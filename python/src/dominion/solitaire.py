"""The one-player form: one learner beside an idle seat, candidate (a) of
docs/design/one-player-form.md.

The engine has two seats. The learner takes agent A's (``Batch.seat_a``), which alternates from
game to game. The other, the idle seat, answers as ``decline`` says, so it plays no card and
gains nothing. The learner's Attacks fall on it, and a Witch's Curses go to it.

The task set is the six kingdoms of ``SETS`` and three goals. Each goal is measured as the
learner's own turn (``own_turn_of``) on which it happens, and lower is better:

1. the 4th Province gained;
2. the 8th Province gained;
3. the game ended with three or more empty Supply piles, the Province pile counting as one.

A game that ends with the Provinces gone and three piles empty reaches goals 2 and 3 on the same
turn. A game cut at the turn limit is reported as cut: it has the Province goals it reached
before the cut and never goal 3. A goal not reached has no turn and enters no mean.

``Driver`` steps many games at once and hands out only the learner's rows. ``run`` plays a policy
with it and collects the turns. The own turn is exact only in a kingdom without extra turns, which
every kingdom of ``SETS`` is; nothing here checks the kingdom.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass, field

import numpy as np

from dominion._core import FIRST_CARD, STOP, card_number
from dominion.agents import join, split
from dominion.batch import VecEnv
from dominion.layout import FIELDS, PHASES, ZONES, get

__all__ = ["PROVINCE_GOALS", "SETS", "Driver", "Ended", "Results", "after_answer", "decline", "own_turn_of", "run"]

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
"""The Province counts of goals 1 and 2."""

_PROVINCES = 8
_STARTING_ESTATES = 3
_PROVINCE_VP = 6
_ASKER_KIND = FIELDS["asker_kind"].offset
_ASKER = FIELDS["asker"].offset
_STEP = FIELDS["step"].offset
_TURN_NUMBER = FIELDS["turn_number"].offset
_SUPPLY = ZONES.index("supply")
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


def _supply_left(obs: np.ndarray) -> np.ndarray:
    """The cards left in each Supply pile of each row, by the row's card slots, as int64."""
    return get(obs, "known")[:, _SUPPLY, :].astype(np.int64)


def _provinces_gained(obs: np.ndarray) -> np.ndarray:
    """Provinces gone from the Supply, read from each row. The idle seat gains none, so they are
    the learner's."""
    column = get(obs, "card") == _PROVINCE
    return _PROVINCES - (_supply_left(obs) * column).sum(axis=1)


def _empty_piles(obs: np.ndarray, left: np.ndarray) -> np.ndarray:
    """The empty Supply piles of each row, given the cards ``left`` in each slot. Every pile
    counts, the Province pile too, as the engine counts them for the end of a game; the slots
    past the game's kinds hold no card (-1) and are no pile."""
    return ((get(obs, "card") >= 0) & (left == 0)).sum(axis=1)


def after_answer(obs: np.ndarray, actions: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Each row's Provinces gained and empty Supply piles once ``actions`` answer the decisions
    of ``obs``. A game's last position is never returned, so this is how its end is read: the
    position before the last step, with that step's answer applied. The answer changes the Supply
    only when it buys (a card entry at the buy phase); a game that ends on any other answer is
    read as if the Supply did not change, which ``Driver`` checks against the end rule."""
    left = _supply_left(obs)
    buy = (obs[:, _ASKER_KIND] == 0) & (obs[:, _STEP] == 0) & (obs[:, _ASKER] == PHASES.index("buy"))
    buy &= actions >= FIRST_CARD
    bought = get(obs, "card") == (actions - FIRST_CARD)[:, None]
    left = left - (bought & buy[:, None])
    column = get(obs, "card") == _PROVINCE
    return _PROVINCES - (left * column).sum(axis=1), _empty_piles(obs, left)


@dataclass(frozen=True)
class Ended:
    """One finished game. ``provinces`` maps each goal of ``PROVINCE_GOALS`` the game reached to
    the learner's own turn that reached it, and ``piles`` is the own turn goal 3 was reached, or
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

    A Province that leaves the Supply in a step is dated to the learner's decision that step
    answered, and a game's end to the learner's decision its last step answered. The last
    position of a game is never returned, so its Provinces and empty piles are read by
    ``after_answer``. ``province_points`` says the learner's points are its Provinces and starting
    Estates only, and the final score must then give the same Provinces.

    ``step`` raises ``AssertionError`` when a Province leaves the Supply after a step that
    answered the idle seat, when a game ends by the rules after such a step, when such a game is
    read as neither Provinces gone nor three empty piles (the read of its end is wrong), or when
    the final score disagrees with the Provinces read. ``learner_decisions`` and
    ``idle_decisions`` count the rows answered so far, ``forced`` those of the idle seat that had
    no Stop."""

    def __init__(self, env: VecEnv, province_points: bool = False):
        self.env = env
        self.province_points = province_points
        self.learner_decisions = self.idle_decisions = self.forced = 0
        self._batch = env.reset()
        self._gained = np.zeros(env.n, np.int64)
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
        mine = batch.seat == batch.seat_a
        own_turn = own_turn_of(batch.obs[:, _TURN_NUMBER], batch.seat)
        final_provinces, final_empty = after_answer(batch.obs, answers)
        batch = self._batch = self.env.step(answers, out=batch)
        self.learner_decisions += len(self.rows)
        self.idle_decisions += len(self._idle)
        self.forced += int(forced.sum())
        self.rows, self._idle = split(batch)

        now = _provinces_gained(batch.obs)
        going = ~batch.done
        rose = going & (now > self._gained)
        assert not (rose & ~mine).any(), "a Province left the Supply after the idle seat's decision"
        for k, turns in self._turn_at.items():
            hit = rose & (self._gained < k) & (now >= k)
            turns[hit] = own_turn[hit]
        self._gained[going] = now[going]

        ended = []
        for i in np.flatnonzero(batch.done):
            game = int(batch.ended_game[i])
            turns = {k: int(t[i]) for k, t in self._turn_at.items() if t[i]}
            if batch.ended_limit[i]:
                if mine[i]:  # the cut followed the learner's answer, which no later row shows
                    end = int(own_turn[i])
                    turns.update({k: end for k in PROVINCE_GOALS if k not in turns and final_provinces[i] >= k})
                ended.append(Ended(game, True, turns, None, None, None))
            else:
                assert mine[i], f"game {game} ended after the idle seat's decision"
                end = int(own_turn[i])
                seat = int(batch.ended_seat_a[i])
                score = int(batch.score[i, seat])
                final, empty = int(final_provinces[i]), int(final_empty[i])
                if self.province_points:
                    points, rest = divmod(score - _STARTING_ESTATES, _PROVINCE_VP)
                    assert rest == 0 and points == final, f"game {game}: score {score}"
                assert final == _PROVINCES or empty >= 3, f"game {game}: end not read"
                turns = {k: turns.get(k, end) for k in PROVINCE_GOALS if k in turns or final >= k}
                piles = end if empty >= 3 else None
                ended.append(Ended(game, False, turns, piles, score, int(batch.score[i, 1 - seat])))
            for t in self._turn_at.values():
                t[i] = 0
            self._gained[i] = now[i]
        return ended


@dataclass
class Results:
    """The finished games of one learner. Each list holds, per game that reached the goal, the
    learner's own turn on which it did: ``provinces[k]`` for the k-th Province gained and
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
        goals = [(f"{k}th Province", self.provinces[k]) for k in PROVINCE_GOALS] + [("three or more empty piles", self.piles)]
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
