"""The Entity Transformer both ways share (docs/design/selfplay-base.md, section 2). Needs PyTorch."""

from __future__ import annotations

from dataclasses import dataclass
from typing import NamedTuple

import numpy as np
import torch
from torch import nn

from dominion import FIRST_CARD, layout
from dominion.selfplay.collect import CARD_PLANS, GAME_PLANS, LAP_PLANS, LAPS, MARGINS
from dominion.selfplay.tokens import (
    CARD_NUMBERS, CARDS, DECISION, EFFECT_KINDS, EFFECT_NUMBERS, EFFECT_ROWS, GLOBALS, ME, MOMENTS, NO_CARD, OTHER,
    PLAYER_NUMBERS, SPLITS, STEPS, TURN, TURN_NUMBERS, Tokens,
)


@dataclass(frozen=True)
class NetConfig:
    """``plan`` is the predictions of the laps ahead and of the end (``Plan``): ``"none"``; ``"read"``, whose
    gradient stops before the rest of the network, so that they change no play; or ``"shape"``.
    ``memo`` is the rows ``think`` writes from what is known at the start; 0 for none."""

    width: int
    layers: int
    heads: int
    feed: int
    plan: str = "none"
    memo: int = 0
    memo_layers: int = 4

    def __post_init__(self) -> None:
        if self.plan not in ("none", "read", "shape"):
            raise ValueError(f"plan is none, read or shape, not {self.plan!r}")


SIZES = {
    "xxs": NetConfig(width=32, layers=4, heads=4, feed=128),
    "xs": NetConfig(width=64, layers=4, heads=4, feed=256),
    "s": NetConfig(width=128, layers=4, heads=4, feed=512),
    "m": NetConfig(width=256, layers=5, heads=8, feed=1024),
    "l": NetConfig(width=384, layers=8, heads=8, feed=1536),
}
"""The rungs of the ladder (docs/design/selfplay-base.md, section 8), each about four times the last.
``xxs`` is a point for the slopes; methods are tried at ``xs``."""


class Plan(NamedTuple):
    """Logits of the predictions of ``collect.Plans``, by the name of the label, seen from the deciding
    player. Never part of a value, a policy or a search."""

    laps: dict[str, torch.Tensor]  # (n, LAPS, classes) each, of LAP_PLANS
    game: dict[str, torch.Tensor]  # (n, classes) each, of GAME_PLANS
    cards: dict[str, torch.Tensor]  # (n, k, classes) each, of CARD_PLANS


class Output(NamedTuple):
    """For ``n`` decisions, seen from the deciding player."""

    policy: torch.Tensor  # (n, a) log-probability of each of ``Tokens.action``; -inf past the last
    result: torch.Tensor  # (n, 3) logits of win, tie, loss
    margin: torch.Tensor  # (n, MARGINS) logits of the own points less the other's at the end, by class
    plan: Plan | None  # unless ``NetConfig.plan`` is "none"
    memo_plan: Plan | None  # the same from the memo alone, when there is one too

    def value(self) -> torch.Tensor:
        """``(n,)`` chance to win less chance to lose, in -1..1."""
        p = self.result.softmax(-1)
        return p[:, 0] - p[:, 2]


def _mlp(inputs: int, width: int, outputs: int) -> nn.Sequential:
    return nn.Sequential(nn.Linear(inputs, width), nn.GELU(), nn.Linear(width, outputs))


class Block(nn.Module):
    """Pre-norm self-attention and feed-forward; ``seen`` is false at the tokens nobody attends to."""

    def __init__(self, config: NetConfig):
        super().__init__()
        self.heads = config.heads
        self.norm = nn.LayerNorm(config.width)
        self.project = nn.Linear(config.width, 3 * config.width)
        self.out = nn.Linear(config.width, config.width)
        self.feed = nn.Sequential(nn.LayerNorm(config.width), _mlp(config.width, config.feed, config.width))

    def forward(self, x: torch.Tensor, seen: torch.Tensor) -> torch.Tensor:
        q, k, v = self.project(self.norm(x)).unflatten(-1, (3, self.heads, -1)).permute(2, 0, 3, 1, 4)
        mixed = nn.functional.scaled_dot_product_attention(q, k, v, attn_mask=seen[:, None, None])
        x = x + self.out(mixed.transpose(1, 2).flatten(2))
        return x + self.feed(x)


class PlanHeads(nn.Module):
    """``Plan`` from one vector a row and one vector a card token."""

    def __init__(self, summary: int, card: int, width: int, shape: bool):
        super().__init__()
        self.shape = shape
        self.row = _mlp(summary, width, LAPS * sum(LAP_PLANS.values()) + sum(GAME_PLANS.values()))
        self.card = _mlp(summary + card, width, sum(CARD_PLANS.values()))

    def forward(self, summary: torch.Tensor, cards: torch.Tensor) -> Plan:
        if not self.shape:
            summary, cards = summary.detach(), cards.detach()
        each = torch.cat([cards, summary.unsqueeze(1).expand(-1, cards.shape[1], -1)], -1)
        laps, game = self.row(summary).split([LAPS * sum(LAP_PLANS.values()), sum(GAME_PLANS.values())], -1)
        return Plan(*(
            dict(zip(sizes, x.split(list(sizes.values()), -1)))
            for sizes, x in ((LAP_PLANS, laps.unflatten(-1, (LAPS, -1))), (GAME_PLANS, game), (CARD_PLANS, self.card(each)))
        ))  # fmt: skip


class EntityTransformer(nn.Module):
    """A card is its effects through one matrix plus a vector of its own that starts at 0, so a card
    never trained on is read from its effects alone. The policy scores each legal action from the
    token it points to, the decision and the turn; nothing depends on the order of the card tokens."""

    def __init__(self, config: NetConfig, cards: np.ndarray, effects: np.ndarray):
        """``effects[i]`` is the row of card number ``cards[i]`` (``dominion.selfplay.effects.rows``). A
        card without a row turns every answer of its game to NaN, never to a card that does nothing."""
        super().__init__()
        width = config.width
        self.config = config
        table = np.full((CARDS + 1, effects.shape[1]), np.nan, np.float32)
        table[cards], table[NO_CARD] = effects, 0
        self.register_buffer("effects", torch.from_numpy(table), persistent=False)
        self.effect = nn.Linear(effects.shape[1], width, bias=False)
        self.own = nn.Embedding(CARDS + 1, width, padding_idx=NO_CARD)
        self.card_numbers = nn.Linear(len(CARD_NUMBERS), width)
        self.player_numbers = nn.Linear(len(PLAYER_NUMBERS), width)
        self.turn_numbers = nn.Linear(len(TURN_NUMBERS), width)
        self.role = nn.Embedding(GLOBALS, width)
        self.phase = nn.Embedding(len(layout.PHASES), width)
        self.step = nn.Embedding(STEPS, width)
        self.given = nn.Embedding(FIRST_CARD + 1, width)
        self.effect_kind = nn.Embedding(len(EFFECT_KINDS), width)
        self.effect_moment = nn.Embedding(len(MOMENTS) + 1, width)
        self.effect_depth = nn.Embedding(EFFECT_ROWS + 1, width)
        self.effect_about = nn.Linear(width, width, bias=False)
        self.effect_numbers = nn.Linear(len(EFFECT_NUMBERS), width)
        self.blocks = nn.ModuleList(Block(config) for _ in range(config.layers))
        self.norm = nn.LayerNorm(width)
        self.verb = nn.Embedding(FIRST_CARD + 1, width)
        self.score = _mlp(3 * width, width, 1)
        self.outcome = _mlp(4 * width, width, 3 + MARGINS)
        shape = config.plan == "shape"
        self.plan = PlanHeads(4 * width, width, width, shape) if config.plan != "none" else None
        self.memo_plan = None
        if config.memo:
            self.memo = nn.Parameter(torch.randn(config.memo, width) * 0.02)
            self.seat = nn.Embedding(2, width)
            self.split = nn.Embedding(SPLITS, width)
            self.think_blocks = nn.ModuleList(Block(config) for _ in range(config.memo_layers))
            self.think_norm = nn.LayerNorm(width)
            self.memo_plan = PlanHeads(width, width, width, shape) if config.plan != "none" else None
        nn.init.zeros_(self.own.weight)
        for last in (self.score[-1], self.outcome[-1]):
            nn.init.normal_(last.weight, std=0.01)
            nn.init.zeros_(last.bias)

    def _what(self, card: torch.Tensor) -> torch.Tensor:
        return self.effect(self.effects[card]) + self.own(card)

    def think(self, tokens: Tokens) -> torch.Tensor:
        """``(n, memo, width)``: the memo rows of each decision's game and player. They depend on the
        kinds, the landscapes, the seat and ``split`` alone, so they are the same at every decision of
        the game and a caller may compute them once for each game, player and state of the weights."""
        t = tokens
        start = self.seat(t.player_numbers[:, 0, PLAYER_NUMBERS.index("seat")].long()) + self.split(t.split)
        x = torch.cat([start.unsqueeze(1), self.memo.expand(len(start), -1, -1), self._what(t.card)], 1)
        rows = 1 + self.config.memo
        seen = nn.functional.pad(t.present, (rows, 0), value=True)
        for block in self.think_blocks:
            x = block(x, seen)
        return self.think_norm(x[:, 1:rows])

    def _effects(self, t: Tokens) -> torch.Tensor:
        return (
            self.effect_kind(t.effect_kind.clamp(min=0))
            + self._what(t.effect_card)
            + self.effect_about(self._what(t.effect_about))
            + self.effect_moment(t.effect_moment + 1)
            + self.effect_depth(t.effect_depth + 1)
            + self.effect_numbers(t.effect_numbers)
        )

    def forward(self, tokens: Tokens, memo: torch.Tensor | None = None) -> Output:
        """``memo`` is what ``think`` said of these decisions; it is computed here when not given."""
        t = tokens
        phase = self.phase(t.phase)
        turn = self.turn_numbers(t.turn_numbers) + phase
        decision = self._what(t.asker) + self.step(t.step) + self.given(t.given) + phase
        both = self.player_numbers(t.player_numbers)
        globals_ = torch.stack([turn, both[:, 0], both[:, 1], decision], 1) + self.role.weight
        cards = self._what(t.card) + self.card_numbers(t.card_numbers)
        rows, seen = [globals_, cards], nn.functional.pad(t.present, (GLOBALS, 0), value=True)
        if t.effect_kind.shape[1]:
            rows.append(self._effects(t))
            seen = torch.cat([seen, t.effect_kind >= 0], 1)
        if self.config.memo:
            memo = self.think(t) if memo is None else memo
            rows.append(memo)
            seen = nn.functional.pad(seen, (0, self.config.memo), value=True)
        x = torch.cat(rows, 1)
        for block in self.blocks:
            x = block(x, seen)
        x = self.norm(x)

        legal = t.action >= 0
        pointed = x.gather(1, t.target.unsqueeze(-1).expand(-1, -1, x.shape[-1]))
        pointed = pointed + self.verb(t.action.clamp(0, FIRST_CARD))
        context = x[:, [DECISION, TURN]].flatten(1).unsqueeze(1).expand(-1, legal.shape[1], -1)
        scores = self.score(torch.cat([pointed, context], -1)).squeeze(-1)
        policy = scores.masked_fill(~legal, -torch.inf).log_softmax(-1)

        x_cards = x[:, GLOBALS : GLOBALS + t.card.shape[1]] * t.present.unsqueeze(-1)
        mean = x_cards.sum(1) / t.present.sum(1, keepdim=True).clamp(min=1)
        summary = torch.cat([x[:, [TURN, ME, OTHER]].flatten(1), mean], -1)
        end = self.outcome(summary)
        plan = self.plan(summary, x_cards) if self.plan else None
        memo_plan = self.memo_plan(memo.mean(1), self._what(t.card)) if self.memo_plan else None
        return Output(policy, end[:, :3], end[:, 3:], plan, memo_plan)


def to_torch(tokens: Tokens, device: torch.device | str = "cpu") -> Tokens:
    """The same decisions as tensors on ``device``."""
    return Tokens(*(torch.from_numpy(a).to(device) for a in tokens))
