"""The one-player form: one learner beside an idle seat, candidate (a) of
docs/design/one-player-form.md.

The engine has two seats. The learner takes agent A's (``Batch.seat_a``), which alternates from
game to game. The other, the idle seat, answers as ``decline`` says, so it plays no card and
gains nothing. The learner's Attacks fall on it, and a Witch's Curses go to it.

The task set is the six kingdoms of ``SETS`` and three goals. Each goal is measured as the
learner's own turn (``own_turn_of``) on which it happens, and lower is better:

1. it holds 4 Provinces at the same time, anywhere among its cards;
2. it holds 8 Provinces at the same time;
3. the game ended with three or more empty Supply piles, the Province pile counting as one.

A game that ends with the Provinces gone and three piles empty reaches goals 2 and 3 on the same
turn. A Province that is trashed is no longer held. The idle seat holds none, so the learner
holds the Provinces gone from the Supply less those in the trash, and after one is trashed goal 2
is out of reach. A game cut at the turn limit is reported as cut: it has the Province goals it reached
before the cut and never goal 3. A goal not reached has no turn and enters no mean.

``Driver`` steps many games at once and hands out only the learner's rows. ``run`` plays a policy
with it and collects the turns. The own turn is exact only in a kingdom without extra turns, which
every kingdom of ``SETS`` is; nothing here checks the kingdom.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass, field

import numpy as np

from dominion._core import STOP, card_number
from dominion.agents import join, split
from dominion.batch import VecEnv
from dominion.layout import FIELDS, ZONES, get

__all__ = ["PROVINCE_GOALS", "SETS", "Driver", "Ended", "Results", "decline", "own_turn_of", "run"]

SETS = {
    "First Game": ("Cellar", "Market", "Merchant", "Militia", "Mine", "Moat", "Remodel", "Smithy", "Village", "Workshop"),
    "Size Distortion": ("Artisan", "Bandit", "Bureaucrat", "Chapel", "Festival", "Gardens", "Sentry", "Throne Room", "Witch", "Workshop"),
    "Deck Top": ("Artisan", "Bureaucrat", "Council Room", "Festival", "Harbinger", "Laboratory", "Moneylender", "Sentry", "Vassal", "Village"),
    "Sleight of Hand": ("Cellar", "Council Room", "Festival", "Gardens", "Library", "Harbinger", "Militia", "Poacher", "Smithy", "Throne Room"),
    "Improvements": ("Artisan", "Cellar", "Market", "Merchant", "Mine", "Moat", "Moneylender", "Poacher", "Remodel", "Witch"),
    "Silver & Gold": ("Bandit", "Bureaucrat", "Chapel", "Harbinger", "Laboratory", "Merchant", "Mine", "Moneylender", "Throne Room", "Vassal"),
}
"""The recommended sets of the base-set rulebook that use base-set cards only."""
PROVINCE_GOALS = (4, 8)
"""The Provinces goals 1 and 2 hold at the same time."""

_PROVINCES = 8
_STARTING_ESTATES = 3
_PROVINCE_VP = 6
_TURN_NUMBER = FIELDS["turn_number"].offset
_TURN_PLAYER = FIELDS["turn_player"].offset
_SUPPLY = ZONES.index("supply")
_TRASH = ZONES.index("trash")
_PROVINCE = card_number("Province")


def decline(mask: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """The idle seat's answers: Stop where it is legal, else the lowest legal entry; and which
    rows had no Stop to give (a decision the idle seat cannot decline)."""
    stop = mask[:, STOP]
    actions = mask.argmax(axis=1).astype(np.int64)
    actions[stop] = STOP
    return actions, ~stop


def own_turn_of(turn_number: np.ndarray, seat: np.ndarray) -> np.ndarray:
    """The learner's own turn, counted from 1, at a decision of turn number ``turn_number`` (it
    counts both seats' turns from 1) when the learner sits at ``seat``: exact in a kingdom
    without extra turns."""
    return (turn_number.astype(np.int64) + 1 - seat) // 2


def _provinces(card: np.ndarray, count: np.ndarray) -> np.ndarray:
    """Each row's Provinces in one zone, given by card slot the ``card`` numbers and ``count``."""
    return (count.astype(np.int64) * (card == _PROVINCE)).sum(axis=1)


def _provinces_gone(card: np.ndarray, supply: np.ndarray) -> np.ndarray:
    """Provinces that have left each row's Supply."""
    return _PROVINCES - _provinces(card, supply)


def _provinces_held(card: np.ndarray, supply: np.ndarray, trash: np.ndarray) -> np.ndarray:
    """Provinces the learner holds: the idle seat has none, so those gone from the Supply and not
    in the trash."""
    return _provinces_gone(card, supply) - _provinces(card, trash)


def _provinces_shown(obs: np.ndarray) -> np.ndarray:
    """``_provinces_held`` in the position each observation shows, whichever seat's it is."""
    known = get(obs, "known")
    return _provinces_held(get(obs, "card"), known[:, _SUPPLY, :], known[:, _TRASH, :])


def _piles_shown(obs: np.ndarray) -> np.ndarray:
    """By card slot, whether the Supply each observation shows holds a card of that kind. At the
    first decision of a game these are its Supply piles: a kind outside the Supply (Pooka's Cursed
    Gold) shows 0 from the start, as an empty pile does later. It takes every kind with cards
    in the Supply to be a pile of its own."""
    return get(obs, "known")[:, _SUPPLY, :] > 0


@dataclass(frozen=True)
class Ended:
    """One finished game. ``provinces`` maps each count of ``PROVINCE_GOALS`` the learner held to
    its own turn that first did, and ``piles`` is the own turn goal 3 was reached, or
    ``None``. ``score`` and ``idle_score`` are the final points of the learner and of the idle
    seat. A game cut at the turn limit (``limited``) has no points and never goal 3."""

    game: int
    limited: bool
    provinces: dict[int, int]
    piles: int | None
    score: int | None
    idle_score: int | None


class Driver:
    """The games of ``env`` with the learner in agent A's seat. Creating one resets ``env``.

    Between steps, ``rows`` are the row indices at which the learner decides, ``obs`` and
    ``mask`` copies of those rows, and ``game`` their game numbers, the key for anything
    remembered about a game. ``step`` takes one action for each of those rows, answers the idle
    seat's rows itself, moves every game one decision and returns the games that ended. ``rows``
    is empty when only the idle seat decides, and ``step`` then takes an empty integer array.

    Game k of the seed stream ends in the same ``Ended`` whatever ``env.n`` is, as long as the
    answer to a row depends on that row alone. The order in which games end does depend on
    ``env.n``: to measure a fixed set of games, keep those numbered below N and step until all N
    have ended. The first N to end lean towards short games.

    A count of Provinces first held after a step, and a game's end, are dated to the learner's
    turn in which the step answered a decision. The decision can be the idle seat's: a learner's
    decision with one legal answer is answered unseen, so its last gain may come before the idle
    seat's answer to a Militia. In the idle seat's own turn no Province leaves the Supply and no
    game ends by the rules, or the run stops; only the turn limit may cut a game there. The count is
    read after every step, so one held only between two answers that the engine gave itself
    (``auto_single``) is not seen. An ended game's Provinces and empty piles are read from its
    final Supply and trash (``Batch.ended_supply``, ``ended_trash``). ``province_points`` says the
    learner's points are its Provinces and starting Estates only, and the final score must then
    give the same Provinces.

    ``step`` raises ``AssertionError`` when a Province leaves the Supply or a game ends by the
    rules after an answer in the idle seat's own turn, when a game ends by the rules with neither
    the Provinces gone nor three empty piles, or when the final score disagrees with the Provinces
    read. ``learner_decisions`` and ``idle_decisions`` count the rows answered so far, ``forced``
    those of the idle seat that had no Stop."""

    def __init__(self, env: VecEnv, province_points: bool = False):
        self.env = env
        self.province_points = province_points
        self.learner_decisions = self.idle_decisions = self.forced = 0
        self._batch = env.reset()
        self._gone = np.zeros(env.n, np.int64)
        self._piles = _piles_shown(self._batch.obs)
        self._turn_at = {k: np.zeros(env.n, np.int64) for k in PROVINCE_GOALS}
        self.rows, self._idle = split(self._batch)

    @property
    def obs(self) -> np.ndarray:
        return self._batch.obs[self.rows]

    @property
    def mask(self) -> np.ndarray:
        return self._batch.mask[self.rows]

    @property
    def game(self) -> np.ndarray:
        return self._batch.game[self.rows]

    def step(self, actions: object) -> list[Ended]:
        batch = self._batch
        declined, forced = decline(batch.mask[self._idle])
        answers = join(self.env.n, self.rows, actions, self._idle, declined)
        own_turn = own_turn_of(batch.obs[:, _TURN_NUMBER], batch.seat_a)
        idle_turn = batch.obs[:, _TURN_PLAYER] != batch.seat_a
        batch = self._batch = self.env.step(answers, out=batch)
        self.learner_decisions += len(self.rows)
        self.idle_decisions += len(self._idle)
        self.forced += int(forced.sum())
        self.rows, self._idle = split(batch)

        gone_at_end = _provinces_gone(batch.ended_card, batch.ended_supply)
        held_at_end = _provinces_held(batch.ended_card, batch.ended_supply, batch.ended_trash)
        final_empty = (self._piles & (batch.ended_supply == 0)).sum(axis=1)
        gone = _provinces_gone(get(batch.obs, "card"), get(batch.obs, "known")[:, _SUPPLY, :])
        held = _provinces_shown(batch.obs)
        going = ~batch.done
        left = going & (gone > self._gone)
        gained = "a Province left the Supply or a game ended in the idle seat's turn"
        ended_there = batch.done & (~batch.ended_limit | (gone_at_end > self._gone))
        assert not (idle_turn & (left | ended_there)).any(), gained
        for k, turns in self._turn_at.items():
            hit = going & (turns == 0) & (held >= k)
            turns[hit] = own_turn[hit]
        self._gone[going] = gone[going]

        ended = []
        for i in np.flatnonzero(batch.done):
            game = int(batch.ended_game[i])
            turns = {k: int(t[i]) for k, t in self._turn_at.items() if t[i]}
            if batch.ended_limit[i]:
                # No later row shows what the last step gained.
                end = int(own_turn[i])
                turns.update({k: end for k in PROVINCE_GOALS if k not in turns and held_at_end[i] >= k})
                ended.append(Ended(game, True, turns, None, None, None))
            else:
                end = int(own_turn[i])
                seat = int(batch.ended_seat_a[i])
                score = int(batch.score[i, seat])
                final, empty = int(held_at_end[i]), int(final_empty[i])
                if self.province_points:
                    points, rest = divmod(score - _STARTING_ESTATES, _PROVINCE_VP)
                    assert rest == 0 and points == final, f"game {game}: score {score}"
                short = f"game {game}: ended with Provinces left and {empty} empty piles"
                assert gone_at_end[i] == _PROVINCES or empty >= 3, short
                turns = {k: turns.get(k, end) for k in PROVINCE_GOALS if k in turns or final >= k}
                piles = end if empty >= 3 else None
                ended.append(Ended(game, False, turns, piles, score, int(batch.score[i, 1 - seat])))
            for t in self._turn_at.values():
                t[i] = 0
            self._gone[i] = gone[i]
        self._piles[batch.done] = _piles_shown(batch.obs[batch.done])
        return ended


@dataclass
class Results:
    """The finished games of one learner. Each list holds, per game that reached the goal, the
    learner's own turn on which it did: ``provinces[k]`` for holding k Provinces and
    ``piles`` for goal 3. ``limited`` counts the games cut at the turn limit."""

    games: int = 0
    limited: int = 0
    forced: int = 0
    decisions: list[int] = field(default_factory=lambda: [0, 0])
    idle_points: list[int] = field(default_factory=list)
    provinces: dict[int, list[int]] = field(default_factory=lambda: {k: [] for k in PROVINCE_GOALS})
    piles: list[int] = field(default_factory=list)

    def add(self, ended: Ended) -> None:
        self.games += 1
        self.limited += ended.limited
        if ended.idle_score is not None:
            self.idle_points.append(ended.idle_score)
        for k, turn in ended.provinces.items():
            self.provinces[k].append(turn)
        if ended.piles is not None:
            self.piles.append(ended.piles)

    def summary(self) -> str:
        lines = [
            f"games {self.games}, ended at the turn limit {self.limited}",
            f"decisions: learner {self.decisions[0]}, idle seat {self.decisions[1]},"
            f" of which the idle seat could not decline {self.forced}",
            f"idle seat's final points: mean {np.mean(self.idle_points):.2f}, lowest {min(self.idle_points)}"
            if self.idle_points
            else "idle seat's final points: no game ended by the rules",
        ]
        goals = [(f"{k} Provinces held", self.provinces[k]) for k in PROVINCE_GOALS] + [("three or more empty piles", self.piles)]
        for name, turns in goals:
            t = np.array(turns)
            if len(t):
                lines.append(
                    f"{name}: reached in {len(t)} games, mean turn {t.mean():.2f}, median {np.median(t):.0f},"
                    f" 10th to 90th percentile {np.percentile(t, 10):.0f} to {np.percentile(t, 90):.0f}"
                )
            else:
                lines.append(f"{name}: reached in no game")
        return "\n".join(lines)


def run(
    env: VecEnv,
    learner: Callable[[np.ndarray, np.ndarray], np.ndarray],
    games: int,
    province_points: bool = False,
) -> Results:
    """Plays until ``games`` games have ended with ``learner(obs, mask) -> actions`` answering
    the learner's rows (``Driver``), and collects the first ``games`` in the order they ended (by
    step, then by row). Which games those are depends on ``env.n``, and the first ``games`` to end
    lean towards short games. ``decisions`` and ``forced``
    count every row answered, those of games left unfinished too."""
    out = Results()
    driver = Driver(env, province_points)
    while out.games < games:
        actions = learner(driver.obs, driver.mask) if len(driver.rows) else np.zeros(0, np.int64)
        for ended in driver.step(actions):
            if out.games < games:
                out.add(ended)
    out.decisions = [driver.learner_decisions, driver.idle_decisions]
    out.forced = driver.forced
    return out
