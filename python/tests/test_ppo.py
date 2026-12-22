"""``dominion.learn.ppo``, ``dominion.learn.imitate`` and examples/train_solitaire.py: the losses
against them written out, the bookkeeping of decisions that wait for their outcome, what imitation
collects and fits, and that a run can be repeated and resumed."""

import copy
import hashlib
import importlib.util
import json
import math
import sys
from pathlib import Path

import numpy as np
import pytest

torch = pytest.importorskip("torch")

import dominion as dm  # noqa: E402
from dominion import evolved, layout, solitaire  # noqa: E402
from dominion.bots import View  # noqa: E402
from dominion.learn import imitate, ppo  # noqa: E402
from dominion.evaluate import evaluate  # noqa: E402
from dominion.learn.features import featurize  # noqa: E402
from dominion.learn.net import NetConfig, PolicyValueNet, to_torch  # noqa: E402
from dominion.learn.ppo import Collector, Config, Decisions, Trainer, estimate, update  # noqa: E402
from dominion.policies import BigMoney, choice_of  # noqa: E402
from dominion.solitaire import own_turn_of  # noqa: E402
from dominion.solitaire_env import Resolved, SolitaireEnv, TurnMeter  # noqa: E402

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
    return Decisions(np.arange(n), obs, mask, action[:, 0].numpy(), logp, value.numpy(), zeros, zeros, zeros, np.zeros(n, np.bool_))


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
        value_loss = value_loss + (value[i] - returns[i] / one.value_scale) ** 2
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


@pytest.mark.parametrize("own_output", [True, False])
def test_only_with_its_own_card_vectors_does_training_leave_a_card_never_offered_where_it_was(own_output):
    torch.manual_seed(0)
    model = PolicyValueNet(NetConfig(own_output=own_output))
    batch = hand_batch(model)
    never = [choice_of("Province"), choice_of("Chapel")]  # no coins for one, no pile for the other
    assert not batch.mask[:, never].any()
    seen = featurize(batch.obs[:1], batch.mask[:1])
    offered = seen._replace(mask=np.ones_like(seen.mask))

    def apart() -> float:
        with torch.no_grad():
            log_policy = model(to_torch(offered))[0][0]
        return float(log_policy[never[0]] - log_policy[never[1]])

    before = apart()
    adam = torch.optim.Adam(model.parameters(), lr=1e-2)
    update(model, adam, batch, np.arange(32.0), np.full(32, -50.0), config(), torch.Generator())
    assert (apart() == before == 0.0) if own_output else (apart() != before)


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


def engine_rollouts(cap, bonus=0.0, action_bonus=0.0, potential=None):
    """One long rollout of the Village and Council Room rule of Deck Top, with all values 0, and
    which of its decisions belong to an episode that ended in it."""
    env = SolitaireEnv(8, 5, solitaire.SETS["Deck Top"], 2, cap)
    bot, game_of = evolved.bot_of("Deck Top", 1), {}

    def answer(obs, mask):
        game_of.update(zip(env.ids.tolist(), env.game.tolist()))
        zeros = np.zeros(len(obs), np.float32)
        return bot(obs, mask), zeros, zeros

    rollout = Collector(env, 8, potential).rollout(answer, 600, 1.0, 1.0, bonus, action_bonus)
    keep = np.array([game_of[i] in set(rollout.game.tolist()) for i in rollout.batch.id.tolist()])
    return rollout, keep, game_of


def test_the_action_bonus_pays_for_each_action_played_and_stays_out_of_the_turns():
    cap, weight = 26, 0.5
    plain, keep, game_of = engine_rollouts(cap)
    paid, _, _ = engine_rollouts(cap, action_bonus=weight)
    assert np.array_equal(plain.batch.id, paid.batch.id)
    assert np.array_equal(plain.turns, paid.turns) and np.array_equal(plain.reached, paid.reached)
    games = 1 + max(plain.game.tolist())
    meter = TurnMeter(games, cap)
    evaluate(evolved.bot_of("Deck Top", 1), solitaire.SETS["Deck Top"], 2, 5, games, cap=cap, rows=8, meter=meter)
    last = dict(zip(plain.game.tolist(), plain.turns.astype(int).tolist()))
    bonus = paid.returns - plain.returns
    first = {}
    for i, b in sorted(zip(plain.batch.id[keep].tolist(), bonus[keep].tolist())):
        first.setdefault(game_of[i], b)
    want = {g: weight * np.maximum(meter.table[g, 1 : last[g] + 1, 0], 0).sum() for g in first}
    assert max(want.values()) > 5 * weight and first == pytest.approx(want, abs=1e-4)


def test_the_money_potentials_bonuses_sum_to_minus_the_potential_of_the_first_state():
    cap, weight = 26, 0.5
    potential = Trainer(config(money_potential=2.0)).potential
    plain, keep, _ = engine_rollouts(cap, potential=potential)
    shaped, _, _ = engine_rollouts(cap, bonus=weight, potential=potential)
    phi = plain.batch.phi
    # 7 Coppers in 10 cards: 3.5 coins a turn at the start of every game.
    assert (phi[plain.batch.id < 8] == 7.0).all() and phi.max() > 12
    np.testing.assert_allclose(shaped.returns[keep], (plain.returns - weight * phi)[keep], rtol=0, atol=1e-4)
    assert np.array_equal(plain.turns, shaped.turns)


def test_the_action_bonus_falls_to_0_at_its_point_and_the_run_then_trains_on_the_goal_alone():
    paid = config(action_bonus=0.4, action_bonus_decisions=100)
    weights_at = [ppo.action_weight(paid, d) for d in (0, 50, 100, 101, 10_000)]
    assert weights_at == pytest.approx([0.4, 0.2, 0.0, 0.0, 0.0])
    with pytest.raises(ValueError, match="action_bonus_decisions"):
        Trainer(config(action_bonus=0.4))
    runs = {}
    for name, c in (("plain", config()), ("paid", paid)):
        trainer = Trainer(c)
        trainer.decisions = 100
        assert trainer.step()["action_bonus"] == 0.0
        runs[name] = weights(trainer)
    assert all(torch.equal(a, b) for a, b in zip(runs["plain"], runs["paid"]))


class Scripted:
    """Three decisions of one game, the learner holding 0, 1 and 0 Provinces (the one it gained
    is in the trash at the third), then the first decision of another game."""

    def __init__(self):
        self.at = 0
        self._hand_out()

    def _hand_out(self):
        gained, trashed = [(0, 0), (1, 0), (1, 1), (0, 0)][self.at]
        obs = np.zeros((1, dm.OBS_LEN), np.int16)
        layout.get(obs, "card")[0, 0] = dm.card_number("Province")
        known = layout.get(obs, "known")
        known[0, layout.ZONES.index("supply"), 0] = 8 - gained
        known[0, layout.ZONES.index("discard0"), 0] = gained - trashed
        known[0, layout.ZONES.index("trash"), 0] = trashed
        self.ids, self.obs = np.array([self.at]), obs
        self.mask = np.zeros((1, dm.ACTIONS), np.bool_)

    def step(self, actions):
        d, last = self.at, self.at == 2
        self.at += 1
        self._hand_out()
        return Resolved(np.array([d]), np.array([0]), np.zeros(1, np.float32), np.array([last]),
                        np.array([False]), np.array([-1 if last else d + 1]))


def test_no_bonus_is_kept_for_a_province_that_is_trashed_again():
    trainer = Trainer(config(province_bonus=2.0))
    zero = lambda obs, mask: (np.zeros(1, np.int64), np.zeros(1, np.float32), np.zeros(1, np.float32))
    env = Scripted()
    rollout = Collector(env, 1, trainer.potential).rollout(zero, 3, gamma=1.0, lam=1.0, bonus=1.0)
    # With no value and no discount, a return is the bonuses from the decision to the end: -phi.
    assert rollout.returns.tolist() == [0.0, -2.0, 0.0]


def test_a_trainers_rollout_equals_the_one_recomputed_from_its_games(monkeypatch):
    """What ``Trainer.step`` hands to the learner, against the games its environment played and the
    network it had before the update."""
    steps, outcomes, envs, handed, minibatches = [], [], [], [], []

    class Recording(SolitaireEnv):
        def __init__(self, *args):
            super().__init__(*args)
            envs.append(self)

        def step(self, actions):
            steps.append((self.ids.copy(), self.obs.copy(), self.mask.copy(), actions.copy()))
            outcomes.append(super().step(actions))
            return outcomes[-1]

    def update_seen(model, optimizer, batch, advantage, returns, config, generator):
        handed.append((batch, advantage, returns))
        return update(model, optimizer, batch, advantage, returns, config, generator)

    def loss_seen(model, features, action, logp_old, advantage, returns, config, learned, loss_of=ppo.loss_of):
        assert learned is None
        minibatches.append(np.stack([logp_old.numpy(), advantage.numpy(), returns.numpy()], 1))
        return loss_of(model, features, action, logp_old, advantage, returns, config)

    monkeypatch.setattr(ppo, "SolitaireEnv", Recording)
    monkeypatch.setattr(ppo, "update", update_seen)
    monkeypatch.setattr(ppo, "loss_of", loss_seen)
    # gamma and lambda differ from 1 and from each other, so that neither can stand for the other.
    c = config(steps=64, gamma=0.9, lam=0.8, epochs=2, minibatch=100, province_bonus=2.0, treasure_bonus=0.25)
    trainer = Trainer(c)
    with torch.no_grad():
        trainer.model.value.bias.fill_(-3.0)  # values far from 0, as a trained critic's are
    before = copy.deepcopy(trainer.model)
    trainer.step()

    (env,), ((batch, advantage, returns),) = envs, handed
    ids, obs, mask = (np.concatenate([s[k] for s in steps] + [last]) for k, last in enumerate((env.ids, env.obs, env.mask)))
    taken = np.concatenate([s[3] for s in steps])
    with torch.no_grad():
        log_policy, value = before(to_torch(featurize(obs, mask)))
    log_policy, value = log_policy.numpy(), value.numpy() * c.value_scale
    view = View(obs)
    phi = 2.0 * view.own_count("Province") + 0.25 * (2 * view.own_count("Silver") + 3 * view.own_count("Gold"))
    row = {i: k for k, i in enumerate(ids.tolist())}
    reward, successor = {}, {}
    for r in outcomes:
        reward.update(zip(r.id.tolist(), r.reward.tolist()))
        successor.update(zip(r.id.tolist(), r.next.tolist()))

    assert sorted(batch.id.tolist()) == sorted(reward)
    at = np.array([row[i] for i in batch.id.tolist()])
    assert np.array_equal(batch.obs, obs[at]) and np.array_equal(batch.mask, mask[at])
    assert np.array_equal(batch.action, taken[at])
    np.testing.assert_allclose(batch.logp, log_policy[at, batch.action], rtol=0, atol=1e-5)
    np.testing.assert_allclose(batch.value, value[at], rtol=0, atol=1e-4)
    # Answers were drawn from the policy: as many are not its most probable action as it gives them.
    p_other = 1 - np.exp(log_policy[: len(taken)].max(1))
    others = int((taken != log_policy[: len(taken)].argmax(1)).sum())
    assert p_other.sum() > 100 and abs(others - p_other.sum()) < 5 * math.sqrt((p_other * (1 - p_other)).sum())

    want = {}
    for i in sorted(reward, reverse=True):  # a successor's id is larger
        k, n = row[i], successor[i]
        v_next, phi_next = (value[row[n]], phi[row[n]]) if n >= 0 else (0.0, 0.0)
        delta = reward[i] + c.gamma * phi_next - phi[k] + c.gamma * v_next - value[k]
        want[i] = delta + c.gamma * c.lam * want.get(n, 0.0)
    expected = np.array([want[i] for i in batch.id.tolist()])
    np.testing.assert_allclose(advantage, expected, rtol=0, atol=1e-4)
    np.testing.assert_allclose(returns, expected + value[at], rtol=0, atol=1e-4)
    # The case holds what it is for: owned treasures, and successors past the rollout's last step.
    assert phi[at].max() > 0 and any(n in env.ids for n in successor.values())

    # Each epoch trains on every row once.
    assert len(batch) % c.minibatch != 0
    seen = np.concatenate(minibatches)
    assert len(seen) == c.epochs * len(batch)
    rows = np.stack([batch.logp, advantage.astype(np.float32), returns.astype(np.float32)], 1)
    for epoch in np.split(seen, c.epochs):
        assert sorted(map(tuple, epoch.tolist())) == sorted(map(tuple, rows.tolist()))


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
    dealt = Trainer(config(), row_seed=5)
    run(dealt, 2)
    with pytest.raises(ValueError, match="row seed 5"):
        Trainer(config()).load_state_dict(dealt.state_dict())
    for given in (5, 0, 6):
        Trainer(config(), row_seed=given).load_state_dict(dealt.state_dict())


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
    with pytest.raises(SystemExit, match="other arguments"):
        train(tmp_path / "parts", 200, "--own-output")
    assert "output" in train(tmp_path / "own", 100, "--own-output")["model"]
    # A checkpoint saved before the network had the choice resumes as one without it.
    old = torch.load(tmp_path / "parts" / "checkpoint.pt", weights_only=True)
    old_config = json.loads(old["config"])
    del old_config["net"]["own_output"]
    torch.save({**old, "config": json.dumps(old_config)}, tmp_path / "parts" / "checkpoint.pt")
    assert train(tmp_path / "parts", 200)["updates"] == whole["updates"]
    assert train(tmp_path / "rows", 100, "--row-seed 5")["row_seed"] == 5
    with pytest.raises(SystemExit, match="--row-seed"):
        train(tmp_path / "rows", 200)
    assert train(tmp_path / "rows", 200, "--row-seed 5")["row_seed"] == 5
    assert train(tmp_path / "rows", 300, "--row-seed 6")["row_seed"] == 6
    (tmp_path / "parts" / "final.json").write_text("{}")
    with pytest.raises(SystemExit, match="move it to another name"):
        train(tmp_path / "parts", 200, "--final-seed", "10003")
    # A new run from another task's weights: with a learning rate of 0 it keeps them.
    source = tmp_path / "whole" / "checkpoint.pt"
    started = train(tmp_path / "from", 100, "--goal 6 --lr 0", f"--init-from {source}")
    assert all(torch.equal(started["model"][k], v) for k, v in whole["model"].items())
    assert json.loads(started["config"])["init_from"] == hashlib.sha256(source.read_bytes()).hexdigest()
    with pytest.raises(SystemExit, match="other arguments"):
        train(tmp_path / "from", 200, "--goal 6 --lr 0")


def test_the_diagnosis_reports_each_window_of_a_run(tmp_path, monkeypatch):
    path = Path(__file__).parent.parent / "examples" / "diagnose_training.py"
    spec = importlib.util.spec_from_file_location("diagnose_training", path)
    command = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(command)
    args = f"--out {tmp_path} --decisions 3000 --window 1000 --rows 32 --steps 16 --minibatch 64 --cap 30"
    monkeypatch.setattr(sys, "argv", ["diagnose_training", *args.split()])
    command.main()
    windows = [json.loads(line) for line in (tmp_path / "diagnose.jsonl").read_text().splitlines()]
    assert len(windows) == 3
    for w in windows:
        assert 0 < w["critic_share"] < 1 and 0 < w["p_shadow"] < 1
        assert sum(w["buys"].values()) > 0
        assert (w["offered"] == 0) == (w["taken"] is None)


def rule():
    return evolved.bot_of("First Game", 5)


@pytest.mark.parametrize("network", [False, True])
def test_each_example_holds_the_rules_answer_to_its_own_row(network):
    c = config(goal=5, cap=20)
    actor = imitate.sampled(net(), 3) if network else None
    examples = imitate.collect(c, rule(), actor, 5, 4, Trainer(c).potential)
    np.testing.assert_array_equal(examples.target, rule()(examples.obs, examples.mask))
    assert examples.mask[np.arange(len(examples)), examples.target].all()
    # The rule's answers differ from row to row, so another row's would show.
    assert len(set(examples.target.tolist())) > 3
    if network:  # the network went its own way, and the rule was asked there all the same
        rules = imitate.collect(c, rule(), None, 5, 4, Trainer(c).potential)
        assert len(examples) != len(rules) or (examples.obs != rules.obs).any()


def test_an_examples_return_is_the_training_reward_to_the_end_of_its_game():
    c = config(goal=5, province_bonus=2.0, treasure_bonus=0.25)
    examples = imitate.collect(c, rule(), None, 5, 1, Trainer(c).potential)
    turns = evaluate(rule(), FIRST_GAME, 5, 5, 1).values[0]
    number = layout.get(examples.obs, "turn_number").astype(int)
    passed = (number + 1 - layout.get(examples.obs, "viewer")) // 2  # the own turn decided in
    passed[0] = 0
    view = View(examples.obs)
    phi = 2.0 * view.own_count("Province") + 0.25 * (2 * view.own_count("Silver") + 3 * view.own_count("Gold"))
    assert phi.max() > 0
    np.testing.assert_allclose(examples.returns, -(turns - passed) - phi, rtol=0, atol=1e-4)


def test_the_imitation_loss_is_of_the_masked_policy_and_of_the_rows_asked_for():
    c = config(goal=5, cap=20)
    examples = imitate.collect(c, rule(), None, 5, 2, Trainer(c).potential)
    rows = np.random.default_rng(0).permutation(len(examples))[:40]
    model = net()
    loss, _ = imitate.loss_of(model, examples, rows, value_scale=10.0, value_coef=0.5)
    expected = []
    for i in rows.tolist():
        log_policy, value = model(to_torch(featurize(examples.obs[i : i + 1], examples.mask[i : i + 1])))
        error = value[0] - float(examples.returns[i]) / 10
        expected.append(-log_policy[0, int(examples.target[i])] + 0.5 * error**2)
    torch.testing.assert_close(loss, torch.stack(expected).mean())
    # With every logit 0 the masked policy is uniform over the legal actions.
    with torch.no_grad():
        model.policy.weight.zero_()
        model.policy.bias.zero_()
    _, measured = imitate.loss_of(model, examples, rows, value_scale=10.0, value_coef=0.5)
    assert measured["cross_entropy"] == pytest.approx(np.log(examples.mask[rows].sum(1)).mean(), rel=1e-5)


def test_imitation_trains_the_value_head_on_the_returns():
    c = config(goal=5, cap=30)
    examples = imitate.collect(c, rule(), None, 5, 4, Trainer(c).potential)
    model = net()
    head = model.value.weight.detach().clone()

    def error() -> float:
        with torch.no_grad():
            _, value = model(to_torch(featurize(examples.obs, examples.mask)))
        return float(np.mean((value.numpy() * c.value_scale - examples.returns) ** 2))

    before = error()
    settings = imitate.Imitation(epochs=60, minibatch=64, lr=3e-3)
    adam = torch.optim.Adam(model.parameters(), lr=settings.lr)
    imitate.fit(model, adam, examples, settings, c.value_scale, torch.Generator().manual_seed(1))
    assert not torch.equal(model.value.weight, head)
    assert error() < before / 10


def test_each_round_after_the_first_plays_the_networks_games_and_keeps_the_earlier_ones(monkeypatch):
    c = config(goal=5, cap=20)
    fitted, logged = [], []

    def fit_seen(model, optimizer, examples, *rest, fit=imitate.fit):
        fitted.append(examples)
        return fit(model, optimizer, examples, *rest)

    monkeypatch.setattr(imitate, "fit", fit_seen)
    # At learning rate 0 the network stays untrained and wanders far from BigMoney.
    settings = imitate.Imitation(games=2, rounds=1, round_games=2, epochs=1, lr=0.0)
    imitate.imitate(net(), money(), c, settings, Trainer(c).potential, logged.append)

    first, both = fitted
    assert [e["rows_fitted"] for e in logged] == [logged[0]["rows"], logged[0]["rows"] + logged[1]["rows"]]
    assert np.array_equal(both.obs[: len(first)], first.obs)
    # BigMoney buys no kingdom card, so only the network's own games hold one.
    kingdom_cards = sum(View(both.obs).own_count(card) for card in FIRST_GAME)
    assert kingdom_cards[: len(first)].max() == 0 and kingdom_cards[len(first) :].max() > 0


def example_command():
    path = Path(__file__).parent.parent / "examples" / "imitate_solitaire.py"
    spec = importlib.util.spec_from_file_location("imitate_solitaire", path)
    command = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(command)
    return command


def test_the_command_goes_on_with_ppo_from_the_imitations_weights(tmp_path, monkeypatch):
    command = example_command()

    def train(out, decisions, *more):
        args = f"--out {out} --decisions {decisions} --rows 16 --steps 8 --minibatch 32 --restart-every 1"
        args += " --eval-games 4 --eval-every 1000000 --cap 30 --goal 5 --imitate 8 --imitate-rounds 1 --imitate-round-games 4"
        monkeypatch.setattr(sys, "argv", ["imitate_solitaire", *args.split(), "--imitate-epochs", "1", *more])
        command.main()
        return torch.load(out / "checkpoint.pt", weights_only=True)

    def same(a, b):
        return all(torch.equal(a[k], v) for k, v in b.items())

    def start(out):
        return torch.load(out / "imitation.pt", weights_only=True)["model"]

    # At learning rate 0 PPO leaves what it started from.
    frozen = train(tmp_path / "frozen", 100, "--lr", "0")
    assert frozen["updates"] > 0 and same(frozen["model"], start(tmp_path / "frozen"))
    fresh = Trainer(config(goal=5, cap=30)).model.state_dict()
    assert not same(frozen["model"], fresh)
    rounds = [json.loads(line)["round"] for line in (tmp_path / "frozen" / "imitation.jsonl").read_text().splitlines()]
    assert rounds == [0, 1]

    only = train(tmp_path / "only", 0)
    assert only["updates"] == 0 and same(only["model"], start(tmp_path / "only"))

    whole = train(tmp_path / "whole", 200)
    assert not same(whole["model"], start(tmp_path / "whole"))
    train(tmp_path / "parts", 100)
    parts = train(tmp_path / "parts", 200)
    assert parts["updates"] == whole["updates"] and same(parts["model"], whole["model"])
    with pytest.raises(SystemExit, match="imitated with other arguments"):
        train(tmp_path / "parts", 200, "--imitate-lr", "0.002")
    with pytest.raises(SystemExit, match="imitated with other arguments"):
        train(tmp_path / "parts", 200, "--imitate", "0")

    train(tmp_path / "only", 0, "--compare-seed", "10002", "--compare-games", "4", "--agreement", "2")
    result = json.loads((tmp_path / "only" / "compare.json").read_text())
    for name in ("rule", "smithy-pure"):
        difference = result["learner minus, paired"][name]
        assert difference["mean"] == pytest.approx(result["learner"]["mean"] - result[name]["mean"])
    with pytest.raises(SystemExit, match="one comparison"):
        train(tmp_path / "only", 0, "--compare-seed", "10002", "--compare-games", "4")


def test_the_comparison_plays_everyone_on_the_same_games_and_the_learner_greedily(tmp_path, monkeypatch):
    command = example_command()
    calls = []

    def measure_seen(policy, args, seed, games, measure=command.train.measure):
        calls.append((policy, seed, games))
        return measure(policy, args, seed, games)

    monkeypatch.setattr(command.train, "measure", measure_seen)
    args = f"train_solitaire --out {tmp_path} --goal 5 --cap 10 --decisions 0"
    monkeypatch.setattr(sys, "argv", args.split())
    trainer = Trainer(config(goal=5, cap=10))
    command.comparison(trainer, command.train.arguments(), 10002, 4, "smithy-pure")

    assert [(seed, games) for _, seed, games in calls] == [(10002, 4)] * 3
    batch = hand_batch(trainer.model)
    with torch.no_grad():
        log_policy, _ = trainer.model(to_torch(featurize(batch.obs, batch.mask)))
    np.testing.assert_array_equal(calls[0][0](batch.obs, batch.mask), log_policy.argmax(1).numpy())
    np.testing.assert_array_equal(calls[1][0](batch.obs, batch.mask), rule()(batch.obs, batch.mask))


def test_the_comparison_is_paired_by_game():
    command = example_command()
    first = command.Evaluation(np.array([20, 30, 25, 40]), np.ones(4, bool))
    second = command.Evaluation(np.array([21, 31, 26, 41]), np.ones(4, bool))
    difference = command.paired(first, second)
    assert (difference.mean, difference.low, difference.high) == (-1.0, -1.0, -1.0)


def test_the_entropy_weight_falls_in_a_straight_line_and_stays_at_its_end():
    c = config(entropy=0.03, entropy_end=0.003, entropy_decisions=1000)
    assert [ppo.entropy_weight(c, d) for d in (0, 500, 1000, 3000)] == pytest.approx([0.03, 0.0165, 0.003, 0.003])
    assert ppo.entropy_weight(config(), 10**9) == config().entropy
    trainer = Trainer(config(entropy=0.03, entropy_end=0.003, entropy_decisions=200))
    first, second = trainer.step(), trainer.step()
    assert first["entropy_weight"] == 0.03
    assert second["entropy_weight"] == pytest.approx(0.03 - 0.027 * first["decisions"] / 200)


def test_the_share_of_games_that_opens_at_random_and_their_turns():
    games = np.arange(100_000)
    turns = ppo.opening_turns(7, games, 0.5, 8)
    assert abs((turns > 0).mean() - 0.5) < 0.01
    counts = np.bincount(turns[turns > 0], minlength=9)
    assert counts[0] == 0 and len(counts) == 9 and abs(counts[1:] / counts.sum() - 1 / 8).max() < 0.01
    # A game's number of turns does not depend on which other games are asked about.
    assert np.array_equal(ppo.opening_turns(7, games[::-1], 0.5, 8), turns[::-1])
    assert not np.array_equal(ppo.opening_turns(8, games, 0.5, 8), turns)
    assert not ppo.opening_turns(7, games, 0.0, 8).any() and (ppo.opening_turns(7, games, 1.0, 8) > 0).all()


def test_a_random_opening_draws_every_legal_buy_and_stop_and_nothing_else():
    env = SolitaireEnv(2000, 11, FIRST_GAME, 1)
    draw = ppo.uniform_openings(5, 1.0, 8, torch.Generator().manual_seed(0))
    seen, buys, stop_at = np.zeros(dm.ACTIONS), 0, dm.STOP
    offered = np.zeros(dm.ACTIONS)
    for _ in range(60):
        obs, mask, game = env.obs, env.mask, env.game
        actions = money()(obs, mask)
        before = actions.copy()
        drawn = draw(game, obs, mask, actions)
        turn = own_turn_of(obs[:, layout.FIELDS["turn_number"].offset], 0)
        buying = (obs[:, layout.FIELDS["asker_kind"].offset] == 0) & (
            obs[:, layout.FIELDS["asker"].offset] == layout.PHASES.index("buy")
        )
        within = turn <= ppo.opening_turns(5, game, 1.0, 8)
        # No First Game card was bought by BigMoney, so no trash choice comes up: buys alone.
        assert np.array_equal(drawn[buying], within[buying])
        assert np.array_equal(actions[~drawn], before[~drawn])
        assert mask[np.arange(len(actions)), actions].all()
        seen += np.bincount(actions[drawn & buying], minlength=dm.ACTIONS)
        legal = mask[drawn & buying] & ((np.arange(dm.ACTIONS) >= dm.FIRST_CARD) | (np.arange(dm.ACTIONS) == stop_at))
        offered += (legal / legal.sum(1, keepdims=True)).sum(0)
        env.step(before)
    assert offered[stop_at] > 0 and (offered > 0).sum() > 8
    # Each legal buy as often as a uniform draw gives it, within 5 standard deviations.
    assert (np.abs(seen - offered) <= 5 * np.sqrt(offered) + 1e-9).all()


def test_a_random_opening_draws_the_choice_of_what_to_trash():
    kind, asker, step = (layout.FIELDS[n].offset for n in ("asker_kind", "asker", "step"))
    rows = np.zeros((5, dm.OBS_LEN), np.int16)
    rows[:, kind] = 1
    for row, (name, at) in enumerate([("Chapel", 1), ("Remodel", 0), ("Remodel", 1), ("Mine", 0), ("Smithy", 0)]):
        rows[row, asker], rows[row, step] = dm.card_number(name), at
    assert ppo.opening_choices(rows).tolist() == [True, True, False, True, False]
    # And in real games: with every turn drawn, bought Chapels and Moneylenders are asked about.
    env = SolitaireEnv(500, 2, solitaire.SETS["Silver & Gold"], 1, 30)
    draw = ppo.uniform_openings(3, 1.0, 1000, torch.Generator().manual_seed(0))
    play, trashing = money(), 0
    for _ in range(200):
        actions = play(env.obs, env.mask)
        acting = (env.obs[:, layout.FIELDS["asker_kind"].offset] == 0) & (
            env.obs[:, layout.FIELDS["asker"].offset] == layout.PHASES.index("action")
        )
        actions[acting] = dm.FIRST_CARD + env.mask[acting, dm.FIRST_CARD :].argmax(1)
        actions[~env.mask[np.arange(len(actions)), actions]] = dm.STOP
        drawn = draw(env.game, env.obs, env.mask, actions)
        assert env.mask[np.arange(len(actions)), actions].all()
        trashing += int((drawn & (env.obs[:, layout.FIELDS["asker_kind"].offset] != 0)).sum())
        env.step(actions)
    assert trashing > 100


def test_drawn_rows_are_left_out_of_the_policy_loss_and_kept_in_the_value_loss():
    model = net()
    batch = hand_batch(model)
    features = to_torch(featurize(batch.obs, batch.mask))
    action, logp = torch.from_numpy(batch.action), torch.from_numpy(batch.logp)
    advantage, returns = torch.arange(32.0), torch.arange(32.0) - 40
    learned = torch.arange(32) % 2 == 0
    c = config()

    def measured(advantage, action, learned):
        return ppo.loss_of(model, features, action, logp, advantage, returns, c, learned)[1]

    both = measured(advantage, action, learned)
    other = torch.where(learned, action, torch.from_numpy(batch.mask).float().argmax(1))
    changed = measured(torch.where(learned, advantage, advantage * 7), other, learned)
    for name in ("policy_loss", "entropy", "kl", "value_loss"):
        assert changed[name] == both[name], name
    assert both["value_loss"] == measured(advantage, action, None)["value_loss"]
    assert both["entropy"] != measured(advantage, action, None)["entropy"]


def test_random_openings_reach_the_learner_marked_and_a_resumed_run_plays_the_same_games(tmp_path):
    c = config(goal=1, steps=64, restart_every=1, random_openings=0.5)

    def run(trainer, updates):
        logs = [trainer.step() for _ in range(updates)]
        return logs, weights(trainer)

    logs, whole = run(Trainer(c), 2)
    assert 0 < logs[0]["drawn"] < 1 and Trainer(config()).step()["drawn"] == 0
    first = Trainer(c)
    run(first, 1)
    torch.save(first.state_dict(), tmp_path / "state.pt")
    second = Trainer(c)
    second.load_state_dict(torch.load(tmp_path / "state.pt", weights_only=True))
    again, resumed = run(second, 1)
    assert again[0]["drawn"] == logs[1]["drawn"]
    assert all(torch.equal(a, b) for a, b in zip(whole, resumed))
