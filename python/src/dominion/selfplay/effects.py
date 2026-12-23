"""What each card does, as ``WIDTH`` numbers. A network reads them through ``table`` when its card
vectors start from them (``selfplay.net``).

``rows(numbers)`` gives the rows of card numbers and raises ``KeyError`` for a card that has
none. A flag is 1 or 0; 0 in a number column means the card does nothing of that sort. "Others"
are the other players. The columns, all in use:

    cost_coins       coins in the cost
    cost_potions     Potions in the cost
    cost_debt        Debt in the cost
    action           flag: the type Action
    treasure         flag: the type Treasure
    victory          flag: the type Victory
    curse            flag: the type Curse
    attack           flag: the type Attack
    reaction         flag: the type Reaction, here also the one card that acts in others' turns
    points           victory points at the end, when the same in every deck
    points_by_deck   flag: its victory points are counted from the owner's cards
    cards            cards its owner always draws when it is played
    actions          Actions it always gives
    buys             Buys it always gives
    coins            coins it always gives when played
    coins_later      most further coins it may give that turn, by a choice or a later play
    draw_to          hand size its owner draws up to, free to pass over drawn Actions
    trash_hand       most cards it trashes from its owner's hand
    trash_optional   flag: its owner may trash nothing
    gain_cost        most coins a card its owner gains by it may cost
    gain_relative    flag: gain_cost is counted on top of the cost of the card trashed for it
    gain_treasure    flag: what it gains is a Treasure, and so is what it trashes to gain
    gain_to          where the gained card goes: 1 the hand, -1 onto the deck, 0 the discard pile
    hand_out         1 its owner discards any number and draws as many; -1 some card must leave
                     the hand other than to the trash
    look_top         most cards from the top of its owner's deck it shows, to discard or use
    trash_top        most of those cards it trashes, always by its owner's choice
    look_discard     flag: its owner looks through the discard pile and may put a card on the deck
    plays            times it plays another card
    opp_hand_to      hand size the others must discard down to
    opp_curse        Curses each of the others gains
    opp_topdeck      cards each of the others must put from the hand onto the deck
    opp_deck_trash   most cards each of the others loses to the trash from the deck
    opp_draw         cards each of the others draws

Costs and types are read from ``data/cards``. Points and effects are written here, and
``tests/test_effects.py`` holds them against the engine's scores and plays.

A later set's card needs new columns, so a wider input: a Duration's later turns, the Night
phase, on-buy and on-gain effects, a Reserve card's call from the Tavern mat, and tokens
(Coffers, Villagers, points), Boons, Hexes, Loot, Horses and split piles.
"""

from __future__ import annotations

import tomllib
from pathlib import Path

import numpy as np

from dominion import ACTIONS, FIRST_CARD, card_number

COLUMNS = (
    "cost_coins", "cost_potions", "cost_debt",
    "action", "treasure", "victory", "curse", "attack", "reaction",
    "points", "points_by_deck",
    "cards", "actions", "buys", "coins", "coins_later", "draw_to",
    "trash_hand", "trash_optional",
    "gain_cost", "gain_relative", "gain_treasure", "gain_to",
    "hand_out", "look_top", "trash_top", "look_discard", "plays",
    "opp_hand_to", "opp_curse", "opp_topdeck", "opp_deck_trash", "opp_draw",
)  # fmt: skip
WIDTH = len(COLUMNS)

_ROOT = Path(__file__).resolve().parents[4]


def _data(name: str) -> dict:
    with open(_ROOT / "data" / "cards" / "dominion" / f"{name.lower().replace(' ', '-')}.toml", "rb") as f:
        return tomllib.load(f)


_SILVER = _data("Silver")["cost"]["coins"]
_GOLD = _data("Gold")["cost"]["coins"]

_EFFECTS: dict[str, dict[str, int]] = {
    "Copper": dict(coins=1),
    "Silver": dict(coins=2),
    "Gold": dict(coins=3),
    "Estate": dict(points=1),
    "Duchy": dict(points=3),
    "Province": dict(points=6),
    "Curse": dict(points=-1),
    "Artisan": dict(gain_cost=5, gain_to=1, hand_out=-1),
    "Bandit": dict(gain_cost=_GOLD, gain_treasure=1, opp_deck_trash=1),
    "Bureaucrat": dict(gain_cost=_SILVER, gain_treasure=1, gain_to=-1, opp_topdeck=1),
    "Cellar": dict(actions=1, hand_out=1),
    "Chapel": dict(trash_hand=4, trash_optional=1),
    "Council Room": dict(cards=4, buys=1, opp_draw=1),
    "Festival": dict(actions=2, buys=1, coins=2),
    "Gardens": dict(points_by_deck=1),
    "Harbinger": dict(cards=1, actions=1, look_discard=1),
    "Laboratory": dict(cards=2, actions=1),
    "Library": dict(draw_to=7),
    "Market": dict(cards=1, actions=1, buys=1, coins=1),
    "Merchant": dict(cards=1, actions=1, coins_later=1),
    "Militia": dict(coins=2, opp_hand_to=3),
    "Mine": dict(trash_hand=1, trash_optional=1, gain_cost=3, gain_relative=1, gain_treasure=1, gain_to=1),
    "Moat": dict(cards=2),
    "Moneylender": dict(trash_hand=1, trash_optional=1, coins_later=3),
    "Poacher": dict(cards=1, actions=1, coins=1, hand_out=-1),
    "Remodel": dict(trash_hand=1, gain_cost=2, gain_relative=1),
    "Sentry": dict(cards=1, actions=1, look_top=2, trash_top=2),
    "Smithy": dict(cards=3),
    "Throne Room": dict(plays=2),
    "Vassal": dict(coins=2, look_top=1, plays=1),
    "Village": dict(cards=1, actions=2),
    "Witch": dict(cards=2, opp_curse=1),
    "Workshop": dict(gain_cost=4),
}


def _row(name: str, effects: dict[str, int]) -> np.ndarray:
    data = _data(name)
    cost = data["cost"]
    values = {
        "cost_coins": cost["coins"],
        "cost_potions": int(cost.get("potion", False)),
        "cost_debt": cost.get("debt", 0),
        **{t.lower(): 1 for t in data["types"]},
        **effects,
    }
    unknown = values.keys() - set(COLUMNS)
    if unknown:
        raise ValueError(f"{name}: no column for {sorted(unknown)}")
    return np.array([values.get(column, 0) for column in COLUMNS], np.float32)


NAMES = tuple(_EFFECTS)
"""The cards that have a row."""

_TABLE = np.full((ACTIONS - FIRST_CARD, WIDTH), np.nan, np.float32)
for _name, _effects in _EFFECTS.items():
    _TABLE[card_number(_name)] = _row(_name, _effects)


def rows(numbers) -> np.ndarray:
    """``(*numbers.shape, WIDTH)`` float32, the rows of card numbers. ``KeyError`` for a number
    with no row."""
    numbers = np.asarray(numbers)
    inside = (numbers >= 0) & (numbers < len(_TABLE))
    out = _TABLE[np.where(inside, numbers, 0)]
    missing = ~inside | np.isnan(out[..., 0])
    if missing.any():
        raise KeyError(f"no effects row for card numbers {sorted(set(numbers[missing].tolist()))}")
    return out


def table() -> np.ndarray:
    """``(ACTIONS - FIRST_CARD + 1, WIDTH)`` float32 by card number, for ``net.EntityTransformer``:
    each column over its largest size, then all over one number so that the rows of the cards in
    ``NAMES`` have a mean squared length of 1. 0 for every other card and for ``tokens.NO_CARD``."""
    out = np.nan_to_num(_TABLE)
    out /= np.maximum(np.abs(out).max(0), 1)
    out /= np.sqrt(np.square(out).sum() / len(NAMES))
    return np.vstack([out, np.zeros(WIDTH, np.float32)])
