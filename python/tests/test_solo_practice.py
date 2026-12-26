from dataclasses import replace

import numpy as np
import pytest

torch = pytest.importorskip("torch")
from dominion.selfplay.kingdoms import BASE, _ten  # noqa: E402
from dominion.selfplay.net import NetConfig  # noqa: E402
from dominion.selfplay.solo import CAP, Games, Spec, evaluate  # noqa: E402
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


def test_midgame_starts_play_on_to_the_points():
    rng, specs = np.random.default_rng(1), []
    while len(specs) < 40:
        k = _ten(rng, BASE)
        specs.append(Spec(k, len(specs), None, 0, middle(rng, k, 10)))
    net = Net(NetConfig(16, 1, facts=True))
    ended = evaluate(policy_of(net, rng), specs)
    assert all(e.turns >= 10 and e.worth >= 0 for e, s in zip(ended, specs))
    assert any(e.reached and s.start.value(s.goal) for e, s in zip(ended, specs))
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


def test_the_trash_rule_takes_estates_and_coppers_but_leaves_money():
    from dominion import FIRST_CARD, STOP, card_number, layout
    from dominion.selfplay.solo import Start
    from dominion.selfplay.solo_practice import trash_rule

    kingdom = tuple(sorted(("Chapel", "Sentry", "Village", "Smithy", "Moat", "Mine", "Militia", "Workshop", "Market", "Remodel")))
    rng = np.random.default_rng(0)

    def end(deck):
        """Plays everything, buys nothing, trashes by the rule; the cards left after six turns."""
        g = Games(iter([Spec(kingdom, 3, None, 0, Start(2, deck))]), 1)
        while not len(g.rows) or layout.get(g.obs, "turn_number")[0] < 16:
            if not len(g.rows):
                g.step(np.zeros(0, np.int64))
                continue
            obs, mask = g.obs[0], g.mask[0]
            told = trash_rule(obs, mask)
            buying = layout.get(obs, "asker_kind") == 0 and layout.get(obs, "asker") == layout.PHASES.index("buy")
            legal = np.flatnonzero(mask)
            cards = legal[legal >= FIRST_CARD]
            free = STOP if mask[STOP] and (buying or not len(cards) or layout.get(obs, "asker_kind") == 1) else rng.choice(legal if not len(cards) else cards)
            g.step(np.array([told if told >= 0 else free]))
        obs = g.obs[0]
        own = layout.get(obs, "known")[[layout.ZONES.index(f"{z}0") for z in ("hand", "deck", "discard", "in_play")]].sum(0) + layout.get(obs, "unknown") * 0
        return {int(c): int(n) for c, n in zip(layout.get(obs, "card"), own) if c >= 0 and n}

    left = end((("Copper", 7), ("Estate", 3), ("Chapel", 1)))
    assert left.get(card_number("Estate"), 0) == 0 and left[card_number("Copper")] == 4
    rich = end((("Copper", 7), ("Estate", 3), ("Chapel", 2), ("Gold", 3)))
    assert rich.get(card_number("Copper"), 0) <= 1 and rich[card_number("Gold")] == 3
    sentry = end((("Copper", 7), ("Estate", 3), ("Sentry", 4)))
    assert sentry.get(card_number("Estate"), 0) == 0 and sentry[card_number("Copper")] >= 4


def test_what_the_rule_chose_is_copied_and_fades():
    rng, net = np.random.default_rng(2), Net(NetConfig(16, 1, facts=True))
    s = Settings(rows=32, decisions=600, minibatch=200, ruled=(100.0, 200.0))
    c = Collector(Games(source(rng, [0.0]), 32), net, s, rng)
    data, _ = c.collect()
    assert data["ruled"].any() and np.isfinite(list(Learner(net, s).learn(data).values())).all()
    c.seen = 300.0
    c.held = [[] for _ in c.held]
    assert not c.collect()[0]["ruled"].any()


def test_a_net_with_a_standing_rule_plays_by_it():
    from dominion.selfplay.solo_practice import trash_rule

    net = Net(NetConfig(16, 1, facts=True))
    net.always = trash_rule
    policy, games, told = policy_of(net, np.random.default_rng(3)), Games(source(np.random.default_rng(4), [0.0]), 32), 0
    for _ in range(300):
        if len(games.rows):
            obs, mask = games.obs, games.mask
            taken = policy(obs, mask)
            for o, m, a in zip(obs, mask, taken):
                want = trash_rule(o, m)
                assert m[a] and (want < 0 or a == want)
                told += want >= 0
        else:
            taken = np.zeros(0, np.int64)
        games.step(taken)
    assert told > 20


def test_a_minibatch_in_pieces_learns_the_same():
    torch.manual_seed(5)
    rng, s = np.random.default_rng(5), Settings(rows=32, decisions=600, minibatch=256, epochs=1)
    net = Net(NetConfig(16, 1, facts=True))
    data, _ = Collector(Games(source(rng, [0.0]), 32), net, s, rng).collect()
    said = []
    for piece in (256, 100):
        twin = Net(NetConfig(16, 1, facts=True))
        twin.load_state_dict(net.state_dict())
        torch.manual_seed(6)
        said.append((Learner(twin, replace(s, piece=piece)).learn(data), twin.state_dict()))
    assert all(np.isclose(said[0][0][k], said[1][0][k], atol=1e-4) for k in said[0][0])
    assert all(torch.allclose(a, b, atol=1e-5) for a, b in zip(said[0][1].values(), said[1][1].values()))


def test_every_goal_is_reached_as_it_says_and_the_network_is_told():
    from dominion import card_number
    from dominion.bots import BigMoneyRule
    from dominion.selfplay.solo import PILES, PILES_AHEAD, POINTS, PROVINCES, Goal
    from dominion.selfplay.solo_practice import goal_games
    from dominion.selfplay.tokens import SCENE_NUMBERS, tokenize

    money = BigMoneyRule(1)
    cheap = [8 + 1 + card_number(c) for c in ("Estate", "Cellar", "Chapel", "Moat", "Village", "Workshop", "Copper")]

    def buyer(obs, mask):
        from dominion import layout

        out = money(obs, mask)
        buying = (layout.get(obs, "asker_kind") == 0) & (layout.get(obs, "asker") == layout.PHASES.index("buy"))
        for a in reversed(cheap):
            out = np.where(buying & mask[:, a], a, out)
        return out

    games = goal_games(40)
    for name, specs in games.items():
        ended = evaluate(buyer if "piles" in name else money, specs)
        for e in ended:
            g = e.spec.goal
            if not e.reached:
                assert e.turns == CAP and e.result < -30
                continue
            assert e.result <= -e.turns + 2 and (g.kind == PILES or e.worth >= g.need)
            if g.kind == PROVINCES:
                assert e.owned[card_number("Province")] * 6 >= g.need
            if g.kind in (PILES, POINTS):
                assert e.bonus.small == e.bonus.share == 0
        share = np.mean([e.reached for e in ended])
        assert share == 1 if name.startswith(("provinces 2", "provinces 4", "points 24")) else share > 0 or "ahead" in name or "with" in name, name
    rows = Games(iter(sum((s[:3] for s in games.values()), [])), 24)
    told = tokenize(rows.obs, rows.mask).scene_numbers[:, len(SCENE_NUMBERS) :]
    kinds = [s.goal.kind for s in rows.spec]
    assert told[:, :4].argmax(1).tolist() == kinds and (told[:, :4].sum(1) == 1).all()
    for row, s in zip(told, rows.spec):
        assert np.isclose(row[4], s.goal.need / 48) and (row[6] < 24 / 24) == (s.goal.kind in (PILES, PILES_AHEAD))
    net = Net(NetConfig(16, 1, facts=True), None, True)
    seen = {next(source(np.random.default_rng(i), [1e9], goals=True)).goal for i in range(200)}
    assert {g.kind for g in seen} == {0, 1, 2, 3} and Goal(PROVINCES, 48) in seen
    rng, s = np.random.default_rng(2), Settings(rows=32, decisions=600, minibatch=200)
    data, _ = Collector(Games(source(rng, [0.0], goals=True), 32), net, s, rng).collect()
    was = net.goal.weight.detach().clone()
    Learner(net, s).learn(data)
    assert (net.goal.weight != was).any()


def test_the_last_province_is_no_three_piles():
    from dominion import card_number
    from dominion.bots import BigMoneyRule
    from dominion.selfplay.solo_practice import goal_games

    for e in evaluate(BigMoneyRule(1), goal_games(20)["piles with 12"]):
        assert e.owned[card_number("Province")] == 8 and not e.reached


def test_a_goal_row_leaves_the_board_alone_and_learns_the_ends():
    from dominion.selfplay.solo import CAP
    from dominion.selfplay.solo_practice import ENDS, GoalNet, end_class, goal_games
    from dominion.selfplay.solo_learn import widened
    from dominion.selfplay.tokens import SCENE_NUMBERS, Tokens, tokenize

    torch.manual_seed(3)
    rng, net = np.random.default_rng(3), GoalNet(NetConfig(16, 2, facts=True))
    games = Games(source(rng, [0.0], goals=True), 32)
    t = Tokens(*map(torch.from_numpy, widened(tokenize(games.obs, games.mask))))
    kept = []
    net.norm.register_forward_hook(lambda _, __, out: kept.append(out.detach()))
    net(t)
    other = t.scene_numbers.clone()
    other[:, len(SCENE_NUMBERS) :] = 1
    net(t._replace(scene_numbers=other))
    assert torch.allclose(kept[0][:, :-1], kept[1][:, :-1], atol=1e-6) and not torch.allclose(kept[0][:, -1], kept[1][:, -1])
    collector, learner, losses = Collector(games, net, s := Settings(rows=32, decisions=1500, minibatch=256, warmup=1, rate=3e-3), rng), Learner(net, s := replace(s, slower=(9e9, 1))), []
    for _ in range(12):
        data, ended = collector.collect()
        if data["past"]:
            assert len(data["past"][1]) >= len([e for e in ended if e.turns > 1]) * 0.9
        losses.append(learner.learn(data)["ends"])
    said = [x for x in losses if x]
    assert len(said) > 5 and said[-1] < said[0] - 0.5
    money = __import__("dominion.bots", fromlist=["BigMoneyRule"]).BigMoneyRule(1)
    for name, how in (("provinces 4", 1), ("provinces 8", 2), ("points 24", 1)):
        for e in evaluate(money, goal_games(5)[name]):
            assert e.end == how and end_class(e) == (how - 1) * CAP + e.turns < ENDS


def test_openings_are_what_the_first_two_turns_could_buy():
    from dominion.selfplay.solo_practice import _COST, opening

    rng, seen = np.random.default_rng(4), set()
    for _ in range(600):
        k = _ten(rng, BASE)
        s = opening(rng, k)
        bought = [c for c, n in s.deck for _ in range(n)][10:]
        assert s.turn == 3 and dict(s.deck)["Copper"] == 7 and len(bought) <= 2 and set(bought) <= {*k, "Silver"}
        assert sum(_COST[c] for c in bought) <= 7 and max((_COST[c] for c in bought), default=0) <= 5
        seen |= set(bought)
    assert "Chapel" in seen and len(seen) > 20
    specs = source(np.random.default_rng(5), [1e9], goals=True, openings=0.25)
    share = np.mean([s.start is not None and s.start.turn == 3 and sum(n for _, n in s.start.deck) in (10, 11, 12) for s in (next(specs) for _ in range(800))])
    assert 0.2 < share < 0.36
    specs = source(np.random.default_rng(5), [90.0], goals=True, openings=1.0, fade=(10, 80))
    assert np.mean([s.start is not None and s.start.turn == 3 for s in (next(specs) for _ in range(300))]) < 0.15


def test_a_better_deck_is_credited_to_what_made_it():
    from dominion.selfplay.solo import PILES, Goal, Start
    from dominion.selfplay.solo_practice import credit, power_left
    from dominion.selfplay.solo_power import NAMES, Power, coins

    said = credit(np.array([7.5, 7.5, 7.0, 6.0]), np.array([3, 3, 3, 5]), 5.0, 0.5)
    assert np.allclose(said, [0.0 + 0.5 * (0.5 + 0.5 * 1.0), 0.5 + 0.5 * 1.0, 1.0, 1.0])
    deck = dict(Copper=7, Estate=3, Silver=2)
    kingdom = ("Chapel", "Village", "Smithy", "Workshop", "Market", "Festival", "Laboratory", "Militia", "Moat", "Cellar")
    thin = {"Copper": 7, "Silver": 2}
    assert coins(kingdom, deck, 200) + 0.8 < coins(kingdom, thin, 200) and coins(kingdom, {"Silver": 2, "Chapel": 1}, 50) < 4.5

    class Money(Power):
        def turns(self, count, short):
            return short / 6 * 8 / np.maximum(5 * (count[:, 0] + 2 * count[:, 1] + 3 * count[:, 2]) / count.sum(1), 1)

    start = Start(3, (("Copper", 7), ("Estate", 3), ("Chapel", 6)))
    from dominion import FIRST_CARD, card_number, layout

    games = Games(iter([Spec(tuple(sorted(kingdom)), 5, None, 0, start, g) for g in (Goal(), Goal(PILES, 0))]), 2)
    chapel, estate = FIRST_CARD + card_number("Chapel"), FIRST_CARD + card_number("Estate")
    before = power_left(Money(), games.obs)
    assert before[0] > 0 and before[1] == 0
    games.step(np.array([chapel, chapel]))
    asked = power_left(Money(), games.obs)[0]
    assert np.isclose(asked, before[0])
    if games.mask[0, estate]:
        games.step(np.array([estate if m[estate] else 0 if m[0] else int(np.flatnonzero(m)[0]) for m in games.mask]))
        if len(games.rows) and layout.get(games.obs, "asker_kind")[0] == 1:
            assert power_left(Money(), games.obs)[0] < asked  # chosen for the trash, it no longer weighs
    assert NAMES[:3] == ("Copper", "Silver", "Gold")
    rng, net = np.random.default_rng(2), Net(NetConfig(16, 1, facts=True), None, True)
    runs = []
    for power, w in ((None, 0.0), (Money(), 0.5)):
        torch.manual_seed(1)
        s = Settings(rows=32, decisions=600, minibatch=200, power=w)
        data, _ = Collector(Games(source(np.random.default_rng(2), [1e9], goals=True), 32), net, s, np.random.default_rng(3), power).collect()
        runs.append(data)
    assert np.allclose(runs[0]["target"], runs[1]["target"]) and not np.allclose(runs[0]["gain"], runs[1]["gain"])


def test_lessons_are_learnt_first_and_the_value_judges_before_the_policy_moves(tmp_path):
    from dominion.bots import BigSmithy
    from dominion.selfplay.solo import FIRST_GAME
    from dominion.selfplay.solo_practice import GoalNet, lessons, mimic

    teacher, rows = BigSmithy(1), []
    games = Games(iter([Spec(FIRST_GAME, i) for i in range(16)]), 16)
    for _ in range(400):
        if not games.live.any():
            break
        obs, mask = games.batch.obs[games.rows].copy(), games.mask
        act = teacher(obs, mask) if len(obs) else np.zeros(0, np.int64)
        rows += [(o, m, a) for o, m, a in zip(obs, mask, act) if m.sum() > 1]
        games.step(act)
    o, m, a = (np.array(x) for x in zip(*rows))
    np.savez(tmp_path / "l.npz", obs=o, mask=m, action=a)
    taught = lessons(tmp_path / "l.npz")
    assert (taught[0].action[np.arange(len(taught[1])), taught[1]] >= 0).all() and len(taught[1]) < len(a)
    torch.manual_seed(1)
    net = GoalNet(NetConfig(32, 2, facts=True))
    assert mimic(net, taught, 12) > 0.85
    rng = np.random.default_rng(2)
    s = Settings(rows=32, decisions=600, minibatch=200, mimic=0.0, judge_first=100.0, warmup=1)
    data, _ = Collector(Games(source(rng, [0.0], goals=True), 32), net, s, rng).collect()
    learner = Learner(net, s, taught)
    was = {k: v.clone() for k, v in net.state_dict().items()}
    learner.learn(data)
    now = net.state_dict()
    assert (now["win.weight"] != was["win.weight"]).any()
    assert torch.allclose(now["card_mlp.2.weight"], was["card_mlp.2.weight"], atol=1e-4)  # weight decay alone
    learner.seen = 200.0
    learner.learn(data)
    assert not torch.allclose(net.state_dict()["card_mlp.2.weight"], was["card_mlp.2.weight"], atol=1e-4)
