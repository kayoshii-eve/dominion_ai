"""The shared base of the two self-play ways (dominion.selfplay): kingdoms, tokens and network."""

import importlib.util
import sys
from pathlib import Path

import numpy as np
import pytest

torch = pytest.importorskip("torch", reason="PyTorch is in the dependency group learn: uv sync --group learn")

import dominion  # noqa: E402
from dominion import FIRST_CARD, STOP, card_number, layout  # noqa: E402
from dominion.selfplay import effects, kingdoms, net, tokens  # noqa: E402

TINY = net.NetConfig(width=32, layers=2)
CARD = tokens.CARD_NUMBERS.index
SCENE = tokens.SCENE_NUMBERS.index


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


def model(config=TINY, readouts=True):
    """A network of fixed weights. A new one reads nothing yet, so with ``readouts`` its readouts are
    drawn too: what it answers then depends on its input."""
    torch.manual_seed(1)
    m = net.EntityTransformer(config).eval()
    if readouts:
        for readout in (m.card_score, m.mode_scores, m.win):
            torch.nn.init.normal_(readout.weight, std=0.3)
    return m


def answer(m, t):
    with torch.no_grad():
        return m(net.to_torch(t))


def test_the_split_keeps_its_kingdoms_out_of_training():
    split = kingdoms.split()
    rng = np.random.default_rng(1)
    drawn = {split.draw(rng) for _ in range(2000)}
    assert len(set(split.new_sets)) == len(set(split.new_cards)) == 100
    assert not drawn & set(split.new_sets)
    assert not {c for k in drawn for c in k} & set(kingdoms.HELD_OUT_CARDS)
    assert all(len(set(k)) == 10 and len(set(k) & set(kingdoms.HELD_OUT_CARDS)) == 2 for k in split.new_cards)
    assert kingdoms.split() == split


def test_an_untrained_network_plays_every_legal_action_alike_and_values_every_row_at_0(rows):
    obs, mask = rows
    t = tokens.tokenize(obs, mask)
    out = answer(model(readouts=False), t)
    legal = t.action >= 0
    share = legal / legal.sum(1, keepdims=True)
    np.testing.assert_allclose(out.policy.exp().numpy(), share, atol=1e-6)
    assert (out.value().numpy() == 0).all()
    assert len(set(legal.sum(1))) > 3, "rows of one width would not tell a padded column from a legal one"


def test_only_the_legal_actions_of_a_row_have_a_share(rows):
    obs, mask = rows
    t = tokens.tokenize(obs, mask)
    p = answer(model(), t).policy.exp().numpy()
    np.testing.assert_allclose(p.sum(1), 1, atol=1e-5)
    assert (p[t.action < 0] == 0).all() and (p[t.action >= 0] > 0).all()
    r, a = np.nonzero(t.action >= 0)
    named = np.zeros_like(mask)
    named[r, t.action[r, a]] = True
    np.testing.assert_array_equal(named, mask)


def test_an_action_that_names_a_card_reads_that_card_s_row(rows):
    obs, mask = rows
    t = tokens.tokenize(obs, mask)
    r, a = np.nonzero(t.action >= FIRST_CARD)
    np.testing.assert_array_equal(t.card[r, t.read[r, a] - FIRST_CARD], t.action[r, a] - FIRST_CARD)

    # Without attention a row's score comes from that row alone: other numbers in the row of one
    # legal card move its action against every other action and nothing else.
    m = model(net.NetConfig(width=32, layers=0))
    j = np.argmax((t.action >= FIRST_CARD).any(1) & ((t.action >= 0).sum(1) > 2))
    one = tokens.Tokens(*(x[j : j + 1] for x in t))
    named = int(np.argmax(one.action[0] >= FIRST_CARD))
    numbers = one.card_numbers.copy()
    numbers[0, one.read[0, named] - FIRST_CARD] += 1
    a, b = answer(m, one), answer(m, one._replace(card_numbers=numbers))
    moved = (b.policy - a.policy).numpy()[0][one.action[0] >= 0]
    others = np.delete(moved, named)
    np.testing.assert_allclose(others, others[0], atol=1e-6)
    assert abs(moved[named] - others[0]) > 1e-3
    assert a.win == b.win


def test_the_answer_does_not_depend_on_the_order_of_the_card_rows(rows):
    obs, mask = rows
    t = tokens.tokenize(obs, mask)
    order = np.random.default_rng(2).permutation(t.card.shape[1])
    place = np.argsort(order)
    moved = t._replace(
        card=t.card[:, order],
        card_numbers=t.card_numbers[:, order],
        read=np.where(t.read >= FIRST_CARD, FIRST_CARD + place[np.maximum(t.read - FIRST_CARD, 0)], t.read),
    )
    m = model().double()
    double = lambda x: x._replace(card_numbers=x.card_numbers.astype(float), scene_numbers=x.scene_numbers.astype(float))
    a, b = answer(m, double(t)), answer(m, double(moved))
    legal = t.action >= 0
    np.testing.assert_allclose(a.policy.numpy()[legal], b.policy.numpy()[legal], rtol=0, atol=1e-6)
    np.testing.assert_allclose(a.win.numpy(), b.win.numpy(), rtol=0, atol=1e-6)


def test_padding_does_not_change_an_answer(rows):
    obs, mask = rows
    t = tokens.tokenize(obs, mask)
    n, more = len(obs), 5
    padded = t._replace(
        card=np.concatenate([t.card, np.full((n, more), tokens.NO_CARD)], 1),
        card_numbers=np.pad(t.card_numbers, ((0, 0), (0, more), (0, 0)), constant_values=9),
        action=np.pad(t.action, ((0, 0), (0, more)), constant_values=-1),
        read=np.pad(t.read, ((0, 0), (0, more))),
    )
    m = model()
    a, b = answer(m, t), answer(m, padded)
    legal = t.action >= 0
    np.testing.assert_allclose(a.policy.numpy()[legal], b.policy.numpy()[:, :-more][legal], atol=1e-5)
    np.testing.assert_allclose(a.win.numpy(), b.win.numpy(), atol=1e-5)
    assert (b.policy.numpy()[:, -more:] == -np.inf).all()


def test_two_states_a_player_cannot_tell_apart_give_the_same_tokens():
    split, rng = kingdoms.split(), np.random.default_rng(5)
    differed = 0
    for seed in range(8):
        game = dominion.Game(list(split.draw(rng)), seed, turn_limit=200)
        policy = dominion.policies.Uniform(seed)
        for step in range(120):
            if game.over:
                break
            me = game.decision[0]
            obs, mask = game.observe(me)
            if step % 10 == 0:
                twin = game.determinize(me, 100 * seed + step)
                differed += bool((twin.observe(1 - me)[0] != game.observe(1 - me)[0]).any())
                theirs, its_mask = twin.observe(me)
                for a, b in zip(tokens.tokenize(obs[None], mask[None]), tokens.tokenize(theirs[None], its_mask[None])):
                    assert a.tobytes() == b.tobytes()
            game.step(int(policy(obs[None], mask[None])[0]))
    assert differed > 20, "the two states have to differ for the player across the table"


def test_the_card_rows_count_every_card_of_both_players_and_name_the_known_deck_positions(rows):
    obs, mask = rows
    t = tokens.tokenize(obs, mask)
    me = layout.get(obs, "viewer").astype(int)
    size = layout.get(obs, "size")
    places = ("hand", "deck", "discard", "in_play", "aside")
    for who, seat in (("me", me), ("other", 1 - me)):
        total = np.array([sum(size[j, layout.ZONES.index(f"{z}{s}")] for z in places) for j, s in enumerate(seat)])
        counted = sum(t.card_numbers[:, :, CARD(f"{who}_{z}")] for z in places)
        if who == "other":
            counted = counted + t.card_numbers[:, :, CARD("other_unknown")]
        np.testing.assert_allclose(counted.sum(1) * 10, total, atol=1e-3)
        for depth in range(tokens.LOOK):
            position = layout.get(obs, "deck_position")[np.arange(len(obs)), seat, depth]
            named = t.card_numbers[:, :, CARD(f"{who}_deck_{depth}")]
            np.testing.assert_array_equal(named.sum(1), position >= 0)
            seen = position >= 0
            np.testing.assert_array_equal(t.card[seen, named[seen].argmax(1)], position[seen])
    assert t.card_numbers[:, :, CARD("me_deck_0")].any()


def test_a_known_card_deep_in_a_deck_is_told_by_its_position():
    batch = dominion.VecEnv(1, 1, kingdom=kingdoms.split().new_sets[0]).reset()
    obs = batch.obs.copy()
    me = int(layout.get(obs, "viewer")[0])
    copper, estate = dominion.card_number("Copper"), dominion.card_number("Estate")
    decks = layout.get(obs, "deck_position")
    decks[0, me, :10] = -1
    decks[0, me, [5, 7]] = copper  # the 6th and the 8th card from the top
    decks[0, me, 6] = estate
    for z in ("deck0", "deck1"):
        layout.get(obs, "size")[0, layout.ZONES.index(z)] = 10
    t = tokens.tokenize(obs, batch.mask)
    below = dict(zip(t.card[0].tolist(), t.card_numbers[0, :, CARD("me_deck_below")].tolist()))
    assert (below[copper], below[estate]) == (1 / 2 + 1 / 8, 1 / 4)
    assert t.card_numbers[0, :, CARD("other_deck_below")].sum() == 0


def test_the_opening_row_reads_as_the_opening_of_the_game():
    batch = dominion.VecEnv(4, 1, kingdom=kingdoms.split().new_sets[0]).reset()
    t = tokens.tokenize(batch.obs, batch.mask)
    scene = dict(zip(tokens.SCENE_NUMBERS, t.scene_numbers.T))
    for name, value in (("own_turn", 0.1), ("actions", 0.1), ("buys", 0.1), ("other_hand", 0.5), ("other_deck", 0.5)):
        np.testing.assert_allclose(scene[name], value, err_msg=name)
    np.testing.assert_allclose(scene["my_points"], 0.3)
    np.testing.assert_allclose(scene["other_points"], 0.3)
    assert (scene["mine"] == 1).all() and (scene["seat"] == layout.get(batch.obs, "viewer")).all()
    province = t.card == dominion.card_number("Province")
    np.testing.assert_allclose(t.card_numbers[:, :, CARD("supply")][province], 0.8)
    for name in tokens.FACTS:
        numbers = t.card_numbers[:, :, CARD(name)] if name in tokens.CARD_NUMBERS else t.scene_numbers[:, SCENE(name)]
        assert not numbers.any(), name
    assert tokens.MISSING == ("given",) and not t.given.any()


FIELDS_OF_VERSION_7 = ("picked", "answered", "plays_owed", "owed_at", "hand_shown", "discard_shown", "deck_shown")


def read_back(t, obs):
    """The fields of version 7 as the tokens alone say them, shaped as in the engine's row."""
    kinds = min(t.card.shape[1], layout.FIELDS["picked"].length)

    def cards(name):
        out = np.zeros((len(obs), layout.FIELDS["picked"].length), np.int64)
        out[:, :kinds] = t.card_numbers[:, :kinds, CARD(name)]
        assert (out[:, :kinds] == t.card_numbers[:, :kinds, CARD(name)]).all(), "a count that is no whole number"
        return out

    def bits(sums):  # of 2 ** -i over the bits i
        halves = np.rint(sums * 2.0**14).astype(np.int64)
        assert (halves == sums * 2.0**14).all(), "a sum that is no sum of 15 halvings"
        return sum((halves >> (14 - i) & 1) << i for i in range(15))

    owed_at = np.zeros((len(obs), layout.FIELDS["owed_at"].length), np.int64)
    owed_at[:, :kinds] = bits(t.card_numbers[:, :kinds, CARD("owed_at")])
    me = layout.get(obs, "viewer").astype(int)
    deck_shown = np.zeros((len(obs), 2), np.int64)
    for who, seat in (("me", me), ("other", 1 - me)):
        top = sum(t.scene_numbers[:, SCENE(f"{who}_deck_{i}_shown")].astype(np.int64) << i for i in range(tokens.LOOK))
        deck_shown[np.arange(len(obs)), seat] = top + (bits(2 * t.scene_numbers[:, SCENE(f"{who}_deck_below_shown")]) << tokens.LOOK)
    answered = np.stack([t.scene_numbers[:, SCENE(f"answered_{m}")] for m in range(layout.FIELDS["answered"].length)], 1)
    return {
        "picked": cards("picked"), "answered": answered, "plays_owed": cards("owed"), "owed_at": owed_at,
        "hand_shown": cards("hand_shown"), "discard_shown": cards("discard_shown"), "deck_shown": deck_shown,
    }  # fmt: skip


def test_rows_that_differ_in_a_fact_of_version_7_give_different_tokens():
    """Every such field is read back from the tokens of random games of the base set, so two rows that
    differ in one cannot give the same tokens. The games play Actions when they can, and buy the cards
    that bring these facts about more often."""
    rng = np.random.default_rng(11)
    often = ("Throne Room", "Sentry", "Militia", "Bureaucrat", "Moat", "Chapel", "Cellar", "Harbinger", "Artisan")
    seen = dict.fromkeys(FIELDS_OF_VERSION_7, 0)
    for game in range(12):
        rest = [c for c in kingdoms.BASE if c not in often]
        kingdom = [*rng.choice(often, 6, replace=False), *rng.choice(rest, 4, replace=False)]
        env = dominion.VecEnv(16, game, kingdom=tuple(str(c) for c in kingdom))
        batch, held = env.reset(), []
        for _ in range(300):
            score = rng.random(batch.mask.shape) * batch.mask
            score[:, [FIRST_CARD + dominion.card_number(c) for c in kingdom if c in often]] *= 4
            score[:, STOP] *= 0.2
            batch = env.step(score.argmax(1))
            held.append((batch.obs.copy(), batch.mask.copy()))
        obs, mask = (np.concatenate(x) for x in zip(*held))
        back = read_back(tokens.tokenize(obs, mask), obs)
        for name in FIELDS_OF_VERSION_7:
            row = layout.get(obs, name)
            np.testing.assert_array_equal(back[name], row, err_msg=name)
            seen[name] += int((row != 0).reshape(len(obs), -1).any(1).sum())
    assert min(seen.values()) > 100, seen


@pytest.mark.parametrize("field", ["owed_at", "deck_shown"])
def test_every_order_of_plays_owed_and_every_set_of_seen_cards_reads_back(rows, field):
    """Both are bits over 15 places, and games meet few of the values."""
    obs, mask = (np.repeat(x[:1], 1 << 15, 0).copy() for x in rows)
    part = layout.get(obs, field)
    part[:, 0] = np.arange(1 << 15)
    np.testing.assert_array_equal(read_back(tokens.tokenize(obs, mask), obs)[field], part)


def test_a_network_reads_the_facts_only_when_its_config_says_so(rows):
    obs, mask = rows
    t = tokens.tokenize(obs, mask)
    plain, reads = model(), model(net.NetConfig(width=32, layers=2, facts=True))
    before, told = answer(plain, t), answer(reads, t)
    assert set(tokens.FACTS) <= {*tokens.CARD_NUMBERS, *tokens.SCENE_NUMBERS}
    for name in tokens.FACTS:
        if name in tokens.CARD_NUMBERS:
            numbers = t.card_numbers.copy()
            numbers[:, :, CARD(name)] += 1
            changed = t._replace(card_numbers=numbers)
        else:
            numbers = t.scene_numbers.copy()
            numbers[:, SCENE(name)] += 1
            changed = t._replace(scene_numbers=numbers)
        after = answer(plain, changed)
        assert torch.equal(before.policy, after.policy) and torch.equal(before.win, after.win), name
        assert not torch.equal(told.win, answer(reads, changed).win), name


@pytest.mark.parametrize("facts", [False, True])
def test_every_weight_gets_a_gradient(rows, facts):
    obs, mask = rows
    t = tokens.tokenize(obs, mask)
    rng = np.random.default_rng(4)
    # ``given``, which nothing fills yet, is filled here, so that its weights are asked for too.
    t = net.to_torch(t._replace(given=rng.integers(0, FIRST_CARD + 1, len(obs))))
    m = model(net.NetConfig(width=32, layers=2, facts=facts), readouts=False).train()
    optimizer = torch.optim.SGD(m.parameters(), 1.0)
    for _ in range(2):  # from readouts at 0 nothing reaches the body before the first step
        out = m(t)
        optimizer.zero_grad()
        (torch.nn.functional.binary_cross_entropy_with_logits(out.win, (t.phase == 1).float()) - out.policy[:, 0].mean()).backward()
        optimizer.step()
    for name, weight in m.named_parameters():
        assert weight.grad is not None and weight.grad.abs().sum() > 0, name


def made_up(n, seed):
    """``n`` rows of five card rows, each card a legal action beside Stop. The right action names the
    card of which most are in the hand, or with many coins the card of the fullest pile: the coins
    are in the scene row and the counts in the card rows. The player is ahead or behind on points."""
    rng = np.random.default_rng(seed)
    k, pool = 5, np.array([dominion.card_number(c) for c in (*kingdoms.BASE, *kingdoms.BASICS)])
    card = np.sort(np.array([rng.choice(pool, k, replace=False) for _ in range(n)]), 1)
    numbers = np.zeros((n, k, len(tokens.CARD_NUMBERS)), np.float32)
    counts = rng.permuted(np.tile(np.arange(k) / 4, (n, 2, 1)), axis=2)
    numbers[:, :, CARD("me_hand")], numbers[:, :, CARD("supply")] = counts[:, 0], counts[:, 1]
    scene = np.zeros((n, len(tokens.SCENE_NUMBERS)), np.float32)
    rich = rng.integers(2, size=n)
    scene[:, SCENE("coins")] = rich
    scene[:, SCENE("my_points") : SCENE("other_points") + 1] = rng.random((n, 2))
    action = np.concatenate([np.full((n, 1), STOP), FIRST_CARD + card], 1)
    read = np.tile(np.concatenate([[STOP], FIRST_CARD + np.arange(k)]), (n, 1))
    zero = np.zeros(n, np.int64)
    right = 1 + counts[np.arange(n), rich].argmax(1)
    ahead = scene[:, SCENE("my_points")] > scene[:, SCENE("other_points")]
    return net.to_torch(tokens.Tokens(card, numbers, scene, zero, zero, zero, action, read)), torch.from_numpy(right), torch.from_numpy(ahead)


@pytest.mark.parametrize("table", [None, effects.table()], ids=["learnt", "effects"])
def test_learning_moves_the_vector_of_a_card_no_row_holds_only_through_a_card_table(rows, table):
    """What the others teach reaches a card never held: with a table through the shared map, without
    one not at all."""
    obs, mask = rows
    t = tokens.tokenize(obs, mask)
    witch = card_number("Witch")
    t = tokens.Tokens(*(x[~(t.card == witch).any(1)] for x in t))
    torch.manual_seed(1)
    m = net.EntityTransformer(TINY, table)
    for readout in (m.card_score, m.mode_scores, m.win):
        torch.nn.init.normal_(readout.weight, std=0.3)
    before = m.card_vectors(torch.arange(tokens.CARDS)).detach()
    out = m(net.to_torch(t))
    (out.win.sum() + out.policy[out.policy > -torch.inf].square().sum()).backward()
    torch.optim.SGD(m.parameters(), 0.01).step()
    moved = (m.card_vectors(torch.arange(tokens.CARDS)).detach() - before).abs().amax(1)
    assert moved[t.card[0, 0]] > 0
    assert (moved[witch] > 0) == (table is not None)
    # Cards start as large with a table as without one.
    assert 0.05 < before[[card_number(c) for c in effects.NAMES]].square().mean().sqrt() < 0.2


def test_a_rule_that_joins_the_scene_row_and_the_card_rows_is_learned():
    train, right, ahead = made_up(1000, 1)
    torch.manual_seed(1)
    m = net.EntityTransformer(TINY)
    optimizer = torch.optim.AdamW(m.parameters(), 1e-2)
    order = torch.Generator().manual_seed(1)
    for _ in range(30):
        for i in torch.randperm(1000, generator=order).split(100):
            out = m(tokens.Tokens(*(x[i] for x in train)))
            loss = -out.policy.gather(1, right[i, None]).mean()
            loss = loss + torch.nn.functional.binary_cross_entropy_with_logits(out.win, ahead[i].float())
            optimizer.zero_grad()
            loss.backward()
            optimizer.step()
    test, right, ahead = made_up(1000, 2)
    with torch.no_grad():
        out = m(test)
    assert (out.policy.argmax(1) == right).float().mean() > 0.9
    assert ((out.value() > 0) == ahead).float().mean() > 0.9


@pytest.fixture(scope="module")
def counts():
    """bench/counts.py, the probe of how numbers of cards are given."""
    spec = importlib.util.spec_from_file_location("counts", Path(__file__).parents[1] / "bench" / "counts.py")
    module = sys.modules["counts"] = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def test_the_probe_s_chance_is_that_of_trying_every_hand_and_purchase(counts):
    choices = counts.choices
    p = counts.Positions(np.random.default_rng(7), 300)
    chance, ahead = p.chance(), p.ahead()
    assert (chance[~ahead] == 0).all()
    tried = np.flatnonzero(ahead)[:40]
    for i in tried:
        piles = {name: int(n) for name, n in zip(counts.NAMES, p.supply[i]) if n}
        prices = {name: int(cost) for name, cost in zip(counts.NAMES, counts.COST)}

        def ends(take):
            for name, left in piles.items():
                cost = prices[name]
                bought = min(take.buys, take.coins // cost) if cost else take.buys
                if left <= bought + (take.gains if cost <= 4 else 0):
                    return True
            return False

        hands = choices.hands(tuple(int(x) for x in p.hidden()[i]), 5)
        want = sum(q for hand, q in hands if any(ends(take) for take in choices.takes(hand)))
        assert chance[i] == pytest.approx(want)
    assert 0.05 < chance[tried].mean() < 0.95


def test_a_purchase_of_the_probe_moves_one_card_to_the_discard_pile(counts):
    rows = np.tile(counts.TEMPLATE, (1, 1))
    estate = FIRST_CARD + dominion.card_number("Estate")
    out, of, value = counts.after(rows, [{STOP: 0.25, estate: 0.75}])
    assert of.tolist() == [0, 0] and value.tolist() == [0.25, 0.75]
    nothing, bought = counts.stop_only(out).card_numbers
    moved = (bought - nothing) * 10
    at = counts.SLOT["Estate"]
    assert moved[at, CARD("supply")] == pytest.approx(-1) and moved[at, CARD("me_discard")] == pytest.approx(1)
    assert np.count_nonzero(moved.round(4)) == 2


@pytest.mark.parametrize("form", ["units", "marks", "table", "waves"])
def test_a_form_of_the_probe_reads_the_numbers_of_cards(rows, counts, form):
    """With the network's own reading of the numbers silenced, what moves an answer is the form's."""
    t = tokens.tokenize(*rows)
    torch.manual_seed(1)
    m = counts.network("xxs", form, "cpu").eval()
    torch.nn.init.normal_(m.win.weight, std=0.3)
    if form != "units":
        torch.nn.init.zeros_(m.card_numbers.linear.weight)
    before = answer(m, t).win
    for name in ("supply", "me_hand", "other_unknown", "me_deck_0", "asks"):
        more = t.card_numbers.copy()
        more[:, 0, CARD(name)] += 0.1
        moved = not torch.allclose(answer(m, t._replace(card_numbers=more)).win, before)
        is_count = CARD(name) in counts.COUNT_COLUMNS
        assert moved == (is_count or form == "units"), name
