"""PPO on the solitaire tasks: collect decisions from ``SolitaireEnv``, estimate advantages,
update ``PolicyValueNet``. No files and no arguments here (examples/train_solitaire.py has both).

**Data shape.** ``Decisions`` holds answered decisions as aligned arrays in ascending id order.
``Collector`` appends the decisions it answers and, at the end of a rollout, moves out exactly
those that the environment has resolved. The rest, at most one per row, are carried with their
observation, mask, action, log-probability and value into the next rollout, so a decision is
trained on once, after its outcome is known. Values are looked up by id in an array filled with
NaN, so a missing value raises instead of bootstrapping 0.

**Units.** Rewards, values and returns are in own turns. The value head predicts
``return / value_scale``. The scale sets how much of the shared layers the critic trains: its loss
is of the scaled returns, so a large scale leaves their gradient to the policy.

**Training bonus.** Play that is close to uniform almost never gains a Province, so the task's
return (-min(T, C)) is then the same in every episode and carries no signal. ``Config`` can add a
potential-based bonus to the training reward: ``phi`` is a weight per Province owned plus a weight
per coin of the Silvers and Golds owned, 0 at the end of every episode, and a decision gets
``gamma * phi(next) - phi(now)`` on top of its reward. With ``gamma`` 1 the bonuses of an episode
sum to minus ``phi`` of its first state, which is 0, so which policy is best does not change.
``bonus_decisions``, when not 0, shrinks the weights to 0 over that many decisions. Episode
statistics, returns in the log and evaluation never include the bonus.

``money_potential`` adds to ``phi`` that many turns per coin of ``average_turn_coins``, which keeps
the same property. ``action_bonus`` is not of that kind: it pays that many turns for each Action
card played, can change which policy is best, and its weight falls in a straight line to 0 at
``action_bonus_decisions`` decisions, after which the run trains on the goal and ``phi`` alone.

**Restarts.** A game cannot be saved, so every ``restart_every`` updates the environment is
built anew from a seed derived from the run's seed and the segment's number, and the running
games and carried decisions are dropped. ``state_dict`` is taken only there, and each update
draws from a generator seeded by the run's seed and the update's number. A resumed run therefore
does what the uninterrupted run does.
"""

from __future__ import annotations

import time
from collections.abc import Callable
from dataclasses import dataclass, field, fields, replace

import numpy as np
import torch

from dominion import ACTIONS, OBS_LEN
from dominion.bots import View
from dominion.learn.features import Features, featurize
from dominion.learn.net import NetConfig, PolicyValueNet, to_torch
from dominion.layout import FIELDS
from dominion.solitaire_env import (
    ACTION_CARDS,
    Resolved,
    SolitaireEnv,
    actions_played,
    advantages,
    average_turn_coins,
)

_TURN_NUMBER = FIELDS["turn_number"].offset

__all__ = ["Collector", "Config", "Decisions", "Rollout", "Trainer", "estimate", "greedy", "loss_of", "update"]

# Streams of derived seeds.
_INIT, _ENV, _UPDATE = range(3)


@dataclass(frozen=True)
class Config:
    """Everything that decides what a training run does, apart from how long it goes on."""

    kingdom: tuple[str, ...]
    goal: int
    seed: int
    cap: int = 100
    rows: int = 256
    steps: int = 128
    restart_every: int = 20
    gamma: float = 1.0
    lam: float = 0.99
    clip: float = 0.2
    epochs: int = 4
    minibatch: int = 4096
    lr: float = 3e-4
    entropy: float = 0.01
    uniform_coef: float = 0.0
    value_coef: float = 0.5
    max_grad_norm: float = 0.5
    value_scale: float = 10.0
    province_bonus: float = 0.0
    treasure_bonus: float = 0.0
    bonus_decisions: int = 0
    money_potential: float = 0.0
    action_bonus: float = 0.0
    action_bonus_decisions: int = 0
    init_from: str = ""  # the weights the run started from, named by whoever loaded them
    net: NetConfig = field(default_factory=NetConfig)


@dataclass
class Decisions:
    """Answered decisions, one per entry of every array, ids ascending."""

    id: np.ndarray  # int64
    obs: np.ndarray  # int16 (m, OBS_LEN)
    mask: np.ndarray  # bool (m, ACTIONS)
    action: np.ndarray  # int64
    logp: np.ndarray  # float32, of the action under the policy that drew it
    value: np.ndarray  # float32, in turns, under that same network
    phi: np.ndarray  # float32, the bonus's potential of the state decided in, at full weight
    played: np.ndarray  # float32, Action cards played in the turn before this decision
    turn: np.ndarray  # float32, the game's turn number of this decision

    @classmethod
    def empty(cls) -> Decisions:
        floats = (np.zeros(0, np.float32) for _ in range(5))
        return cls(
            np.zeros(0, np.int64),
            np.zeros((0, OBS_LEN), np.int16),
            np.zeros((0, ACTIONS), np.bool_),
            np.zeros(0, np.int64),
            *floats,
        )

    @classmethod
    def concat(cls, parts: list[Decisions]) -> Decisions:
        return cls(*(np.concatenate([getattr(p, f.name) for p in parts]) for f in fields(cls)))

    def take(self, index: np.ndarray) -> Decisions:
        return Decisions(*(getattr(self, f.name)[index] for f in fields(self)))

    def __len__(self) -> int:
        return len(self.id)


@dataclass
class Rollout:
    """The decisions resolved by one rollout with their advantages and lambda-returns, in turns.
    ``game``, ``turns`` and ``reached`` are of the episodes that ended: the game's number,
    min(T, C) and whether the goal was reached."""

    batch: Decisions
    advantage: np.ndarray
    returns: np.ndarray
    game: np.ndarray
    turns: np.ndarray
    reached: np.ndarray
    seconds_policy: float


def _by_id(first: int, size: int, *parts: tuple[np.ndarray, np.ndarray]) -> np.ndarray:
    """An array over ids ``first`` to ``first + size - 1``; NaN where no part gives a number."""
    out = np.full(size, np.nan)
    for ids, numbers in parts:
        out[ids - first] = numbers
    return out


def estimate(
    resolved: Resolved, first: int, values: np.ndarray, gamma: float, lam: float
) -> tuple[np.ndarray, np.ndarray]:
    """``advantages`` over ``values`` by id from ``first``, raising when one it needs is NaN."""
    advantage, returns = advantages(resolved, values, gamma, lam, first_id=first)
    if not np.isfinite(advantage).all():
        raise ValueError("a decision or a successor has no value")
    return advantage, returns


class Collector:
    """The rollouts of one environment of ``rows`` games. ``potential(obs)`` gives ``phi`` of
    ``Decisions`` for rows ``obs``."""

    def __init__(
        self,
        env: SolitaireEnv,
        rows: int,
        potential: Callable[[np.ndarray], np.ndarray] | None = None,
    ):
        self.env, self.rows = env, rows
        self.potential = potential or (lambda obs: np.zeros(len(obs), np.float32))
        self.carried = Decisions.empty()
        self._returns: dict[int, float] = {}  # game number to the task's reward so far

    def rollout(
        self,
        act: Callable[[np.ndarray, np.ndarray], tuple[np.ndarray, np.ndarray, np.ndarray]],
        steps: int,
        gamma: float,
        lam: float,
        bonus: float = 0.0,
        action_bonus: float = 0.0,
    ) -> Rollout:
        """``steps`` steps of the environment answered by ``act(obs, mask) -> (actions,
        log-probabilities, values)``. ``bonus`` is the weight of the potential's bonus and
        ``action_bonus`` the turns paid per Action card played. Neither enters ``turns``."""
        env = self.env
        parts, outcomes, seconds = [self.carried], [], 0.0
        for _ in range(steps):
            start = time.perf_counter()
            actions, logp, value = act(env.obs, env.mask)
            seconds += time.perf_counter() - start
            now = (self.potential(env.obs), *_turn_of(env.obs))
            parts.append(Decisions(env.ids, env.obs, env.mask, actions, logp, value, *now))
            outcomes.append(env.step(actions))
        # The decisions handed out and not yet answered: successors of some resolved ones.
        _, _, ahead_value = act(env.obs, env.mask)
        ahead_phi = self.potential(env.obs)
        ahead_played, ahead_turn = _turn_of(env.obs)

        held, resolved = Decisions.concat(parts), Resolved.concat(outcomes)
        at = np.searchsorted(held.id, resolved.id)
        if not np.array_equal(held.id[at], resolved.id):
            raise RuntimeError("an outcome names a decision that is not held")
        left = np.ones(len(held), np.bool_)
        left[at] = False
        if int(left.sum()) != len(held) - len(resolved.id) or int(left.sum()) > self.rows:
            raise RuntimeError(f"{int(left.sum())} decisions stay unresolved of {len(held)}")
        self.carried = held.take(left)

        first, size = int(held.id[0]), int(env.ids[-1]) + 1 - int(held.id[0])
        values = _by_id(first, size, (held.id, held.value), (env.ids, ahead_value))
        phi = _by_id(first, size, (held.id, held.phi), (env.ids, ahead_phi))
        batch = held.take(at)
        ended = resolved.next < 0
        turns = self._episodes(resolved)
        if bonus:
            going = resolved.next >= 0
            following = np.zeros(len(batch))  # phi is 0 once an episode has ended
            following[going] = phi[resolved.next[going] - first]
            resolved = replace(resolved, reward=resolved.reward + bonus * (gamma * following - batch.phi))
        if action_bonus:
            going = resolved.next >= 0
            at_next = resolved.next[going] - first
            played = _by_id(first, size, (held.id, held.played), (env.ids, ahead_played))[at_next]
            turn = _by_id(first, size, (held.id, held.turn), (env.ids, ahead_turn))[at_next]
            # The plays between a decision and the next one, which may be of a later turn.
            paid = np.zeros(len(batch))
            paid[going] = played - np.where(turn == batch.turn[going], batch.played[going], 0)
            resolved = replace(resolved, reward=resolved.reward + action_bonus * paid)
        advantage, returns = estimate(resolved, first, values, gamma, lam)
        return Rollout(
            batch, advantage, returns, resolved.game[ended], turns, resolved.terminated[ended], seconds
        )

    def _episodes(self, resolved: Resolved) -> np.ndarray:
        """min(T, C) of the episodes that ended: an episode's rewards sum to -min(T, C)."""
        games, of = np.unique(resolved.game, return_inverse=True)
        for game, total in zip(games.tolist(), np.bincount(of, resolved.reward).tolist()):
            self._returns[game] = self._returns.get(game, 0.0) + total
        return np.array([-self._returns.pop(game) for game in resolved.game[resolved.next < 0].tolist()])


def _turn_of(obs: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """``played`` and ``turn`` of ``Decisions`` for rows ``obs``."""
    return actions_played(obs).astype(np.float32), obs[:, _TURN_NUMBER].astype(np.float32)


def action_weight(config: Config, decisions: int) -> float:
    """The turns paid per Action card played once a run has made ``decisions``."""
    if not config.action_bonus:
        return 0.0
    return config.action_bonus * max(0.0, 1.0 - decisions / config.action_bonus_decisions)


def loss_of(
    model: PolicyValueNet,
    features: Features,
    action: torch.Tensor,
    logp_old: torch.Tensor,
    advantage: torch.Tensor,
    returns: torch.Tensor,
    config: Config,
) -> tuple[torch.Tensor, dict[str, float]]:
    """The loss of one minibatch and what it measured. Advantages are normalised over the
    minibatch; the value loss is of the scaled returns."""
    log_policy, value = model(features)
    logp = log_policy.gather(1, action[:, None])[:, 0]
    normal = (advantage - advantage.mean()) / (advantage.std(correction=0) + 1e-8)
    log_ratio = logp - logp_old
    ratio = log_ratio.exp()
    policy_loss = -torch.minimum(ratio * normal, ratio.clamp(1 - config.clip, 1 + config.clip) * normal).mean()
    value_loss = (value - returns / config.value_scale).square().mean()
    entropy = -(log_policy.exp() * log_policy).sum(1).mean()
    loss = policy_loss + config.value_coef * value_loss - config.entropy * entropy
    if config.uniform_coef:
        legal = features.mask
        unlikely = -((log_policy * legal).sum(1) / legal.sum(1)).mean()
        loss = loss + config.uniform_coef * unlikely
    with torch.no_grad():
        measured = {
            "policy_loss": float(policy_loss),
            "value_loss": float(value_loss),
            "entropy": float(entropy),
            "clip_fraction": float(((ratio - 1).abs() > config.clip).float().mean()),
            "kl": float((ratio - 1 - log_ratio).mean()),
            "ratio_off": float((ratio - 1).abs().max()),
        }
    return loss, measured


def update(
    model: PolicyValueNet,
    optimizer: torch.optim.Optimizer,
    batch: Decisions,
    advantage: np.ndarray,
    returns: np.ndarray,
    config: Config,
    generator: torch.Generator,
) -> dict[str, float]:
    """``config.epochs`` passes over ``batch`` in shuffled minibatches of at least
    ``config.minibatch`` rows (the whole batch when it is smaller). Returns the means over the
    minibatches, and ``ratio_off_first``, the largest |ratio - 1| of the first one."""
    features = to_torch(featurize(batch.obs, batch.mask))
    action, logp_old = torch.from_numpy(batch.action), torch.from_numpy(batch.logp)
    adv = torch.from_numpy(advantage.astype(np.float32))
    ret = torch.from_numpy(returns.astype(np.float32))
    seen = []
    for _ in range(config.epochs):
        order = torch.randperm(len(batch), generator=generator)
        for rows in order.tensor_split(max(1, len(batch) // config.minibatch)):
            part = Features(*(t[rows] for t in features))
            loss, measured = loss_of(model, part, action[rows], logp_old[rows], adv[rows], ret[rows], config)
            optimizer.zero_grad()
            loss.backward()
            measured["grad_norm"] = float(torch.nn.utils.clip_grad_norm_(model.parameters(), config.max_grad_norm))
            optimizer.step()
            seen.append(measured)
    out = {name: float(np.mean([m[name] for m in seen])) for name in seen[0] if name != "ratio_off"}
    out["ratio_off_first"] = seen[0]["ratio_off"]
    return out


def greedy(model: PolicyValueNet) -> Callable[[np.ndarray, np.ndarray], np.ndarray]:
    """The policy that takes the most probable legal action, as ``dominion.evaluate`` calls it."""

    def policy(obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        with torch.no_grad():
            log_policy, _ = model(to_torch(featurize(obs, mask)))
        return log_policy.argmax(1).numpy()

    return policy


def _derived(*words: int) -> int:
    return int(np.random.SeedSequence(words).generate_state(1)[0])


class Trainer:
    """A training run of ``config``: the network, Adam, the counters and the running games.
    A ``row_seed`` other than 0 deals other games from the next restart on: the way past a game
    that stops the run, which a resume would otherwise meet again. It is saved with the state, and
    loading a state that has one into a trainer given None raises, as that would change the games
    without saying so."""

    def __init__(self, config: Config, row_seed: int | None = None):
        self.config, self.row_seed = config, row_seed
        if config.action_bonus and config.action_bonus_decisions <= 0:
            raise ValueError("action_bonus needs action_bonus_decisions, the point where its weight is 0")
        if config.action_bonus and (unknown := sorted(set(config.kingdom) - ACTION_CARDS - {"Gardens"})):
            raise ValueError(f"Action cards are counted only for the cards of solitaire.SETS, not {unknown}")
        with torch.random.fork_rng(devices=[]):
            torch.manual_seed(_derived(config.seed, _INIT))
            self.model = PolicyValueNet(config.net)
        self.optimizer = torch.optim.Adam(self.model.parameters(), lr=config.lr)
        self.updates = self.decisions = self.episodes = 0
        self._collector: Collector | None = None
        self.rollout: Rollout | None = None  # of the last step, for diagnosis

    @property
    def at_restart(self) -> bool:
        """Whether the next update starts on a new environment: the state can be saved."""
        return self.updates % self.config.restart_every == 0

    def state_dict(self) -> dict:
        if not self.at_restart:
            raise RuntimeError(f"the state is complete only every {self.config.restart_every} updates")
        return {
            "model": self.model.state_dict(),
            "optimizer": self.optimizer.state_dict(),
            "updates": self.updates,
            "decisions": self.decisions,
            "episodes": self.episodes,
            "row_seed": self.row_seed or 0,
        }

    def load_state_dict(self, state: dict) -> None:
        saved = state.get("row_seed", 0)
        if saved and self.row_seed is None:
            raise ValueError(f"row seed {saved} dealt the saved games: give {saved} to go on with them, or another")
        self.model.load_state_dict(state["model"])
        self.optimizer.load_state_dict(state["optimizer"])
        self.updates, self.decisions, self.episodes = state["updates"], state["decisions"], state["episodes"]
        self._collector = None

    def potential(self, obs: np.ndarray) -> np.ndarray:
        """``phi`` of the states of rows ``obs``, from what the deciding player owns."""
        view = View(obs)
        coins = 2 * view.own_count("Silver") + 3 * view.own_count("Gold")
        phi = self.config.province_bonus * view.own_count("Province") + self.config.treasure_bonus * coins
        if self.config.money_potential:
            phi = phi + self.config.money_potential * average_turn_coins(obs)
        return phi.astype(np.float32)

    def step(self) -> dict[str, float]:
        """One rollout and one update; returns the log of them."""
        config = self.config
        if self.at_restart:
            words = (config.seed, _ENV, self.updates // config.restart_every)
            seed = _derived(*words, self.row_seed) if self.row_seed else _derived(*words)
            env = SolitaireEnv(config.rows, seed, config.kingdom, config.goal, config.cap)
            self._collector = Collector(env, config.rows, self.potential)
        elif self._collector is None:
            raise RuntimeError("a state is loaded only where the environment restarts")
        generator = torch.Generator().manual_seed(_derived(config.seed, _UPDATE, self.updates))

        def act(obs: np.ndarray, mask: np.ndarray) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
            with torch.no_grad():
                log_policy, value = self.model(to_torch(featurize(obs, mask)))
                action = torch.multinomial(log_policy.exp(), 1, generator=generator)
                logp = log_policy.gather(1, action)
            return action[:, 0].numpy(), logp[:, 0].numpy(), (value * config.value_scale).numpy()

        bonus = max(0.0, 1.0 - self.decisions / config.bonus_decisions) if config.bonus_decisions else 1.0
        if not (config.province_bonus or config.treasure_bonus or config.money_potential):
            bonus = 0.0
        paid = action_weight(config, self.decisions)
        start = time.perf_counter()
        rollout = self._collector.rollout(act, config.steps, config.gamma, config.lam, bonus, paid)
        self.rollout = rollout
        collected = time.perf_counter()
        measured = update(
            self.model, self.optimizer, rollout.batch, rollout.advantage, rollout.returns, config, generator
        )
        learned = time.perf_counter()

        self.updates += 1
        self.decisions += len(rollout.batch)
        self.episodes += len(rollout.turns)
        error = rollout.returns - rollout.batch.value
        ended = len(rollout.turns)
        return {
            "update": self.updates,
            "row_seed": self.row_seed or 0,
            "decisions": self.decisions,
            "episodes": self.episodes,
            "ended": ended,
            "turns": float(rollout.turns.mean()) if ended else float("nan"),
            "reached": float(rollout.reached.mean()) if ended else float("nan"),
            "bonus": bonus,
            "action_bonus": paid,
            **measured,
            "value_rmse": float(np.sqrt(np.mean(error**2))),
            "explained_variance": float(1 - error.var() / max(rollout.returns.var(), 1e-12)),
            "seconds_collect": collected - start,
            "seconds_policy": rollout.seconds_policy,
            "seconds_learn": learned - collected,
        }
