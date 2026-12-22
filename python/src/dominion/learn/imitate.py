"""Imitation of a rule, the start of a PPO run (examples/imitate_solitaire.py is the command): the
network learns the rule's answer by cross-entropy on its masked policy, and its value head the
returns of the same games.

The first round's games are the rule's own. Each further round is played by the network as it then
is, drawing from its policy, while the rule answers every one of its decisions, so the network also
learns what the rule does in positions the rule never reaches. A round is fitted on all the rounds'
decisions so far.

A return is what PPO's critic is trained on (``dominion.learn.ppo``): the rewards from the decision
to the end of its game in own turns, discounted by ``gamma``, with the training bonus. The bonus is
potential-based and its potential is 0 at an episode's end, so from a decision on it sums to minus
that decision's potential. Only finished games are used, so no return is cut.
"""

from __future__ import annotations

import time
from collections.abc import Callable
from dataclasses import dataclass, fields

import numpy as np
import torch

from dominion.learn.features import featurize
from dominion.learn.net import PolicyValueNet, to_torch
from dominion.learn.ppo import Config
from dominion.solitaire_env import Resolved, SolitaireEnv, advantages

__all__ = ["Examples", "Imitation", "collect", "fit", "imitate", "loss_of", "sampled"]

# Streams of derived seeds, apart from those of dominion.learn.ppo.
_GAMES, _DRAWS, _ORDER = range(10, 13)

Policy = Callable[[np.ndarray, np.ndarray], np.ndarray]
Potential = Callable[[np.ndarray], np.ndarray]


def _derived(*words: int) -> int:
    return int(np.random.SeedSequence(words).generate_state(1)[0])


@dataclass(frozen=True)
class Imitation:
    """How long imitation goes on and how it fits. ``games`` of the rule's own, then ``rounds``
    rounds of ``round_games`` games of the network's; after each, ``epochs`` passes with Adam."""

    games: int = 2000
    rounds: int = 3
    round_games: int = 1000
    epochs: int = 4
    minibatch: int = 512
    lr: float = 1e-3
    value_coef: float = 0.5


@dataclass
class Examples:
    """Decisions of finished games, one per entry of every array."""

    obs: np.ndarray  # int16 (m, OBS_LEN)
    mask: np.ndarray  # bool (m, ACTIONS)
    target: np.ndarray  # int64, the rule's answer to the row
    returns: np.ndarray  # float32, in own turns

    @classmethod
    def concat(cls, parts: list[Examples]) -> Examples:
        return cls(*(np.concatenate([getattr(p, f.name) for p in parts]) for f in fields(cls)))

    def __len__(self) -> int:
        return len(self.target)


def sampled(model: PolicyValueNet, seed: int) -> Policy:
    """The policy that draws from ``model``'s probabilities."""
    generator = torch.Generator().manual_seed(seed)

    def policy(obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        with torch.no_grad():
            log_policy, _ = model(to_torch(featurize(obs, mask)))
        return torch.multinomial(log_policy.exp(), 1, generator=generator)[:, 0].numpy()

    return policy


def collect(
    config: Config, teacher: Policy, actor: Policy | None, seed: int, games: int, potential: Potential
) -> Examples:
    """Games 0 to ``games`` - 1 of ``seed`` on ``config``'s task, played by ``actor`` (by
    ``teacher`` when it is None), with ``teacher``'s answer to every decision. ``potential(obs)``
    is the training bonus's potential of the states of rows ``obs`` (``Trainer.potential``)."""
    env = SolitaireEnv(min(config.rows, games), seed, config.kingdom, config.goal, config.cap)
    ids, game, obs, mask, target, phi, outcomes = [], [], [], [], [], [], []
    left = set(range(games))
    while left:
        answer = teacher(env.obs, env.mask)
        ids.append(env.ids)
        game.append(env.game)
        obs.append(env.obs)
        mask.append(env.mask)
        target.append(answer)
        phi.append(potential(env.obs))
        resolved = env.step(answer if actor is None else actor(env.obs, env.mask))
        outcomes.append(resolved)
        left.difference_update(resolved.game[resolved.next < 0].tolist())

    ids, game, phi = np.concatenate(ids), np.concatenate(game), np.concatenate(phi)
    resolved = Resolved.concat(outcomes)
    # Ids count from 0 in the order handed out, so an id is its decision's place in these arrays.
    wanted = resolved.game < games
    resolved = Resolved(*(getattr(resolved, f.name)[wanted] for f in fields(Resolved)))
    _, returns = advantages(resolved, np.zeros(len(ids)), config.gamma, 1.0)
    order = np.argsort(resolved.id)
    at = resolved.id[order]
    if not np.array_equal(at, np.flatnonzero(game < games)):
        raise RuntimeError("a decision of a finished game has no outcome")
    return Examples(
        np.concatenate(obs)[at],
        np.concatenate(mask)[at],
        np.concatenate(target)[at].astype(np.int64),
        (returns[order] - phi[at]).astype(np.float32),
    )


def loss_of(
    model: PolicyValueNet,
    examples: Examples,
    rows: np.ndarray,
    value_scale: float,
    value_coef: float,
) -> tuple[torch.Tensor, dict[str, float]]:
    """The loss of the examples at ``rows`` and what it measured: the cross-entropy of the masked
    policy against the rule's answers, plus ``value_coef`` times the squared error of the value head
    against the scaled returns."""
    log_policy, value = model(to_torch(featurize(examples.obs[rows], examples.mask[rows])))
    target = torch.from_numpy(examples.target[rows])
    cross_entropy = -log_policy.gather(1, target[:, None]).mean()
    value_loss = (value - torch.from_numpy(examples.returns[rows]) / value_scale).square().mean()
    with torch.no_grad():
        measured = {
            "cross_entropy": float(cross_entropy),
            "value_loss": float(value_loss),
            "agreement": float((log_policy.argmax(1) == target).float().mean()),
        }
    return cross_entropy + value_coef * value_loss, measured


def fit(
    model: PolicyValueNet,
    optimizer: torch.optim.Optimizer,
    examples: Examples,
    settings: Imitation,
    value_scale: float,
    generator: torch.Generator,
) -> dict[str, float]:
    """``settings.epochs`` passes over ``examples`` in shuffled minibatches. Returns the means
    over the last pass."""
    for _ in range(settings.epochs):
        order = torch.randperm(len(examples), generator=generator).numpy()
        seen = []
        for rows in np.array_split(order, max(1, len(examples) // settings.minibatch)):
            loss, measured = loss_of(model, examples, rows, value_scale, settings.value_coef)
            optimizer.zero_grad()
            loss.backward()
            optimizer.step()
            seen.append(measured)
    return {name: float(np.mean([m[name] for m in seen])) for name in seen[0]}


def imitate(
    model: PolicyValueNet,
    teacher: Policy,
    config: Config,
    settings: Imitation,
    potential: Potential,
    log: Callable[[dict], None] = lambda entry: None,
) -> None:
    """Fits ``model`` to ``teacher`` on ``config``'s task, one call of ``log`` per round. The
    optimiser lives here and is dropped at the end."""
    optimizer = torch.optim.Adam(model.parameters(), lr=settings.lr)
    held: list[Examples] = []
    for number in range(settings.rounds + 1):
        start = time.perf_counter()
        actor = sampled(model, _derived(config.seed, _DRAWS, number)) if number else None
        games = settings.round_games if number else settings.games
        held.append(collect(config, teacher, actor, _derived(config.seed, _GAMES, number), games, potential))
        examples = Examples.concat(held)
        collected = time.perf_counter()
        generator = torch.Generator().manual_seed(_derived(config.seed, _ORDER, number))
        measured = fit(model, optimizer, examples, settings, config.value_scale, generator)
        log(
            {
                "round": number,
                "games": games,
                "rows": len(held[-1]),
                "rows_fitted": len(examples),
                **measured,
                "seconds_collect": collected - start,
                "seconds_fit": time.perf_counter() - collected,
            }
        )
