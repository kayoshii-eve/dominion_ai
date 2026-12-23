"""The counted answers of bench/choices.py: by hand, and against the engine's own shuffles."""

import dataclasses
import importlib.util
import sys
from collections import Counter
from itertools import permutations
from pathlib import Path

import numpy as np
import pytest

from dominion import STOP

_spec = importlib.util.spec_from_file_location("choices", Path(__file__).parents[1] / "bench" / "choices.py")
choices = sys.modules["choices"] = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(choices)

FULL = {c: 8 for c in ("Province", "Duchy", "Gardens", "Estate", "Village", "Smithy", "Moat", "Witch", "Council Room", "Workshop")}
MONEY = {"Copper": 40, "Silver": 30, "Gold": 20}


def position(kingdom_piles, **parts):
    zones = {z: Counter(parts.get(z, {})) for z in ("hand", "deck", "discard", "play", "theirs", "their_known")}
    zones["theirs"] += zones["their_known"]
    owned = zones["theirs"] + Counter(parts.get("their_rest", {}))
    return choices.Position(**zones, their_owned=owned, piles=dict(kingdom_piles), coins=parts.get("coins", 0), turn=30)


def test_the_hands_of_a_pool_are_those_of_every_order_of_its_cards():
    pool = (2, 3, 1)
    cards = [i for i, n in enumerate(pool) for _ in range(n)]
    want = Counter(tuple(order[:3].count(i) for i in range(3)) for order in permutations(cards))
    got = dict(choices.hands(pool, 3))
    assert got.keys() == want.keys()
    assert all(got[h] == pytest.approx(n / 720) for h, n in want.items())


def test_a_draw_that_leaves_only_victory_cards_for_the_next_hand_loses():
    """The hand pays for a Province and that is not enough. After the draw the next hand is five Estates;
    without it the Golds are shuffled in."""
    hand = {"Smithy": 1, "Gold": 2, "Copper": 2}
    p = position({**FULL, **MONEY}, hand=hand, discard={"Estate": 8}, theirs={"Estate": 5}, their_rest={"Province": 2})
    draw, stop = choices.draw_or_not(p)
    assert draw == 0 < stop


def test_a_draw_from_a_good_discard_pile_buys_the_province_of_this_turn_and_the_next():
    p = position(
        {**FULL, **MONEY}, hand={"Smithy": 1, "Copper": 2, "Estate": 2}, discard={"Gold": 8}, theirs={"Estate": 5},
        their_rest={"Province": 1},
    )  # fmt: skip
    draw, stop = choices.draw_or_not(p)
    assert draw == pytest.approx(1) and stop < 1


def _two_empty(gardens, **parts):
    """Two empty piles, 12 points against 11, and an other player with 8 coins, 2 Buys and a Workshop in
    hand. Three Gardens bring it 3 points, a Province 6."""
    piles = {c: 9 for c in (*choices.ENDINGS, "Province", "Duchy", "Curse") if c not in ("Workshop", "Gardens")}
    hand = {"Festival": 1, "Workshop": 1, "Gold": 2, "Curse": 1}
    return position({**piles, **MONEY, "Gardens": gardens}, their_known=hand, their_rest={"Province": 2},
                    hand={"Copper": 5}, discard={"Gold": 5, "Province": 2}, **parts)  # fmt: skip


def test_two_purchases_and_a_gain_empty_a_third_pile_of_three_and_not_one_of_four():
    three, four = (choices.purchase(_two_empty(n, coins=4)) for n in (3, 4))
    assert three.can_end[None] == 1 and three.win[None] == 0
    assert four.can_end[None] == 0 and four.can_end["Gardens"] == 1
    assert four.win["Gardens"] == 0 < four.win[None]


def test_the_last_province_wins_only_when_it_brings_the_lead():
    piles = {**{c: 9 for c in choices.ENDINGS}, **MONEY, "Estate": 8, "Duchy": 8, "Curse": 10, "Province": 1}
    for their, right in ((1, True), (3, False)):
        p = position(piles, hand={"Gold": 3}, discard={"Gold": 5}, theirs={"Copper": 5}, their_rest={"Duchy": their}, coins=9)
        e = choices.purchase(p)
        assert (e.win["Province"] == 1) == right
        assert (max(e.win, key=e.win.get) == "Province") == right


def test_a_throne_room_doubles_what_the_hand_can_take():
    hand = choices._hand(Counter({"Throne Room": 1, "Workshop": 1, "Copper": 3}))
    assert choices.takes(hand) == (choices.Take(3, 1, 2),)
    hand = choices._hand(Counter({"Throne Room": 1, "Festival": 1, "Workshop": 2, "Copper": 1}))
    assert choices.takes(hand) == (choices.Take(3, 2, 3), choices.Take(5, 3, 2))


@pytest.fixture(scope="module")
def draws():
    return choices.shuffle_positions(64, 3)


def test_a_position_is_reached_again_in_the_engine_and_is_cut_after_the_next_turn(draws):
    for found, p in [*draws[:5], *choices.ending_positions(6, 3)[:5]]:
        g = found.game()
        row, mask = g.observe(g.decision[0])
        np.testing.assert_array_equal(row, found.row)
        np.testing.assert_array_equal(mask, found.mask)
        assert g.turn_limit == p.turn + 2


def _finish(g, me, act, buy):
    """Plays ``act`` and buys ``buy``, lets the other player buy nothing, then plays every card of the
    last turn, the best draw first, and buys the most points. Returns the chance to win the result is."""
    first = int(choices.layout.get(g.observe(me)[0], "turn_number"))
    g.step(act)
    draws = [choices._number(c) for c in ("Village", "Council Room", "Smithy")]
    victory = [choices._number(c) for c in choices.VICTORY]
    bought = False
    while not g.over:
        actor, _, kind, asker, _ = g.decision
        row, mask = g.observe(actor)
        turn = int(choices.layout.get(row, "turn_number"))
        phase = choices.layout.PHASES[asker] if kind == 0 else None
        wanted = []
        if phase == "treasure":
            wanted = [choices.PLAY_ALL, *np.flatnonzero(mask)[::-1]]
        elif turn == first + 2:
            wanted = {"action": draws, "buy": victory}.get(phase, [])
        elif turn == first and phase == "buy" and not bought:
            wanted, bought = [choices._number(buy)], True
        g.step(int(next((a for a in wanted if mask[a]), STOP)))
    return choices.win(g.result[1][me])


@pytest.mark.parametrize("buy", (None, "Silver", "Council Room"))
def test_the_counted_chance_is_the_share_of_games_the_engine_plays_out(draws, buy):
    """With one purchase now and none by the other player, so that both sides follow one line."""
    rng = np.random.default_rng(1)
    open_ = []
    for found, p in draws:
        if choices.coins_of(p.hand) < 5:
            continue
        counted = choices.draw_or_not(p, {0: 1.0}, (buy,))
        if abs(counted[0] - counted[1]) > 0.05 and 0.1 < min(counted) and max(counted) < 0.9:
            open_.append((found, counted))
    assert open_
    found, counted = open_[0]
    start = found.game()
    me = start.decision[0]
    for act, want in zip((choices._number("Smithy"), STOP), counted):
        wins = [_finish(start.determinize(me, int(rng.integers(1 << 40))), me, act, buy) for _ in range(1000)]
        assert np.mean(wins) == pytest.approx(want, abs=0.06)


def test_the_best_purchase_is_at_least_as_good_as_each_and_a_chance_is_at_most_1(draws):
    for _, p in draws[:12]:
        best = choices.draw_or_not(p)
        for buy in choices.purchases(choices.coins_of(p.hand)):
            one = choices.draw_or_not(p, only=(buy,))
            assert all(0 <= x <= b + 1e-9 and b <= 1 + 1e-9 for x, b in zip(one, best))


def test_a_changed_row_is_the_changed_position_and_the_file_keeps_the_answers(draws, tmp_path):
    found, p = next((f, p) for f, p in draws if p.discard["Village"] + p.discard["Smithy"] >= 2)
    many = p.discard["Village"] + p.discard["Smithy"]
    for villages in range(many + 1):
        q = choices.read(choices.row_with_villages(p, found.row, villages))
        assert q == choices.with_villages(p, villages)
        assert choices.coins_of(q.discard) == choices.coins_of(p.discard) and q.discard.total() == p.discard.total()
    np.testing.assert_array_equal(choices.row_with_villages(p, found.row, p.discard["Village"]), found.row)
    kept = [choices.Counted(f, q, {STOP: 0.25, choices._number("Smithy"): 0.5}) for f, q in draws[:3]]
    choices.save(tmp_path / "x.npz", kept)
    file = np.load(tmp_path / "x.npz")
    past = file["past"][1]
    again = choices.Found("", tuple(map(str, file["kingdom"][1])), int(file["chance"][1]), tuple(map(int, past[past >= 0])), file["obs"][1], file["mask"][1])
    g = again.game()
    np.testing.assert_array_equal(g.observe(g.decision[0])[0], draws[1][0].row)
    assert file["win"][1].tolist() == [0.25, 0.5]


def _piles(empty=(), **over):
    """The piles of an ``endings`` game, those of ``empty`` gone."""
    piles = {**{c: 9 for c in choices.ENDINGS}, **MONEY, "Estate": 8, "Duchy": 8, "Province": 8, "Curse": 10, **over}
    return {c: n for c, n in piles.items() if c not in empty}


@pytest.mark.parametrize("turn, seat", ((29, 0), (30, 1)))
def test_level_points_go_to_the_player_with_fewer_turns_when_the_rules_end_the_game(turn, seat):
    """Seat 0 has had one turn more than seat 1 after its own turn, and as many after the other's."""

    def chance(buy=None, **parts):
        return choices.purchase(dataclasses.replace(position(**parts), turn=turn)).win[buy]

    # The player's purchase levels the points and takes the last Province.
    assert chance(
        "Province", kingdom_piles=_piles(Province=1), hand={"Gold": 3}, discard={"Gold": 5}, theirs={"Chapel": 5},
        their_rest={"Province": 1}, coins=9,
    ) == (0.0, 0.5)[seat]  # fmt: skip
    # The other player takes the last Province and levels: it has to, or it loses.
    assert chance(
        kingdom_piles=_piles(Province=1), deck={"Chapel": 5}, hand={"Province": 1}, their_known={"Gold": 3},
        theirs={"Chapel": 2},
    ) == (0.5, 1.0)[seat]  # fmt: skip
    # The player's last turn levels the points only with the Estate that empties a third pile.
    assert chance(
        kingdom_piles=_piles(("Bandit", "Bureaucrat"), Estate=1), deck={"Copper": 2, "Chapel": 3},
        theirs={"Chapel": 5}, their_rest={"Estate": 1},
    ) == (0.0, 0.5)[seat]  # fmt: skip
    # Nothing ends the game: the cap cuts it, and the turns have no say.
    assert chance(kingdom_piles=_piles(), deck={"Chapel": 5}, theirs={"Chapel": 5}) == 0.5


def test_two_positions_the_rules_end_level_are_counted_as_the_engine_ends_them():
    """Both from bots' games. Seat 0 loses by taking the last Province; seat 1 wins for certain by taking
    a Province, since the other player can do no better than level."""
    found = {(f.seed, p.turn): (f, p) for f, p in choices.ending_positions(1536, 71)}
    province = choices._number("Province")
    for key, want in (((14588639996192975005, 39), 0.0), ((15297079131466099698, 36), 1.0)):
        f, p = found[key]
        e = choices.purchase(p)
        assert e.win["Province"] == want
        assert want == 0 or max(e.win, key=e.win.get) == "Province"
        assert choices.engine_purchase(f.game(), province, 100, np.random.default_rng(0))[0] == pytest.approx(want)


def test_the_other_players_turn_counts_in_a_draw():
    p = position(
        {**FULL, **MONEY}, hand={"Smithy": 1, "Estate": 1, "Moat": 3}, discard={"Moat": 8}, their_known={"Gold": 3},
        theirs={"Village": 2},
    )  # fmt: skip
    assert choices.draw_or_not(p) == (0, 0)


def test_every_card_of_the_discard_pile_is_in_the_shuffle_at_the_end():
    """The next hand is all five cards, 8 coins, and only a Province brings the lead."""
    p = position(_piles(), hand={"Copper": 2, "Estate": 1}, discard={"Gold": 2}, theirs={"Chapel": 5}, their_rest={"Province": 1})
    assert choices.purchase(p).win[None] == 1


def test_a_council_room_gives_its_buy_in_the_last_turn():
    """12 coins and a second Buy take a Province and an Estate, 7 points against 6."""
    p = position({**FULL, **MONEY}, hand={"Gold": 2}, discard={"Gold": 2}, theirs={"Village": 5}, their_rest={"Province": 1})
    assert choices.draw_or_not(p, only=("Council Room",))[1] == 1


def test_a_purchase_that_is_not_counted_is_in_no_score():
    k = choices.Counted(None, None, {STOP: 0.25, choices._number("Smithy"): 0.5})
    assert k.lost(STOP) == 0.25 and k.lost(choices._number("Militia")) is None


def test_the_engine_plays_out_a_counted_draw(draws):
    """Every purchase open, both players and the cards dealt by the engine."""
    rng = np.random.default_rng(2)
    found, counted = next((f, c) for f, p in draws if 0.2 < max(c := choices.draw_or_not(p)) < 0.8 and abs(c[0] - c[1]) > 0.05)
    for act, want in zip((choices._number("Smithy"), STOP), counted):
        got, error = choices.engine_draw(found.game(), act, 150, rng)
        assert got == pytest.approx(want, abs=3 * error + 0.01)
