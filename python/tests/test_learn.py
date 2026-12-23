"""dominion.learn: the features of a row and the policy and value network (docs/design/stage1-learner.md)."""

import subprocess
import sys
import time

import numpy as np
import pytest

torch = pytest.importorskip("torch", reason="PyTorch is not installed: uv sync --locked --group learn")

import dominion as dm  # noqa: E402
from dominion import layout  # noqa: E402
from dominion.bots import BigSmithy  # noqa: E402
from dominion.learn.features import CONTEXT, COUNTS, NO_CARD, Features, featurize  # noqa: E402
from dominion.learn.net import PolicyValueNet, to_torch  # noqa: E402
from dominion.policies import Uniform, choice_of  # noqa: E402

FIRST_GAME = ["Cellar", "Market", "Merchant", "Militia", "Mine", "Moat", "Remodel", "Smithy", "Village", "Workshop"]
# Cards that ask at the start of a turn (Start phase) and add a kind (Potion) for Possession.
STARTING = ["Caravan", "Outpost", "Possession", "Ratcatcher", "Royal Carriage",
            "Cellar", "Village", "Militia", "Moat", "Throne Room"]  # fmt: skip
# Cobbler is played at Night: the random kingdoms need not hold a Night card.
NIGHT = ["Cobbler", *FIRST_GAME[1:]]


@pytest.fixture(autouse=True, scope="module")
def one_thread():
    before = torch.get_num_threads()
    torch.set_num_threads(1)
    yield
    torch.set_num_threads(before)


@pytest.fixture(scope="module")
def rows():
    """Rows of uniform self-play: random kingdoms, one kingdom with start-of-turn cards where Potion
    and Possession are bought and played whenever offered, and one where Cobbler is."""
    obs, mask = [], []
    for kingdom, names in ((None, ()), (STARTING, ("Potion", "Possession")), (NIGHT, ("Cobbler",))):
        wanted = [choice_of(c) for c in names]
        env, uniform = dm.VecEnv(32, 1, kingdom), Uniform(1)
        batch = env.reset()
        for step in range(400):
            if step % 7 == 0:
                obs.append(batch.obs.copy())
                mask.append(batch.mask.copy())
            actions = uniform(batch.obs, batch.mask)
            for c in wanted:
                actions[batch.mask[:, c]] = c
            batch = env.step(actions)
    return np.concatenate(obs), np.concatenate(mask)


def net(seed: int = 0) -> PolicyValueNet:
    torch.manual_seed(seed)
    return PolicyValueNet()


def run(model, features: Features):
    with torch.no_grad():
        return model(to_torch(features))


def test_importing_dominion_does_not_import_torch():
    code = "import sys, dominion; sys.exit('torch' in sys.modules)"
    subprocess.run([sys.executable, "-c", code], check=True)


def test_learn_without_torch_names_the_group():
    code = "import sys; sys.modules['torch'] = None; import dominion.learn.features"
    done = subprocess.run([sys.executable, "-c", code], capture_output=True, text=True, check=False)
    assert done.returncode != 0
    assert "ImportError: dominion.learn needs PyTorch" in done.stderr
    assert "uv sync --locked --group learn" in done.stderr
    assert done.stderr.count("Traceback") == 1


def test_shapes_and_probabilities(rows):
    obs, mask = rows
    n, k = len(obs), int(layout.get(obs, "kinds").max())
    f = featurize(obs, mask)
    assert [(a.shape, a.dtype) for a in f] == [
        ((n, k), np.int64),
        ((n, k), np.int64),
        ((n, k, COUNTS), np.float32),
        ((n, k), np.bool_),
        ((n, CONTEXT), np.float32),
        ((n, 2), np.int64),
        ((n, dm.ACTIONS), np.bool_),
    ]
    assert f.mask is mask
    one = mask.copy()
    one[0] = False
    one[0, np.flatnonzero(mask[0])[-1]] = True
    for legal in (mask, one):
        log_policy, value = run(net(), featurize(obs, legal))
        p = log_policy.exp().numpy()
        assert log_policy.shape == (n, dm.ACTIONS) and value.shape == (n,)
        assert (p[~legal] == 0).all()
        np.testing.assert_allclose(p.sum(1), 1, atol=1e-5)
        assert torch.isfinite(log_policy).all() and torch.isfinite(value).all()
    assert p[0, np.flatnonzero(one[0])] == 1


def test_order_of_slots_and_rows(rows):
    f = featurize(*rows)
    model = net()
    log_policy, value = run(model, f)
    random = np.random.default_rng(0)
    slots = random.permuted(np.tile(np.arange(f.card.shape[1]), (len(f.card), 1)), axis=1)
    shuffled = f._replace(
        card=np.take_along_axis(f.card, slots, 1),
        trait=np.take_along_axis(f.trait, slots, 1),
        counts=np.take_along_axis(f.counts, slots[:, :, None], 1),
        present=np.take_along_axis(f.present, slots, 1),
    )
    again, value_again = run(model, shuffled)
    torch.testing.assert_close(again.exp(), log_policy.exp(), atol=1e-6, rtol=1e-5)
    torch.testing.assert_close(value_again, value, atol=1e-5, rtol=1e-5)

    order = random.permutation(len(f.card))
    again, value_again = run(model, Features(*(a[order] for a in f)))
    torch.testing.assert_close(again.exp(), log_policy[order].exp(), atol=1e-6, rtol=1e-5)
    torch.testing.assert_close(value_again, value[order], atol=1e-5, rtol=1e-5)


def test_absent_slots_have_no_influence(rows):
    f = featurize(*rows)
    random = np.random.default_rng(0)
    n, k = f.card.shape
    extra = 3
    card = np.concatenate([f.card, random.integers(0, NO_CARD, (n, extra))], 1)
    counts = np.concatenate([f.counts, random.random((n, extra, COUNTS), np.float32) * 5], 1)
    present = np.concatenate([f.present, np.zeros((n, extra), np.bool_)], 1)
    trait = np.concatenate([f.trait, np.full((n, extra), NO_CARD)], 1)
    absent = ~present
    assert absent[:, :k].any(), "some rows have fewer kinds than the batch"
    card[absent] = random.integers(0, NO_CARD, absent.sum())
    counts[absent] = random.random((absent.sum(), COUNTS), np.float32) * 5
    trait[absent] = random.integers(0, NO_CARD, absent.sum())
    model = net()
    log_policy, value = run(model, f)
    again, value_again = run(model, f._replace(card=card, trait=trait, counts=counts, present=present))
    torch.testing.assert_close(again.exp(), log_policy.exp(), atol=1e-6, rtol=1e-5)
    torch.testing.assert_close(value_again, value, atol=1e-5, rtol=1e-5)


def test_features_agree_with_the_row(rows):
    obs, mask = rows
    seen = {name: set(layout.get(obs, name).tolist()) for name in ("phase", "asker_kind", "viewer", "subject")}
    # No card the engine runs asks in the Clean-up phase.
    assert {layout.PHASES[p] for p in seen["phase"]} == {"start", "action", "treasure", "buy", "night"}
    assert seen["asker_kind"] == {0, 1} and seen["viewer"] == {0, 1}
    assert (layout.get(obs, "subject") != layout.get(obs, "viewer")).any(), "a possessed turn"

    f = featurize(obs, mask)
    zones = layout.ZONES
    for i in range(0, len(obs), 3):
        row = {name: layout.get(obs[i], name) for name in layout.FIELDS}
        viewer, kinds = int(row["viewer"]), int(row["kinds"])
        # The row's name of each zone as the viewer's features order them.
        seats = str.maketrans("01", "10") if viewer else {}
        order = [zones.index(z.translate(seats)) for z in zones]
        assert f.present[i].tolist() == [j < kinds for j in range(f.card.shape[1])]
        assert f.card[i, :kinds].tolist() == row["card"][:kinds].tolist()
        for column, z in enumerate(order):
            assert (f.counts[i, :kinds, column] == row["known"][z, :kinds] / np.float32(10)).all(), zones[column]
        assert (f.counts[i, :kinds, len(zones)] == row["unknown"][:kinds] / np.float32(10)).all()
        assert (f.counts[i, :kinds, len(zones) + 1] == row["turn_played"][:kinds] / np.float32(10)).all()
        traits = [int(c) if c >= 0 else NO_CARD for c in row["pile_trait"][:kinds]]
        assert f.trait[i].tolist() == traits + [NO_CARD] * (f.card.shape[1] - kinds)
        assert (f.counts[i, kinds:] == 0).all()
        turn = int(row["turn_number"])
        expected = [float(p == row["phase"]) for p in range(len(layout.PHASES))]
        expected += [
            row["asker_kind"],
            row["step"] / 10,
            (turn + 1 - viewer) // 2 / 10,
            row["legal_len"] / 10,
            viewer,
            row["turn_player"] == viewer,
            row["subject"] == viewer,
        ]
        expected += [min(int(row[f"turn_{n}"]), 255) / 10 for n in ("actions", "buys", "coins", "potions")]
        expected += [row["size"][z] / 10 for z in order]
        assert f.context[i].tolist() == np.array(expected, np.float32).tolist()
        asker = int(row["asker"]) if row["asker_kind"] == 1 else NO_CARD
        top = int(row["discard_top"][viewer])
        assert f.context_card[i].tolist() == [asker, top if top >= 0 else NO_CARD]


def test_the_fields_of_the_turn_and_the_traits_are_read_and_saturated(rows):
    obs = rows[0][:4].copy()
    mask = rows[1][:4]
    values = {"turn_actions": 3, "turn_buys": 2, "turn_coins": 1000, "turn_potions": 1}
    for name, value in values.items():
        obs[:, layout.FIELDS[name].offset] = value
    for name, value in (("turn_played", 4), ("pile_trait", 7)):
        obs[:, layout.FIELDS[name].offset + 1] = value
    f = featurize(obs, mask)
    after_phase = len(layout.PHASES) + 7
    np.testing.assert_allclose(f.context[:, after_phase : after_phase + 4], [[0.3, 0.2, 25.5, 0.1]] * 4, rtol=1e-6)
    np.testing.assert_allclose(f.counts[:, 1, -1], 0.4, rtol=1e-6)
    assert f.trait[:, 1].tolist() == [7] * 4
    # The network reads the Trait: taking it away changes the values.
    model = net()
    without = f._replace(trait=np.full(f.trait.shape, NO_CARD))
    assert not torch.equal(run(model, f)[1], run(model, without)[1])


def test_every_parameter_gets_a_gradient(rows):
    obs, mask = rows
    model = net()
    log_policy, value = model(to_torch(featurize(obs, mask)))
    action = torch.from_numpy(Uniform(2)(obs, mask).astype(np.int64))
    policy_loss = -log_policy.gather(1, action[:, None]).mean()
    (policy_loss + ((value - 3) ** 2).mean()).backward()
    for name, parameter in model.named_parameters():
        assert parameter.grad is not None, name
        assert torch.isfinite(parameter.grad).all(), name
        assert parameter.grad.abs().max() > 0, name


def batch_of(card, counts, context, context_card, mask) -> Features:
    present = np.ones(card.shape, np.bool_)
    trait = np.full(card.shape, NO_CARD)
    return to_torch(Features(card, trait, counts, present, context, context_card, mask))


def test_the_counts_of_each_slot_are_read():
    # Rows differ only in which slot has a Supply count, and the answer is that slot's card.
    random = np.random.default_rng(0)
    n, k = 64, 8
    card = random.permuted(np.tile(np.arange(k), (n, 1)), axis=1)
    hot = random.integers(0, k, n)
    counts = np.zeros((n, k, COUNTS), np.float32)
    counts[np.arange(n), hot, layout.ZONES.index("supply")] = 1
    target = torch.from_numpy(card[np.arange(n), hot] + dm.FIRST_CARD)
    mask = np.zeros((n, dm.ACTIONS), np.bool_)
    mask[:, dm.FIRST_CARD : dm.FIRST_CARD + k] = True
    f = batch_of(card, counts, np.zeros((n, CONTEXT), np.float32), np.full((n, 2), NO_CARD), mask)
    model = net()
    adam = torch.optim.Adam(model.parameters(), lr=1e-2)
    for _ in range(300):
        log_policy, _ = model(f)
        if (log_policy.argmax(1) == target).all():
            break
        adam.zero_grad()
        (-log_policy.gather(1, target[:, None]).mean()).backward()
        adam.step()
    assert (log_policy.argmax(1) == target).float().mean() >= 0.99


def test_a_card_action_goes_with_its_embedding():
    # Renaming cards (in the input, the embedding rows and the mask together) renames the actions.
    random = np.random.default_rng(0)
    n, cards = 16, np.array([0, 1, 5, 40, 200, NO_CARD - 1])
    name = np.arange(NO_CARD + 1)
    name[cards] = np.roll(cards, 1)
    action = np.arange(dm.ACTIONS)
    action[dm.FIRST_CARD :] = dm.FIRST_CARD + name[:NO_CARD]
    card = np.tile(cards, (n, 1))
    counts = random.random((n, len(cards), COUNTS), np.float32)
    context = random.random((n, CONTEXT), np.float32)
    top = cards[random.integers(0, len(cards), (n, 2))]
    mask = random.random((n, dm.ACTIONS)) < 0.5
    mask[:, 0] = True
    renamed_mask = np.zeros_like(mask)
    renamed_mask[:, action] = mask
    model = net()
    with torch.no_grad():
        log_policy, _ = model(batch_of(card, counts, context, top, mask))
        model.embed.weight[torch.from_numpy(name)] = model.embed.weight.clone()
        renamed, _ = model(batch_of(name[card], counts, context, name[top], renamed_mask))
    torch.testing.assert_close(renamed[:, torch.from_numpy(action)].exp(), log_policy.exp(), atol=1e-6, rtol=1e-5)


def test_a_large_entropy_loss_has_finite_gradients(rows):
    model = net()
    log_policy, _ = model(to_torch(featurize(rows[0][:32], rows[1][:32])))
    (-1.5 * (log_policy.exp() * -log_policy).sum()).backward()
    assert all(torch.isfinite(p.grad).all() for p in model.parameters() if p.grad is not None)


def smithy_rows():
    """Every decision of four First Game games of the smithy rule against itself, with its answer."""
    env, bot = dm.VecEnv(4, 1, FIRST_GAME), BigSmithy(1)
    batch = env.reset()
    playing = np.ones(4, np.bool_)
    obs, mask, actions = [], [], []
    while playing.any():
        answer = bot(batch.obs, batch.mask)
        obs.append(batch.obs[playing])
        mask.append(batch.mask[playing])
        actions.append(answer[playing])
        batch = env.step(answer)
        playing &= ~batch.done
    return np.concatenate(obs), np.concatenate(mask), np.concatenate(actions).astype(np.int64)


def test_it_learns_the_smithy_rule():
    start = time.perf_counter()
    obs, mask, actions = smithy_rows()
    features = to_torch(featurize(obs, mask))
    target = torch.from_numpy(actions)
    model = net()
    adam = torch.optim.Adam(model.parameters(), lr=1e-2)
    for step in range(600):
        log_policy, _ = model(features)
        accuracy = float((log_policy.argmax(1) == target).float().mean())
        if accuracy == 1:
            break
        adam.zero_grad()
        (-log_policy.gather(1, target[:, None]).mean()).backward()
        adam.step()
    print(f"smithy rule: accuracy {accuracy:.4f} on {len(obs)} rows after {step} steps, "
          f"{time.perf_counter() - start:.1f} s")  # fmt: skip
    assert accuracy >= 0.99
