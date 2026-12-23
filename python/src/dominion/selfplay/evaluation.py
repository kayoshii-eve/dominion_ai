"""How strong a player is and how it plays (docs/design/selfplay-base.md, section 6). NumPy only.

A player is behind ``Rival``: a fixed bot answers rows, a network or a search answers tokens. Nothing
here reads what is inside the tokens but the points of a game that is cut.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Sequence
from dataclasses import dataclass
from functools import lru_cache

import numpy as np

from dominion import Game, VecEnv, card_number, layout
from dominion.policies import choice_of
from dominion.selfplay.collect import TURN_CAP, Player, Roots
from dominion.selfplay.kingdoms import BASE, Kingdom
from dominion.selfplay.tokens import SCENE_NUMBERS, tokenize

Policy = Callable[[np.ndarray, np.ndarray], np.ndarray]
"""``(obs, mask) -> actions``, as the fixed bots of ``dominion.bots`` answer."""

Rival = Player | Policy
"""Anything that can play a match."""


@dataclass(frozen=True)
class Habits:
    """How the measured player played, over its games; nan where no game could tell."""

    chapel: float  # share of games with Chapel in the kingdom where it played one
    village: float  # the same for Village
    actions_a_turn: float  # Action cards played a turn of its own, by itself or through another card
    first_province: float  # its own turn of its first Province, over games with one
    provinces: float  # Provinces it bought a game


@dataclass(frozen=True)
class Report:
    """``pairs`` of games, each pair one kingdom and one seed with the seats swapped. ``rate`` counts a
    tie as half a win. ``low`` and ``high`` bound its 95% interval over the kingdoms, not the games:
    games of one kingdom are not independent. With one kingdom they are over its pairs and speak of
    that kingdom alone. The interval is never narrower than the games alone allow, so a player that
    won every game is not said to win always."""

    pairs: int
    rate: float
    low: float
    high: float
    capped: int  # games cut at ``TURN_CAP`` and decided by the points there
    habits: Habits
    kingdoms: tuple[Kingdom, ...]
    rates: tuple[float, ...]  # ``rate`` on each of ``kingdoms``, all of as many games


def versus(player: Rival, other: Rival, kingdoms: Sequence[Kingdom], pairs: int, seed: int, rows: int = 1024) -> Report:
    """``pairs`` pairs on each of ``kingdoms``; a ``Player`` takes its most likely action. About ``rows``
    games run at once; only a player that draws random numbers answers differently for another
    ``rows``."""
    if not kingdoms or pairs < 1 or len(kingdoms) * pairs < 2:
        raise ValueError("a match needs a kingdom and two pairs of games")
    seeds = np.random.SeedSequence(seed).generate_state(len(kingdoms), np.uint64)
    together = max(1, rows // (2 * pairs))
    wins, capped, diary = np.zeros((len(kingdoms), 2, pairs)), 0, []
    for at in range(0, len(kingdoms), together):
        part = slice(at, at + together)
        tables = _Tables(kingdoms[part], seeds[part], pairs)
        result, cut, seen = _play(player, other, tables)
        wins[part] = result.reshape(-1, 2, pairs)
        capped += cut
        diary.append(seen)
    by_kingdom = wins.mean((1, 2))
    rate = float(by_kingdom.mean())
    low, high = _interval(by_kingdom if len(kingdoms) > 1 else wins.mean(1)[0], wins.size)
    names = tuple(tuple(k) for k in kingdoms)
    return Report(len(names) * pairs, rate, low, high, capped, _habits(diary), names, tuple(by_kingdom.tolist()))


class _Tables:
    """The games of some kingdoms, side by side: for each kingdom ``pairs`` rows with the measured player
    in seat 0, then the same games with it in seat 1. It is the ``Roots`` of a search."""

    def __init__(self, kingdoms: Sequence[Kingdom], seeds: np.ndarray, pairs: int):
        self.pairs = pairs
        self.envs = [VecEnv(pairs, int(s), kingdom=k) for k, s in zip(kingdoms, seeds) for _ in (0, 1)]
        self.mine = np.tile(np.repeat((0, 1), pairs), len(kingdoms))  # the measured player's seat
        self.batches = [e.reset() for e in self.envs]

    def column(self, name: str) -> np.ndarray:
        return np.concatenate([getattr(b, name) for b in self.batches])

    def step(self, actions: np.ndarray) -> None:
        self.batches = [e.step(a) for e, a in zip(self.envs, np.split(actions, len(self.envs)))]

    def sample_game(self, i: int, seed: int) -> Game:
        return self.envs[i // self.pairs].sample_game(i % self.pairs, seed)


def _answer(rival: Rival, obs: np.ndarray, mask: np.ndarray, rows: np.ndarray, roots: Roots) -> np.ndarray:
    if not hasattr(rival, "answer"):
        return rival(obs, mask)
    tokens = tokenize(obs, mask)
    likeliest = np.where(tokens.action >= 0, rival.answer(tokens, rows, roots).policy, -np.inf).argmax(1)
    return tokens.action[np.arange(len(obs)), likeliest]


def _play(player: Rival, other: Rival, tables: _Tables) -> tuple[np.ndarray, int, _Diary]:
    """Each row's first game to its end: the measured player's share of the win, by row."""
    n = len(tables.mine)
    share, open_, capped, diary = np.zeros(n), np.ones(n, bool), 0, _Diary(n)
    while True:
        obs, mask, mine = tables.column("obs"), tables.column("mask"), tables.column("seat") == tables.mine
        cut = np.flatnonzero(open_ & (layout.get(obs, "turn_number") > TURN_CAP))
        if len(cut):
            scene = tokenize(obs[cut], mask[cut]).scene_numbers
            ahead = np.sign(scene[:, SCENE_NUMBERS.index("my_points")] - scene[:, SCENE_NUMBERS.index("other_points")])
            share[cut] = (np.where(mine[cut], ahead, -ahead) + 1) / 2
            capped += len(cut)
            open_[cut] = False
        if not open_.any():
            return share, capped, diary
        actions = mask.argmax(1)  # a row whose game is over plays on unread
        for rival, turns in ((player, mine), (other, ~mine)):
            rows = np.flatnonzero(open_ & turns)
            if len(rows):
                actions[rows] = _answer(rival, obs[rows], mask[rows], rows, tables)
                if turns is mine:
                    diary.see(rows, obs[rows], actions[rows])
        tables.step(actions)
        done = np.flatnonzero(open_ & tables.column("done"))
        if tables.column("ended_limit")[done].any():
            raise RuntimeError("a game passed the engine's turn limit without a decision after the turn cap")
        share[done] = (tables.column("outcome")[done, tables.mine[done]] + 1) / 2
        open_[done] = False


_ACTIONS = np.array([card_number(c) for c in BASE if c != "Gardens"])
_BUY = layout.PHASES.index("buy")


class _Diary:
    """What ``Habits`` needs of each row's game, read at the measured player's decisions. A turn is read
    at its first Buy decision, when all its Action cards have been played."""

    def __init__(self, n: int):
        self.turns, self.actions, self.last = np.zeros(n, int), np.zeros(n, int), np.zeros(n, int)
        self.held = {c: np.zeros(n, bool) for c in ("Chapel", "Village")}
        self.used = {c: np.zeros(n, bool) for c in self.held}
        self.province, self.provinces = np.zeros(n, int), np.zeros(n, int)

    def see(self, rows: np.ndarray, obs: np.ndarray, actions: np.ndarray) -> None:
        number, seat = layout.get(obs, "turn_number").astype(int), layout.get(obs, "viewer").astype(int)
        # A player without a Province can only name one to gain it.
        named = actions == choice_of("Province")
        first = named & (self.province[rows] == 0)
        self.province[rows[first]] = ((number + 1 - seat) // 2)[first]
        buy = (layout.get(obs, "asker_kind") == 0) & (layout.get(obs, "asker") == _BUY)
        self.provinces[rows] += named & buy
        new = buy & (layout.get(obs, "turn_player") == seat) & (self.last[rows] != number)
        rows, obs = rows[new], obs[new]
        self.last[rows] = number[new]
        card, played = layout.get(obs, "card"), layout.get(obs, "turn_played")
        self.turns[rows] += 1
        self.actions[rows] += (played * np.isin(card, _ACTIONS)).sum(1)
        for name in self.held:
            here = card == card_number(name)
            self.held[name][rows] = here.any(1)
            self.used[name][rows] |= (played * here).any(1)


def _habits(diary: Sequence[_Diary]) -> Habits:
    def share(part: float, whole: float) -> float:
        return float(part / whole) if whole else math.nan

    used = {c: share(sum(d.used[c].sum() for d in diary), sum(d.held[c].sum() for d in diary)) for c in ("Chapel", "Village")}
    province = np.concatenate([d.province for d in diary])
    return Habits(
        used["Chapel"],
        used["Village"],
        share(sum(d.actions.sum() for d in diary), sum(d.turns.sum() for d in diary)),
        share(province.sum(), (province > 0).sum()),
        share(sum(d.provinces.sum() for d in diary), len(province)),
    )


def _interval(groups: np.ndarray, games: int) -> tuple[float, float]:
    """The wider at each end of two 95% intervals: Student's over ``groups``, and Wilson's over the
    games, which alone says something when every group came out the same."""
    rate, z = float(groups.mean()), 1.96
    half = student(len(groups) - 1) * float(groups.std(ddof=1)) / len(groups) ** 0.5
    middle = (rate + z * z / (2 * games)) / (1 + z * z / games)
    wilson = z / (1 + z * z / games) * (rate * (1 - rate) / games + z * z / (4 * games * games)) ** 0.5
    return max(0.0, min(rate - half, middle - wilson)), min(1.0, max(rate + half, middle + wilson))


@lru_cache(maxsize=None)
def student(freedom: float) -> float:
    """The half-width in standard errors of a 95% interval with ``freedom`` degrees of freedom, at least
    1; a fraction is read between its neighbours. The distribution's closed form for whole degrees, bisected."""
    whole = math.floor(freedom)
    if whole != freedom:
        part = freedom - whole
        return (1 - part) * student(whole) + part * student(whole + 1)

    def inside(angle: float) -> float:
        cos2, odd = math.cos(angle) ** 2, whole % 2
        term = math.sin(angle) * (math.cos(angle) if odd else 1)
        total = term if whole > 1 else 0.0
        for k in range(2 + odd, whole - 1, 2):
            term *= cos2 * (k - 1) / k
            total += term
        return (angle + total) * 2 / math.pi if odd else total

    low, high = 0.0, math.pi / 2
    for _ in range(60):
        middle = (low + high) / 2
        low, high = (middle, high) if inside(middle) < 0.95 else (low, middle)
    return math.tan(low) * whole**0.5
