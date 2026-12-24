"""The network both ways share (docs/design/selfplay-base.md): a plain pre-norm Transformer over one
scene row and one row a card kind. Needs PyTorch.

A card's score is read from its row by one vector shared by all of them; the scores of the modes and
of Stop, and the chance to win, from the scene row. The readouts start at 0, so an untrained network
plays every legal action alike and gives one half. Nothing depends on the order of the card rows.

Two options of ``NetConfig`` make one mechanism of planning. The memo is rows that the network writes
for itself before the first turn, by reading the kingdom through its own blocks; they stand beside the
card rows at every decision after. ``foresee`` makes it say at every decision how the game will end.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import NamedTuple

import torch
from torch import nn

from dominion import FIRST_CARD, layout
from dominion.selfplay.collect import Ending
from dominion.selfplay.tokens import CARD_NUMBERS, CARDS, NO_CARD, OWNERS, SCENE_NUMBERS, STEPS, Tokens

HEADS = 4
"""Attention heads of every size; the weights do not depend on it."""


@dataclass(frozen=True)
class NetConfig:
    width: int
    layers: int
    memo: int = 0  # rows of the memo; 0: none
    reads: int = 1  # times the kingdom is read, each with the memo the last one left
    foresee: bool = False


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
        q, k, v = self.project(self.norm(x)).unflatten(-1, (3, HEADS, -1)).permute(2, 0, 3, 1, 4)
        mixed = nn.functional.scaled_dot_product_attention(q, k, v, attn_mask=seen[:, None, None])
        x = x + self.out(mixed.transpose(1, 2).flatten(2))
        return x + self.feed(x)


class EntityTransformer(nn.Module):
    def __init__(self, config: NetConfig):
        super().__init__()
        self.config = config
        width = config.width
        self.card = nn.Embedding(CARDS + 1, width)
        self.card_numbers = nn.Linear(len(CARD_NUMBERS), width)
        self.scene_numbers = nn.Linear(len(SCENE_NUMBERS), width)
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
        # Made last, so that the options leave the weights above as they are without them.
        if config.memo:
            self.blank = nn.Parameter(0.1 * torch.randn(config.memo, width))
            self.write = nn.Linear(width, width)
            nn.init.zeros_(self.write.bias)
        if config.foresee:
            self.register_buffer("owners", torch.from_numpy(OWNERS), persistent=False)
            self.last_cards = nn.Linear(width, 2)
            self.last_turn = nn.Linear(width, 2)
            for weight in (*self.last_cards.parameters(), *self.last_turn.parameters()):
                nn.init.zeros_(weight)

    def think(self, card: torch.Tensor) -> torch.Tensor:
        """The memo ``(g, memo, width)`` of ``g`` games from ``Tokens.card``, their kinds of card, which
        is all that is known before the cards are dealt."""
        cards = self.card(card) + self.card_numbers.bias  # the row of a card that is nowhere yet
        seen = nn.functional.pad(card != NO_CARD, (self.config.memo, 0), value=True)
        memo = self.blank.expand(len(card), -1, -1)
        for _ in range(self.config.reads):
            memo = self.blank + self.write(self._body(torch.cat([memo, cards], 1), seen)[:, : self.config.memo])
        return memo

    def _body(self, x: torch.Tensor, seen: torch.Tensor) -> torch.Tensor:
        for block in self.blocks:
            x = block(x, seen)
        return self.norm(x)

    def forward(self, tokens: Tokens, memo: torch.Tensor | None = None) -> Output:
        """``memo`` is ``think(tokens.card)`` where the caller kept it."""
        t = tokens
        if memo is None and self.config.memo:
            memo = self.think(t.card)
        scene = self.scene_numbers(t.scene_numbers) + self.phase(t.phase) + self.step(t.step) + self.given(t.given)
        cards = self.card(t.card) + self.card_numbers(t.card_numbers)
        before = 1 + self.config.memo
        x = torch.cat([scene[:, None], *([] if memo is None else [memo]), cards], 1)
        x = self._body(x, nn.functional.pad(t.card != NO_CARD, (before, 0), value=True))

        scores = torch.cat([self.mode_scores(x[:, 0]), self.card_score(x[:, before:]).squeeze(-1)], 1)
        policy = scores.gather(1, t.read).masked_fill(t.action < 0, -torch.inf).log_softmax(-1)
        ending = None
        if self.config.foresee:
            provinces, turns = self.last_turn(x[:, 0]).unbind(-1)
            ending = Ending(t.card_numbers @ self.owners + self.last_cards(x[:, before:]), provinces, turns)
        return Output(policy, self.win(x[:, 0]).squeeze(-1), ending)


def to_torch(tokens: Tokens, device: torch.device | str = "cpu") -> Tokens:
    """The same decisions as tensors on ``device``."""
    return Tokens(*(torch.from_numpy(a).to(device) for a in tokens))
