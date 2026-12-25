import numpy as np

from dominion import FIRST_CARD, STOP, card_number, layout
from dominion.selfplay.solo import CAP, FIRST_GAME, Games, Spec
from dominion.selfplay.solo_search import Reader, best, key


def money(obs, mask):
    """Plays Treasures, buys the dearest of Province, Gold, Silver."""
    order = [FIRST_CARD + card_number(c) for c in ("Province", "Gold", "Silver")]
    buying = (layout.get(obs, "asker_kind") == 0) & (layout.get(obs, "asker") == layout.PHASES.index("buy"))
    out = np.where(mask[:, STOP], STOP, mask.argmax(1))
    for a in reversed(order):
        out = np.where(buying & mask[:, a], a, out)
    return np.where(~buying & mask[:, 0], 0, out)


def test_reading_buys_silver_rather_than_nothing_or_a_curse():
    games = Games(iter([Spec(FIRST_GAME, 1)]), 1)
    while layout.get(games.obs, "asker")[0] != layout.PHASES.index("buy"):
        games.step(money(games.obs, games.mask))
    reader = Reader(256, 1500, 1, money)
    handle = games.env.sample_game(0, 5)
    actions, count, mean = reader.read([lambda seed: handle])[0]
    at = {int(a): m for a, m in zip(actions, mean)}
    assert count.sum() == reader.played == 1500 and -CAP - 12 <= mean.min()
    silver = at[FIRST_CARD + card_number("Silver")]
    assert silver > at[STOP] + 0.3 and silver > at[FIRST_CARD + card_number("Curse")] + 1
    assert best(actions, count, mean) != STOP


def test_ties_do_not_hide_the_better_action():
    assert best(np.array([8, 70]), np.array([50, 50]), np.array([-18.0, -16.0])) == 70


def test_an_empty_pile_is_another_decision():
    games = Games(iter([Spec(FIRST_GAME, 1)]), 1)
    while layout.get(games.obs, "asker")[0] != layout.PHASES.index("buy"):
        games.step(money(games.obs, games.mask))
    obs, mask = games.obs[0], games.mask[0]
    fewer = mask.copy()
    fewer[FIRST_CARD + card_number("Silver")] = False
    assert key(obs, mask) == key(obs, mask.copy()) != key(obs, fewer)
