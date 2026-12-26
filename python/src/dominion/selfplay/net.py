"""The network both ways share (docs/design/selfplay-base.md): a plain pre-norm Transformer over one
scene row and one row a card kind. Needs PyTorch.

A card's score is read from its row by one vector shared by all of them; the scores of the modes and
of Stop, and the chance to win, from the scene row. The readouts start at 0, so an untrained network
plays every legal action alike and gives one half. Nothing depends on the order of the card rows.

A card's vector is learnt from random numbers. With a ``card_table``, a row of numbers by card
number that is known before any game, it is instead a learnt linear map of the card's row plus a
learnt remainder that starts at 0: cards with like rows start alike, and a card no game has held is
read through the map the others taught.

With ``NetConfig.foresee`` it also says at every decision how the game will end: from each card row, the
cards of that kind each player will own; from the scene row, the Province pile and the turns to come.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import NamedTuple

import numpy as np
import torch
from torch import nn

from dominion import FIRST_CARD, layout
from dominion.selfplay.collect import Ending
from dominion.selfplay.tokens import CARD_NUMBERS, CARDS, FACTS, NO_CARD, OWNERS, SCENE_NUMBERS, STEPS, Tokens

HEADS = 4
"""Attention heads of every size; the weights do not depend on it."""


@dataclass(frozen=True)
class NetConfig:
    width: int
    layers: int
    facts: bool = False
    """Whether it reads the columns ``tokens.FACTS``. Without them its weights, those a seed draws
    included, and its answers are as if the rows did not hold these facts."""
    foresee: bool = False
    """Whether it says ``Output.ending``."""


SIZES = {
    "xxs": NetConfig(width=32, layers=4),
    "xs": NetConfig(width=64, layers=4),
    "s": NetConfig(width=128, layers=4),
    "m": NetConfig(width=256, layers=5),
    "l": NetConfig(width=384, layers=8),
}
"""The rungs of the ladder. ``xxs`` is a point for the slopes; methods are tried at ``xs``."""


class Output(NamedTuple):
    """For ``n`` decisions, seen from the deciding player."""

    policy: torch.Tensor  # (n, a) log-probability of each of ``Tokens.action``; -inf past the last
    win: torch.Tensor  # (n,) logit of the chance p to win, a tie as half
    ending: Ending | None = None

    def value(self) -> torch.Tensor:
        """``(n,)`` the chance to win less the chance to lose, ``2p - 1`` in -1..1: the value every
        caller of the network gets (``collect.Answer.value``, ``search.Leaves.value``)."""
        return 2 * torch.sigmoid(self.win) - 1


class Block(nn.Module):
    """Pre-norm self-attention and feed-forward; ``seen`` is false at the rows nobody attends to."""

    def __init__(self, width: int):
        super().__init__()
        self.norm = nn.LayerNorm(width)
        self.project = nn.Linear(width, 3 * width)
        self.out = nn.Linear(width, width)
        self.feed = nn.Sequential(nn.LayerNorm(width), nn.Linear(width, 4 * width), nn.GELU(), nn.Linear(4 * width, width))

    def forward(self, x: torch.Tensor, seen: torch.Tensor) -> torch.Tensor:
        return self.masked(x, seen[:, None, None])

    def masked(self, x: torch.Tensor, mask: torch.Tensor) -> torch.Tensor:
        """``mask`` broadcasts to ``(n, HEADS, rows, rows)``: true where the first row attends to the second."""
        q, k, v = self.project(self.norm(x)).unflatten(-1, (3, HEADS, -1)).permute(2, 0, 3, 1, 4)
        mixed = nn.functional.scaled_dot_product_attention(q, k, v, attn_mask=mask)
        x = x + self.out(mixed.transpose(1, 2).flatten(2))
        return x + self.feed(x)


class EntityTransformer(nn.Module):
    def __init__(self, config: NetConfig, card_table: np.ndarray | None = None):
        """``card_table`` is ``(CARDS + 1, d)``, such as ``effects.table()``; its rows should have a
        mean squared length near 1, so that the vectors start as large as without it."""
        super().__init__()
        width = config.width
        self.card = nn.Embedding(CARDS + 1, width)
        # Without ``facts`` it reads each kind of row up to the first column that came with them, and
        # reads as 0 the three card columns that had their place before the rows filled them.
        cards, scene = len(CARD_NUMBERS), len(SCENE_NUMBERS)
        read = None
        if not config.facts:
            cards, scene = CARD_NUMBERS.index("owed"), SCENE_NUMBERS.index("answered_0")
            read = torch.tensor([float(n not in FACTS) for n in CARD_NUMBERS[:cards]])
        self.card_columns, self.scene_columns = cards, scene
        self.register_buffer("read", read, persistent=False)
        self.card_numbers = nn.Linear(cards, width)
        self.scene_numbers = nn.Linear(scene, width)
        self.phase = nn.Embedding(len(layout.PHASES), width)
        self.step = nn.Embedding(STEPS, width)
        self.given = nn.Embedding(FIRST_CARD + 1, width)
        self.blocks = nn.ModuleList(Block(width) for _ in range(config.layers))
        self.norm = nn.LayerNorm(width)
        self.card_score = nn.Linear(width, 1, bias=False)
        self.mode_scores = nn.Linear(width, FIRST_CARD)
        self.win = nn.Linear(width, 1)
        for vectors in (self.card, self.phase, self.step, self.given):
            nn.init.normal_(vectors.weight, std=0.1)
        for weight in (self.card_score.weight, *self.mode_scores.parameters(), *self.win.parameters()):
            nn.init.zeros_(weight)
        self.foresee = config.foresee
        if config.foresee:  # made last: the weights above are the same with it and without
            self.register_buffer("owners", torch.from_numpy(OWNERS), persistent=False)
            self.last_cards = nn.Linear(width, 2)
            self.last_turn = nn.Linear(width, 2)
            for weight in (*self.last_cards.parameters(), *self.last_turn.parameters()):
                nn.init.zeros_(weight)
        self.card_map = None
        if card_table is not None:
            self.register_buffer("card_table", torch.tensor(card_table, dtype=torch.float32))
            self.card_map = nn.Linear(self.card_table.shape[1], width, bias=False)
            nn.init.normal_(self.card_map.weight, std=0.1)
            nn.init.zeros_(self.card.weight)

    def card_vectors(self, card: torch.Tensor) -> torch.Tensor:
        """``(*card.shape, width)``, the vectors of card numbers."""
        if self.card_map is None:
            return self.card(card)
        return self.card_map(self.card_table[card]) + self.card(card)

    def forward(self, tokens: Tokens) -> Output:
        t = tokens
        numbers = t.card_numbers[..., : self.card_columns]
        if self.read is not None:
            numbers = numbers * self.read
        scene = self.scene_numbers(t.scene_numbers[..., : self.scene_columns])
        scene = scene + self.phase(t.phase) + self.step(t.step) + self.given(t.given)
        cards = self.card_vectors(t.card) + self.card_numbers(numbers)
        x = torch.cat([scene[:, None], cards], 1)
        seen = nn.functional.pad(t.card != NO_CARD, (1, 0), value=True)
        for block in self.blocks:
            x = block(x, seen)
        x = self.norm(x)

        scores = torch.cat([self.mode_scores(x[:, 0]), self.card_score(x[:, 1:]).squeeze(-1)], 1)
        policy = scores.gather(1, t.read).masked_fill(t.action < 0, -torch.inf).log_softmax(-1)
        ending = None
        if self.foresee:
            provinces, turns = self.last_turn(x[:, 0]).unbind(-1)
            ending = Ending(t.card_numbers @ self.owners + self.last_cards(x[:, 1:]), provinces, turns)
        return Output(policy, self.win(x[:, 0]).squeeze(-1), ending)


def to_torch(tokens: Tokens, device: torch.device | str = "cpu") -> Tokens:
    """The same decisions as tensors on ``device``."""
    return Tokens(*(torch.from_numpy(a).to(device) for a in tokens))
