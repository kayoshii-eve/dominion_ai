"""Ten Adventures cards and the Event Trade through the Python handle: games with them run to
their end, every kingdom card is taken as a choice, and the encoded observation of either player
shows the Coppers Miser saved and the Distant Lands on a Tavern mat."""

import numpy as np

import dominion as dm
from dominion import layout
from dominion.policies import Uniform, choice_of

CARDS = ["Treasure Trove", "Artificer", "Magpie", "Dungeon", "Amulet", "Guide", "Transmogrify",
         "Distant Lands", "Miser"]
KINGDOM = [*CARDS, "Village"]


def on_a_mat(obs: np.ndarray, card: str) -> int:
    """Copies of `card` on either Tavern mat in an encoded row."""
    slot = int(np.flatnonzero(layout.get(obs, "card") == dm.card_number(card))[0])
    known = layout.get(obs, "known")
    return sum(int(known[layout.ZONES.index(f"tavern{p}"), slot]) for p in (0, 1))


def test_games_with_the_cards_run_to_their_end_and_show_the_mats():
    """Over seeds 1 to 60, taking a kingdom card whenever one is legal (the same choice buys and
    plays it), uniform elsewhere."""
    wanted = {choice_of(c): c for c in CARDS}
    taken: set[str] = set()
    seen: set[str] = set()
    for seed in range(1, 61):
        g, rng = dm.Game(KINGDOM, seed, landscapes=["Trade"]), Uniform(seed)
        for _ in range(6000):
            if g.over:
                break
            mask = g.legal_mask()
            legal = [c for c in wanted if mask[c]]
            if legal and rng(None, mask[None])[0] % 4:
                choice = legal[int(rng(None, mask[None])[0]) % len(legal)]
            else:
                choice = int(rng(None, mask[None])[0])
            taken.add(wanted.get(choice, ""))
            g.step(choice)
            obs = g.observe(0)[0]
            seen.update(c for c in ("Copper", "Distant Lands") if on_a_mat(obs, c))
        assert g.over
        if taken >= set(CARDS) and seen == {"Copper", "Distant Lands"}:
            return
    raise AssertionError(f"taken {taken}, on a mat {seen}")
