"""What the cards of further sets do, in the columns of ``effects`` and ``MORE``. A network that learnt with
``effects.table()`` reads ``table()`` after ``grown``: the rows of the base set keep their numbers, so on
base kingdoms it plays as before, and a card it never met is known by what it does alone.

    choose         how many of its options its owner takes; 0 for a card that offers none
    cards_more     most further cards it may draw, by a choice or a condition
    actions_more   most further Actions, likewise
    buys_more      most further Buys, likewise
    gain_exact     flag: gain_cost is the exact cost, not the most
    trash_self     flag: it may trash itself for what it offers

Against the engine: ``tests/test_effects_more.py``.
"""

from __future__ import annotations

import tomllib

import numpy as np
import torch

from dominion import ACTIONS, FIRST_CARD, card_number
from dominion.selfplay import effects

MORE = ("choose", "cards_more", "actions_more", "buys_more", "gain_exact", "trash_self")
COLUMNS = effects.COLUMNS + MORE

INTRIGUE: dict[str, dict[str, int]] = {
    "Baron": dict(buys=1, coins_later=4),
    "Courtier": dict(choose=1, actions_more=1, buys_more=1, coins_later=3, gain_cost=6, gain_treasure=1),
    "Courtyard": dict(cards=3, hand_out=-1),
    "Duke": dict(points_by_deck=1),
    "Harem": dict(coins=2, points=2),
    "Ironworks": dict(gain_cost=4, cards_more=1, actions_more=1, coins_later=1),
    "Mill": dict(cards=1, actions=1, coins_later=2, points=1),
    "Mining Village": dict(cards=1, actions=2, coins_later=2, trash_self=1),
    "Minion": dict(actions=1, choose=1, coins_later=2, cards_more=4, opp_hand_to=4),
    "Nobles": dict(choose=1, cards_more=3, actions_more=2, points=2),
    "Pawn": dict(choose=2, cards_more=1, actions_more=1, buys_more=1, coins_later=1),
    "Replace": dict(trash_hand=1, gain_cost=2, gain_relative=1, opp_curse=1),
    "Shanty Town": dict(actions=2, cards_more=2),
    "Steward": dict(choose=1, cards_more=2, coins_later=2, trash_hand=2),
    "Swindler": dict(coins=2, opp_deck_trash=1),
    "Torturer": dict(cards=3, opp_curse=1),
    "Trading Post": dict(trash_hand=2, gain_cost=3, gain_treasure=1, gain_to=1),
    "Upgrade": dict(cards=1, actions=1, trash_hand=1, gain_cost=1, gain_relative=1, gain_exact=1),
    "Wishing Well": dict(cards=1, actions=1, cards_more=1),
}
"""Every card of the set that the engine and its rows run on 2026-12-26."""


def _row(name: str) -> np.ndarray:
    path = effects._ROOT / "data" / "cards" / "intrigue" / f"{name.lower().replace(' ', '-')}.toml"
    with open(path, "rb") as f:
        data = tomllib.load(f)
    values = {"cost_coins": data["cost"]["coins"], **{t.lower(): 1 for t in data["types"]}, **INTRIGUE[name]}
    if unknown := values.keys() - set(COLUMNS):
        raise ValueError(f"{name}: no column for {sorted(unknown)}")
    return np.array([values.get(c, 0) for c in COLUMNS], np.float32)


ROWS = {name: _row(name) for name in INTRIGUE}
VICTORY = tuple(n for n, r in ROWS.items() if r[COLUMNS.index("victory")])
PLAYED = tuple(n for n, r in ROWS.items() if r[COLUMNS.index("action")])


def gives_action(card: int) -> bool:
    """Whether a play of the card gives an Action back, always or by a choice; so not, for a terminal one."""
    row = next((r for n, r in ROWS.items() if card_number(n) == card), None)
    if row is None:
        return bool(effects._TABLE[card][effects.COLUMNS.index("actions")] > 0)
    return bool(row[COLUMNS.index("actions")] + row[COLUMNS.index("actions_more")] > 0)


def table() -> np.ndarray:
    """``(ACTIONS - FIRST_CARD + 1, len(COLUMNS))``: ``effects.table()`` with the new cards on its scale."""
    base = effects.table()
    out = np.hstack([base, np.zeros((len(base), len(MORE)), np.float32)])
    raw = np.nan_to_num(effects._TABLE)
    most = np.maximum(np.abs(raw).max(0), 1)
    scale = np.sqrt(np.square(raw / most).sum() / len(effects.NAMES))
    most = np.concatenate([most, np.abs(np.stack(list(ROWS.values()))[:, -len(MORE) :]).max(0)])
    for name, row in ROWS.items():
        out[card_number(name)] = row / most / scale
    assert len(out) == ACTIONS - FIRST_CARD + 1
    return out


def grown(weights: dict) -> dict:
    """The weights of a ``solo_practice.Net`` made with ``effects.table()``, for one made with ``table()``."""
    out, old, new = dict(weights), len(effects.COLUMNS), len(COLUMNS)
    out["card_table"] = torch.tensor(table(), dtype=torch.float32, device=weights["card_table"].device)
    w = weights["card_map.weight"]
    out["card_map.weight"] = torch.cat([w, w.new_zeros(len(w), new - old)], 1)
    w = weights["sums.weight"]  # three times the columns and a count
    parts = []
    for part in w.split(old + 1, 1):
        parts += [part[:, :old], w.new_zeros(len(w), new - old), part[:, old:]]
    out["sums.weight"] = torch.cat(parts, 1)
    return out
