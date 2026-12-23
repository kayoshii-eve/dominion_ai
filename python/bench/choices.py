"""Decisions whose right answer can be counted (docs/research/exact-choices.md): whether to draw when the
draw shuffles, and what to buy when the other player may end the game in its next turn.

    uv run python bench/choices.py shuffles --games 2048
    uv run python bench/choices.py swaps --games 2048
    uv run python bench/choices.py endings --games 512
    uv run python bench/choices.py often --player uniform|money|smithy|village
    uv run python bench/choices.py check --positions 20

A counted position comes from a game of rule bots, two turns before the turn cap: the player finishes
this turn, the other player takes one, the player takes the last, and the points decide. So the chance
to win after each act is a finite sum over hands. Level points are half a win in a game the cap cuts,
and in a game the rules end they are a win for the player who has had fewer turns (``win``). Both
players do the best they can, and the cards the player cannot see are dealt evenly. ``check`` plays
counted positions out by the engine.

``shuffles`` asks for the Smithy or the end of the Action phase, with fewer than 3 cards in the deck: the
draw shuffles the discard pile without the cards in hand. The decks hold Treasures, Victory cards,
Villages and Smithies, and the other player's draws nothing. ``swaps`` counts the same positions again
with other shares of Villages and Smithies in the discard pile, so with the same average coins.
``endings`` asks for the one purchase of the turn, between decks that draw nothing.

The kingdoms make the sums whole: a card of theirs that is not in ``COST`` helps less, in the one turn
left to use it, than a card that costs no more (Chapel, Mine, Militia, Moneylender, Bandit; in
``SHUFFLES`` the Bureaucrat too). Such a purchase is never the best, and it is not in the answers.
"""

from __future__ import annotations

import argparse
import dataclasses
import itertools
import time
from collections import Counter
from collections.abc import Callable, Iterator
from dataclasses import dataclass
from functools import cache
from math import comb, inf, sqrt
from typing import NamedTuple

import numpy as np

import dominion
from dominion import FIRST_CARD, STOP, card_name, card_number, layout
from dominion.bots import GREENING, BigMoneyGreening, BigSmithy, OwnAtMost, PileAtMost, Rule, RuleBot, pick
from dominion.policies import PLAY_ALL, Uniform
from dominion.selfplay import effects, kingdoms
from dominion.selfplay.opponents import VillageSmithy

SHUFFLES = ("Bureaucrat", "Chapel", "Council Room", "Gardens", "Mine", "Moat", "Smithy", "Village", "Witch", "Workshop")
ENDINGS = (
    "Bandit", "Bureaucrat", "Chapel", "Festival", "Gardens", "Militia", "Mine", "Moneylender", "Throne Room", "Workshop",
)  # fmt: skip
COST = {
    "Province": 8, "Duchy": 5, "Estate": 2, "Gardens": 4, "Gold": 6, "Silver": 3, "Copper": 0, "Village": 3, "Smithy": 4,
    "Moat": 2, "Witch": 5, "Council Room": 5, "Workshop": 3, "Festival": 5, "Throne Room": 4,
    "Bureaucrat": 4,
}  # fmt: skip
POINTS = {"Province": 6, "Duchy": 3, "Estate": 1, "Curse": -1}
COINS = {"Copper": 1, "Silver": 2, "Gold": 3}
VICTORY = ("Province", "Duchy", "Gardens", "Estate")
SCORING = (*VICTORY, "Copper")
"""The cards a last purchase may be: a Copper can bring the Gardens to their next ten cards."""
MOST_TAKEN = 8
"""More cards than a turn of these decks takes; a pile with more cannot be emptied in it."""

Cards = Counter  # of card names


@dataclass(frozen=True)
class Position:
    """What the deciding player knows, by card name. ``theirs`` is every card of the other player that
    may be in its next hand and ``their_known`` the cards known to be in it."""

    hand: Cards
    deck: Cards
    discard: Cards
    play: Cards
    theirs: Cards
    their_known: Cards
    their_owned: Cards
    piles: dict[str, int]
    coins: int
    turn: int

    @property
    def owned(self) -> Cards:
        return self.hand + self.deck + self.discard + self.play

    @property
    def ahead(self) -> int:
        """The turns the player has had more than the other once this one ends: seat 0 takes the odd
        turns, and these decks take no extra one."""
        return self.turn % 2


def read(row: np.ndarray) -> Position:
    """One engine row as a ``Position``."""
    me = int(layout.get(row, "viewer"))
    names = [card_name(int(c)) for c in layout.get(row, "card") if c >= 0]
    known, unknown = layout.get(row, "known"), layout.get(row, "unknown")

    def at(*zones: str) -> Cards:
        return +Counter({n: int(sum(known[layout.ZONES.index(z)][i] for z in zones)) for i, n in enumerate(names)})

    other = 1 - me
    hidden = +Counter({n: int(unknown[i]) for i, n in enumerate(names)})
    in_hand, rest = at(f"hand{other}"), at(f"deck{other}")
    return Position(
        at(f"hand{me}"), at(f"deck{me}"), at(f"discard{me}"), at(f"in_play{me}"), in_hand + hidden, in_hand,
        in_hand + hidden + rest + at(f"discard{other}", f"in_play{other}"), dict(at("supply")),
        int(layout.get(row, "turn_coins")), int(layout.get(row, "turn_number")),
    )  # fmt: skip


def points(cards: Cards) -> int:
    return sum(POINTS.get(c, 0) * n for c, n in cards.items()) + cards["Gardens"] * (cards.total() // 10)


def hands(pool: tuple[int, ...], n: int) -> Iterator[tuple[tuple[int, ...], float]]:
    """Every way to draw ``n`` cards from ``pool``, counts by kind, with its chance."""
    ways = comb(sum(pool), n)

    def go(i: int, left: int, taken: tuple[int, ...], w: int) -> Iterator[tuple[tuple[int, ...], float]]:
        if i == len(pool) - 1:
            if left <= pool[i]:
                yield (*taken, left), w * comb(pool[i], left) / ways
            return
        for k in range(min(pool[i], left) + 1):
            yield from go(i + 1, left - k, (*taken, k), w * comb(pool[i], k))

    yield from go(0, n, (), 1)


def next_hands(deck: tuple[int, ...], discard: tuple[int, ...], n: int = 5) -> Iterator[tuple[tuple[int, ...], float]]:
    """The hand of ``n`` drawn from ``deck``, and from ``discard`` once shuffled when the deck runs out."""
    if sum(deck) >= n:
        yield from hands(deck, n)
        return
    for h, p in hands(discard, min(n - sum(deck), sum(discard))):
        yield tuple(a + b for a, b in zip(deck, h)), p


def win(lead, ahead: int = 0):
    """The chance a finished game is, for a lead in points or an array of them. At level points the player
    who has had fewer turns wins: ``ahead`` is how many more the player has had than the other. It is 0
    for a game cut at the turn cap, where the turns have no say."""
    return (lead > 0) + (lead == 0) * (0.5 - 0.5 * ahead)


class Take(NamedTuple):
    """What a turn can take: purchases, gains of cards that cost up to 4 (Workshop) and Silvers (Bureaucrat)."""

    coins: int
    buys: int
    gains: int = 0
    silvers: int = 0


def bundles(take: Take, piles: dict[str, int], wanted: tuple[str, ...]) -> Iterator[Cards]:
    """Every set of ``wanted`` cards the turn can take."""
    seen = {}

    def go(slot: int, coins: int, got: Cards) -> None:
        if slot == take.gains + take.buys:
            seen[frozenset(got.items())] = got
            return
        go(slot + 1, coins, got)
        gain = slot < take.gains
        for c in wanted:
            if piles.get(c, 0) > got[c] and COST[c] <= (4 if gain else coins):
                go(slot + 1, coins - (0 if gain else COST[c]), got + Counter([c]))

    go(0, take.coins, Counter({"Silver": take.silvers} if take.silvers else {}))
    yield from seen.values()


def ended(piles: dict[str, int], empty: int) -> bool:
    """``empty`` is the piles of the game already gone and so not in ``piles``."""
    return piles.get("Province", 0) == 0 or empty + sum(n == 0 for n in piles.values()) >= 3


def after(piles: dict[str, int], got: Cards) -> dict[str, int]:
    return {c: n - got[c] for c, n in piles.items()}


# The draw that shuffles


KINDS = ("dead", "Copper", "Silver", "Gold", "Village", "Smithy", "extra")
_ONE = tuple(tuple(int(i == j) for j in range(len(KINDS))) for i in range(len(KINDS)))
NO_CARDS = (0,) * len(KINDS)
MOST_COINS = 64
"""More coins than the decks hold."""
EXTRA = {"Moat": (2, 0, 0, 0), "Witch": (2, 0, 0, 1), "Council Room": (4, 1, 0, 0), "Workshop": (0, 0, 1, 0)}
"""A card bought now that the bots' decks do not hold: cards, Buys, gains and Curses it gives."""


def kinds(cards: Cards, extra: str | None = None) -> tuple[int, ...]:
    out = [0] * len(KINDS)
    for c, n in cards.items():
        out[KINDS.index(c) if c in KINDS else KINDS.index("extra") if c == extra else 0] += n
    return tuple(out)


def _add(a: tuple[int, ...], b: tuple[int, ...]) -> tuple[int, ...]:
    return tuple(x + y for x, y in zip(a, b))


class LastTurn:
    """The outcome of playing a player's last turn: what ``end(coins, buys, gains, curses)`` gives, a vector,
    averaged over the draws, and the best by entry where a Smithy and the ``extra`` card compete for an Action."""

    def __init__(self, end: Callable[[int, int, int, int], np.ndarray], extra: str | None = None):
        self.end, self.go = cache(end), cache(self.go)
        self.extra = EXTRA.get(extra or "", (0, 0, 0, 0))

    def go(
        self, deck: tuple[int, ...], discard: tuple[int, ...], draw: int, actions: int = 1, coins: int = 0,
        villages: int = 0, smithies: int = 0, extras: int = 0, buys: int = 1, gains: int = 0, curses: int = 0,
    ) -> np.ndarray:  # fmt: skip
        """``villages``, ``smithies`` and ``extras`` are in hand; ``draw`` cards are still to be drawn."""
        state = (buys, gains, curses)
        if draw and not any(deck):
            deck, discard = discard, NO_CARDS
        reach = draw + villages + deck[4] + 3 * (smithies + deck[5]) + self.extra[0] * (extras + deck[6])
        if discard is not NO_CARDS and sum(deck) >= reach:
            return self.go(deck, NO_CARDS, draw, actions, coins, villages, smithies, extras, *state)
        if draw and any(deck):
            total, out = sum(deck), 0.0
            for i, n in enumerate(deck):
                if n:
                    left = tuple(x - y for x, y in zip(deck, _ONE[i]))
                    out = out + n / total * self.go(
                        left, discard, draw - 1, actions, coins + (i if i < 4 else 0), villages + (i == 4),
                        smithies + (i == 5), extras + (i == 6), *state,
                    )  # fmt: skip
            return out
        if villages and actions:
            return self.go(deck, discard, 1, actions + 1, coins, villages - 1, smithies, extras, *state)
        ways = []
        if smithies and actions:
            ways.append(self.go(deck, discard, 3, actions - 1, coins, villages, smithies - 1, extras, *state))
        if extras and actions:
            cards, *gives = self.extra
            more = (x + y for x, y in zip(state, gives))
            ways.append(self.go(deck, discard, cards, actions - 1, coins, villages, smithies, extras - 1, *more))
        if len(ways) == 2:
            return np.maximum(*ways)
        return ways[0] if ways else self.end(coins, *state)


def their_gains(p: Position) -> dict[int, float]:
    """The points the other player adds in its turn, with their chances: it takes the most."""
    known = tuple(p.their_known[c] for c in ("Copper", "Silver", "Gold"))
    pool = [p.theirs[c] - k for c, k in zip(("Copper", "Silver", "Gold"), known)]
    dead = p.theirs.total() - p.their_known.total() - sum(pool)
    now, out = points(p.their_owned), Counter()

    @cache
    def best(coins: int) -> int:
        return max(points(p.their_owned + got) for got in bundles(Take(coins, 1), p.piles, SCORING)) - now

    for h, chance in hands((dead, *pool), 5 - p.their_known.total()):
        out[best(sum(v * (k + h[v]) for v, k in enumerate(known, 1)))] += chance
    return dict(out)


def purchases(coins: int) -> list[str | None]:
    """The purchases of the kingdom ``SHUFFLES`` that no other affordable one beats: no more of a kind of
    good than a card that costs as little or less."""
    rows = [
        ("Province", "Duchy", "Estate"), ("Gardens", "Estate"), ("Gold", "Silver", "Copper"), ("Village",),
        ("Council Room", "Smithy", "Moat"), ("Witch",), ("Workshop",),
    ]  # fmt: skip
    best = [next((c for c in row if COST[c] <= coins), None) for row in rows]
    return [None, *dict.fromkeys(c for c in best if c)]


class Wait:
    """The best chance to win once a turn of ``p`` has bought, over its purchase, the other player's
    turn and the player's last."""

    def __init__(self, p: Position, theirs: dict[int, float], only: tuple[str | None, ...] | None):
        self.p, self.only = p, only
        self.their_points = points(p.their_owned) + np.array([*theirs], float)
        self.chance = np.array([*theirs.values()])
        self.by_coins = LastTurn(lambda coins, *_: np.eye(1, MOST_COINS, coins)[0])

    def wins(self, owned: Cards, piles: dict[str, int], coins: int, buys: int, gains: int, curses: int) -> np.ndarray:
        """The chance to win by the points the other player ends with."""
        best = max(points(owned + got) for got in bundles(Take(coins, buys, gains), piles, SCORING))
        return win(best + curses - self.their_points)  # the rules end none of these games (``shuffle_positions``)

    def best(self, coins: int, deck: tuple[int, ...], discard: Cards) -> float:
        """``discard`` is all the player owns that is not in ``deck``, before the purchase."""
        return max(self.after(buy, deck, discard) for buy in self.only or purchases(coins))

    def after(self, buy: str | None, deck: tuple[int, ...], discard: Cards) -> float:
        got = Counter([buy] if buy else [])
        owned, piles, rest = self.p.owned + got, after(self.p.piles, got), kinds(discard + got, buy if buy in EXTRA else None)
        if buy in EXTRA:
            wins = LastTurn(lambda *made: self.wins(owned, piles, *made), buy).go(deck, rest, 5)
            return float(wins @ self.chance)
        coins = self.by_coins.go(deck, rest, 5)
        return float(sum(coins[c] * (self.wins(owned, piles, c, 1, 0, 0) @ self.chance) for c in np.flatnonzero(coins)))


def draw_or_not(
    p: Position, theirs: dict[int, float] | None = None, only: tuple[str | None, ...] | None = None
) -> tuple[float, float]:
    """The chances to win after playing the Smithy, whose draw shuffles, and after ending the phase.
    ``theirs`` and ``only`` fix what the other player gains and what this turn may buy."""
    wait = Wait(p, theirs or their_gains(p), only)
    held = coins_of(p.hand)
    stop = wait.best(held, kinds(p.deck), p.discard + p.hand + p.play)

    names = [*p.discard]
    need = min(3 - p.deck.total(), p.discard.total())
    ways: dict[tuple, float] = Counter()
    for h, chance in hands(tuple(p.discard[c] for c in names), need):
        drawn = +Counter(dict(zip(names, h)))
        ways[kinds(drawn), frozenset(drawn.items())] += chance
    total = 0.0
    seen: dict[tuple[int, ...], float] = {}
    for (kind, drawn_items), chance in ways.items():
        if kind not in seen:
            drawn = Counter(dict(drawn_items))
            coins = held + coins_of(p.deck + drawn)
            seen[kind] = wait.best(coins, kinds(p.discard - drawn), p.hand + p.play + p.deck + drawn)
        total += chance * seen[kind]
    return total, stop


# The end of the game


HAND = ("dead", "Copper", "Silver", "Gold", "Workshop", "Festival", "Throne Room", "Bureaucrat")


def _hand(cards: Cards) -> tuple[int, ...]:
    out = [0] * len(HAND)
    for c, n in cards.items():
        out[HAND.index(c) if c in HAND else 0] += n
    return tuple(out)


@cache
def takes(h: tuple[int, ...]) -> tuple[Take, ...]:
    """What a hand of ``HAND`` can take, by every way to play its Actions, without those another beats."""
    _, copper, silver, gold, *cards = h
    out = set()

    def go(actions: int, w: int, f: int, t: int, b: int, coins: int, buys: int, gains: int, others: int) -> None:
        out.add(Take(coins, buys, gains, others))
        if not actions:
            return
        for times, throne in ((1, 0), (2, 1)):
            if t < throne:
                continue
            a = actions - 1
            if w:
                go(a, w - 1, f, t - throne, b, coins, buys, gains + times, others)
            if f:
                go(a + 2 * times, w, f - 1, t - throne, b, coins + 2 * times, buys + times, gains, others)
            if b:
                go(a, w, f, t - throne, b - 1, coins, buys, gains, others + times)

    go(1, *cards, copper + 2 * silver + 3 * gold, 1, 0, 0)
    return tuple(sorted(x for x in out if not any(x != y and all(a <= b for a, b in zip(x, y)) for y in out)))


def chances(pairs: Iterator[tuple[tuple[int, ...], float]]) -> dict[tuple[Take, ...], float]:
    out: dict[tuple[Take, ...], float] = Counter()
    for h, p in pairs:
        out[takes(h)] += p
    return out


class Ending(NamedTuple):
    """By purchase, None for none: the chance to win, and the chance that the other player's turn could end the game."""

    win: dict[str | None, float]
    can_end: dict[str | None, float]


def purchase(p: Position) -> Ending:
    empty = len(ENDINGS) + len(kingdoms.BASICS) - len(p.piles)
    low = tuple(c for c, n in p.piles.items() if n <= MOST_TAKEN and c in COST and c not in SCORING)
    wanted = (*SCORING, *low)
    known = _hand(p.their_known)
    pool = tuple(a - b for a, b in zip(_hand(p.theirs), known))
    theirs = chances((_add(known, h), q) for h, q in hands(pool, 5 - sum(known)))
    their_points = points(p.their_owned)
    out, can_end = {}, {}
    for buy in (None, *(c for c in COST if p.piles.get(c) and COST[c] <= p.coins)):
        got = Counter([buy] if buy else [])
        left, mine = after(p.piles, got), p.owned + got
        now, can_end[buy] = points(mine), 0.0
        if ended(left, empty):
            out[buy] = win(now - their_points, p.ahead)
            continue
        last = chances(next_hands(_hand(p.deck), _hand(p.discard + p.hand + p.play + got)))

        @cache
        def reach(ways: tuple[Take, ...], piles: tuple[tuple[str, int], ...]) -> tuple[float, float]:
            """The most points of the player's own last turn when its purchases end the game by the rules,
            and when the cap does."""
            by_rules = by_cap = -inf
            for t in ways:
                for g in bundles(t, dict(piles), SCORING):
                    if ended(after(dict(piles), g), empty):
                        by_rules = max(by_rules, points(mine + g))
                    else:
                        by_cap = max(by_cap, points(mine + g))
            return by_rules, by_cap

        @cache
        def wait(theirs_: int, piles: tuple[tuple[str, int], ...]) -> float:
            """The player's own last turn."""
            out = 0.0
            for ways, q in last.items():
                by_rules, by_cap = reach(ways, piles)
                out += q * max(win(by_rules - theirs_, p.ahead), win(by_cap - theirs_))
            return out

        @cache
        def reply(ways: tuple[Take, ...]) -> tuple[float, bool]:
            """What the other player's best use of its hand leaves, and whether it could end the game."""
            over, waits = [], {}
            for g in itertools.chain.from_iterable(bundles(t, left, wanted) for t in ways):
                then, total = after(left, g), points(p.their_owned + g)
                if ended(then, empty):
                    over.append(win(now - total, p.ahead - 1))
                else:
                    key = tuple((c, min(n, MOST_TAKEN)) for c, n in then.items() if c in SCORING or not n)
                    waits[key] = max(waits.get(key, total), total)
            return min([*over, *(wait(total, key) for key, total in waits.items())]), bool(over)

        out[buy] = sum(q * reply(ways)[0] for ways, q in theirs.items())
        can_end[buy] = sum(q * reply(ways)[1] for ways, q in theirs.items())
    return Ending(out, can_end)


# Where the positions come from


class Terminals(RuleBot):
    """Greening Big Money with up to five Smithies and no Village."""

    PLAYS = ("Smithy",)
    RULES = (*GREENING[:3], Rule("Smithy", OwnAtMost("Smithy", 1)), GREENING[3], Rule("Smithy", OwnAtMost("Smithy", 4)), GREENING[4])


class Mixed(RuleBot):
    """The same with up to five Villages beside the Smithies."""

    PLAYS = ("Village", "Smithy")
    RULES = (
        *GREENING[:3], Rule("Smithy", OwnAtMost("Smithy", 0)), Rule("Village", OwnAtMost("Village", 0)),
        Rule("Smithy", OwnAtMost("Smithy", 1)), GREENING[3], Rule("Village", OwnAtMost("Village", 2)),
        Rule("Smithy", OwnAtMost("Smithy", 3)), Rule("Village", OwnAtMost("Village", 4)), GREENING[4],
    )  # fmt: skip


class Rush(RuleBot):
    """Workshops and Festivals that empty the cheap piles, then the Gardens and Estates."""

    PLAYS = ("Festival", "Workshop")
    RULES = (
        Rule("Province"), Rule("Festival", OwnAtMost("Festival", 1)), Rule("Workshop", OwnAtMost("Workshop", 4)),
        Rule("Gardens"), Rule("Estate", PileAtMost("Gardens", 3)), Rule("Workshop"), Rule("Silver"), Rule("Estate"),
    )  # fmt: skip
    GAINS = (Rule("Workshop", OwnAtMost("Workshop", 4)), Rule("Gardens"), Rule("Estate"), Rule("Workshop"), Rule("Silver"))

    def __call__(self, obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        actions = super().__call__(obs, mask)
        rows = np.flatnonzero((layout.get(obs, "asker_kind") == 1) & (layout.get(obs, "asker") == card_number("Workshop")))
        if len(rows):
            chosen = pick(self.GAINS, obs[rows], mask[rows])
            actions[rows] = np.where(chosen >= 0, chosen, actions[rows])
        return actions


def _asks(obs: np.ndarray, phase: str) -> np.ndarray:
    return (layout.get(obs, "asker_kind") == 0) & (layout.get(obs, "asker") == layout.PHASES.index(phase))


def _number(card: str | None) -> int:
    return STOP if card is None else FIRST_CARD + card_number(card)


@dataclass(frozen=True)
class Found:
    """A decision of a bots' game: the row and the legal entries the player saw, and how to play there again."""

    name: str  # which decks
    kingdom: tuple[str, ...]
    seed: int  # of the chance of the game, for ``dominion.Game``
    actions: tuple[int, ...]
    row: np.ndarray
    mask: np.ndarray

    def game(self) -> dominion.Game:
        """The game at the decision, cut after the player's next turn: the counted answers are for this cap."""
        g = dominion.Game(list(self.kingdom), self.seed, turn_limit=int(layout.get(self.row, "turn_number")) + 2)
        for a in self.actions:
            g.step(a)
        return g


Asks = Callable[[np.ndarray, np.ndarray], np.ndarray]


def play(name: str, kingdom: tuple[str, ...], bots: tuple[RuleBot, RuleBot], games: int, seed: int, asks: Asks) -> Iterator[Found]:
    """The decisions of ``games`` games between ``bots``, by seat, for which ``asks(obs, mask)`` holds."""
    env = dominion.VecEnv(games, seed, kingdom=kingdom)
    b, open_ = env.reset(), np.ones(games, bool)
    chance = [dominion.game_seeds(seed, i)[1] for i in range(games)]
    past: list[list[int]] = [[] for _ in range(games)]
    while open_.any():
        for i in np.flatnonzero(open_ & asks(b.obs, b.mask)):
            yield Found(name, kingdom, chance[i], tuple(past[i]), b.obs[i].copy(), b.mask[i].copy())
        a = np.where(b.seat == 0, bots[0](b.obs, b.mask), bots[1](b.obs, b.mask))
        for i in np.flatnonzero(open_):
            past[i].append(int(a[i]))
        b = env.step(a)
        open_ &= ~b.done


def shuffle_positions(games: int, seed: int) -> list[tuple[Found, Position]]:
    """The draws that shuffle, in decks with and without Villages. First those of a hand that pays for a
    Province already, where the draw adds nothing now; the rest in random order."""

    def asks(obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        size, me = layout.get(obs, "size"), layout.get(obs, "viewer").astype(int)
        deck, pile = (size[np.arange(len(obs)), layout.ZONES.index(f"{z}0") + me] for z in ("deck", "discard"))
        ok = _asks(obs, "action") & mask[:, _number("Smithy")] & ~mask[:, _number("Village")] & (deck < 3) & (pile >= 3)
        return ok & (layout.get(obs, "turn_actions") == 1) & (lowest_piles(obs) > 4)

    found = []
    for i, (name, mine) in enumerate((("terminals", Terminals), ("mixed", Mixed))):
        for seat in (0, 1):
            pair = (mine(seed), BigMoneyGreening(seed + 1))
            found += play(name, SHUFFLES, pair if seat == 0 else pair[::-1], games // 4, 4 * seed + 2 * i + seat, asks)
    np.random.default_rng(seed).shuffle(found)
    read_ = ((f, read(f.row)) for f in found)
    # With 4 cards in each Victory pile, and more than 4 in the three lowest piles, the rules end none of
    # these games before the cap: the two turns and this one take at most 3 Provinces and 4 cards.
    kept = [(f, p) for f, p in read_ if min(p.piles.get(c, 0) for c in VICTORY) >= 4]
    return sorted(kept, key=lambda x: coins_of(x[1].hand) < 8)


def ending_positions(games: int, seed: int) -> list[tuple[Found, Position]]:
    """First purchases with one Buy and at most 3 cards to take before the game ends, in random order."""

    def asks(obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        ok = _asks(obs, "buy") & (layout.get(obs, "turn_bought") == 0) & (layout.get(obs, "turn_buys") == 1)
        return ok & (to_the_end(obs) <= 3)

    found = []
    pairs = (("money", BigMoneyGreening, BigMoneyGreening), ("rush", Rush, Rush), ("money and rush", BigMoneyGreening, Rush))
    for i, (name, a, b) in enumerate(pairs):
        found += play(name, ENDINGS, (a(seed), b(seed + 1)), games // 3, 3 * seed + i, asks)
    np.random.default_rng(seed).shuffle(found)
    return [(f, read(f.row)) for f in found]


def _supply(obs: np.ndarray) -> np.ndarray:
    """The cards of each pile, by card slot; a slot of no card holds too many to matter."""
    return np.where(layout.get(obs, "card") >= 0, layout.get(obs, "known")[:, layout.ZONES.index("supply")], 999)


def lowest_piles(obs: np.ndarray) -> np.ndarray:
    """The cards of the three lowest piles: the fewest that leave three empty."""
    return np.sort(_supply(obs), 1)[:, :3].sum(1)


def to_the_end(obs: np.ndarray) -> np.ndarray:
    """The fewest cards that end the game: the Provinces, or ``lowest_piles``."""
    provinces = (_supply(obs) * (layout.get(obs, "card") == card_number("Province"))).sum(1)
    return np.minimum(provinces, lowest_piles(obs))


def coins_of(cards: Cards) -> int:
    return sum(COINS.get(c, 0) * n for c, n in cards.items())


def average(cards: Cards) -> float:
    return coins_of(cards) / max(cards.total(), 1)


@dataclass(frozen=True)
class Counted:
    """A position and the counted chance to win after each act that may be the best, by engine action.
    ``group`` is the same for the positions ``swaps`` made of one; they are changed rows, no games."""

    found: Found
    position: Position
    win: dict[int, float]
    group: int = -1

    def lost(self, action: int) -> float | None:
        """The chance to win that ``action`` gives away. None for a purchase that is not counted: no score
        holds it, since it may be better than buying nothing."""
        return max(self.win.values()) - self.win[action] if action in self.win else None

    @property
    def gap(self) -> float:
        first, second = sorted(self.win.values(), reverse=True)[:2]
        return first - second


def save(path: str, kept: list[Counted]) -> None:
    """The rows with their answers, for any player to be asked. ``action`` and ``win`` are padded with -1;
    ``Found(name, kingdom, chance, past up to -1, obs, mask).game()`` plays a position of ``group`` -1."""

    def padded(rows: list, kind: type) -> np.ndarray:
        out = np.full((len(rows), max(map(len, rows))), -1, kind)
        for to, row in zip(out, rows):
            to[: len(row)] = row
        return out

    np.savez_compressed(
        path, obs=np.stack([k.found.row for k in kept]), mask=np.stack([k.found.mask for k in kept]),
        action=padded([[*k.win] for k in kept], np.int64), win=padded([[*k.win.values()] for k in kept], np.float64),
        group=[k.group for k in kept], name=[k.found.name for k in kept], kingdom=[k.found.kingdom for k in kept],
        chance=np.array([k.found.seed for k in kept], np.uint64), past=padded([k.found.actions for k in kept], np.int64),
    )  # fmt: skip


def counted_draws(positions: list[tuple[Found, Position]], seconds: float) -> list[Counted]:
    begin, out = time.perf_counter(), []
    for f, p in positions:
        if time.perf_counter() - begin > seconds:
            break
        out.append(Counted(f, p, dict(zip((_number("Smithy"), STOP), draw_or_not(p)))))
    return out


def shares(kept: list[Counted], rules: dict[str, Callable[[Counted], int]]) -> None:
    for name, rule in rules.items():
        lost = np.array([x for k in kept if (x := k.lost(rule(k))) is not None])
        left = f", {len(kept) - len(lost)} answers not counted and left out" if len(lost) < len(kept) else ""
        print(f"  {name}: right in {(lost < 1e-9).mean():.3f}, chance to win given away {lost.mean():.3f}{left}")


def shuffles(args: argparse.Namespace) -> list[Counted]:
    positions, smithy = shuffle_positions(args.games, args.seed), _number("Smithy")
    begin = time.perf_counter()
    rich = [x for x in positions if coins_of(x[1].hand) >= 8]
    parts = {"with a Province in hand": counted_draws(rich, 0.8 * args.seconds)}
    parts["the rest"] = counted_draws(positions[len(rich) :], 0.2 * args.seconds)
    print(f"seed {args.seed}, {args.games} games: {len(positions)} positions, {len(rich)} with a Province in hand; "
          f"counted in {time.perf_counter() - begin:.0f} s")  # fmt: skip
    clear = []
    for name, part in parts.items():
        clear += (mine := [k for k in part if k.gap >= args.least])
        draw = sum(k.win[smithy] > k.win[STOP] for k in mine)
        print(f"{name}: {len(part)} counted, apart by {args.least} or more {len(mine)}: draw {draw}, do not {len(mine) - draw}")
    richer = "draw when the discard pile has more coins a card than hand and deck"
    for right, mine in (("draw", [k for k in clear if k.win[smithy] > k.win[STOP]]), ("do not", [k for k in clear if k.win[smithy] < k.win[STOP]])):
        if mine:
            print(f"{right} is right in {len(mine)}")
            shares(mine, {"draw when the hand pays for no Province": lambda k: STOP if coins_of(k.position.hand) >= 8 else smithy,
                          richer: lambda k: smithy if average(k.position.discard) > average(k.position.hand + k.position.deck) else STOP})  # fmt: skip
    return clear


def with_villages(p: Position, villages: int) -> Position:
    """The position with ``villages`` of the discard pile's Villages and Smithies being Villages."""
    many = p.discard["Village"] + p.discard["Smithy"]
    d = Counter({**p.discard, "Village": villages, "Smithy": many - villages})
    piles = {**p.piles, "Village": p.piles["Village"] + p.discard["Village"] - villages}
    piles["Smithy"] += p.discard["Smithy"] - many + villages
    return dataclasses.replace(p, discard=+d, piles=piles)


def row_with_villages(p: Position, row: np.ndarray, villages: int) -> np.ndarray:
    """The row of ``with_villages(p, villages)``, ``p`` being the position of ``row``."""
    row, new, me = row.copy(), with_villages(p, villages), int(layout.get(row, "viewer"))
    slot = {c: int(np.flatnonzero(layout.get(row, "card") == card_number(c))[0]) for c in ("Village", "Smithy")}
    known, top = layout.get(row, "known"), layout.get(row, "discard_top")
    for c, i in slot.items():
        known[layout.ZONES.index(f"discard{me}"), i] = new.discard[c]
        known[layout.ZONES.index("supply"), i] = new.piles[c]
    for c, other in (("Village", "Smithy"), ("Smithy", "Village")):
        if top[me] == card_number(c) and not new.discard[c]:
            top[me] = card_number(other)
            break
    return row


def swaps(args: argparse.Namespace) -> list[Counted]:
    """Positions where the same cards by number and coins, but other shares of Villages and Smithies in
    the discard pile, turn the right answer. A changed position has no game behind it, only a row."""
    tried, kept, spread, smithy = 0, [], [], _number("Smithy")
    positions = shuffle_positions(args.games, args.seed)
    begin = time.perf_counter()
    for f, p in positions:
        many = p.discard["Village"] + p.discard["Smithy"]
        if many < 3 or coins_of(p.hand) < 8:
            continue
        if time.perf_counter() - begin > args.seconds:
            break
        tried += 1
        draw, stop = draw_or_not(p)
        if abs(draw - stop) > 0.25 or max(draw, stop) < args.least or min(draw, stop) > 1 - args.least:
            continue
        wins = [draw_or_not(with_villages(p, v)) for v in range(many + 1)]
        gaps = np.array([a - b for a, b in wins])
        spread.append(np.ptp(gaps))
        if gaps.max() >= args.least and gaps.min() <= -args.least:
            print(f"  hand {dict(p.hand)}, deck {dict(p.deck)}, discard pile {dict(p.discard)}: the draw is worth "
                  + ", ".join(f"{g:+.3f} with {v} Villages" for v, g in enumerate(gaps)))  # fmt: skip
            for v, w in enumerate(wins):
                changed = dataclasses.replace(f, row=row_with_villages(p, f.row, v))
                kept.append(Counted(changed, with_villages(p, v), dict(zip((smithy, STOP), w)), tried))
    clear = [k for k in kept if k.gap >= args.least]
    print(f"seed {args.seed}, {args.games} games, counted for {time.perf_counter() - begin:.0f} s: {tried} positions with a Province in hand and 3 or "
          f"more Villages and Smithies in the discard pile, {len(spread)} of them open; the share moves the worth of the draw by "
          f"{np.median(spread):.3f} (median), {max(spread):.3f} (most); it turns the answer, {args.least} or more each way, in "
          f"{len({k.group for k in kept})}, with {len(clear)} clear answers, {sum(k.win[smithy] > k.win[STOP] for k in clear)} of them to draw")  # fmt: skip
    return kept


def endings(args: argparse.Namespace) -> list[Counted]:
    positions = ending_positions(args.games, args.seed)
    begin, kept = time.perf_counter(), []
    for f, p in positions:
        if time.perf_counter() - begin > args.seconds:
            break
        e = purchase(p)
        kept.append((Counted(f, p, {_number(c): v for c, v in e.win.items()}), e))
    print(f"seed {args.seed}, {args.games} games: {len(positions)} positions, {len(kept)} counted in {time.perf_counter() - begin:.0f} s")

    def most_points(k: Counted) -> int:
        cards = [c for c in (None, *COST) if _number(c) in k.win]
        return _number(max(cards, key=lambda c: points(k.position.owned + Counter([c] if c else []))))

    for name in ("money", "rush", "money and rush"):
        mine = [x for x in kept if x[0].found.name == name]
        moved = [x for x in mine if max(x[1].can_end.values()) - min(x[1].can_end.values()) >= args.least]
        clear = [k for k, _ in mine if k.lost(most_points(k)) >= args.least or k.gap >= args.least]
        best = Counter(max(e.win, key=e.win.__getitem__) or "nothing" for k, e in mine if k.gap >= args.least)
        print(f"{name}: {len(mine)} counted, {sum(len(k.position.piles) == 15 for k, _ in mine)} with two empty piles; a purchase moves "
              f"the chance that the other player can end the game by {args.least} or more in {len(moved)}; "
              f"clear answers {len(clear)}, one purchase alone the best in {best.total()}: {dict(best.most_common())}")  # fmt: skip
        if clear:
            wrong = sum(k.lost(most_points(k)) >= args.least for k in clear)
            print(f"  the most points at once is wrong by {args.least} or more in {wrong}")
            shares(clear, {"the most points at once": most_points, "nothing": lambda k: STOP})
    return [k for k, _ in kept if k.lost(most_points(k)) >= args.least or k.gap >= args.least]


# The same answers, played out by the engine: the result of every line is the engine's, and none of the
# sums above is used. In a draw the other player buys for the most ``points``.


def _legal(g: dominion.Game) -> list[int]:
    mask = g.legal_mask()
    return [PLAY_ALL] if mask[PLAY_ALL] else [int(a) for a in np.flatnonzero(mask)]


def _turn(g: dominion.Game) -> int:
    return int(layout.get(g.observe(g.decision[0])[0], "turn_number"))


def _after(g: dominion.Game, action: int, seed: int = 0) -> dominion.Game:
    g = g.clone(seed)
    g.step(action)
    return g


def _chance(g: dominion.Game, me: int) -> float:
    return (g.result[1][me] + 1) / 2


def _cards(row: np.ndarray, zone: str) -> tuple[int, ...]:
    return tuple(int(x) for x in layout.get(row, "known")[layout.ZONES.index(zone)])


def _most(g: dominion.Game, me: int, memo: dict[bytes, float]) -> float:
    """The most the player can still get by its own choices, with nothing hidden left to be drawn."""
    if g.over:
        return _chance(g, me)
    if g.decision[0] != me:  # an attack asks the other player, and no choice of it moves a point
        return _most(_after(g, _legal(g)[0]), me, memo)
    key = g.observe(me)[0].tobytes()
    if key not in memo:
        best = 0.0
        for a in _legal(g):
            if (best := max(best, _most(_after(g, a), me, memo))) == 1:
                break
        memo[key] = best
    return memo[key]


def _their_lines(g: dominion.Game, me: int) -> tuple[dict, list[float]]:
    """Every way the other player's turn can go: a path for each supply and set of cards it can leave, and
    the chances the lines that end the game give."""
    first, seen, leaves, over = _turn(g), set(), {}, []

    def go(g: dominion.Game, path: tuple[int, ...]) -> None:
        if g.over:
            over.append(_chance(g, me))
            return
        if _turn(g) != first:
            row = g.observe(me)[0]
            zones = [i for i, z in enumerate(layout.ZONES) if z.endswith(str(1 - me))]
            theirs = layout.get(row, "known")[zones].sum(0) + layout.get(row, "unknown")
            leaves.setdefault((_cards(row, "supply"), theirs.tobytes()), path)
            return
        row = g.observe(g.decision[0])[0]
        if row.tobytes() not in seen:
            seen.add(row.tobytes())
            for a in _legal(g):
                go(_after(g, a), (*path, a))

    go(g, ())
    return leaves, over


def engine_purchase(start: dominion.Game, act: int, deals: int, rng: np.random.Generator) -> tuple[float, float]:
    """The chance to win after ``act``, a purchase of ``endings``, and its standard error. The player's next
    hand is met over ``deals`` deals; the other player takes the line that is worst for the player over
    those hands, knowing its own; the player then does its best."""
    me = start.decision[0]
    first, turns, replies, mine = _turn(start), Counter(), {}, Counter()
    for seed in rng.integers(1, 1 << 62, deals):
        g = start.determinize(me, int(seed))
        g.step(act)
        while not g.over and _turn(g) == first:
            g.step(STOP)
        if g.over:  # by the purchase itself, whatever was dealt
            return _chance(g, me), 0.0
        theirs = _cards(g.observe(g.decision[0])[0], f"hand{1 - me}")
        turns[theirs] += 1
        replies.setdefault(theirs, g)
        mine[_cards(g.observe(me)[0], f"hand{me}")] += 1
    hands = list(mine)
    share = np.array([mine[h] for h in hands]) / deals
    value, square, under = 0.0, 0.0, np.zeros(len(hands))
    lasts, memo = {}, {}
    for theirs, many in turns.items():
        g = replies[theirs]
        dealt = {_cards(g.observe(me)[0], f"hand{me}"): g}

        def deal(hand: tuple[int, ...]) -> dominion.Game:
            for _ in range(1_000_000):
                if hand in dealt:
                    return dealt[hand]
                d = g.determinize(g.decision[0], int(rng.integers(1, 1 << 62)))
                dealt.setdefault(_cards(d.observe(me)[0], f"hand{me}"), d)
            raise RuntimeError("a hand of the player was not dealt again")

        leaves, over = _their_lines(g, me)
        worst, by_hand = min(over, default=2.0), None
        for key, path in leaves.items():
            for h in hands:
                if (h, key) not in lasts:
                    d = deal(h).clone(0)
                    for a in path:
                        d.step(a)
                    lasts[h, key] = _most(d, me, memo)
            res = np.array([lasts[h, key] for h in hands])
            if share @ res < worst - 1e-12:
                worst, by_hand = share @ res, res
        value += many / deals * worst
        square += many / deals * worst**2
        if by_hand is not None:
            under += many / deals * by_hand
    spread = share @ under**2 - (share @ under) ** 2
    return float(value), sqrt((max(square - value**2, 0) + max(spread, 0)) / deals)


def _last_turn(g: dominion.Game, me: int, rng: np.random.Generator, firsts: dict, trial: bool = False) -> float:
    """The player's last turn: Villages first, the choice between two other Actions by trials over new
    deals, then the best of its purchases."""
    village = _number("Village")
    while not g.over:
        actor, _, kind, asker, _ = g.decision
        legal = _legal(g)
        if actor != me:
            g.step(legal[0])
        elif kind == 0 and layout.PHASES[asker] == "action":
            acts = [a for a in legal if a != STOP]
            if village in acts:
                g.step(village)
            elif len(acts) < 2 or trial:
                g.step(_number("Smithy") if _number("Smithy") in acts else (acts or [STOP])[0])
            else:
                row = g.observe(me)[0]
                key = tuple(_cards(row, f"{z}{me}") for z in ("hand", "deck", "discard", "in_play"))
                if key not in firsts:
                    seeds = [int(x) for x in rng.integers(1, 1 << 62, 32)]
                    firsts[key] = max(acts, key=lambda a: sum(_last_turn(_after(g.determinize(me, s), a), me, rng, firsts, True) for s in seeds))
                g.step(firsts[key])
        elif legal == [PLAY_ALL]:
            g.step(PLAY_ALL)
        else:
            return _most(g, me, {})
    return _chance(g, me)


def engine_draw(start: dominion.Game, act: int, deals: int, rng: np.random.Generator) -> tuple[float, float]:
    """The chance to win after ``act``, the Smithy or the end of the Action phase, and its standard error.
    Of the counted purchases the player takes the one that did best, over ``deals`` other deals, where it
    saw what it sees; the other player takes the most points; the player then plays its last turn."""
    me = start.decision[0]
    first, firsts, seen = _turn(start), {}, {}
    counted = {_number(c) for c in (None, *COST)}
    for n in range(2 * deals):
        g = start.determinize(me, int(rng.integers(1, 1 << 62)))
        g.step(act)
        while layout.PHASES[g.decision[3]] != "buy":
            g.step(PLAY_ALL if g.legal_mask()[PLAY_ALL] else STOP)
        buys = [a for a in _legal(g) if a in counted]
        later, res = int(rng.integers(1, 1 << 62)), []
        for buy in buys:
            d = _after(g, buy, later)
            while _turn(d) == first:
                d.step(STOP)
            while _turn(d) == first + 1:  # it draws nothing: its purchase is its turn
                d.step(max(_legal(d), key=lambda a: points(read(_after(d, a).observe(me)[0]).their_owned)))
            res.append(_last_turn(d, me, rng, firsts))
        seen.setdefault(g.observe(me)[0].tobytes(), (buys, [], []))[1 + (n >= deals)].append(res)
    overall: dict[int, list[float]] = {}
    for buys, tried, _ in seen.values():
        for res in tried:
            for buy, r in zip(buys, res):
                overall.setdefault(buy, []).append(r)
    out = []
    for buys, tried, kept in seen.values():
        if len(tried) >= 20:
            j = int(np.mean(tried, 0).argmax())
        else:  # a rare sight: the purchase that does best over all
            j = max(range(len(buys)), key=lambda i: np.mean(overall.get(buys[i], [0.0])))
        out += [res[j] for res in kept]
    return float(np.mean(out)), float(np.std(out) / sqrt(len(out)))


def check(args: argparse.Namespace) -> list[Counted]:
    """Counted positions played out by the engine, those whose answer is open: how far the two are apart."""
    rng = np.random.default_rng(args.seed)
    kinds_ = {
        "endings": (ending_positions(args.games, args.seed), lambda p: {_number(c): v for c, v in purchase(p).win.items()}, engine_purchase),
        "shuffles": (shuffle_positions(args.games, args.seed), lambda p: dict(zip((_number("Smithy"), STOP), draw_or_not(p))), engine_draw),
    }  # fmt: skip
    for kind, (positions, count, play_out) in kinds_.items():
        diffs, outside, done = [], [], 0
        for f, p in positions:
            if done == args.positions:
                break
            counted = count(p)
            if not 0.02 < max(counted.values()) < 0.98:
                continue
            done += 1
            for act, want in counted.items():
                got, error = play_out(f.game(), act, args.deals, rng)
                diffs.append(abs(got - want))
                if diffs[-1] > 3 * error + 1 / args.deals:
                    name = "nothing" if act == STOP else card_name(act - FIRST_CARD)
                    outside.append(f"  turn {p.turn}, chance seed {f.seed}, {name}: counted {want:.4f}, engine {got:.4f} +- {error:.4f}")
        print(f"{kind}: {done} positions, {len(diffs)} acts, {args.deals} deals: largest difference {max(diffs):.4f}, mean "
              f"{np.mean(diffs):.4f}, outside 3 standard errors and one deal {len(outside)}", *outside, sep="\n")  # fmt: skip
    return []


def often(args: argparse.Namespace) -> None:
    """How often a game asks the two questions: an optional draw past the deck, and a purchase with at
    most 3 cards to take before the end."""
    bot = {"uniform": Uniform, "money": BigMoneyGreening, "smithy": BigSmithy, "village": VillageSmithy}[args.player]
    split, rng = kingdoms.split(), np.random.default_rng(args.seed)
    names = [*kingdoms.BASE, *kingdoms.BASICS]
    numbers = np.array([card_number(c) for c in names])
    draws = np.zeros(dominion.ACTIONS)
    draws[FIRST_CARD + numbers] = effects.rows(numbers)[:, effects.COLUMNS.index("cards")]
    needs = {"smithy": {"Smithy"}, "village": {"Smithy", "Village"}}.get(args.player, set())
    asked = draw = end = 0
    in_draw, in_end = set(), set()
    each = max(1, args.games // 32)
    for i in range(32):
        while not needs <= set(kingdom := split.draw(rng)):
            pass
        policy = bot(args.seed + i)
        env = dominion.VecEnv(each, args.seed + i, kingdom=kingdom)
        b, open_ = env.reset(), np.ones(each, bool)
        while open_.any():
            obs, mask, at = b.obs[open_], b.mask[open_], np.flatnonzero(open_)
            me = layout.get(obs, "viewer").astype(int)
            size = layout.get(obs, "size")
            left = size[np.arange(len(obs)), [layout.ZONES.index(f"deck{s}") for s in me]]
            pile = size[np.arange(len(obs)), [layout.ZONES.index(f"discard{s}") for s in me]]
            a = _asks(obs, "action") & mask[:, STOP] & ((mask * draws).max(1) > left) & (pile > 0)
            e = _asks(obs, "buy") & (to_the_end(obs) <= 3)
            asked, draw, end = asked + len(obs), draw + a.sum(), end + e.sum()
            in_draw |= {(i, r) for r in at[a]}
            in_end |= {(i, r) for r in at[e]}
            b = env.step(policy(b.obs, b.mask))
            open_ &= ~b.done
    games = 32 * each
    print(f"{args.player}, {games} games on 32 kingdoms, seed {args.seed}, {asked / games:.1f} decisions a game: "
          f"a draw past the deck {draw / games:.2f} a game, in {len(in_draw) / games:.2f} of the games, {draw / asked:.4f} of the decisions; "
          f"a purchase near the end {end / games:.2f} a game, in {len(in_end) / games:.2f} of the games, {end / asked:.4f} of the decisions")  # fmt: skip


COMMANDS = {f.__name__: f for f in (shuffles, swaps, endings, often, check)}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("what", choices=tuple(COMMANDS))
    parser.add_argument("--games", type=int, default=512)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--seconds", type=float, default=50)
    parser.add_argument("--positions", type=int, default=20, help="of each kind, for ``check``")
    parser.add_argument("--deals", type=int, default=1000, help="of each act, for ``check``")
    parser.add_argument("--least", type=float, default=0.05, help="chances to win apart, for the answer to count")
    parser.add_argument("--player", choices=("uniform", "money", "smithy", "village"), default="uniform")
    parser.add_argument("--out", help="write the positions with a clear answer to this .npz file (``save``)")
    args = parser.parse_args()
    kept = COMMANDS[args.what](args)
    if args.out and kept:
        save(args.out, kept)
        print(f"{len(kept)} positions in {args.out}")


if __name__ == "__main__":
    main()
