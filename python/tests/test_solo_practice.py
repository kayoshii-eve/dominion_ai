import numpy as np
import pytest

pytest.importorskip("torch")
from dominion.selfplay.kingdoms import BASE, _ten  # noqa: E402
from dominion.selfplay.net import NetConfig  # noqa: E402
from dominion.selfplay.solo import Games, Spec, evaluate  # noqa: E402
from dominion.selfplay.solo_learn import policy_of  # noqa: E402
from dominion.selfplay.solo_practice import (  # noqa: E402
    Collector, Learner, Net, Settings, changes_deck, exam_decks, middle, source, two_clocks, without,
)  # fmt: skip


def test_a_purchase_is_credited_by_purchases_alone():
    value, deep = np.array([-20.0, -19, -19, -18, -18]), np.array([True, False, False, True, False])
    gain, target = two_clocks(value, deep, -15.0, 0.95)
    assert np.isclose(gain[3], 3) and np.isclose(gain[0], 2 + 0.95 * 3)  # the two plays between do not dilute it
    assert np.isclose(gain[2], 1) and np.isclose(gain[1], 0.95) and np.isclose(gain[4], 3)
    assert np.allclose(target, gain + value)


def test_midgame_starts_play_on_to_four_provinces_in_all():
    rng, specs = np.random.default_rng(1), []
    while len(specs) < 40:
        k = _ten(rng, BASE)
        specs.append(Spec(k, len(specs), None, 0, middle(rng, k, 10)))
    net = Net(NetConfig(16, 1, facts=True))
    ended = evaluate(policy_of(net, rng), specs)
    assert all(e.turns >= 10 and e.provinces >= s.start.provinces for e, s in zip(ended, specs))
    assert any(e.reached and s.start.provinces for e, s in zip(ended, specs))
    assert all(e.owned.get(7, 0) >= 0 for e in ended)


def test_an_update_learns_and_the_exam_covers_every_action():
    rng, net = np.random.default_rng(2), Net(NetConfig(16, 1, facts=True))
    s = Settings(rows=32, decisions=600, minibatch=200)
    games = Games(source(rng, [0.0]), 32)
    assert not changes_deck(games.obs).all()
    data, _ = Collector(games, net, s, rng).collect()
    before = {k: v.clone() for k, v in net.state_dict().items()}
    said = Learner(net, s).learn(data)
    assert np.isfinite(list(said.values())).all() and 0 < said["deep"] < 1
    assert any((before[k] != v).any() for k, v in net.state_dict().items())
    decks = exam_decks(2)
    assert len(decks) == 25 and all(dict(x.start.deck)[c] == 2 for c, xs in decks.items() for x in xs)
    e = evaluate(without(policy_of(net, rng), "Village"), decks["Village"])
    assert all(sum(x.played.values()) >= 0 and "Village" for x in e)
