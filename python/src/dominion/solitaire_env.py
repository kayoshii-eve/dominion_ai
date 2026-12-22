"""The solitaire environment for PPO: ``dominion.solitaire`` with one goal as the task, handing
out the learner's decisions and, later, what followed each.

**Data shape.** Every decision handed out has an ``id``, counting from 0 in the order handed out.
``SolitaireEnv`` holds the decisions to answer now (``ids``, ``game``, ``obs``, ``mask``, all
aligned) and ``step`` takes one action per id and returns a ``Resolved``: flat arrays, one entry
per earlier decision whose outcome became known, with its reward, how its episode ended and the
id of the same game's next decision (``next``, -1 when the episode ended). Each id is resolved
exactly once. A loop keeps what it needs about a decision in flat arrays by id, and
``advantages`` follows ``next``. Rows of different games reach decisions at different times, so a
T x N array would hold empty cells (the idle seat's) and its rewards would be written back into
earlier cells; the flat form stores each observation once and names its successor.

**Rewards.** Write n_k for the learner's own turn (counted from 1) of its k-th decision of a
game. The episode's return is -T, T the own turn that reached the goal, or -C when it was not
reached. Decision k's reward is -(n_next - p_k): n_next is the turn of the next decision (of the
last decision of an episode, T or C), and p_k is n_k, except p_1 = 0. So the minus one of a new
turn goes to the last decision of the turn before (the one that passed the turn), and that of the
first turn to the first decision.

**Ends.** ``terminated``: the goal was reached. ``truncated``: it was not, because the game ran
past the learner's C-th own turn (the engine cuts it there, at turn number 2C) or ended by its
rules first (a Province goal's game that ends on three empty piles). Both count as -C and neither is
bootstrapped: the return is complete.

**How the last decision learns of the end.** Three piles, and every truncation, arrives with the step
that ends the game, as does a Province goal reached by the answer that ends it. That
step may be an answer of the idle seat, after the learner's last decision. A Province goal
reached before the game is over shows in the row of the learner's next decision (in the same turn
if a buy is left, else after the idle seat has played), or arrives with the cut if no decision comes
before it; that resolves the decision after which the count was held, with T its own turn. The learner
never sees that next decision: the rest of the game is played by ``dominion.policies.BigMoney``,
because a ``VecEnv`` cannot reset one row. A goal reached on the learner's C-th turn counts, the cut
that follows notwithstanding: the return is -C and the episode reads terminated.

**Strength goals.** Goals 6 and 7 are about one turn: it has 16 coins to spend (6), or the draw
pile and the discard pile are both empty, so that every card of the deck is in hand or in play (7).
Their numbers follow those of ``solitaire.GOALS``.
A row of the learner's turn shows it, and T is the turn of that row. Like a Province goal it ends
the episode, and the fixed rule plays the rest.

**Measures.** ``row_measures`` reads from a row what its turn holds so far, and ``TurnMeter``
keeps them per game and own turn. ``actions_played`` and ``average_turn_coins`` are what the
extra training rewards of ``dominion.learn.ppo`` are made of. None of them enters a reward here.

So a decision is unresolved while the idle seat plays: at most one per running game is carried
from one rollout into the next.

Which games are running depends on ``n``; game k of the seed stream has the same episode for
every ``n``, as long as an answer depends on its row alone. A kingdom with extra turns is refused:
the own turn is not exact there.
"""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass, fields

import numpy as np

from dominion._core import card_number
from dominion.batch import VecEnv
from dominion.bots import View
from dominion.layout import FIELDS, PHASES, ZONES, get
from dominion.policies import BigMoney
from dominion.solitaire import GOALS, SETS, Driver, _provinces_shown, own_turn_of

__all__ = [
    "GOALS",
    "MEASURES",
    "STRENGTH_GOALS",
    "Resolved",
    "SolitaireEnv",
    "TurnMeter",
    "actions_played",
    "advantages",
    "average_turn_coins",
    "row_measures",
    "strength_met",
]

STRENGTH_GOALS = (6, 7)
"""A turn with ``COINS_GOAL`` coins to spend, and a turn that draws the whole deck."""
COINS_GOAL = 16
MEASURES = ("actions", "coins", "cards", "deck_left", "own_cards", "junk_trashed")
"""Of one turn: Action cards played, coins to spend, cards in hand and in play when the Action
phase is over, cards left in the draw pile and cards owned then, and the Coppers and Estates in the
trash. The idle seat trashes neither, and in a kingdom of ``solitaire.SETS`` the learner trashes
in its Action phase, so its Buy decision shows every one of the turn."""
_GROWING, _SETTLED = [0, 1, 5], [2, 3, 4]

# Per card, what playing or holding it gives an average turn: coins, cards drawn, and Actions
# beyond the one it takes (-1 takes one away). Treasures take none. A card whose yield depends on
# a choice has a typical one.
_YIELD = {
    "Copper": (1, 0, 0), "Silver": (2, 0, 0), "Gold": (3, 0, 0),
    "Artisan": (0, 0, -1), "Bandit": (0, 0, -1), "Bureaucrat": (0, 0, -1), "Cellar": (0, 0, 0),
    "Chapel": (0, 0, -1), "Council Room": (0, 4, -1), "Festival": (2, 0, 1), "Harbinger": (0, 1, 0),
    "Laboratory": (0, 2, 0), "Library": (0, 3, -1), "Market": (1, 1, 0), "Merchant": (0, 1, 0),
    "Militia": (2, 0, -1), "Mine": (0, 0, -1), "Moat": (0, 2, -1), "Moneylender": (2, 0, -1),
    "Poacher": (1, 1, 0), "Remodel": (0, 0, -1), "Sentry": (0, 1, 0), "Smithy": (0, 3, -1),
    "Throne Room": (0, 0, -1), "Vassal": (2, 0, -1), "Village": (0, 1, 1), "Witch": (0, 2, -1),
    "Workshop": (0, 0, -1),
}  # fmt: skip
ACTION_CARDS = frozenset(c for cards in SETS.values() for c in cards) - {"Gardens"}
"""The Actions of the kingdoms of ``solitaire.SETS``: the cards the measures count."""
_ACTION_NUMBERS = np.array(sorted(card_number(c) for c in ACTION_CARDS))
_BEFORE_BUYS = tuple(PHASES.index(p) for p in ("start", "action"))
_HAND, _DECK, _DISCARD, _IN_PLAY = (ZONES.index(f"{z}0") for z in ("hand", "deck", "discard", "in_play"))
_TRASH = ZONES.index("trash")

_JUNK = np.array([card_number("Copper"), card_number("Estate")])
_EXTRA_TURN_CARDS = frozenset({"Outpost", "Possession"})
_TURN_NUMBER = FIELDS["turn_number"].offset


def actions_played(obs: np.ndarray) -> np.ndarray:
    """Action cards played so far in the turn of each row, a card played twice counting twice."""
    action = np.isin(get(obs, "card"), _ACTION_NUMBERS)
    return (get(obs, "turn_played").astype(np.int64) * action).sum(axis=1)


def _own_sizes(obs: np.ndarray, zone: int) -> np.ndarray:
    """The size of the viewer's ``zone``, given by its index for seat 0, in each row."""
    viewer = get(obs, "viewer").astype(np.intp)
    return get(obs, "size")[np.arange(len(obs)), zone + viewer].astype(np.int64)


def row_measures(obs: np.ndarray) -> np.ndarray:
    """``(n, len(MEASURES))``: each row's turn so far. ``cards``, ``deck_left`` and ``own_cards``
    are -1 in the Action phase and before it, where they are not yet what the turn ends the phase
    with."""
    out = np.empty((len(obs), len(MEASURES)), np.int64)
    out[:, 0] = actions_played(obs)
    out[:, 1] = get(obs, "turn_coins")
    early = np.isin(get(obs, "phase"), _BEFORE_BUYS)
    out[:, 2] = np.where(early, -1, _own_sizes(obs, _HAND) + _own_sizes(obs, _IN_PLAY))
    out[:, 3] = np.where(early, -1, _own_sizes(obs, _DECK))
    out[:, 4] = np.where(early, -1, View(obs).own_total())
    out[:, 5] = (get(obs, "known")[:, _TRASH, :] * np.isin(get(obs, "card"), _JUNK)).sum(axis=1)
    return out


def strength_met(goal: int, obs: np.ndarray) -> np.ndarray:
    """Which rows show goal ``goal`` of ``STRENGTH_GOALS`` in a turn of the viewer."""
    mine = get(obs, "turn_player") == get(obs, "viewer")
    if goal == STRENGTH_GOALS[0]:
        return mine & (get(obs, "turn_coins") >= COINS_GOAL)
    return mine & (_own_sizes(obs, _DECK) + _own_sizes(obs, _DISCARD) == 0)


def average_turn_coins(obs: np.ndarray) -> np.ndarray:
    """Coins an average turn of the viewer's deck yields, from its card counts alone. With N cards
    of which d are drawn by cards, a turn sees 5 / (N - d) of the deck. Cards that take an Action
    count only as far as a turn has Actions for them."""
    view = View(obs)
    total = view.own_total()
    coins, draws, extra = (np.zeros(len(obs)) for _ in range(3))
    terminal_coins, terminal_draws, terminals = (np.zeros(len(obs)) for _ in range(3))
    for name, (c, d, a) in _YIELD.items():
        owned = (view.own * (view.cards == card_number(name))).sum(axis=1)
        if a < 0:
            terminals += owned
            terminal_coins += c * owned
            terminal_draws += d * owned
        else:
            coins += c * owned
            draws += d * owned
            extra += a * owned
    share = 5 / np.maximum(total, 5)
    usable = np.minimum(1.0, (1 + extra * share) / np.maximum(terminals * share, 1e-9))
    coins += usable * terminal_coins
    draws += usable * terminal_draws
    return (coins * np.minimum(1.0, 5 / np.maximum(total - draws, 1))).astype(np.float32)


class TurnMeter:
    """``MEASURES`` per game and own turn of games 0 to ``games`` - 1, turns 1 to ``turns``, and
    the first turn of each that showed each strength goal. ``see(game, obs)`` takes the learner's
    rows as a driver hands them out."""

    def __init__(self, games: int, turns: int):
        self.table = np.full((games, turns + 1, len(MEASURES)), -1, np.int64)
        self.first = {goal: np.full(games, turns + 1) for goal in STRENGTH_GOALS}

    def see(self, game: np.ndarray, obs: np.ndarray) -> None:
        games, turns = len(self.table), self.table.shape[1] - 1
        turn = own_turn_of(obs[:, _TURN_NUMBER], get(obs, "viewer"))
        kept = (game < games) & (turn <= turns) & (get(obs, "turn_player") == get(obs, "viewer"))
        game, turn, obs = game[kept], turn[kept], obs[kept]
        now, seen = row_measures(obs), self.table[game, turn]
        # Plays, coins and the trash only grow before the first buy; cards are those of the first
        # row after the Action phase.
        now[:, _GROWING] = np.maximum(now[:, _GROWING], seen[:, _GROWING])
        now[:, _SETTLED] = np.where(seen[:, _SETTLED] >= 0, seen[:, _SETTLED], now[:, _SETTLED])
        self.table[game, turn] = now
        for goal, first in self.first.items():
            met = strength_met(goal, obs)
            np.minimum.at(first, game[met], turn[met])

    def means(self, last: np.ndarray) -> dict[str, float]:
        """Over the turns 1 to ``last[g]`` of every game g: the mean of each of ``MEASURES``
        (``junk_trashed`` per game: the Coppers and Estates trashed by then), the share of the own
        cards in hand or in play when the Action phase is over (``deck_seen``, which leaves out a
        card discarded before that), the share of turns with 2 Actions or more (``chained``) and
        with ``COINS_GOAL`` coins or more (``rich``), and the share of games that had drawn the
        whole deck (``whole_deck``)."""
        turns = np.arange(self.table.shape[1])
        inside = (turns[None, :] >= 1) & (turns[None, :] <= np.asarray(last)[:, None])
        rows = self.table[inside]
        out = {}
        for i, name in enumerate(MEASURES):
            column = rows[:, i]
            out[name] = float(column[column >= 0].mean())
        out["junk_trashed"] = float(np.where(inside, self.table[:, :, 5], 0).max(axis=1).mean())
        settled = rows[rows[:, 2] >= 0]
        out["deck_seen"] = float((settled[:, 2] / settled[:, 4]).mean())
        out["chained"] = float((rows[rows[:, 0] >= 0, 0] >= 2).mean())
        out["rich"] = float((rows[rows[:, 1] >= 0, 1] >= COINS_GOAL).mean())
        out["whole_deck"] = float((self.first[STRENGTH_GOALS[1]] <= np.asarray(last)).mean())
        return out


@dataclass
class Resolved:
    """The outcomes of earlier decisions, one entry per decision, in no particular order.
    ``next`` is the id of the same game's next decision, -1 when the episode ended here, which is
    when one of ``terminated`` and ``truncated`` is true."""

    id: np.ndarray  # int64
    game: np.ndarray  # int64
    reward: np.ndarray  # float32
    terminated: np.ndarray  # bool
    truncated: np.ndarray  # bool
    next: np.ndarray  # int64

    @classmethod
    def concat(cls, parts: Sequence[Resolved]) -> Resolved:
        """The entries of ``parts`` together, as one rollout."""
        dtypes = (np.int64, np.int64, np.float32, np.bool_, np.bool_, np.int64)
        return cls(
            *(
                np.concatenate([np.zeros(0, t), *(getattr(p, f.name) for p in parts)]).astype(t)
                for f, t in zip(fields(cls), dtypes, strict=True)
            )
        )


def _entries(ids, game, reward, terminated=False, truncated=False, following=-1) -> Resolved:
    n = len(ids)
    return Resolved(
        ids.astype(np.int64),
        game.astype(np.int64),
        reward.astype(np.float32),
        np.full(n, terminated),
        np.full(n, truncated),
        np.broadcast_to(np.asarray(following, np.int64), n),
    )


class SolitaireEnv:
    """``n`` games of ``kingdom`` side by side, the task being ``goal`` within ``limit`` (C) own
    turns. Between steps, ``ids``, ``game``, ``obs`` and ``mask`` are the decisions to answer:
    at least one, at most ``n``, each a copy and each the learner's. ``ruled`` counts the
    decisions answered by the fixed rule after a game's goal was reached."""

    def __init__(self, n: int, seed: int, kingdom: Sequence[str], goal: int, limit: int = 100):
        if goal not in GOALS and goal not in STRENGTH_GOALS:
            raise ValueError(f"goal must be one of {(*GOALS, *STRENGTH_GOALS)}, got {goal}")
        if limit < 1:
            raise ValueError(f"limit must be at least 1, got {limit}")
        if extra := sorted(_EXTRA_TURN_CARDS & set(kingdom)):
            raise ValueError(f"own turns are not counted with extra turns: {', '.join(extra)}")
        self.goal, self.limit = goal, limit
        self.ruled = 0
        self._driver = Driver(VecEnv(n, seed, kingdom=kingdom, turn_limit=2 * limit))
        self._finish = BigMoney(seed)
        self._row_game = np.full(n, -1, np.int64)
        self._over = np.zeros(n, np.bool_)  # the episode of the row's game has ended
        self._open = np.full(n, -1, np.int64)  # id of the row's unresolved decision
        self._turn = np.zeros(n, np.int64)  # its own turn, n_k
        self._from = np.zeros(n, np.int64)  # p_k
        self._count = 0
        self._run([])

    def step(self, actions: object) -> Resolved:
        """Answers ``ids[i]`` with ``actions[i]``, plays on to the next decisions of the learner
        and returns what was resolved meanwhile. An illegal action raises as ``VecEnv.step``
        does, and nothing moves."""
        actions = np.asarray(actions)
        if actions.shape != self.ids.shape or actions.dtype.kind not in "iu":
            raise ValueError(f"needs {len(self.ids)} integer actions, got {actions.dtype} {actions.shape}")
        parts: list[Resolved] = []
        self._drive(actions, parts)
        self._run(parts)
        return Resolved.concat(parts)

    def _run(self, parts: list[Resolved]) -> None:
        """Steps until the learner has a decision in a game whose episode goes on."""
        while not self._hand_out(parts):
            self._drive(np.zeros(0, np.int64), parts)

    def _hand_out(self, parts: list[Resolved]) -> bool:
        """Reads the driver's rows: ends the episodes whose Province goal shows, and takes the
        others as the decisions to answer, resolving the ones before them."""
        driver = self._driver
        rows, obs, mask, game = driver.rows, driver.obs, driver.mask, driver.game.astype(np.int64)
        new = self._row_game[rows] != game
        self._row_game[rows[new]] = game[new]
        self._over[rows[new]] = False
        self._open[rows[new]] = -1
        strength = self.goal in STRENGTH_GOALS
        spec = GOALS.get(self.goal)
        if strength or spec.provinces:
            if strength:
                # No turn can show one before the game's first decision has been taken.
                met = ~self._over[rows] & (self._open[rows] >= 0) & strength_met(self.goal, obs)
            else:
                met = ~self._over[rows] & (_provinces_shown(obs, spec.held) >= spec.provinces)
            r = rows[met]
            # A Province was gained in the turn of the unresolved decision; a strength goal is of
            # the turn of this row.
            end = own_turn_of(obs[met, _TURN_NUMBER], 0) if strength else self._turn[r]
            parts.append(_entries(self._open[r], game[met], self._from[r] - end, terminated=True))
            self._over[r] = True
            self._open[r] = -1
        keep = ~self._over[rows]
        self._keep = keep
        if not keep.all():
            # What the rule answers on the next step, kept here to copy no row twice.
            self._ruled_rows = obs[~keep], mask[~keep]
            rows, obs, mask, game = rows[keep], obs[keep], mask[keep], game[keep]
        if not rows.size:
            return False
        self.obs, self.mask, self.game = obs, mask, game
        self.ids = np.arange(self._count, self._count + len(rows))
        self._count += len(rows)
        # The learner decides in its own turns only, and then either seat gives the same count.
        turn = own_turn_of(obs[:, _TURN_NUMBER], 0)
        seen = self._open[rows] >= 0
        r = rows[seen]
        parts.append(_entries(self._open[r], game[seen], self._from[r] - turn[seen], following=self.ids[seen]))
        self._open[rows] = self.ids
        self._turn[rows] = turn
        self._from[rows] = np.where(seen, turn, 0)
        return True

    def _drive(self, actions: np.ndarray, parts: list[Resolved]) -> None:
        """One step of the driver, ``actions`` answering the kept rows and the rule the rows of
        games whose episode has ended; then ends the episodes of the games that ended."""
        driver, keep = self._driver, self._keep
        answers = np.zeros(len(driver.rows), np.int64)
        answers[keep] = actions
        if not keep.all():
            answers[~keep] = self._finish(*self._ruled_rows)
        ended = driver.step(answers)
        self.ruled += int((~keep).sum())
        for e in ended:
            [row] = np.flatnonzero(self._row_game == e.game)
            if self._over[row]:
                continue
            if self.goal in STRENGTH_GOALS:  # a row shows these, never the end of a game
                reached = None
            else:
                reached = GOALS[self.goal].turn(e)
            end = self.limit if reached is None else reached
            parts.append(
                _entries(
                    self._open[[row]],
                    np.array([e.game]),
                    self._from[[row]] - end,
                    terminated=reached is not None,
                    truncated=reached is None,
                )
            )
            self._over[row] = True
            self._open[row] = -1


def advantages(
    resolved: Resolved, values: object, gamma: float, lam: float, first_id: int = 0
) -> tuple[np.ndarray, np.ndarray]:
    """Generalised advantage estimates and lambda-returns of the decisions in ``resolved``, in its
    order. ``values[i - first_id]`` is the value of decision ``i`` and must cover every ``id`` and
    ``next`` of ``resolved``. A decision whose successor is in ``resolved`` continues into it; one
    whose successor is not (the rollout was cut there) bootstraps with the successor's value; one
    whose episode ended (``next`` -1) takes nothing after its reward."""
    values = np.asarray(values, np.float64)
    m = len(resolved.id)
    at = resolved.id - first_id
    ahead = resolved.next >= 0
    follow = resolved.next[ahead] - first_id
    for index in (at, follow):
        if index.size and not (0 <= index.min() and index.max() < len(values)):
            raise ValueError(f"values holds decisions {first_id} to {first_id + len(values) - 1} only")
    value = values[at]
    next_value = np.zeros(m)
    next_value[ahead] = values[follow]
    advantage = resolved.reward + gamma * next_value - value
    position = np.full(len(values), -1)
    position[at] = np.arange(m)
    link = np.full(m, -1)
    link[ahead] = position[follow]
    linked = link >= 0
    before = np.full(m, -1)
    before[link[linked]] = np.flatnonzero(linked)
    # Back along every game's chain at once, from its last entry here.
    frontier = np.flatnonzero(~linked)
    while frontier.size:
        previous = before[frontier]
        has = previous >= 0
        previous = previous[has]
        advantage[previous] += gamma * lam * advantage[frontier[has]]
        frontier = previous
    return advantage, advantage + value
