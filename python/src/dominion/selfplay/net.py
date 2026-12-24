"""The network both ways share (docs/design/selfplay-base.md): a plain pre-norm Transformer over one
scene row and one row a card kind. Needs PyTorch.

A card's score is read from its row by one vector shared by all of them; the scores of the modes and
of Stop, and the chance to win, from the scene row. The readouts start at 0, so an untrained network
plays every legal action alike and gives one half. Nothing depends on the order of the card rows.
"""

from __future__ import annotations

from dataclasses import dataclass
from math import tau
from typing import NamedTuple

import torch
from torch import nn

from dominion import FIRST_CARD, layout
from dominion.selfplay.tokens import CARD_NUMBERS, CARDS, COUNT_COLUMNS, NO_CARD, SCENE_NUMBERS, STEPS, Tokens

HEADS = 4
"""Attention heads of every size; the weights do not depend on it."""


CAP = 12
"""The largest number of cards that has a mark or a vector of its own; the number in tens goes on."""
PERIODS = (3, 6, 12, 24, 48, 96)
"""The wavelengths, in cards, of the sines of ``waves``."""
COUNTS = ("tenth", "units", "marks", "table", "waves")
"""How a number of cards can be given, the same for every zone and card (docs/design/selfplay-base.md,
section 1). ``tenth``: the number over 10 alone. ``units``: the number itself. The others add to
``tenth`` one weight a column, width and feature: ``marks`` "at least k" for k to ``CAP``, ``table`` a
vector for each number to ``CAP``, ``waves`` a sine and a cosine of each of ``PERIODS``."""


@dataclass(frozen=True)
class NetConfig:
    width: int
    layers: int
    counts: str = "tenth"  # one of COUNTS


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

    def value(self) -> torch.Tensor:
        """``(n,)`` the chance to win less the chance to lose, ``2p - 1`` in -1..1: the value every
        caller of the network gets (``collect.Answer.value``, ``search.Leaves.value``)."""
        return 2 * torch.sigmoid(self.win) - 1


def count_features(n: torch.Tensor, form: str) -> torch.Tensor:
    """``(..., 12)`` of numbers of cards ``n``, all 0 for none."""
    k = torch.arange(1, CAP + 1, device=n.device)
    if form == "marks":
        return (n[..., None] >= k).float()
    if form == "table":
        return (n.clamp(max=CAP)[..., None] == k).float()
    angle = n[..., None] * (tau / torch.tensor(PERIODS, device=n.device))
    return torch.cat([angle.sin(), angle.cos() - 1], -1)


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
        width = config.width
        if config.counts not in COUNTS:
            raise ValueError(f"counts must be one of {COUNTS}, got {config.counts!r}")
        self.counts = config.counts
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
        if config.counts in ("marks", "table", "waves"):
            self.of_count = nn.Linear(len(COUNT_COLUMNS) * CAP, width, bias=False)
        for vectors in (self.card, self.phase, self.step, self.given):
            nn.init.normal_(vectors.weight, std=0.1)
        for weight in (self.card_score.weight, *self.mode_scores.parameters(), *self.win.parameters()):
            nn.init.zeros_(weight)

    def forward(self, tokens: Tokens) -> Output:
        t = tokens
        scene = self.scene_numbers(t.scene_numbers) + self.phase(t.phase) + self.step(t.step) + self.given(t.given)
        cards = self.card(t.card) + self._numbers(t.card_numbers)
        x = torch.cat([scene[:, None], cards], 1)
        seen = nn.functional.pad(t.card != NO_CARD, (1, 0), value=True)
        for block in self.blocks:
            x = block(x, seen)
        x = self.norm(x)

        scores = torch.cat([self.mode_scores(x[:, 0]), self.card_score(x[:, 1:]).squeeze(-1)], 1)
        policy = scores.gather(1, t.read).masked_fill(t.action < 0, -torch.inf).log_softmax(-1)
        return Output(policy, self.win(x[:, 0]).squeeze(-1))

    def _numbers(self, numbers: torch.Tensor) -> torch.Tensor:
        """What the numbers of the card rows add to them."""
        if self.counts == "tenth":
            return self.card_numbers(numbers)
        columns = torch.tensor(COUNT_COLUMNS, device=numbers.device)
        if self.counts == "units":
            scale = torch.ones(numbers.shape[-1], device=numbers.device)
            scale[columns] = 10
            return self.card_numbers(numbers * scale)
        n = (numbers[..., columns] * 10).round()
        return self.card_numbers(numbers) + self.of_count(count_features(n, self.counts).flatten(-2))


def to_torch(tokens: Tokens, device: torch.device | str = "cpu") -> Tokens:
    """The same decisions as tensors on ``device``."""
    return Tokens(*(torch.from_numpy(a).to(device) for a in tokens))
