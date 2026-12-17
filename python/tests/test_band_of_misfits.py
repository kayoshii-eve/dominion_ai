"""Band of Misfits through the Python handle: a game reaches its choice of a Supply pile, in a
normal turn and in a possessed turn, and the legal answers are the piles the rule allows."""

import numpy as np

import dominion as dm
from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

KINGDOM = [
    "Band of Misfits",
    "Possession",
    "Throne Room",
    "Village",
    "Workshop",
    "Caravan",
    "Smithy",
    "Laboratory",
    "Market",
    "Gardens",
]
BAND_OF_MISFITS = dm.card_number("Band of Misfits")
# The rule written out (Dominion-Rules-DarkAges p.5 with the February 2025 errata): an Action
# that is neither a Command nor a Duration and costs less than 5 coins with no Potion. Of this
# kingdom and the base cards: Throne Room (4), Village (3), Workshop (3), Smithy (4). Not Caravan
# (a Duration), Laboratory and Market (5), Possession (a Potion), Gardens and the base cards (not
# Actions), Band of Misfits (a Command, and not cheaper than itself).
ALLOWED = ["Throne Room", "Village", "Workshop", "Smithy"]
PLAYS = [choice_of(c) for c in ("Possession", "Band of Misfits")]
BUYS = [choice_of(c) for c in ("Possession", "Band of Misfits", "Potion", "Gold")]


def phase(name: str) -> int:
    return layout.PHASES.index(name)


def answer(g: dm.Game, rng: Uniform) -> int:
    """Plays Possession, else Band of Misfits; buys Possession, else Band of Misfits, Potion,
    Gold; plays every Treasure; uniform elsewhere."""
    mask = g.legal_mask()
    _, _, kind, asker, step = g.decision
    prefer: list[int] = []
    if kind == 0 and asker == phase("action") and step == 0:
        prefer = PLAYS
    elif kind == 0 and asker == phase("buy") and step == 0:
        prefer = BUYS
    elif kind == 0 and asker == phase("treasure") and step == 0:
        prefer = [PLAY_ALL]
    for c in prefer:
        if mask[c]:
            return c
    return int(rng(None, mask[None])[0])


def in_supply(obs: np.ndarray, name: str) -> int:
    """Cards of `name` left in the Supply in an encoded row."""
    slot = int(np.flatnonzero(layout.get(obs, "card") == dm.card_number(name))[0])
    return int(layout.get(obs, "known")[layout.ZONES.index("supply"), slot])


def test_a_game_reaches_the_choice_of_band_of_misfits_in_a_normal_and_in_a_possessed_turn():
    """Over seeds 1 to 40, the first choice of Band of Misfits in a turn of its player, and the
    first in a possessed turn, where the possessor answers. At each, the deciding player's mask
    offers exactly the allowed piles that still hold cards, and no Stop: choosing is compulsory."""
    found: dict[str, tuple[int, int]] = {}
    for seed in range(1, 41):
        g, rng = dm.Game(KINGDOM, seed), Uniform(seed)
        for _ in range(4000):
            if g.over or len(found) == 2:
                break
            actor, subject, kind, asker, step = g.decision
            if kind == 1 and asker == BAND_OF_MISFITS and step == 0:
                case = "possessed" if actor != subject else "normal"
                obs, mask = g.observe(actor)
                offered = {dm.card_name(i - dm.FIRST_CARD) for i in np.flatnonzero(mask) if i >= dm.FIRST_CARD}
                expected = {c for c in ALLOWED if in_supply(obs, c) > 0}
                assert offered == expected, (case, offered, expected)
                assert not mask[dm.STOP], case
                found.setdefault(case, (seed, layout.get(obs, "turn_number").item()))
            g.step(answer(g, rng))
        if len(found) == 2:
            break
    print(f"the choice reached: {found}")
    assert set(found) == {"normal", "possessed"}, found
