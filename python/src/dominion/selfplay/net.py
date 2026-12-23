"""The Entity Transformer both ways share (docs/design/selfplay-base.md, section 2). Needs PyTorch."""

from __future__ import annotations

from dataclasses import dataclass
from typing import NamedTuple

import numpy as np
import torch
from torch import nn

from dominion.selfplay.tokens import Tokens

EFFECTS = 32
"""Columns of the effect table (``dominion.selfplay.effects``)."""


@dataclass(frozen=True)
class NetConfig:
    width: int
    layers: int
    heads: int
    feed: int


SMALL = NetConfig(width=128, layers=4, heads=4, feed=512)
LARGE = NetConfig(width=256, layers=5, heads=8, feed=1024)
CLOUD = NetConfig(width=384, layers=8, heads=8, feed=1536)


class Output(NamedTuple):
    """For ``n`` decisions, seen from the deciding player."""

    policy: torch.Tensor  # (n, a) log-probability of each of ``Tokens.action``; -inf past the last
    result: torch.Tensor  # (n, 3) logits of win, tie, loss
    margin: torch.Tensor  # (n,) own points less the other's at the end, in tens

    def value(self) -> torch.Tensor:
        """``(n,)`` chance to win less chance to lose, in -1..1."""
        p = self.result.softmax(-1)
        return p[:, 0] - p[:, 2]


class EntityTransformer(nn.Module):
    def __init__(self, config: NetConfig, effects: np.ndarray):
        """``effects`` is ``(CARDS, EFFECTS)`` float32, one row a card number."""
        super().__init__()
        raise NotImplementedError

    def forward(self, tokens: Tokens) -> Output:
        raise NotImplementedError


def to_torch(tokens: Tokens, device: torch.device | str = "cpu") -> Tokens:
    """The same decisions as tensors on ``device``."""
    return Tokens(*(torch.from_numpy(a).to(device) for a in tokens))
