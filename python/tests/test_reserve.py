"""Ratcatcher through the Python handle: a game reaches the start-of-turn decision whose legal
answers include calling it, in a normal turn and in a possessed turn, and the encoded observation
of either player shows it on its owner's Tavern mat."""

import numpy as np

import dominion as dm
from dominion import layout
from dominion.policies import PLAY_ALL, Uniform, choice_of

KINGDOM = ["Ratcatcher", "Possession", "Village", "Smithy", "Market", "Cellar", "Festival", "Laboratory", "Moat", "Militia"]
RATCATCHER = choice_of("Ratcatcher")
PLAYS = [choice_of(c) for c in ("Possession", "Ratcatcher")]
BUYS = [choice_of(c) for c in ("Possession", "Ratcatcher", "Potion", "Gold")]


def phase(name: str) -> int:
    return layout.PHASES.index(name)


def answer(g: dm.Game, rng: Uniform) -> int:
    """Calls Ratcatcher whenever it may; plays Possession, else Ratcatcher; buys Possession, else
    Ratcatcher, Potion, Gold; plays every Treasure; uniform elsewhere."""
    mask = g.legal_mask()
    _, _, kind, asker, step = g.decision
    prefer: list[int] = []
    if kind == 0 and asker == phase("start") and step == 1:
        prefer = [RATCATCHER]
    elif kind == 0 and asker == phase("action") and step == 0:
        prefer = PLAYS
    elif kind == 0 and asker == phase("buy") and step == 0:
        prefer = BUYS
    elif kind == 0 and asker == phase("treasure") and step == 0:
        prefer = [PLAY_ALL]
    for c in prefer:
        if mask[c]:
            return c
    return int(rng(None, mask[None])[0])


def on_the_mat(obs: np.ndarray, owner: int) -> int:
    """Ratcatchers on `owner`'s Tavern mat in an encoded row: its `known` entry for that zone."""
    slot = int(np.flatnonzero(layout.get(obs, "card") == dm.card_number("Ratcatcher"))[0])
    return int(layout.get(obs, "known")[layout.ZONES.index(f"tavern{owner}"), slot])


def test_a_game_reaches_the_call_of_ratcatcher_in_a_normal_and_in_a_possessed_turn():
    """Over seeds 1 to 40, the first decision where calling Ratcatcher is legal in a turn of its
    owner, and the first in a possessed turn, where the possessor answers for the owner. At each,
    both players' rows show the card on the owner's mat (the mat is public), and the deciding
    player's row lists the call among its legal answers."""
    found: dict[str, tuple[int, int]] = {}
    for seed in range(1, 41):
        g, rng = dm.Game(KINGDOM, seed), Uniform(seed)
        for _ in range(4000):
            if g.over or len(found) == 2:
                break
            actor, subject, kind, asker, step = g.decision
            if kind == 0 and asker == phase("start") and step == 1 and g.legal_mask()[RATCATCHER]:
                case = "possessed" if actor != subject else "normal"
                if case not in found:
                    found[case] = (seed, layout.get(g.observe(actor)[0], "turn_number").item())
                    for viewer in (0, 1):
                        obs, mask = g.observe(viewer)
                        assert on_the_mat(obs, subject) > 0, (case, viewer)
                        assert mask[RATCATCHER] == (viewer == actor), (case, viewer)
            g.step(answer(g, rng))
        if len(found) == 2:
            break
    print(f"the call reached: {found}")
    assert set(found) == {"normal", "possessed"}, found
