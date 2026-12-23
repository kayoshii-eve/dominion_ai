"""The Entity Transformer both ways share (docs/design/selfplay-base.md, section 2). Needs PyTorch."""

from __future__ import annotations

from dataclasses import dataclass
from typing import NamedTuple

import numpy as np
import torch
from torch import nn

from dominion import FIRST_CARD, layout
from dominion.selfplay.tokens import (
    CARD_NUMBERS, CARDS, DECISION, GLOBALS, ME, NO_CARD, OTHER, PLAYER_NUMBERS, STEPS, TURN, TURN_NUMBERS, Tokens,
)

@dataclass(frozen=True)
class NetConfig:
    width: int
    layers: int
    heads: int
    feed: int


SIZES = {
    "xxs": NetConfig(width=32, layers=4, heads=4, feed=128),
    "xs": NetConfig(width=64, layers=4, heads=4, feed=256),
    "s": NetConfig(width=128, layers=4, heads=4, feed=512),
    "m": NetConfig(width=256, layers=5, heads=8, feed=1024),
    "l": NetConfig(width=384, layers=8, heads=8, feed=1536),
}
"""The rungs of the ladder (docs/design/selfplay-base.md, section 8), each about four times the last.
``xxs`` is a point for the slopes; methods are tried at ``xs``."""


class Output(NamedTuple):
    """For ``n`` decisions, seen from the deciding player."""

    policy: torch.Tensor  # (n, a) log-probability of each of ``Tokens.action``; -inf past the last
    result: torch.Tensor  # (n, 3) logits of win, tie, loss
    margin: torch.Tensor  # (n,) own points less the other's at the end, in tens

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
        self.blocks = nn.ModuleList(Block(config) for _ in range(config.layers))
        self.norm = nn.LayerNorm(width)
        self.verb = nn.Embedding(FIRST_CARD + 1, width)
        self.score = _mlp(3 * width, width, 1)
        self.outcome = _mlp(4 * width, width, 4)
        nn.init.zeros_(self.own.weight)
        for last in (self.score[-1], self.outcome[-1]):
            nn.init.normal_(last.weight, std=0.01)
            nn.init.zeros_(last.bias)

    def _what(self, card: torch.Tensor) -> torch.Tensor:
        return self.effect(self.effects[card]) + self.own(card)

    def forward(self, tokens: Tokens) -> Output:
        t = tokens
        phase = self.phase(t.phase)
        turn = self.turn_numbers(t.turn_numbers) + phase
        decision = self._what(t.asker) + self.step(t.step) + phase
        both = self.player_numbers(t.player_numbers)
        globals_ = torch.stack([turn, both[:, 0], both[:, 1], decision], 1) + self.role.weight
        cards = self._what(t.card) + self.card_numbers(t.card_numbers)
        x = torch.cat([globals_, cards], 1)
        seen = nn.functional.pad(t.present, (GLOBALS, 0), value=True)
        for block in self.blocks:
            x = block(x, seen)
        x = self.norm(x)

        legal = t.action >= 0
        pointed = x.gather(1, t.target.unsqueeze(-1).expand(-1, -1, x.shape[-1]))
        pointed = pointed + self.verb(t.action.clamp(0, FIRST_CARD))
        context = x[:, [DECISION, TURN]].flatten(1).unsqueeze(1).expand(-1, legal.shape[1], -1)
        scores = self.score(torch.cat([pointed, context], -1)).squeeze(-1)
        policy = scores.masked_fill(~legal, -torch.inf).log_softmax(-1)

        x_cards = x[:, GLOBALS:] * t.present.unsqueeze(-1)
        mean = x_cards.sum(1) / t.present.sum(1, keepdim=True).clamp(min=1)
        end = self.outcome(torch.cat([x[:, [TURN, ME, OTHER]].flatten(1), mean], -1))
        return Output(policy, end[:, :3], end[:, 3])


def to_torch(tokens: Tokens, device: torch.device | str = "cpu") -> Tokens:
    """The same decisions as tensors on ``device``."""
    return Tokens(*(torch.from_numpy(a).to(device) for a in tokens))
