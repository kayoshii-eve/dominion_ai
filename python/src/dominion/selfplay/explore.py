"""Other ways for a game to begin (docs/design/selfplay-base.md, section 4): near its end, from decks drawn
at random, with the order that begins it farther from it as a run learns; and without some of the
starting cards. NumPy only."""

from __future__ import annotations

import numpy as np

from dominion import Game, card_number, layout
from dominion.selfplay.kingdoms import BASICS, Kingdom
from dominion.selfplay.tokens import CARDS

_PILE = {"Copper": 46, "Silver": 40, "Gold": 30, "Estate": 8, "Duchy": 8, "Province": 8, "Gardens": 8}
_START = {"Copper": 7, "Estate": 3}


FAR = 14
"""The farthest from the end, in turns of one player, that a game from drawn decks begins."""

_COINS = {"Copper": 1, "Silver": 2, "Gold": 3}
_POINTS = {"Estate": 1, "Duchy": 3, "Province": 6, "Curse": -1}


def turns_left(distance: int) -> int:
    """Turns of both players that a game begun at ``distance`` may last, the first one included. The
    points decide it then, as at the turn cap: a game near its end is short, and what won it is plain."""
    return 2 + 4 * distance


def midway(rng: np.random.Generator, kingdom: Kingdom, seed: int, distance: int, turn_cap: int) -> Game:
    """A game of ``kingdom`` about ``distance`` turns of each player before its end. At 0 and 1 one
    Province is left, and the player on move is behind and wins by buying it; at 0 that player holds 8
    coins for it. Farther off the more Provinces are left and the fewer turns were played.

    The Provinces gone are shared out by chance. Each player's other cards, on their own: 1 to 8 kinds
    of the other 16 piles, each as likely, in random shares, about a card a turn; in half the decks some
    of the starting cards are trashed. In a third of the games one or two piles have lost cards to the
    trash too."""
    piles = tuple(c for c in (*BASICS, *kingdom) if c != "Province")
    while True:
        own = max(2, FAR + 4 - distance + int(rng.integers(-2, 3)))  # the turn of the player on move
        turn = 2 * own - int(rng.integers(2))
        mover = 1 - turn % 2
        provinces = 1 if distance < 2 else int(np.clip(round(0.4 + 0.6 * distance + rng.uniform(-1, 1)), 1, 8))
        left = {c: _PILE.get(c, 10) for c in piles}
        decks, trash = [], dict.fromkeys(_START, 0)
        for seat in (0, 1):
            deck = dict(_START)
            if rng.random() < 0.5:
                share = rng.random()
                for c, n in _START.items():
                    gone = int(rng.binomial(n, share))
                    deck[c] -= gone
                    trash[c] += gone
            many = max(0, round((turn - seat) // 2 * rng.uniform(0.7, 1.3)) - (8 - provinces) // 2)
            kinds = rng.choice(len(piles), int(rng.integers(1, 9)), replace=False)
            for i, n in zip(kinds.tolist(), rng.multinomial(many, rng.dirichlet(np.ones(len(kinds)))).tolist()):
                n = min(n, left[piles[i]])
                left[piles[i]] -= n
                deck[piles[i]] = deck.get(piles[i], 0) + n
            decks.append(deck)
        if rng.random() < 1 / 3:
            for i in rng.choice(len(piles), int(rng.integers(1, 3)), replace=False).tolist():
                gone = int(rng.integers(left[piles[i]] + 1))
                left[piles[i]] -= gone
                trash[piles[i]] = trash.get(piles[i], 0) + gone
        if sum(n == 0 for n in left.values()) > 2:
            continue
        me, other = decks[mover], decks[1 - mover]
        if distance < 2:
            splits = []
            for mine in range(8):
                me["Province"], other["Province"] = mine, 7 - mine
                if _points(me) < _points(other) < _points({**me, "Province": mine + 1}):
                    splits.append(mine)
            if not splits:
                continue
            mine = splits[rng.integers(len(splits))]
        else:
            mine = int(rng.binomial(8 - provinces, 0.5))
        me["Province"], other["Province"] = mine, 8 - provinces - mine
        lists = tuple([(c, n) for c, n in deck.items() if n] for deck in decks)
        thrown = [(c, n) for c, n in trash.items() if n]
        if distance:
            return Game.later(list(kingdom), seed, turn, lists, thrown, turn_cap)
        purse = sorted((v for c, v in _COINS.items() for _ in range(decks[mover].get(c, 0))), reverse=True)
        if sum(purse[:5]) >= 8 and 5 * sum(purse) >= 4 * sum(me.values()):  # else hardly a hand holds 8
            for deal in rng.integers(2**63, size=20).tolist():
                game = Game.later(list(kingdom), deal, turn, lists, thrown, turn_cap)
                if _hand_coins(game, mover) >= 8:
                    return game


def lean(rng: np.random.Generator, kingdom: Kingdom, seed: int, turn_cap: int) -> Game:
    """A new game whose players both lack the same starting cards: 0 to 4 Coppers and 0 to 3 Estates, not
    neither, each pair as likely."""
    coppers, estates = divmod(int(rng.integers(1, 20)), 4)
    gone = {"Copper": coppers, "Estate": estates}
    deck = [(c, n - gone[c]) for c, n in _START.items() if n > gone[c]]
    return Game.later(list(kingdom), seed, 1, (deck, deck), [(c, 2 * n) for c, n in gone.items() if n], turn_cap)


def _points(deck: dict[str, int]) -> int:
    return sum(p * deck.get(c, 0) for c, p in _POINTS.items()) + deck.get("Gardens", 0) * (sum(deck.values()) // 10)


def _hand_coins(game: Game, seat: int) -> int:
    obs = game.observe(seat)[0][None]
    hand = layout.get(obs, "known")[0, layout.ZONES.index(f"hand{seat}")]
    return int(_VALUE[layout.get(obs, "card")[0]] @ hand)


_VALUE = np.zeros(CARDS + 1, np.int64)
for _c, _v in _COINS.items():
    _VALUE[card_number(_c)] = _v


class Backward:
    """How far from the end games may begin: one turn farther once the farthest games are mastered, or
    after ``PATIENCE`` updates. At distance 0, where the player on move can win at once, mastered is a
    share ``WON`` of them won. Farther off nobody knows what can be won: it is that the chance to win
    said at a seat's first decision explains ``ENOUGH`` of the variance of the results and no more than
    in an update before."""

    WON, ENOUGH, SEATS, PATIENCE = 0.9, 0.3, 100, (20, 6)

    def __init__(self) -> None:
        self.reach = self.waited = 0
        self.best = -np.inf

    def saw(self, distance: np.ndarray, moves: np.ndarray, said: np.ndarray, result: np.ndarray) -> None:
        """An update's drawn games, one entry a seat: where it began, whether this seat was on move,
        the chance said at its first decision and how the game went, 0 to 1."""
        self.waited += 1
        far, known = distance == self.reach, False
        if far.sum() >= self.SEATS:
            if self.reach == 0:
                known = result[far & moves].mean() >= self.WON
            else:
                now = explained(said[far], result[far])
                known = self.ENOUGH <= now <= self.best
                self.best = max(self.best, now)
        if self.reach < FAR and (known or self.waited >= self.PATIENCE[self.reach > 0]):
            self.reach, self.waited, self.best = self.reach + 1, 0, -np.inf


def explained(said: np.ndarray, result: np.ndarray) -> float:
    """The share of the variance of ``result`` that ``said`` explains."""
    return float(1 - ((result - said) ** 2).mean() / max(result.var(), 1e-9))
