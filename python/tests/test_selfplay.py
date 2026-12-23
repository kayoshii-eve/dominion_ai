"""The shared base of the two self-play ways (dominion.selfplay): kingdoms, tokens and network."""

import dataclasses

import numpy as np
import pytest

torch = pytest.importorskip("torch", reason="PyTorch is in the dependency group learn: uv sync --group learn")

import dominion  # noqa: E402
from dominion import layout  # noqa: E402
from dominion.selfplay import effects, kingdoms, net, tokens  # noqa: E402
from dominion.selfplay.collect import CARD_PLANS, GAME_PLANS, LAP_PLANS, LAPS, TURN_CAP  # noqa: E402

TINY = net.NetConfig(width=32, layers=2, heads=2, feed=64)


@pytest.fixture(scope="module")
def rows():
    """Rows of 16 random training kingdoms, 60 uniform decisions into each game."""
    split, rng = kingdoms.split(), np.random.default_rng(3)
    policy = dominion.policies.Uniform(3)
    obs, mask = [], []
    for seed in range(16):
        env = dominion.VecEnv(2, seed, kingdom=split.draw(rng))
        batch = env.reset()
        for _ in range(60):
            batch = env.step(policy(batch.obs, batch.mask))
            obs.append(batch.obs)
            mask.append(batch.mask)
    return np.concatenate(obs), np.concatenate(mask)


def model(**switches):
    torch.manual_seed(1)
    cards = np.array([dominion.card_number(c) for c in (*kingdoms.BASE, *kingdoms.BASICS)])
    return net.EntityTransformer(dataclasses.replace(TINY, **switches), cards, effects.rows(cards)).eval()


def loud(m):
    """An untrained network answers nearly evenly; larger last weights show what its answer depends on."""
    with torch.no_grad():
        m.score[-1].weight *= 100
    return m


def with_effects(t, *effects_):
    """``t`` with the same effects at every decision, each ``(kind, card, about, moment, depth)``."""
    n, number = len(t.card), dominion.card_number

    def each(values):
        return np.tile(np.array(values, np.int64), (n, 1))

    numbers = np.zeros((n, len(effects_), len(tokens.EFFECT_NUMBERS)), np.float32)
    numbers[:, :, tokens.EFFECT_NUMBERS.index("times")] = 0.1
    return t._replace(
        effect_kind=each([tokens.EFFECT_KINDS.index(k) for k, *_ in effects_]),
        effect_card=each([number(c) for _, c, *_ in effects_]),
        effect_about=each([number(a) if a else tokens.NO_CARD for _, _, a, *_ in effects_]),
        effect_moment=each([tokens.MOMENTS.index(m) if m else -1 for *_, m, _ in effects_]),
        effect_depth=each([d for *_, d in effects_]),
        effect_numbers=numbers,
    )


def test_the_split_keeps_its_kingdoms_out_of_training():
    split = kingdoms.split()
    rng = np.random.default_rng(1)
    drawn = {split.draw(rng) for _ in range(2000)}
    assert len(set(split.new_sets)) == len(set(split.new_cards)) == 100
    assert not drawn & set(split.new_sets)
    assert not {c for k in drawn for c in k} & set(kingdoms.HELD_OUT_CARDS)
    assert all(len(set(k)) == 10 and len(set(k) & set(kingdoms.HELD_OUT_CARDS)) == 2 for k in split.new_cards)
    assert kingdoms.split() == split


def test_an_untrained_network_answers_a_batch_of_kingdoms_with_legal_actions_only(rows):
    obs, mask = rows
    t = tokens.tokenize(obs, mask, TURN_CAP)
    with torch.no_grad():
        out = model()(net.to_torch(t))
    p = out.policy.exp().numpy()
    assert np.isfinite(out.value().numpy()).all() and np.isfinite(out.margin.numpy()).all()
    np.testing.assert_allclose(p.sum(1), 1, atol=1e-5)
    assert (p[t.action < 0] == 0).all() and (p[t.action >= 0] > 0).all()
    r, a = np.nonzero(t.action >= 0)
    named = np.zeros_like(mask)
    named[r, t.action[r, a]] = True
    np.testing.assert_array_equal(named, mask)


def test_a_card_action_points_to_its_own_card(rows):
    obs, mask = rows
    t = tokens.tokenize(obs, mask, TURN_CAP)
    r, a = np.nonzero(t.action >= dominion.FIRST_CARD)
    np.testing.assert_array_equal(
        t.card[r, t.target[r, a] - tokens.GLOBALS], t.action[r, a] - dominion.FIRST_CARD
    )
    assert (t.target[(t.action >= 0) & (t.action < dominion.FIRST_CARD)] == tokens.DECISION).all()


def test_the_answer_does_not_depend_on_the_order_of_the_card_tokens(rows):
    obs, mask = rows
    t = tokens.tokenize(obs, mask, TURN_CAP)
    order = np.random.default_rng(2).permutation(t.card.shape[1])
    back = np.concatenate([np.arange(tokens.GLOBALS), tokens.GLOBALS + np.argsort(order)])
    moved = t._replace(
        card=t.card[:, order], card_numbers=t.card_numbers[:, order], present=t.present[:, order], target=back[t.target]
    )
    m = model()
    with torch.no_grad():
        a, b = m(net.to_torch(t)), m(net.to_torch(moved))
    legal = t.action >= 0
    np.testing.assert_allclose(a.policy.numpy()[legal], b.policy.numpy()[legal], atol=1e-4)
    np.testing.assert_allclose(a.margin.numpy(), b.margin.numpy(), atol=1e-4)


def test_padding_does_not_change_an_answer(rows):
    obs, mask = rows
    t = tokens.tokenize(obs, mask, TURN_CAP)
    n, more = len(obs), 5
    padded = t._replace(
        card=np.concatenate([t.card, np.full((n, more), tokens.NO_CARD)], 1),
        card_numbers=np.pad(t.card_numbers, ((0, 0), (0, more), (0, 0)), constant_values=9),
        present=np.pad(t.present, ((0, 0), (0, more))),
        action=np.pad(t.action, ((0, 0), (0, more)), constant_values=-1),
        target=np.pad(t.target, ((0, 0), (0, more)), constant_values=tokens.DECISION),
    )
    m = model()
    with torch.no_grad():
        a, b = m(net.to_torch(t)), m(net.to_torch(padded))
    legal = t.action >= 0
    np.testing.assert_allclose(a.policy.numpy()[legal], b.policy.numpy()[:, :-more][legal], atol=1e-4)
    np.testing.assert_allclose(a.margin.numpy(), b.margin.numpy(), atol=1e-4)


def test_the_tokens_count_every_card_of_both_players_and_name_the_known_deck_positions(rows):
    obs, mask = rows
    t = tokens.tokenize(obs, mask, TURN_CAP)
    column = tokens.CARD_NUMBERS.index
    me = layout.get(obs, "viewer").astype(int)
    size = layout.get(obs, "size")
    for who, seat in (("me", me), ("other", 1 - me)):
        mine = [i for i, z in enumerate(layout.ZONES) if z[-1] in "01" and z != "trash"]
        total = np.array([sum(size[j, i] for i in mine if layout.ZONES[i][-1] == str(s)) for j, s in enumerate(seat)])
        np.testing.assert_allclose(t.card_numbers[:, :, column(f"{who}_owned")].sum(1) * 10, total, atol=1e-3)
        for depth in range(tokens.LOOK):
            position = layout.get(obs, "deck_position")[np.arange(len(obs)), seat, depth]
            named = t.card_numbers[:, :, column(f"{who}_deck_{depth}")]
            np.testing.assert_array_equal(named.sum(1), position >= 0)
            seen = position >= 0
            np.testing.assert_array_equal(t.card[seen, named[seen].argmax(1)], position[seen])
    assert t.card_numbers[:, :, column("me_deck_0")].any()


def test_a_card_without_a_row_of_effects_makes_the_answer_nan_and_not_a_guess(rows):
    obs, mask = rows
    t = tokens.tokenize(obs, mask, TURN_CAP)
    m = model()
    village = dominion.card_number("Village")
    m.effects[village] = torch.nan
    with torch.no_grad():
        value = m(net.to_torch(t)).value().numpy()
    has = (t.card == village).any(1)
    assert has.any() and not has.all()
    np.testing.assert_array_equal(np.isnan(value), has)


def test_the_opening_row_reads_as_the_opening_of_the_game():
    batch = dominion.VecEnv(4, 1, kingdom=kingdoms.split().new_sets[0]).reset()
    t = tokens.tokenize(batch.obs, batch.mask, TURN_CAP)
    player = dict(zip(tokens.PLAYER_NUMBERS, np.moveaxis(t.player_numbers, 2, 0)))
    turn = dict(zip(tokens.TURN_NUMBERS, t.turn_numbers.T))
    np.testing.assert_allclose(player["owned"], 1.0)
    np.testing.assert_allclose(player["points"], 0.3)
    np.testing.assert_allclose(player["hand"], 0.5)
    np.testing.assert_allclose(turn["provinces"], 0.8)
    np.testing.assert_allclose(turn["own_turn"], 0.1)
    np.testing.assert_allclose(turn["turns_to_cap"], (TURN_CAP - 1) / 100)
    assert (turn["empty_piles"] == 0).all() and (turn["mine"] == 1).all()


def test_the_effects_are_told_apart_by_their_depth_and_not_by_their_place_in_the_array(rows):
    t = tokens.tokenize(*(a[:64] for a in rows), TURN_CAP)
    again = ("again", "Village", None, None)
    window = ("window", "Moat", "Witch", "attack_played")
    m = loud(model())

    def policy(*effects_):
        with torch.no_grad():
            return m(net.to_torch(with_effects(t, *effects_))).policy.exp().numpy()

    first = policy((*window, 0), (*again, 1))
    np.testing.assert_allclose(first, policy((*again, 1), (*window, 0)), atol=1e-4)
    assert np.abs(first - policy((*window, 1), (*again, 0))).max() > 1e-3
    assert np.abs(first - policy((*window, 0))).max() > 1e-3
    more = with_effects(t, (*window, 0), (*again, 1), (*again, 2))
    more.effect_kind[:, 2] = -1
    with torch.no_grad():
        np.testing.assert_allclose(first, m(net.to_torch(more)).policy.exp().numpy(), atol=1e-4)


def test_an_action_can_point_to_an_effect_so_two_effects_of_one_card_are_two_answers(rows):
    t = tokens.tokenize(*(a[:8] for a in rows), TURN_CAP)
    t = with_effects(t, ("waits", "Merchant", None, "played", -1), ("waits", "Merchant", None, "turn_end", -1))
    first = tokens.GLOBALS + t.card.shape[1]
    merchant = dominion.FIRST_CARD + dominion.card_number("Merchant")
    two = t._replace(action=np.full((8, 2), merchant), target=np.tile([first, first + 1], (8, 1)))
    with torch.no_grad():
        p = loud(model())(net.to_torch(two)).policy.exp().numpy()
    assert np.abs(p[:, 0] - p[:, 1]).min() > 1e-3


def test_the_switch_plan_adds_predictions_and_says_whether_they_move_the_rest_of_the_network(rows):
    t = net.to_torch(tokens.tokenize(*(a[:64] for a in rows), TURN_CAP))
    n, k = t.card.shape
    assert model()(t).plan is None
    for switch in ("read", "shape"):
        m = model(plan=switch, memo=2, memo_layers=1)
        out = m(t)
        for plan in (out.plan, out.memo_plan):
            assert {name: x.shape for name, x in plan.laps.items()} == {c: (n, LAPS, s) for c, s in LAP_PLANS.items()}
            assert {name: x.shape for name, x in plan.game.items()} == {c: (n, s) for c, s in GAME_PLANS.items()}
            assert {name: x.shape for name, x in plan.cards.items()} == {c: (n, k, s) for c, s in CARD_PLANS.items()}
            m.zero_grad()
            sum(x.square().mean() for part in plan for x in part.values()).backward(retain_graph=True)
            moved = {name.split(".")[0] for name, p in m.named_parameters() if p.grad is not None and p.grad.any()}
            assert moved & {"plan", "memo_plan"}
            assert bool(moved - {"plan", "memo_plan"}) == (switch == "shape")
    with pytest.raises(ValueError, match="none, read or shape"):
        model(plan="on")


def test_the_memo_is_one_view_of_the_start_and_later_decisions_read_it():
    split = kingdoms.split()
    m = loud(model(memo=3, memo_layers=2))
    policy = dominion.policies.Uniform(5)
    env = dominion.VecEnv(1, 1, kingdom=split.new_sets[0])
    batch, memos = env.reset(), {0: [], 1: []}
    with torch.no_grad():
        for _ in range(60):
            t = net.to_torch(tokens.tokenize(batch.obs, batch.mask, TURN_CAP))
            memo = m.think(t)
            memos[int(batch.seat[0])].append(memo.numpy())
            np.testing.assert_array_equal(m(t).policy.numpy(), m(t, memo).policy.numpy())
            batch = env.step(policy(batch.obs, batch.mask))
        for seen in memos.values():
            assert len(seen) > 5
            for memo in seen[1:]:
                np.testing.assert_allclose(memo, seen[0], atol=1e-5)
        assert np.abs(memos[0][0] - memos[1][0]).max() > 1e-4
        assert np.abs(m.think(t._replace(split=t.split + 3)).numpy() - m.think(t).numpy()).max() > 1e-4
        other = m(t, torch.randn(1, 3, TINY.width)).policy.exp().numpy()
        assert np.abs(other - m(t).policy.exp().numpy()).max() > 1e-3
