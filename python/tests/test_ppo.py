"""``dominion.learn.ppo`` and examples/train_solitaire.py: the loss against it written out, the
bookkeeping of decisions that wait for their outcome, and that a run can be repeated and resumed."""

import copy
import importlib.util
import json
import math
import sys
from pathlib import Path

import numpy as np
import pytest

torch = pytest.importorskip("torch")

from dominion import solitaire  # noqa: E402
from dominion.evaluate import evaluate  # noqa: E402
from dominion.learn.features import featurize  # noqa: E402
from dominion.learn.net import PolicyValueNet, to_torch  # noqa: E402
from dominion.learn.ppo import Collector, Config, Decisions, Trainer, estimate, update  # noqa: E402
from dominion.policies import BigMoney  # noqa: E402
from dominion.solitaire_env import Resolved, SolitaireEnv  # noqa: E402

FIRST_GAME = solitaire.SETS["First Game"]


@pytest.fixture(autouse=True)
def one_thread():
    before = torch.get_num_threads()
    torch.set_num_threads(1)
    yield
    torch.set_num_threads(before)


def net(seed: int = 0) -> PolicyValueNet:
    torch.manual_seed(seed)
    return PolicyValueNet()


def money():
    """BigMoney with the one random answer replaced, so that each answer depends on its row."""
    policy = BigMoney(0)
    policy.uniform = lambda obs, mask: solitaire.decline(mask)[0]
    return policy


def hand_batch(model: PolicyValueNet, n: int = 32) -> Decisions:
    """``n`` decisions of different games and depths, answered by ``model``'s own draws, with the
    log-probabilities it gives them."""
    env, bot = SolitaireEnv(64, 4, FIRST_GAME, 2), money()
    for _ in range(40):
        env.step(bot(env.obs, env.mask))
    obs, mask = env.obs[:n], env.mask[:n]
    assert len(obs) == n
    with torch.no_grad():
        log_policy, value = model(to_torch(featurize(obs, mask)))
    action = torch.multinomial(log_policy.exp(), 1, generator=torch.Generator().manual_seed(1))
    zeros = np.zeros(n, np.float32)
    logp = log_policy.gather(1, action)[:, 0].numpy()
    return Decisions(np.arange(n), obs, mask, action[:, 0].numpy(), logp, value.numpy(), zeros)


def config(**changes) -> Config:
    small = dict(kingdom=FIRST_GAME, goal=2, seed=1, rows=16, steps=8, minibatch=32, restart_every=2)
    return Config(**{**small, **changes})


def test_one_update_equals_the_loss_written_out():
    model = net()
    reference = copy.deepcopy(model)
    batch = hand_batch(model)
    n = len(batch)
    rng = np.random.default_rng(0)
    # Ratios on both sides of the clip range, advantages of both signs.
    batch.logp = batch.logp + rng.uniform(-0.6, 0.6, n).astype(np.float32)
    advantage = rng.normal(3.0, 4.0, n)
    returns = rng.uniform(-60.0, -5.0, n)
    one = config(epochs=1, minibatch=1000)

    measured = update(
        model, torch.optim.SGD(model.parameters(), lr=1.0), batch, advantage, returns, one, torch.Generator()
    )

    log_policy, value = reference(to_torch(featurize(batch.obs, batch.mask)))
    mean = sum(advantage) / n
    std = math.sqrt(sum((a - mean) ** 2 for a in advantage) / n)
    policy_loss = value_loss = entropy = 0.0
    clipped = 0
    for i in range(n):
        normal = (advantage[i] - mean) / (std + 1e-8)
        ratio = torch.exp(log_policy[i, batch.action[i]] - float(batch.logp[i]))
        clipped += abs(float(ratio.detach()) - 1) > 0.2
        policy_loss = policy_loss - torch.minimum(ratio * normal, torch.clamp(ratio, 0.8, 1.2) * normal)
        value_loss = value_loss + (value[i] - returns[i] / 100) ** 2
        for action in np.flatnonzero(batch.mask[i]):
            entropy = entropy - torch.exp(log_policy[i, action]) * log_policy[i, action]
    (policy_loss / n + 0.5 * value_loss / n - 0.01 * entropy / n).backward()
    norm = math.sqrt(sum(float((p.grad**2).sum()) for p in reference.parameters()))
    scale = min(1.0, 0.5 / norm)
    assert 0 < clipped < n and scale < 1
    for p, q in zip(model.parameters(), reference.parameters(), strict=True):
        np.testing.assert_allclose(p.detach(), (q - scale * q.grad).detach(), rtol=0, atol=2e-6)
    assert measured["clip_fraction"] == pytest.approx(clipped / n)
    assert measured["grad_norm"] == pytest.approx(norm, rel=1e-4)
    assert measured["entropy"] == pytest.approx(float(entropy) / n, rel=1e-5)


def test_the_ratio_of_the_present_policys_rows_is_1_at_the_start():
    model = net()
    batch = hand_batch(model)
    adam = torch.optim.Adam(model.parameters(), lr=3e-4)
    measured = update(model, adam, batch, np.zeros(len(batch)), np.zeros(len(batch)), config(minibatch=1000), torch.Generator())
    assert measured["ratio_off_first"] == 0.0
    # Collected rows were answered in other batches, where float32 sums differ in the last bits.
    assert Trainer(config()).step()["ratio_off_first"] < 1e-5


def test_the_better_actions_probability_rises():
    model = net()
    one = hand_batch(model, 1)
    a, b = np.flatnonzero(one.mask[0])[:2]
    batch = one.take(np.zeros(2, np.int64))
    batch.action = np.array([a, b])
    with torch.no_grad():
        before = model(to_torch(featurize(batch.obs, batch.mask)))[0]
    batch.logp = before[[0, 1], [int(a), int(b)]].numpy()
    sgd = torch.optim.SGD(model.parameters(), lr=0.1)
    alone = config(epochs=1, entropy=0.0, value_coef=0.0)
    update(model, sgd, batch, np.array([1.0, -1.0]), np.zeros(2), alone, torch.Generator())
    with torch.no_grad():
        after = model(to_torch(featurize(batch.obs, batch.mask)))[0]
    assert after[0, a] > before[0, a] and after[0, b] < before[0, b]


class Recorded:
    """An ``act`` for ``Collector``: BigMoney, keeping what it answered to each id and marking
    log-probability and value with the id."""

    def __init__(self, env):
        self.env, self.bot, self.given = env, money(), {}

    def __call__(self, obs, mask):
        actions = self.bot(obs, mask)
        ids = self.env.ids
        for i, o, m, a in zip(ids.tolist(), obs, mask, actions.tolist()):
            self.given[i] = (o.tobytes(), m.tobytes(), a)
        return actions, -ids.astype(np.float32), (ids % 7).astype(np.float32)


def test_a_decision_carried_over_a_rollout_boundary_is_used_once_as_it_was_answered():
    env = SolitaireEnv(8, 3, FIRST_GAME, 2)
    act = Recorded(env)
    collector = Collector(env, 8)
    used, carried_over = [], 0
    for _ in range(12):
        waiting = set(collector.carried.id.tolist())
        rollout = collector.rollout(act, 5, 1.0, 0.95)
        batch = rollout.batch
        carried_over += len(waiting & set(batch.id.tolist()))
        used += batch.id.tolist()
        for k, i in enumerate(batch.id.tolist()):
            assert (batch.obs[k].tobytes(), batch.mask[k].tobytes(), int(batch.action[k])) == act.given[i]
            assert batch.logp[k] == -i and batch.value[k] == i % 7
    assert carried_over > 0
    assert len(used) == len(set(used))
    assert sorted(used + collector.carried.id.tolist()) == list(range(int(env.ids[0])))


def test_a_missing_value_raises_and_a_truncated_episode_is_not_bootstrapped():
    chain = Resolved(
        id=np.array([0, 1]),
        game=np.array([0, 0]),
        reward=np.array([-1.0, -9.0], np.float32),
        terminated=np.array([False, False]),
        truncated=np.array([False, True]),
        next=np.array([1, -1]),
    )
    _, returns = estimate(chain, 0, np.array([50.0, 70.0]), 1.0, 1.0)
    assert returns.tolist() == [-10.0, -9.0]
    for values in ([np.nan, 70.0], [50.0, np.nan]):
        with pytest.raises(ValueError, match="no value"):
            estimate(chain, 0, np.array(values), 1.0, 0.95)


def zero_valued(policy):
    return lambda obs, mask: (policy(obs, mask), np.zeros(len(obs), np.float32), np.zeros(len(obs), np.float32))


def test_the_turns_taken_from_the_returns_are_the_evaluations():
    games, cap = 40, 26  # some games reach the goal within the cap and some do not
    potential = Trainer(config(province_bonus=2.0, treasure_bonus=0.25)).potential
    collector = Collector(SolitaireEnv(8, 5, FIRST_GAME, 2, cap), 8, potential)
    turns, reached = {}, {}
    while not set(range(games)) <= set(turns):
        # A bonus in the training reward must not change the episode's turns.
        rollout = collector.rollout(zero_valued(money()), 64, 1.0, 0.95, bonus=1.0)
        turns.update(zip(rollout.game.tolist(), rollout.turns.tolist()))
        reached.update(zip(rollout.game.tolist(), rollout.reached.tolist()))
    want = evaluate(money(), FIRST_GAME, 2, 5, games, cap=cap, rows=8)
    assert [turns[g] for g in range(games)] == want.values.tolist()
    assert [reached[g] for g in range(games)] == want.reached.tolist()
    assert 0 < want.reached.sum() < games


def test_the_bonuses_of_an_episode_from_a_decision_on_sum_to_minus_its_potential():
    """So the bonuses of a whole episode sum to minus the start's potential, which is 0, whether
    the goal was reached or not, and the task's return is unchanged."""
    cap, weight = 26, 0.5  # some episodes reach the goal and some are cut short of it
    potential = Trainer(config(province_bonus=2.0, treasure_bonus=0.25)).potential

    def played(bonus):
        env = SolitaireEnv(8, 5, FIRST_GAME, 2, cap)
        act, game_of = Recorded(env), {}

        def answer(obs, mask):
            game_of.update(zip(env.ids.tolist(), env.game.tolist()))
            actions, _, _ = act(obs, mask)
            return actions, np.zeros(len(obs), np.float32), np.zeros(len(obs), np.float32)

        first = env.game.tolist()
        rollout = Collector(env, 8, potential).rollout(answer, 600, 1.0, 1.0, bonus)
        ended = dict(zip(rollout.game.tolist(), rollout.reached.tolist()))
        # The decisions of episodes that ended within the rollout: their returns take no value.
        keep = np.array([game_of[i] in ended for i in rollout.batch.id.tolist()])
        return rollout, keep, ended, first

    plain, keep, ended, first = played(0.0)
    shaped, _, _, _ = played(weight)
    assert np.array_equal(plain.batch.id, shaped.batch.id)
    assert set(first) <= set(ended) and {True, False} == set(ended.values())
    phi = plain.batch.phi
    assert phi.max() > 16 and (phi[plain.batch.id < len(first)] == 0).all()
    np.testing.assert_allclose(shaped.returns[keep], (plain.returns - weight * phi)[keep], rtol=0, atol=1e-4)
    assert np.array_equal(plain.turns, shaped.turns)


def weights(trainer: Trainer) -> list[torch.Tensor]:
    return [p.detach().clone() for p in trainer.model.parameters()]


def test_a_seed_gives_the_same_weights_again_and_so_does_a_resumed_run(tmp_path):
    def run(trainer, updates):
        for _ in range(updates):
            trainer.step()
        return weights(trainer)

    whole = run(Trainer(config()), 4)
    assert all(torch.equal(a, b) for a, b in zip(whole, run(Trainer(config()), 4)))
    assert not all(torch.equal(a, b) for a, b in zip(whole, run(Trainer(config(seed=2)), 4)))
    assert not all(torch.equal(a, b) for a, b in zip(whole, run(Trainer(config(), row_seed=1), 4)))
    first = Trainer(config())
    first.step()
    with pytest.raises(RuntimeError, match="complete only every"):
        first.state_dict()
    first.step()
    torch.save(first.state_dict(), tmp_path / "state.pt")
    second = Trainer(config())
    second.load_state_dict(torch.load(tmp_path / "state.pt", weights_only=True))
    assert second.decisions == first.decisions
    assert all(torch.equal(a, b) for a, b in zip(whole, run(second, 2)))


def test_the_command_resumes_from_its_checkpoint(tmp_path, monkeypatch):
    path = Path(__file__).parent.parent / "examples" / "train_solitaire.py"
    spec = importlib.util.spec_from_file_location("train_solitaire", path)
    command = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(command)

    def train(out, decisions, *more):
        args = f"--out {out} --decisions {decisions} --rows 16 --steps 8 --minibatch 32 --restart-every 1"
        args += f" --eval-games 4 --eval-every 1000000 --cap 30 {' '.join(more)}"
        monkeypatch.setattr(sys, "argv", ["train_solitaire", *args.split()])
        command.main()
        return torch.load(out / "checkpoint.pt", weights_only=True)

    whole = train(tmp_path / "whole", 200)
    half = train(tmp_path / "parts", 100)
    assert 100 <= half["decisions"] < 200
    parts = train(tmp_path / "parts", 200)
    assert parts["updates"] == whole["updates"] > half["updates"]
    assert all(torch.equal(parts["model"][k], v) for k, v in whole["model"].items())
    logs = [(tmp_path / name / "updates.jsonl").read_text().count("\n") for name in ("whole", "parts")]
    assert logs == [whole["updates"]] * 2
    # A point of the curve follows each multiple of --eval-every at the next restart.
    # Reached between two restarts, the target stops the run at the second: all of it is saved.
    saved = train(tmp_path / "curve", 800, "--restart-every 3 --eval-every 100")
    assert saved["decisions"] >= 800 and saved["updates"] % 3 == 0
    read = lambda name: [json.loads(line) for line in (tmp_path / "curve" / name).read_text().splitlines()]
    expected, last = [0], 0
    for u in read("updates.jsonl"):
        if u["update"] % 3 == 0 and (u["decisions"] // 100 > last // 100 or u["decisions"] >= 800):
            expected.append(u["update"])
            last = u["decisions"]
    assert [p["update"] for p in read("curve.jsonl")] == expected and len(expected) > 2
    assert read("updates.jsonl")[-1]["update"] == saved["updates"]
    with pytest.raises(SystemExit, match="other arguments"):
        train(tmp_path / "parts", 200, "--seed", "2")
