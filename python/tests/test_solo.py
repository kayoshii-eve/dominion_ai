"""``dominion.selfplay.solo``: its games, bonus and plans; and, with PyTorch, its learner."""

import dataclasses
import json
import subprocess
import sys
from itertools import islice
from pathlib import Path

import numpy as np
import pytest

from dominion import FIRST_CARD, STOP, card_number, layout
from dominion.bots import BigMoneyRule, BigSmithy
from dominion.selfplay.opponents import ChapelMoney
from dominion.selfplay.solo import (
    BONUS_MAX, CAP, FIRST_GAME, FOLLOW, MISSING, Games, Plan, Spec, bonus, evaluate, held_out, summary, training,
)  # fmt: skip

CHAPEL = ("Cellar", "Chapel", "Festival", "Laboratory", "Market", "Militia", "Moat", "Smithy", "Village", "Workshop")


def games(kingdom, n=40):
    return [Spec(kingdom, 100 + i) for i in range(n)]


def test_treasures_only_reach_the_points_in_the_known_time():
    ended = evaluate(BigMoneyRule(1), games(FIRST_GAME, 400))
    said = summary(ended)
    assert said["reached"] == 1 and 16.3 < said["turns"] < 17.4  # 16.86 in docs/design/one-player-form.md
    for e in ended:
        assert e.gained[card_number("Province")] == 4 and e.worth == 24 and e.actions_played == 0
        assert e.deck == 10 + sum(e.gained.values()) - e.trashed
        assert e.result == pytest.approx(e.bonus.total() - e.turns)


def test_plays_and_trashes_are_counted():
    smithy = evaluate(BigSmithy(1), games(FIRST_GAME))
    assert all(set(e.played) <= {card_number("Smithy")} for e in smithy) and summary(smithy)["actions_per_game"] > 2
    chapel = evaluate(ChapelMoney(1), games(CHAPEL))
    assert summary(chapel)["trashed"] > 3
    assert all(e.deck == 10 + sum(e.gained.values()) - e.trashed for e in chapel)


def test_a_game_without_a_buy_ends_at_the_cap_as_a_bad_result():
    ended = evaluate(lambda obs, mask: np.where(mask[:, STOP], STOP, mask.argmax(1)), games(FIRST_GAME, 3))
    for e in ended:
        assert (e.reached, e.turns, e.worth, e.deck) == (False, CAP, 0, 10)
        assert e.result == pytest.approx(-CAP - (4 - 3.5 / 8) * MISSING)  # 7 Coppers in 10 cards, no bonus


def test_among_bad_ends_the_richer_deck_is_better_and_every_good_end_is_better_still():
    def silver(obs, mask):
        out = BigMoneyRule(1)(obs, mask)
        province = FIRST_CARD + card_number("Province")
        return np.where(out == province, STOP, out)

    for e in evaluate(silver, games(FIRST_GAME, 3)):
        assert not e.reached and -CAP - (4 - 3.5 / 8) * MISSING < e.result <= -CAP - 3 * MISSING


def test_three_empty_piles_before_the_fourth_province_are_a_bad_end():
    order = [FIRST_CARD + card_number(c) for c in ("Cellar", "Moat", "Estate", "Village", "Workshop")]

    def cheap(obs, mask):
        out = np.where(mask[:, STOP], STOP, mask.argmax(1))
        out[mask[:, 0]] = 0
        for a in reversed(order):
            out[mask[:, a] & (layout.get(obs, "asker") == layout.PHASES.index("buy"))] = a
        return out

    for e in evaluate(cheap, games(FIRST_GAME, 3)):
        assert not e.reached and e.turns == CAP and e.deck == 10 + sum(e.gained.values()) - e.trashed


def test_the_smaller_deck_gets_more_and_the_bonus_is_bounded():
    for owned in range(5, 40):
        assert bonus(4, owned, 12, 13).small > bonus(4, owned + 1, 12, 13).small
        assert bonus(0, owned, 12, 13).total() > bonus(0, owned + 1, 12, 13).total()
    assert bonus(100, 100, 1000, 10).total() <= BONUS_MAX == 2.0
    assert bonus(20, 40, 90, 10).total() < BONUS_MAX


def test_one_more_turn_for_the_bonus_never_pays():
    # A turn of ten Actions that gains no card, and one that trashes four of the deck besides.
    for turns in range(8, 30):
        for owned in range(10, 40):
            for actions in range(0, owned + 1, 3):
                for rate in (0, 1, 2, 4):
                    before = bonus(actions, owned, rate * turns, turns).total()
                    for gone in (0, 4):
                        after = bonus(min(actions, owned - gone), owned - gone, rate * turns + 10, turns + 1).total()
                        assert after - before < 1


def test_training_never_deals_an_evaluation_kingdom():
    kept = {*held_out(), FIRST_GAME}
    drawn = list(islice(training(np.random.default_rng(1), 0.25), 4000))
    assert len(held_out()) == 200 and not kept & {s.kingdom for s in drawn}
    assert 0.22 < np.mean([s.plan is not None for s in drawn]) < 0.28


def test_a_plan_names_legal_cards_up_to_its_copies():
    smithy, rng = card_number("Smithy"), np.random.default_rng(1)
    plan = Plan({smithy: 2})

    def policy(obs, mask):
        out = BigMoneyRule(1)(obs, mask)
        for i in range(len(obs)):
            if (a := plan.wants(obs[i], mask[i], rng)) >= 0:
                assert mask[i, a]
                out[i] = a
        return out

    ended = evaluate(policy, games(FIRST_GAME))
    assert all(e.gained.get(smithy, 0) <= 2 for e in ended) and np.mean([e.gained.get(smithy, 0) for e in ended]) > 1.5


def test_a_plan_trashes_with_a_chapel():
    plan, rng = Plan({card_number("Chapel"): 1}, (card_number("Estate"),)), np.random.default_rng(1)
    bot = ChapelMoney(1)
    seen = []

    def policy(obs, mask):
        for i in np.flatnonzero((layout.get(obs, "asker_kind") == 1) & (layout.get(obs, "asker") == card_number("Chapel"))):
            seen.append(plan.wants(obs[i], mask[i], rng))
            assert seen[-1] in (-1, FIRST_CARD + card_number("Estate"))
        return bot(obs, mask)

    evaluate(policy, games(CHAPEL))
    assert max(seen) > 0


def learner(exploring=0.5, rows=32, decisions=600, only=None):
    torch = pytest.importorskip("torch")
    from dominion.selfplay import effects
    from dominion.selfplay.net import EntityTransformer, NetConfig
    from dominion.selfplay.solo_learn import Collector, Learner, Settings

    torch.manual_seed(1)
    torch.set_num_threads(1)
    s = Settings(rows=rows, decisions=decisions, minibatch=256, exploring=exploring, warmup=1)
    net = EntityTransformer(NetConfig(32, 2, facts=True), effects.table())
    rng = np.random.default_rng(3)
    return net, Collector(Games(training(rng, exploring, only), rows), net, s, rng), Learner(net, s)


def test_weights_are_the_ratio_of_policy_and_true_probability():
    _, collector, _ = learner()
    data, _ = collector.collect()
    p, w, forced = np.exp(data["before"]), data["weight"], data["forced"]
    assert forced.any() and (w <= 1 / (1 - FOLLOW) + 1e-5).all()
    np.testing.assert_allclose(w[forced], (p / ((1 - FOLLOW) * p + FOLLOW))[forced], rtol=1e-4)
    assert (np.isclose(w[~forced], 1) | np.isclose(w[~forced], 1 / (1 - FOLLOW))).all()
    _, plain, _ = learner(exploring=0.0)
    data, _ = plain.collect()
    assert (data["weight"] == 1).all() and not data["forced"].any()


def test_the_trace_is_gae_on_the_policy_and_corrects_a_plan():
    pytest.importorskip("torch")
    from dominion.selfplay.solo_learn import policy_weight, traced

    value, after, last = np.array([1.0, 2.0, 5.0]), np.array([2.0, 5.0, 4.0]), np.array([False, False, True])
    gain, target = traced(value, after, last, np.ones(3), 0.5)
    np.testing.assert_allclose(gain, [1 + 0.5 * (3 + 0.5 * -1), 3 - 0.5, -1])
    np.testing.assert_allclose(target, value + gain)
    gain, target = traced(value, after, last, np.array([1, 0, 1.0]), 0.5)
    np.testing.assert_allclose(gain, [1, 2.5, -1])  # nothing of a plan's choice reaches the decision before it
    np.testing.assert_allclose(target, [2, 2, 4])  # nor the value of where it was made

    # One state, two actions worth 0 and 1, policy .2 and .8: the plan always names the first.
    p, q, follow = np.array([0.2, 0.8]), np.array([0.0, 1.0]), FOLLOW
    truly = (1 - follow) * p + follow * np.array([1, 0])
    targets = [traced(np.array([0.3]), q[[a]], np.array([True]), p[[a]] / truly[a], 1.0)[1][0] for a in (0, 1)]
    assert truly @ targets == pytest.approx(p @ q)

    weight = policy_weight(np.array([1e-4, 1e-4, 0.05, 1.0]), np.array([1, 1, 1, 0], bool), np.array([1e-4, 1e-4, 0.05, 0.5]), np.array([1, -1, -1, 1.0]))  # fmt: skip
    np.testing.assert_allclose(weight, [0.3, 1e-4, 0.3, 1.0])


def test_an_update_learns_and_no_decision_is_lost_between_pieces():
    net, collector, learn = learner()
    before = {k: v.clone() for k, v in net.state_dict().items()}
    total = 0
    for _ in range(3):
        data, _ = collector.collect()
        held = sum(map(len, collector.held))
        total += len(data["column"])
        assert held <= 32 and all(len(h) <= 1 for h in collector.held)
        said = learn.learn(data)
        assert all(np.isfinite(v) for v in said.values())
    assert total >= 3 * 600 - 32
    assert any((before[k] != v).any() for k, v in net.state_dict().items())


def test_a_run_saves_and_goes_on(tmp_path):
    pytest.importorskip("torch")
    script = Path(__file__).parents[1] / "examples" / "train_solo.py"
    command = [sys.executable, str(script), "--out", str(tmp_path), "--width", "16", "--layers", "1", "--device", "cpu",
               "--pause", "", "--eval-every", "1", "--hours"]  # fmt: skip
    subprocess.run([*command, "0.0001"], check=True)
    first = json.loads((tmp_path / "done.json").read_text())
    subprocess.run([*command, "0.004"], check=True)
    second = json.loads((tmp_path / "done.json").read_text())
    assert first["why"] == second["why"] == "time" and second["resumed"] == 1
    assert second["update"] > first["update"] or second["decisions"] >= first["decisions"]
    updates = [json.loads(x)["update"] for x in (tmp_path / "updates.jsonl").read_text().splitlines()]
    assert updates == list(range(1, second["update"] + 1))


def test_specs_are_plain_data():
    assert dataclasses.asdict(Spec(FIRST_GAME, 1))["tag"] == 0


def test_points_are_those_of_the_engine():
    from random import Random

    from dominion import Game, layout
    from dominion.selfplay import effects_more
    from dominion.selfplay.kingdoms import BASE
    from dominion.selfplay.solo import Goal, Start, _owned, points

    r = Random(3)
    for seed in range(60):
        kingdom = ["Gardens", "Duke", "Harem", "Mill", "Nobles", *r.sample([c for c in BASE if c != "Gardens"], 5)]
        deck = [(c, r.randint(1, 4)) for c in ("Copper", "Estate", "Duchy", "Province", "Curse", "Gardens", "Duke", "Harem", "Mill", "Nobles")]
        game = Game.later(kingdom, seed, 5, (deck, [("Copper", 7), ("Estate", 3)]), [], 6)
        while game.decision is not None:
            obs = game.observe(0)[0][None]
            said, legal = int(points(layout.get(obs, "card"), _owned(obs))[0]), np.flatnonzero(game.legal_mask())
            game.step(0 if 0 in legal else int(legal[0]))
        assert said == game.result[0][0]
        assert Start(3, tuple(deck)).value(Goal()) == 6 * dict(deck)["Province"]


def test_a_trashed_province_no_longer_counts():
    from dominion.selfplay.solo import Start

    kingdom = tuple(sorted(("Chapel", *FIRST_GAME[:9])))
    chapel, province = FIRST_CARD + card_number("Chapel"), FIRST_CARD + card_number("Province")

    def burn(obs, mask):
        play = BigMoneyRule(1)(obs, mask)
        for a in (chapel, province):
            play = np.where(mask[:, a], a, play)
        return play

    start = Start(9, (("Gold", 8), ("Province", 3), ("Chapel", 4)))
    lost = []
    for e in evaluate(burn, [Spec(kingdom, s, None, 0, start) for s in range(30)]):
        own, came = (d.get(card_number("Province"), 0) for d in (e.owned, e.gained))
        assert e.worth == 6 * own and e.reached == (own >= 4)
        lost.append((3 + came - own, e.reached))
    assert any(n for n, reached in lost if not reached)  # four gained in all, and not four left
