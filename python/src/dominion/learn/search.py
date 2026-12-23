"""Playing ahead on the solitaire tasks: at a decision, deal games from what the player knows, try
every legal choice in each of them, let a base player finish, and take the choice whose games
reach the goal soonest (docs/research/search.md).

**Data shape.** A ``Root`` is a decision to search: the player's row (``obs``, ``mask``), a
``deal(seed)`` that gives a ``Game`` sampled from that row, and a ``key``. The search reads
nothing else, so it cannot see the true game's hidden cards. A ``Playout`` is one choice of one
root in one sample. The sample's deal and the base player's draws come from the root's key and the
sample's number, not from the choice, so every choice meets the same samples.

Where "play every Treasure" is legal, the base player takes it, in the playouts and in the run's
own games, and such a decision is not searched: a turn has several, and playing them one by one
ends the same way.

Samples go out in rounds that double them. After each round but the last, the worse half of a
root's choices drops out, but never below two.

``play`` runs whole games with the search as the learner and returns a ``Log``: every searched
decision with its answer and what the samples said. A run is resumed from its log: a decision that
is in it is answered from it, so the games are the same.

The goal is one of the Province goals of ``dominion.solitaire.GOALS``.
"""

from __future__ import annotations

import time
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from typing import NamedTuple

import numpy as np
import torch

from dominion import ACTIONS, STOP
from dominion._core import Game, IllegalActionError
from dominion.batch import VecEnv
from dominion.layout import FIELDS, PHASES, get
from dominion.learn.features import featurize
from dominion.learn.net import PolicyValueNet, to_torch
from dominion.policies import PLAY_ALL
from dominion.solitaire import GOALS, Driver, _provinces_shown, own_turn_of

__all__ = ["Log", "Player", "Root", "Settings", "net_player", "play", "search"]

PLAYERS = ("greedy", "sampled", "random-actions")
FORMS = ("none", "buy", "all")
"""Which decisions are searched: none (the base player alone), the Buy phase's, or every one."""

_CHUNK = 4096  # rows of one forward pass
_GOLDEN = np.uint64(0x9E3779B97F4A7C15)
_TURN_NUMBER = FIELDS["turn_number"].offset
_BUY = PHASES.index("buy")
_TREASURE = PHASES.index("treasure")


@dataclass(frozen=True)
class Settings:
    """``first`` samples for every choice, doubled round by round up to ``most``."""

    goal: int = 1
    first: int = 16
    most: int = 128
    cap: int = 100

    def rounds(self) -> list[int]:
        """The samples each surviving choice has after each round."""
        out = [self.first]
        while out[-1] < self.most:
            out.append(min(2 * out[-1], self.most))
        return out


def _mix(x: np.ndarray) -> np.ndarray:
    """SplitMix64's finaliser over an array of uint64."""
    x = x + _GOLDEN
    x = (x ^ (x >> np.uint64(30))) * np.uint64(0xBF58476D1CE4E5B9)
    x = (x ^ (x >> np.uint64(27))) * np.uint64(0x94D049BB133111EB)
    return x ^ (x >> np.uint64(31))


def keys(*words) -> np.ndarray:
    """A uint64 key per entry of the broadcast ``words``."""
    with np.errstate(over="ignore"):
        out = np.zeros((), np.uint64)
        for word in words:
            out = _mix(out ^ np.asarray(word).astype(np.uint64))
    return out


def uniform(key: np.ndarray, number) -> np.ndarray:
    """A number in [0, 1) per entry, from a key and a counter."""
    return (keys(key, number) >> np.uint64(11)).astype(np.float64) * 2.0**-53


class Player(NamedTuple):
    """A base player. ``act(obs, mask, u)`` answers rows, ``u`` a uniform number per row, and
    ``prior(obs, mask)`` gives the log-probability of every action, which orders equal choices."""

    act: Callable[[np.ndarray, np.ndarray, np.ndarray], np.ndarray]
    prior: Callable[[np.ndarray, np.ndarray], np.ndarray]


def paying(obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
    """Which rows are the Treasure phase's own decision with "play every Treasure" legal."""
    return (get(obs, "asker_kind") == 0) & (get(obs, "asker") == _TREASURE) & mask[:, PLAY_ALL]


def buying(obs: np.ndarray) -> np.ndarray:
    """Which rows are the Buy phase's own decision."""
    return (get(obs, "asker_kind") == 0) & (get(obs, "asker") == _BUY)


def net_player(model: PolicyValueNet, how: str, seconds: dict | None = None) -> Player:
    """``model``'s most probable legal action (``greedy``), a draw from its policy (``sampled``),
    or its most probable buy and a uniformly random legal choice everywhere else
    (``random-actions``); all three play every Treasure at once. ``seconds`` collects the time of the features and of the network."""
    if how not in PLAYERS:
        raise ValueError(f"how must be one of {PLAYERS}, got {how!r}")
    seconds = seconds if seconds is not None else {}

    def prior(obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        out = []
        for at in range(0, len(obs), _CHUNK):
            start = time.perf_counter()
            batch = to_torch(featurize(obs[at : at + _CHUNK], mask[at : at + _CHUNK]))
            middle = time.perf_counter()
            with torch.no_grad():
                out.append(model(batch)[0].numpy())
            seconds["features"] = seconds.get("features", 0.0) + middle - start
            seconds["net"] = seconds.get("net", 0.0) + time.perf_counter() - middle
            seconds["rows"] = seconds.get("rows", 0) + len(out[-1])
        return np.concatenate(out) if out else np.zeros((0, ACTIONS), np.float32)

    def drawn(probability: np.ndarray, u: np.ndarray) -> np.ndarray:
        total = probability.cumsum(1, dtype=np.float64)
        return (total > (u * total[:, -1])[:, None]).argmax(1)

    def chosen(obs: np.ndarray, mask: np.ndarray, u: np.ndarray) -> np.ndarray:
        if how == "greedy":
            return prior(obs, mask).argmax(1)
        if how == "sampled":
            return drawn(np.exp(prior(obs, mask)), u)
        out = drawn(mask.astype(np.float32), u)
        if (buy := buying(obs)).any():
            out[buy] = prior(obs[buy], mask[buy]).argmax(1)
        return out

    def act(obs: np.ndarray, mask: np.ndarray, u: np.ndarray) -> np.ndarray:
        out = np.full(len(obs), PLAY_ALL)
        if (rest := ~paying(obs, mask)).any():
            out[rest] = chosen(obs[rest], mask[rest], u[rest])
        return out

    return Player(act, prior)


@dataclass
class Root:
    """A decision to search (module docstring). ``keys(game, decision number, ...)`` makes
    ``key``."""

    obs: np.ndarray
    mask: np.ndarray
    deal: Callable[[int], Game]
    key: int


class Verdict(NamedTuple):
    """``choice`` of one root; per legal action of ``actions``, the mean own turn that reached the
    goal over ``samples`` samples."""

    choice: int
    actions: np.ndarray
    mean: np.ndarray
    samples: np.ndarray


def _answered(game: Game, action: int) -> bool:
    try:
        game.step(action)
    except IllegalActionError:
        return False
    return True


def _play_ahead(
    games: list[Game],
    seat: np.ndarray,
    turn: np.ndarray,
    key: np.ndarray,
    player: Player,
    settings: Settings,
    stats: dict,
) -> np.ndarray:
    """min(T, C) of every game: each is played on by ``player`` in the seat ``seat``, the other
    seat declining. ``turn`` is the own turn of the choice just made in it."""
    spec = GOALS[settings.goal]
    cap, result, last = settings.cap, np.full(len(games), settings.cap), turn.copy()
    live = np.arange(len(games))
    ply = 0
    while live.size:
        going, ended = [], []
        for j in live.tolist():
            game, me = games[j], seat[j]
            while True:
                decision = game.decision
                if decision is None:
                    ended.append(j)
                    break
                actor, _, asker_kind, asker, _ = decision
                if actor != me:
                    if not _answered(game, STOP):
                        game.step(int(game.legal_mask().argmax()))
                elif not (asker_kind == 0 and asker == _TREASURE and _answered(game, PLAY_ALL)):
                    going.append(j)
                    break
        # A game over by its rules still shows its Supply; one cut at the turn limit counts C.
        ended = [j for j in ended if not games[j].result[3]]
        rows = going + ended
        if not rows:
            break
        seen = [games[j].observe(int(seat[j])) for j in rows]
        obs = np.stack([o for o, _ in seen])
        met = _provinces_shown(obs, spec.held) >= spec.provinces
        rows = np.array(rows)
        result[rows[met]] = np.minimum(last[rows[met]], cap)
        answer = np.flatnonzero(~met[: len(going)])
        live = rows[answer]
        if not live.size:
            break
        obs, mask = obs[answer], np.stack([seen[i][1] for i in answer])
        last[live] = own_turn_of(obs[:, _TURN_NUMBER], seat[live])
        actions = player.act(obs, mask, uniform(key[live], ply))
        for j, action in zip(live.tolist(), actions.tolist()):
            games[j].step(action)
        stats["steps"] = stats.get("steps", 0) + len(live)
        ply += 1
    return result


def search(roots: Sequence[Root], player: Player, settings: Settings, stats: dict | None = None) -> list[Verdict]:
    """One verdict per root, the playouts of all of them in one batch. ``stats`` counts the
    playouts and the base player's steps."""
    stats = stats if stats is not None else {}
    if not roots:
        return []
    obs = np.stack([r.obs for r in roots])
    mask = np.stack([r.mask for r in roots])
    prior = player.prior(obs, mask)
    seat = get(obs, "viewer").astype(np.int64)
    turn = own_turn_of(obs[:, _TURN_NUMBER], seat)
    actions = [np.flatnonzero(r.mask) for r in roots]
    total = [np.zeros(len(a)) for a in actions]
    count = [np.zeros(len(a), np.int64) for a in actions]
    alive = [np.arange(len(a)) for a in actions]

    had = 0
    schedule = settings.rounds()
    for number, samples in enumerate(schedule):
        games, of = [], []
        for i, root in enumerate(roots):
            if len(actions[i]) < 2:
                continue
            own = keys(root.key, np.arange(had, samples))
            for sample, deal_seed in zip(own.tolist(), keys(own, 1).tolist()):
                for c in alive[i].tolist():
                    game = root.deal(deal_seed)
                    game.step(int(actions[i][c]))
                    games.append(game)
                    of.append((i, c, sample))
        if not games:
            break
        i_of, c_of, key = (np.array(column, np.uint64) for column in zip(*of))
        i_of, c_of = i_of.astype(np.int64), c_of.astype(np.int64)
        values = _play_ahead(games, seat[i_of], turn[i_of], key, player, settings, stats)
        stats["playouts"] = stats.get("playouts", 0) + len(games)
        for i, c, value in zip(i_of.tolist(), c_of.tolist(), values.tolist()):
            total[i][c] += value
            count[i][c] += 1
        had = samples
        if number + 1 < len(schedule):
            for i in range(len(roots)):
                keep = max(2, (len(alive[i]) + 1) // 2)
                alive[i] = alive[i][_order(total[i], count[i], prior[i, actions[i]], alive[i])][:keep]

    out = []
    for i in range(len(roots)):
        mean = np.divide(total[i], count[i], out=np.full(len(actions[i]), np.nan), where=count[i] > 0)
        if len(actions[i]) < 2:
            choice = int(actions[i][0])
        else:
            choice = int(actions[i][alive[i][_order(total[i], count[i], prior[i, actions[i]], alive[i])][0]])
        out.append(Verdict(choice, actions[i], mean, count[i]))
    return out


def _order(total: np.ndarray, count: np.ndarray, prior: np.ndarray, alive: np.ndarray) -> np.ndarray:
    """The places of ``alive``, best first: the lowest mean, then the base player's preference."""
    return np.lexsort((-prior[alive], total[alive] / count[alive]))


@dataclass
class Log:
    """The searched decisions of a run, by (game, decision number of the game): the row, the
    answer, the learner's own turn, and per action what the samples said. ``turns`` is min(T, C)
    of each finished game and ``buys`` the buys of each game by action."""

    decisions: dict[tuple[int, int], tuple] = field(default_factory=dict)
    turns: dict[int, int] = field(default_factory=dict)
    buys: dict[int, list[int]] = field(default_factory=dict)
    stats: dict = field(default_factory=dict)

    def arrays(self) -> dict[str, np.ndarray]:
        """The decisions as aligned arrays in (game, number) order. ``mean`` and ``samples`` are
        ``(m, ACTIONS)``, NaN and 0 where an action was not tried."""
        ordered = sorted(self.decisions)
        m = len(ordered)
        obs, mask, answer, turn, verdict = zip(*(self.decisions[k] for k in ordered)) if m else ([],) * 5
        mean = np.full((m, ACTIONS), np.nan, np.float32)
        samples = np.zeros((m, ACTIONS), np.int32)
        for row, v in enumerate(verdict):
            mean[row, v.actions] = v.mean
            samples[row, v.actions] = v.samples
        return {
            "game": np.array([g for g, _ in ordered], np.int64),
            "number": np.array([n for _, n in ordered], np.int64),
            "obs": np.array(obs, np.int16),
            "mask": np.array(mask, np.bool_),
            "action": np.array(answer, np.int64),
            "turn": np.array(turn, np.int64),
            "mean": mean,
            "samples": samples,
        }


def play(
    player: Player,
    kingdom: Sequence[str],
    seed: int,
    games: int,
    form: str,
    settings: Settings,
    log: Log | None = None,
    rows: int = 32,
    search_seed: int = 0,
    step_done: Callable[[Log], bool] = lambda log: False,
) -> Log:
    """Games 0 to ``games`` - 1 of ``seed``, ``rows`` at a time, the decisions of ``form``
    searched and the others answered by ``player``. A game is finished when it reaches the goal
    or ends. ``step_done(log)`` is called after each step of the games; True stops the run, and
    ``play`` with the same arguments and that log goes on with it."""
    if form not in FORMS:
        raise ValueError(f"form must be one of {FORMS}, got {form!r}")
    spec = GOALS[settings.goal]
    if not spec.provinces:
        raise ValueError(f"goal {settings.goal} is not a Province goal")
    log = log if log is not None else Log()
    driver = Driver(VecEnv(min(rows, games), seed, kingdom=kingdom, turn_limit=2 * settings.cap))
    number: dict[int, int] = {}  # game to the learner's decisions so far
    turn_of: dict[int, int] = {}  # game to the own turn of its last decision
    buys: dict[int, list[int]] = {}
    finished: set[int] = set()

    def finish(game: int, turns: int) -> None:
        finished.add(game)
        log.turns[game] = turns
        log.buys[game] = buys.pop(game, [])

    while len(finished) < games:
        answers = np.zeros(len(driver.rows), np.int64)
        if len(driver.rows):
            obs, mask = driver.obs, driver.mask
            game = driver.game.astype(np.int64)
            met = _provinces_shown(obs, spec.held) >= spec.provinces
            for g in game[met].tolist():
                if g < games and g not in finished:
                    finish(g, min(turn_of[g], settings.cap))
            wanted = np.array([g < games and g not in finished for g in game.tolist()])
            seat = get(obs, "viewer").astype(np.int64)
            turn = own_turn_of(obs[:, _TURN_NUMBER], seat)
            numbers = np.array([number.get(g, 0) for g in game.tolist()], np.int64)
            answers = player.act(obs, mask, uniform(keys(search_seed, seed, game, numbers), 0))
            buy = buying(obs)
            searched = wanted & (mask.sum(1) > 1) & (buy if form == "buy" else form == "all") & ~paying(obs, mask)
            roots, at = [], []
            for i in np.flatnonzero(searched).tolist():
                held = log.decisions.get((int(game[i]), int(numbers[i])))
                if held is None:
                    row = int(driver.rows[i])
                    deal = lambda s, row=row: driver.env.sample_game(row, s)
                    key = int(keys(search_seed, seed, game[i], numbers[i], 1))
                    roots.append(Root(obs[i], mask[i], deal, key))
                    at.append(i)
                else:
                    if not np.array_equal(held[0], obs[i]):
                        raise RuntimeError(f"the log is of other games: game {game[i]} decision {numbers[i]}")
                    answers[i] = held[2]
            start = time.perf_counter()
            verdicts = search(roots, player, settings, log.stats)
            log.stats["seconds_search"] = log.stats.get("seconds_search", 0.0) + time.perf_counter() - start
            for i, root, verdict in zip(at, roots, verdicts):
                answers[i] = verdict.choice
                log.decisions[int(game[i]), int(numbers[i])] = (root.obs, root.mask, verdict.choice, int(turn[i]), verdict)
            for i, g in enumerate(game.tolist()):
                if not wanted[i]:
                    continue
                number[g] = int(numbers[i]) + 1
                turn_of[g] = int(turn[i])
                if buy[i] and answers[i] != STOP:
                    buys.setdefault(g, []).append(int(answers[i]))
        for ended in driver.step(answers):
            if ended.game < games and ended.game not in finished:
                reached = spec.turn(ended)
                finish(ended.game, settings.cap if reached is None else min(reached, settings.cap))
        if step_done(log):
            break
    return log
