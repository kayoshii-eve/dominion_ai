"""One-player games for training: the turns until the learner owns ``GOAL`` points in Provinces, plus a bounded
bonus. NumPy only; ``solo_learn`` holds the learner.

The learner sits at seat 0 of an engine game and the other seat is idle (``solitaire.decline``). Every
game has its own ten kingdom cards. It ends when the cards the learner owns are worth ``GOAL`` points (a
Province it trashed is worth nothing), or badly: when the learner's own turn would pass ``CAP``, or by the
rules first (three empty piles).

The result of a game is ``bonus - turns``, and the bonus is at most ``BONUS_MAX`` turns in all. A bad end
has no bonus, or buying nothing would pay (the smallest deck): it counts as ``CAP`` turns and ``MISSING``
more for each six points not owned, less up to one ``MISSING`` for how near the deck's Treasures are to 8
coins a hand. That grades bad ends among themselves only: every good end is better. Nothing is discounted.

In an exploring game a random ``Plan`` is drawn before the game: kingdom cards to buy and starting cards
to trash. At a decision where it names a card, that card is taken with probability ``FOLLOW`` and
otherwise the network's policy is drawn from, so the action's true probability is known and no legal
action loses its chance. Everything else, the play of the hand above all, is the policy's.
"""

from __future__ import annotations

from collections.abc import Callable, Iterator
from dataclasses import dataclass, replace
from typing import NamedTuple

import numpy as np

from dominion import ACTIONS, layout
from dominion._core import FIRST_CARD, KINDS, Game, card_number
from dominion.batch import VecEnv
from dominion.policies import PLAY_ALL
from dominion.selfplay import effects_more
from dominion.selfplay.kingdoms import BASE, Kingdom, _ten
from dominion.solitaire import SETS, decline, own_turn_of

KINDS_ALL = ACTIONS - FIRST_CARD
GOAL = 24
"""What ``worth`` must come to: four Provinces owned, or by all points ``GOAL`` of them."""
ALL_POINTS = False
"""Whether every point counts, or Provinces alone. With 24 of all points the networks bought Duchies from the
start and were done in 12 turns, too few for a better deck to pay."""
CAP = 40
MISSING = 3.0
FOLLOW = 0.7
FIRST_GAME: Kingdom = tuple(sorted(SETS["First Game"]))

_ACTIONS = np.array([card_number(c) for c in (*(c for c in BASE if c != "Gardens"), *effects_more.PLAYED)])
_PROVINCE, _CURSE, _CHAPEL = card_number("Province"), card_number("Curse"), card_number("Chapel")
_MINE = [layout.ZONES.index(f"{z}0") for z in ("hand", "deck", "discard", "in_play", "tavern", "aside")]
_SUPPLY, _TRASH = layout.ZONES.index("supply"), layout.ZONES.index("trash")
_BUY, _TREASURE = layout.PHASES.index("buy"), layout.PHASES.index("treasure")
_MONEY = [FIRST_CARD + card_number(c) for c in ("Gold", "Silver")]
_COINS = {card_number(c): v for c, v in (("Copper", 1), ("Silver", 2), ("Gold", 3))}

_FIXED = np.zeros(KINDS_ALL, np.int64)
for _n, _p in (("Estate", 1), ("Duchy", 3), ("Province", 6), ("Curse", -1), ("Harem", 2), ("Mill", 1), ("Nobles", 2)):
    _FIXED[card_number(_n)] = _p
_GARDENS, _DUKE, _DUCHY = (card_number(c) for c in ("Gardens", "Duke", "Duchy"))
_VILLAGES = [card_number(c) for c in ("Village", "Festival", "Mining Village", "Shanty Town", "Nobles")]
_TERMINAL = [int(c) for c in _ACTIONS if not effects_more.gives_action(int(c))]


def points(card: np.ndarray, owned: np.ndarray) -> np.ndarray:
    """What the cards ``owned`` are worth at the end of a game; ``card`` numbers by slot, -1 for none."""

    def of(c: int) -> np.ndarray:
        return (owned * (card == c)).sum(-1)

    fixed = (owned * np.where(card >= 0, _FIXED[card], 0)).sum(-1)
    return fixed + of(_GARDENS) * (owned.sum(-1) // 10) + of(_DUKE) * of(_DUCHY)


def worth(card: np.ndarray, owned: np.ndarray) -> np.ndarray:
    """The points that count towards ``GOAL``."""
    return points(card, owned) if ALL_POINTS else 6 * (owned * (card == _PROVINCE)).sum(-1)


SHARE, PER_TURN, PER_GAME, SMALL = 0.4, 0.4, 0.4, 0.8
"""The most each part of the bonus is worth, in turns."""
BONUS_MAX = SHARE + PER_TURN + PER_GAME + SMALL


class Bonus(NamedTuple):
    share: np.ndarray | float  # Actions among the cards owned at the end, full at one half
    per_turn: np.ndarray | float  # Actions played a turn, full at 3
    per_game: np.ndarray | float  # Actions played in the game, full at 30
    small: np.ndarray | float  # fewer cards owned at the end is always more, down to 0 at 40 cards

    def total(self):
        return self.share + self.per_turn + self.per_game + self.small


COMBOS = ("with_2_actions", "with_3_actions", "with_5_actions", "village_and_terminal", "two_terminals")


def bonus(actions_owned, owned, played, turns) -> Bonus:
    """In turns. ``owned`` counts every card the learner owns at the end, wherever it lies."""
    return Bonus(
        SHARE * np.minimum(actions_owned / np.maximum(owned, 1) / 0.5, 1),
        PER_TURN * np.minimum(played / np.maximum(turns, 1) / 3, 1),
        PER_GAME * np.minimum(played / 30, 1),
        SMALL * np.maximum(1 - owned / 40, 0),
    )


@dataclass(frozen=True)
class Plan:
    """Kingdom cards to buy, each up to a number of copies, and cards to trash with a Chapel. Beside them it
    plays the Treasures and buys Provinces, and Gold or Silver when it wants no card on offer: without
    that no game of an untrained policy reaches a Province, and nothing tells good play from bad."""

    copies: dict[int, int]  # by card number
    trash: tuple[int, ...] = ()

    @staticmethod
    def draw(rng: np.random.Generator, kingdom: Kingdom) -> Plan:
        """Two to five of the ten cards, one to three copies of each; in two plans of three Estates are
        trashed, in one of three Coppers too. All drawn evenly."""
        cards = rng.choice(kingdom, rng.integers(2, 6), replace=False)
        trash = ("Curse", "Estate", "Copper")[: (0, 2, 3)[rng.integers(3)]]
        return Plan({card_number(str(c)): int(rng.integers(1, 4)) for c in cards}, tuple(map(card_number, trash)))

    def wants(self, obs: np.ndarray, mask: np.ndarray, rng: np.random.Generator) -> int:
        """The action the plan names at one row, or -1. When buying: a Province if one is on offer,
        else a card of the plan still short of its copies, drawn among those on offer, else a Treasure."""
        asker, card = int(layout.get(obs, "asker")), layout.get(obs, "card")
        if layout.get(obs, "asker_kind") == 1:
            return next((FIRST_CARD + c for c in self.trash if asker == _CHAPEL and mask[FIRST_CARD + c]), -1)
        if asker == _TREASURE and mask[PLAY_ALL]:
            return PLAY_ALL
        if asker != _BUY:
            return -1
        if mask[FIRST_CARD + _PROVINCE]:
            return FIRST_CARD + _PROVINCE
        own = layout.get(obs, "known")[_MINE].sum(0)
        short = [c for c, n in self.copies.items() if mask[FIRST_CARD + c] and own[card == c].sum() < n]
        return FIRST_CARD + int(rng.choice(short)) if short else next((a for a in _MONEY if mask[a]), -1)


@dataclass(frozen=True)
class Start:
    """A game taken up at the learner's own turn ``turn`` with the cards of ``deck``; ``trash`` is in the trash."""

    turn: int
    deck: tuple[tuple[str, int], ...]
    trash: tuple[tuple[str, int], ...] = ()

    @property
    def worth(self) -> int:
        card, owned = zip(*((card_number(c), n) for c, n in self.deck))
        return int(worth(np.array(card), np.array(owned)))


@dataclass(frozen=True)
class Spec:
    """One game to play. ``tag`` is the caller's."""

    kingdom: Kingdom
    seed: int
    plan: Plan | None = None
    tag: int = 0
    start: Start | None = None


@dataclass(frozen=True)
class Ended:
    spec: Spec
    reached: bool
    turns: int  # CAP when not reached
    worth: int
    result: float
    bonus: Bonus  # as the cards say; ``result`` holds it only when reached
    owned: dict[int, int]  # card number -> copies at the end
    gained: dict[int, int]  # by the learner; Curses are left out, the idle seat takes them from a Witch
    played: dict[int, int]  # Actions
    trashed: int
    combos: tuple[int, ...] = (0,) * 5
    """Turns with 2, 3 and 5 Actions or more, with a village and a terminal Action, with two terminals."""

    @property
    def deck(self) -> int:
        return sum(self.owned.values())

    @property
    def actions_played(self) -> int:
        return sum(self.played.values())


def _owned(obs: np.ndarray) -> np.ndarray:
    """``(n, KINDS)`` every card of the learner, from either seat's row."""
    own = layout.get(obs, "known")[:, _MINE].sum(1, dtype=np.int64)
    return own + layout.get(obs, "unknown") * (layout.get(obs, "viewer") == 1)[:, None]


def _piles(obs: np.ndarray) -> np.ndarray:
    """``(n, 2, KINDS)`` the Supply and the trash."""
    return layout.get(obs, "known")[:, [_SUPPLY, _TRASH]].astype(np.int64)


class Games:
    """``rows`` games side by side, taken from ``specs``; a row whose turn comes after the last spec
    idles. Between steps ``rows`` are those where the learner decides, ``obs`` and ``mask`` copies."""

    def __init__(self, specs: Iterator[Spec], rows: int):
        self.specs, self.n = specs, rows
        self.env = VecEnv(rows, 0, kingdom=FIRST_GAME)
        self.batch = self.env.reset()
        self.spec: list[Spec | None] = [None] * rows
        self.supply0 = np.zeros((rows, KINDS), np.int64)
        self.plays = np.zeros((rows, KINDS), np.int64)
        self.now = np.zeros((rows, KINDS), np.int64)
        self.combos = np.zeros((rows, 5), np.int64)
        self._deal(np.arange(rows))
        self._look()

    def _deal(self, rows: np.ndarray) -> None:
        if not len(rows):
            return
        games, seeds = [], []
        for i in rows:
            self.spec[i] = next(self.specs, None)
            spec = self.spec[i] or Spec(FIRST_GAME, 0)
            if (s := spec.start) is None:
                games.append(Game(list(spec.kingdom), spec.seed))
            else:
                idle = [("Copper", 7), ("Estate", 3)]
                decks = (list(s.deck), idle)
                games.append(Game.later(list(spec.kingdom), spec.seed, 2 * s.turn - 1, decks, list(s.trash)))
            seeds.append(spec.seed + 1)
        self.env.place(rows, games, np.array(seeds, np.uint64), self.batch)
        self.supply0[rows] = _piles(self.batch.obs[rows])[:, 0]
        self.plays[rows] = self.now[rows] = 0
        self.combos[rows] = 0

    def _look(self) -> None:
        self.live = np.array([s is not None for s in self.spec])
        self.rows = np.flatnonzero(self.live & (self.batch.seat == 0))

    @property
    def obs(self) -> np.ndarray:
        return self.batch.obs[self.rows]

    @property
    def mask(self) -> np.ndarray:
        return self.batch.mask[self.rows]

    def step(self, actions: np.ndarray) -> list[tuple[int, Ended]]:
        """Answers ``rows`` with ``actions`` and the idle seat's itself; the rows whose games ended."""
        batch, get = self.batch, layout.get
        answers, _ = decline(batch.mask)
        answers[self.rows] = actions
        number = get(batch.obs, "turn_number").astype(np.int64)
        turn = own_turn_of(number, 0)
        cards0, owned0, piles0 = get(batch.obs, "card").copy(), _owned(batch.obs), _piles(batch.obs)
        self.env.step(answers, out=batch)

        done = batch.done
        cards, owned, piles = get(batch.obs, "card").copy(), _owned(batch.obs), _piles(batch.obs)
        if done.any():  # the last position is not shown: what left the Supply and was not trashed is the learner's
            cards[done] = cards0[done]
            piles[done, 0], piles[done, 1] = batch.ended_supply[done], batch.ended_trash[done]
            came = piles0[done].sum(1) - piles[done].sum(1)
            owned[done] = owned0[done] + np.where(cards[done] == _CURSE, 0, came)
        number1, player1 = get(batch.obs, "turn_number").astype(np.int64), get(batch.obs, "turn_player")
        passed = ~done & (number1 != number)
        self.combos[passed] += self._combos(passed)
        self.plays[passed] += self.now[passed]
        self.now[passed] = 0
        mine = ~done & (player1 == 0)
        self.now[mine] = np.maximum(self.now[mine], get(batch.obs, "turn_played")[mine])

        value = worth(cards, owned)
        late = ~done & mine & (own_turn_of(number1, 0) > CAP)
        over = np.flatnonzero(self.live & (done | late | (value >= GOAL)))
        ended = [(int(i), self._end(i, cards[i], owned[i], piles[i], int(value[i]), int(turn[i]))) for i in over]
        self._deal(np.union1d(over, np.flatnonzero(done)))
        self._look()
        return ended

    def _combos(self, rows: np.ndarray) -> np.ndarray:
        """``Ended.combos`` of the turn just played in each of ``rows``, a mask or numbers."""
        card, now = layout.get(self.batch.obs[rows], "card"), self.now[rows]
        many, terminal = (now * np.isin(card, _ACTIONS)).sum(1), (now * np.isin(card, _TERMINAL)).sum(1)
        village = (now * np.isin(card, _VILLAGES)).sum(1)
        return np.stack([many >= 2, many >= 3, many >= 5, (village > 0) & (terminal > 0), terminal >= 2], 1).astype(np.int64)

    def _end(self, i, card, owned, piles, value: int, turn: int) -> Ended:
        reached = value >= GOAL
        turns = turn if reached else CAP
        action = np.isin(card, _ACTIONS)
        plays = (self.plays[i] + self.now[i]) * action
        extra = bonus(owned[action].sum(), owned.sum(), plays.sum(), turn)
        now, kinds = self.now[i] * action, (_VILLAGES, _TERMINAL)
        village, terminal = (int((now * np.isin(card, k)).sum()) for k in kinds)
        many = int(now.sum())
        last = np.array([many >= 2, many >= 3, many >= 5, village > 0 < terminal, terminal >= 2])
        gained = np.where(card == _CURSE, 0, self.supply0[i] - piles[0])

        def named(counts: np.ndarray) -> dict[int, int]:
            return {int(c): int(m) for c, m in zip(card, counts) if c >= 0 and m}

        hand = 5 * sum(v * owned[card == c].sum() for c, v in _COINS.items()) / max(owned.sum(), 5)
        far = 0.0 if reached else (GOAL - value) / 6 - min(hand / 8, 1)
        result = (float(extra.total()) if reached else 0.0) - turns - MISSING * float(far)
        extra = Bonus(*map(float, extra))
        combos = tuple(int(x) for x in self.combos[i] + last)
        return Ended(
            self.spec[i], reached, turns, value, result, extra, named(owned), named(gained), named(plays), int(piles[1].sum()), combos
        )


HELD_OUT_SEED = 20261225


def held_out(kingdoms: int = 200) -> tuple[Kingdom, ...]:
    """The random kingdoms of the evaluation; no training game has one of them."""
    rng, found = np.random.default_rng(HELD_OUT_SEED), {}
    while len(found) < kingdoms:
        if (k := _ten(rng, BASE)) != FIRST_GAME:
            found[k] = None
    return tuple(found)


def training(rng: np.random.Generator, exploring: float, only: Kingdom | None = None) -> Iterator[Spec]:
    """Games without end, a share ``exploring`` of them with a plan; ``only`` fixes the kingdom."""
    kept = {*held_out(), FIRST_GAME}
    while True:
        kingdom = only or _ten(rng, BASE)
        if only is None and kingdom in kept:
            continue
        plan = Plan.draw(rng, kingdom) if rng.random() < exploring else None
        yield Spec(kingdom, int(rng.integers(1 << 62)), plan)


Policy = Callable[[np.ndarray, np.ndarray], np.ndarray]


def evaluate(policy: Policy, specs: list[Spec], rows: int = 256, wait: Callable[[], None] = lambda: None) -> list[Ended]:
    """Every game of ``specs`` to its end, in their order. ``policy(obs, mask) -> actions``."""
    tagged = [replace(s, tag=i) for i, s in enumerate(specs)]
    games, out = Games(iter(tagged), min(rows, len(tagged))), {}
    while len(out) < len(tagged):
        wait()
        actions = policy(games.obs, games.mask) if len(games.rows) else np.zeros(0, np.int64)
        out.update({e.spec.tag: e for _, e in games.step(actions)})
    return [out[i] for i in range(len(tagged))]


def summary(ended: list[Ended]) -> dict:
    """Means over games; ``turns`` counts a bad end as ``CAP``."""

    def mean(f: Callable[[Ended], float]) -> float:
        return float(np.mean([f(e) for e in ended]))

    return {
        "games": len(ended),
        "turns": mean(lambda e: e.turns),
        "turns_sd": float(np.std([e.turns for e in ended])),
        "reached": mean(lambda e: e.reached),
        "result": mean(lambda e: e.result),
        "bonus": mean(lambda e: e.bonus.total()),
        **{f"bonus_{name}": mean(lambda e, i=i: e.bonus[i]) for i, name in enumerate(Bonus._fields)},
        "actions_per_turn": mean(lambda e: e.actions_played / e.turns),
        "actions_per_game": mean(lambda e: e.actions_played),
        "deck": mean(lambda e: e.deck),
        "trashed": mean(lambda e: e.trashed),
        **{f"turns_{n}": mean(lambda e, i=i: e.combos[i] / e.turns) for i, n in enumerate(COMBOS)},
    }
