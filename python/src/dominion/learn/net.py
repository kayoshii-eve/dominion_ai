"""The policy and value network over a feature batch (``dominion.learn.features``).

Every card slot goes through one encoder of (card embedding, embedding of the pile's Trait, 18
counts), the second zero when the pile has no Trait; the present slots are
pooled by sum and by maximum, so the output does not depend on the order of the slots. A trunk
reads the pooled vector and the context. The policy head gives the ``FIRST_CARD`` actions that
are not cards (modes and Stop) and one vector, whose inner product with each card's embedding is
that card's logit. With ``own_output`` the policy head takes the inner product with card vectors
of its own, 0 at first, so a card that was never a legal action keeps logit 0. The value head
gives one number, the predicted return (for stage 1, minus the own turns left).
"""

from __future__ import annotations

from dataclasses import dataclass

import torch
from torch import nn

from dominion import FIRST_CARD
from dominion.learn.features import CARDS, CONTEXT, COUNTS, NO_CARD, Features


@dataclass(frozen=True)
class NetConfig:
    """The sizes of the network (docs/design/stage1-learner.md)."""

    embed: int = 32
    slot: int = 64
    trunk: int = 128
    own_output: bool = False  # the policy head's card vectors are a table of their own, 0 at first


def _layers(inputs: int, width: int) -> nn.Sequential:
    return nn.Sequential(nn.Linear(inputs, width), nn.ReLU(), nn.Linear(width, width), nn.ReLU())


def to_torch(features: Features, device: torch.device | str = "cpu") -> Features:
    """The same batch as tensors on ``device``; on the CPU they share the arrays' memory."""
    return Features(*(torch.from_numpy(a).to(device) for a in features))


class PolicyValueNet(nn.Module):
    def __init__(self, config: NetConfig = NetConfig()):
        super().__init__()
        self.config = config
        # The last row stands for "no card" and stays zero.
        self.embed = nn.Embedding(CARDS + 1, config.embed, padding_idx=NO_CARD)
        self.slot = _layers(2 * config.embed + COUNTS, config.slot)
        self.trunk = _layers(2 * config.slot + CONTEXT + 2 * config.embed, config.trunk)
        self.policy = nn.Linear(config.trunk, FIRST_CARD + config.embed)
        self.value = nn.Linear(config.trunk, 1)
        if config.own_output:
            self.output = nn.Parameter(torch.zeros(CARDS, config.embed))

    def forward(self, features: Features) -> tuple[torch.Tensor, torch.Tensor]:
        """Log-probabilities ``(n, ACTIONS)`` and values ``(n,)`` of a batch of tensors.

        An action outside the mask has probability exactly 0: its logit is -1e9, which leaves
        ``p * log p`` at 0 and its gradient finite. -inf, or the most negative float32, gives NaN.
        """
        card, trait, counts, present, context, context_card, mask = features
        slots = self.slot(torch.cat([self.embed(card), self.embed(trait), counts], -1))
        # The encoder ends in a ReLU, so a zeroed absent slot changes neither the sum nor the maximum.
        slots = slots * present.unsqueeze(-1)
        hidden = self.trunk(
            torch.cat([slots.sum(1), slots.amax(1), context, self.embed(context_card).flatten(1)], -1)
        )
        other, query = self.policy(hidden).split([FIRST_CARD, self.config.embed], -1)
        cards = self.output if self.config.own_output else self.embed.weight[:CARDS]
        logits = torch.cat([other, query @ cards.T], -1)
        logits = logits.masked_fill(~mask, -1e9)
        return logits.log_softmax(-1), self.value(hidden).squeeze(-1)
