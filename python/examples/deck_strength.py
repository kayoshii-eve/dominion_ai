"""Prints what ``average_turn_coins`` (the potential of ``--money-potential``) says of hand-made
decks: docs/research/exploration.md.

    uv run --locked python examples/deck_strength.py
"""
import numpy as np
from dominion import card_number, solitaire_env

NAMES = ("Copper", "Estate", "Silver", "Gold", "Chapel", "Smithy", "Laboratory", "Village", "Province")

class Deck:
    def __init__(self, rows):
        self.cards = np.tile([card_number(n) for n in NAMES], (len(rows), 1))
        self.own = np.array([[row.get(n, 0) for n in NAMES] for row in rows])
    def own_total(self):
        return self.own.sum(1)

start = {"Copper": 7, "Estate": 3}
def plus(base, **more):
    return {k: base.get(k, 0) + more.get(k, 0) for k in {*base, *more}}
mid = plus(start, Silver=4, Gold=2)
decks = {
    "start": start,
    "start, 1 Estate trashed": plus(start, Estate=-1),
    "start, 1 Copper trashed": plus(start, Copper=-1),
    "start + Silver": plus(start, Silver=1),
    "start + Smithy": plus(start, Smithy=1),
    "start + Laboratory": plus(start, Laboratory=1),
    "start + Chapel": plus(start, Chapel=1),
    "mid (+4 Silver 2 Gold)": mid,
    "mid, 1 Estate trashed": plus(mid, Estate=-1),
    "mid, 1 Copper trashed": plus(mid, Copper=-1),
    "mid + Silver": plus(mid, Silver=1),
    "mid + Gold": plus(mid, Gold=1),
    "mid + Smithy": plus(mid, Smithy=1),
    "mid + 2 Smithy": plus(mid, Smithy=2),
    "mid + Laboratory": plus(mid, Laboratory=1),
    "mid + 2 Smithy + Village": plus(mid, Smithy=2, Village=1),
    "mid + Village": plus(mid, Village=1),
    "mid + Province": plus(mid, Province=1),
    "mid + Chapel": plus(mid, Chapel=1),
    "3 Gold 4 Silver only": {"Gold": 3, "Silver": 4},
    "3 Gold 4 Silver only, 1 Silver trashed": {"Gold": 3, "Silver": 3},
    "4 Copper only": {"Copper": 4},
}
view = Deck(list(decks.values()))
solitaire_env.View = lambda obs: view
coins = solitaire_env.average_turn_coins(np.zeros((len(decks), 1), np.int16))
for name, c in zip(decks, coins):
    print(f"{name}: {c:.3f}")
