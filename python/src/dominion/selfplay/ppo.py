"""Way A's learner: PPO on the results of whole games (docs/design/selfplay-base.md, section 4).
Needs PyTorch.

Everything is counted in chances to win, 0 to 1, a tie as half. Nothing is given on the way to the
end of a game and nothing is discounted.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import NamedTuple

import numpy as np
import torch
from torch import nn

from dominion.selfplay.collect import Answer, Decisions, Ending, Roots
from dominion.selfplay.net import EntityTransformer, to_torch
from dominion.selfplay.tokens import NO_CARD, Tokens


@dataclass(frozen=True)
class Settings:
    decisions: int = 65_536  # of finished games, at least, that one update learns from
    epochs: int = 2
    minibatch: int = 4096
    part: int = 1024  # rows sent through the network at once; the gradients of a minibatch are summed
    trace: float = 0.99  # the lambda of GAE
    clip: float = 0.2
    entropy: float = 0.01
    foresee: float = 0.03  # weight of the prediction of the end, where the network makes one
    rate: float = 5e-4
    decay: float = 0.01
    norm: float = 1.0  # the most the gradient's norm may be


class Estimate(NamedTuple):
    advantage: np.ndarray  # (n,) float32, how much better the action did than the chance said before it
    target: np.ndarray  # (n,) float32, in 0..1: what the chance to win is taught
    ending: Ending | None = None  # what a network that foresees is taught of the end


def estimate(decisions: Decisions, trace: float) -> Estimate:
    """GAE over each seat's own decisions of each game: what follows a decision is the same seat's
    next one, however often it or the other seat answers between, and the result after its last."""
    chance = (decisions.value.astype(np.float64) + 1) / 2
    result = (decisions.result.astype(np.float64) + 1) / 2
    last = np.ones(len(chance), bool)
    last[:-1] = (decisions.game[1:] != decisions.game[:-1]) | (decisions.seat[1:] != decisions.seat[:-1])
    change = np.where(last, result, np.roll(chance, -1)) - chance
    advantage, after = np.empty(len(chance)), 0.0
    for i, (ends, by) in enumerate(zip(last[::-1].tolist(), change[::-1].tolist()), 1):
        after = by if ends else by + trace * after
        advantage[-i] = after
    return Estimate(advantage.astype(np.float32), (chance + advantage).astype(np.float32))


class Sampler:
    """Way A's ``Player``: draws each action from the network's policy with the numbers of ``rng``. It
    keeps the memo of every kingdom it meets, so a network that has learned needs a new ``Sampler``."""

    def __init__(self, net: EntityTransformer, rng: np.random.Generator):
        self.net, self.rng = net, rng
        self._memos: dict[bytes, np.ndarray] = {}

    def memo(self, card: np.ndarray) -> torch.Tensor | None:
        """The network's memo for the games of ``Tokens.card``; None from one that writes none."""
        if not self.net.config.memo:
            return None
        device, games = next(self.net.parameters()).device, [kinds.tobytes() for kinds in card]
        new = {game: kinds for game, kinds in zip(games, card) if game not in self._memos}
        if new:
            thought = self.net.think(torch.from_numpy(_padded(np.stack(list(new.values())))).to(device))
            self._memos.update(zip(new, thought.cpu().numpy()))
        return torch.from_numpy(np.stack([self._memos[game] for game in games])).to(device)

    def answer(self, tokens: Tokens, rows: np.ndarray, roots: Roots) -> Answer:
        with torch.no_grad():
            out = self.net(to_torch(tokens, next(self.net.parameters()).device), self.memo(tokens.card))
            said = torch.cat([out.policy.exp(), out.value()[:, None]], 1).cpu().numpy()
        policy, value = said[:, :-1], said[:, -1]
        up_to = policy.cumsum(1, dtype=np.float64)
        drawn = self.rng.random(len(policy)) * up_to[:, -1]
        return Answer((up_to <= drawn[:, None]).sum(1), policy, value)


def _padded(rows: np.ndarray) -> np.ndarray:
    """``rows``, then some of them again up to a power of two: a device compiles for every new shape."""
    return np.resize(rows, (1 << (len(rows) - 1).bit_length(), *rows.shape[1:]))


class Losses(NamedTuple):
    """Means over every decision an update learned from, each as the network said it before the step
    that used it; ``drift`` is of the first minibatch alone."""

    policy: float
    win: float  # cross-entropy of the chance to win with ``Estimate.target``
    entropy: float
    ending: float  # of the end foreseen, ``_ending``; 0 from a network that does not
    clipped: float  # share of decisions whose probability had moved past the clip
    drift: float  # KL from the network that played to the one that begins to learn: games span updates


class Learner:
    def __init__(self, net: EntityTransformer, settings: Settings, rng: np.random.Generator):
        self.net, self.settings, self.rng = net, settings, rng
        self.device = next(net.parameters()).device
        self.optimizer = torch.optim.AdamW(net.parameters(), settings.rate, weight_decay=settings.decay)

    def learn(self, decisions: Decisions, learned: Estimate) -> Losses:
        """One update. The decisions past the last whole minibatch of an epoch, others in each, are
        left out of it: every step then has as many, and the network sees one shape of batch."""
        s, n = self.settings, len(decisions.column)
        gain = learned.advantage - learned.advantage.mean()
        gain /= gain.std() + 1e-8
        before = np.log(decisions.policy[np.arange(n), decisions.column])
        size, sums, drift = min(s.minibatch, n), [], None
        for _ in range(s.epochs):
            order = self.rng.permutation(n)
            for at in range(0, n - size + 1, size):
                self.optimizer.zero_grad()
                rows, memo = order[at : at + size], None
                if self.net.config.memo:  # written once for all parts, and learned from all their decisions
                    kingdoms, of = np.unique(decisions.tokens.card[rows], axis=0, return_inverse=True)
                    written = self.net.think(torch.from_numpy(_padded(kingdoms)).to(self.device))
                    memo = written.detach().requires_grad_()
                for part in np.array_split(np.arange(size), -(-size // s.part)):
                    read = None if memo is None else memo[torch.from_numpy(of[part]).to(self.device)]
                    sums.append(self._part(decisions, gain, learned, before, rows[part], size, read))
                if memo is not None:
                    written.backward(memo.grad)
                nn.utils.clip_grad_norm_(self.net.parameters(), s.norm)
                self.optimizer.step()
                if drift is None:
                    drift = float(torch.stack(sums).sum(0)[-1]) / size
        *means, _ = (torch.stack(sums).sum(0) / (size * (n // size) * s.epochs)).tolist()
        return Losses(*means, drift)

    def _part(
        self, decisions: Decisions, gain: np.ndarray, learned: Estimate, before: np.ndarray, part: np.ndarray, size: int,
        memo: torch.Tensor | None,
    ) -> torch.Tensor:  # fmt: skip
        """Adds the gradient of the rows ``part`` of a minibatch of ``size``; the sums of what
        ``Losses`` averages."""
        arrays = (gain, learned.target, before, decisions.column)
        gain, target, before, column = (torch.from_numpy(x[part]).to(self.device) for x in arrays)
        tokens = to_torch(Tokens(*(x[part] for x in decisions.tokens)), self.device)
        out = self.net(tokens, memo)
        moved = out.policy.gather(1, column[:, None])[:, 0] - before
        ratio, clip = moved.exp(), self.settings.clip
        policy = -torch.minimum(ratio * gain, ratio.clamp(1 - clip, 1 + clip) * gain).sum()
        win = nn.functional.binary_cross_entropy_with_logits(out.win, target, reduction="sum")
        entropy = -(out.policy.exp() * out.policy.masked_fill(out.policy == -torch.inf, 0)).sum()
        ending = torch.zeros_like(win)
        if out.ending is not None:
            came = Ending(*(torch.from_numpy(x[part]).to(self.device) for x in learned.ending))
            ending = _ending(out.ending, came, tokens.card != NO_CARD)
        ((policy + win - self.settings.entropy * entropy + self.settings.foresee * ending) / size).backward()
        with torch.no_grad():
            return torch.stack([policy, win, entropy, ending, ((ratio - 1).abs() > clip).sum(), (ratio - 1 - moved).sum()])


def _ending(said: Ending, came: Ending, present: torch.Tensor) -> torch.Tensor:
    """The sum over the decisions of how wrong the end foreseen was: the squares of the tens of cards of
    all kinds and of the tens of turns, each straight past ten, and the cross-entropy of the Province pile."""
    huber = nn.functional.smooth_l1_loss
    cards = huber(said.cards[present], came.cards[present], reduction="sum")
    turns = huber(said.turns, came.turns, reduction="sum")
    return cards + turns + nn.functional.binary_cross_entropy_with_logits(said.provinces, came.provinces, reduction="sum")
