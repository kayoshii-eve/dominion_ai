from dataclasses import replace

import numpy as np
import pytest

pytest.importorskip("torch")
from dominion import card_number  # noqa: E402
from dominion.selfplay import effects  # noqa: E402
from dominion.selfplay.net import EntityTransformer, NetConfig  # noqa: E402
from dominion.selfplay.solo import FIRST_GAME, Spec  # noqa: E402
from dominion.selfplay.solo_compare import GROUP, Found, Way, arrays, credits, play  # noqa: E402

CHAPEL = tuple(sorted(("Chapel", "Village", "Smithy", "Market", "Militia", "Moat", "Mine", "Cellar", "Workshop", "Merchant")))


def net():
    return EntityTransformer(NetConfig(16, 1, facts=True), effects.table())


def test_credits_add_up_to_nothing_over_the_moves():
    results, moves = np.array([-14.0, -16.0, -30.0]), np.array([60, 70, 150])
    c = credits(results, moves)
    assert c[0] > c[1] > 0 > c[2] and abs((c * moves).sum()) < 1e-9
    assert np.allclose(credits(np.full(4, -15.0), np.arange(1, 5)), 0)


def test_a_way_gets_its_cards_and_trashes():
    rng = np.random.default_rng(1)
    way = Way(((card_number("Chapel"), 1), (card_number("Smithy"), 2)), trash=2, gold=False)
    with_way, _ = play(net(), [Spec(CHAPEL, s, way) for s in range(24)], rng)
    without, _ = play(net(), [Spec(CHAPEL, s) for s in range(24)], rng)
    assert np.mean([e.gained.get(card_number("Smithy"), 0) for e in with_way]) > 1.5
    assert np.mean([e.trashed for e in with_way]) > np.mean([e.trashed for e in without]) + 1


def test_moves_are_kept_with_their_probability():
    ended, moves = play(net(), [Spec(FIRST_GAME, s) for s in range(4)], np.random.default_rng(2), keep=lambda s: True)
    assert len(ended) == 4 and all(len(moves[i].column) == len(moves[i].before) > 20 for i in range(4))
    assert all(b <= 0 for m in moves.values() for b in m.before)


def test_only_a_winning_way_is_copied_and_the_hand_is_judged_within_a_way():
    rng, way = np.random.default_rng(3), Way(((card_number("Smithy"), 2),), gold=False)
    ended, moves = play(net(), [Spec(CHAPEL, s, way) for s in range(GROUP)], rng, keep=lambda s: True)
    found = Found(CHAPEL, way, 2.0, 0.1, ended, ended, [moves[i] for i in range(GROUP)])
    data, lost = arrays([found]), arrays([replace(found, margin=-1.0)])
    assert (data["copy"] > 0).sum() == sum(sum(m.named) for m in moves.values()) > 0
    assert not ((data["copy"] > 0) & (data["credit"] != 0)).any() and abs(data["credit"].sum()) < 1e-2
    assert (lost["copy"] == 0).all() and len(lost["copy"]) < len(data["copy"])
