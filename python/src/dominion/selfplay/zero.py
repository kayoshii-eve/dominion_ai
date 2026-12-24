"""Way B: a tree search at every decision, and what the network learns from it (docs/design/selfplay-base.md,
section 5). Needs PyTorch."""

from __future__ import annotations

import numpy as np
import torch

from dominion.selfplay.collect import Answer, Decisions, Roots
from dominion.selfplay.net import EntityTransformer, Output, to_torch
from dominion.selfplay.ppo import Estimate, Learner
from dominion.selfplay.search import Evaluate, Leaves, SearchConfig
from dominion.selfplay.tokens import SCENE_NUMBERS, Tokens, tokenize
from dominion.selfplay.tree import Tree

_OWN_TURN = SCENE_NUMBERS.index("own_turn")


def leaves(net: EntityTransformer) -> Evaluate:
    """What ``net`` says of the rows a search asks about."""
    device = next(net.parameters()).device

    def evaluate(obs: np.ndarray, mask: np.ndarray) -> Leaves:
        with torch.no_grad():
            out = net(to_torch(tokenize(obs, mask), device))
            said = torch.cat([out.policy.exp(), out.value()[:, None]], 1).cpu().numpy()
        return Leaves(said[:, :-1], said[:, -1])

    return evaluate


class Searcher:
    """Way B's ``Player``: answers with the shares of the visits. It draws an action by them in its first
    ``drawn`` own turns and takes the most visited one later. The value is the search's; NaN with one
    legal action, where nothing is searched."""

    def __init__(self, net: EntityTransformer, config: SearchConfig, rng: np.random.Generator, threads: int = 2, drawn: int = 10):
        self.tree, self.rng, self.drawn, self._evaluate = Tree(config, threads=threads), rng, drawn, leaves(net)

    def answer(self, tokens: Tokens, rows: np.ndarray, roots: Roots) -> Answer:
        found = self.tree.run(roots.sample_game, rows, self._evaluate, int(self.rng.integers(2**63)))
        policy = np.zeros(tokens.action.shape, np.float32)
        for share, root in zip(policy, found):
            share[: len(root.visits)] = root.visits / root.visits.sum()
        up_to = policy.cumsum(1, dtype=np.float64)
        drawn = self.rng.random(len(policy)) * up_to[:, -1]
        early = np.rint(10 * tokens.scene_numbers[:, _OWN_TURN]) <= self.drawn
        column = np.where(early, (up_to <= drawn[:, None]).sum(1), policy.argmax(1))
        return Answer(column, policy, np.array([r.value for r in found], np.float32))


def results(decisions: Decisions) -> Estimate:
    """Way B's targets of the chance to win: the result of the game. The advantage is only for the log."""
    result = (decisions.result + 1) / 2
    return Estimate(np.nan_to_num(result - (decisions.value + 1) / 2), result)


class VisitLearner(Learner):
    """Teaches the policy the shares of the visits, by their cross-entropy over the legal actions, where
    there was a search. ``Losses.drift`` is the KL from the network to the search's shares."""

    def _acts(
        self, out: Output, decisions: Decisions, gain: np.ndarray, before: np.ndarray, part: np.ndarray
    ) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
        shares = decisions.policy[part] * ~np.isnan(decisions.value[part])[:, None]
        shares = torch.from_numpy(shares).to(self.device)
        policy = -(shares * out.policy.masked_fill(out.policy == -torch.inf, 0)).sum()
        with torch.no_grad():
            return policy, torch.zeros_like(policy), policy + torch.xlogy(shares, shares).sum()
