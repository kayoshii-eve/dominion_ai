"""Way B's player and learner (dominion.selfplay.zero) and its run."""

import json
from types import SimpleNamespace

import numpy as np
import pytest

torch = pytest.importorskip("torch", reason="PyTorch is in the dependency group learn: uv sync --group learn")

from dominion import VecEnv, layout  # noqa: E402
from dominion.selfplay import run as runs  # noqa: E402
from dominion.selfplay.collect import TURN_CAP, Answer  # noqa: E402
from dominion.selfplay.kingdoms import split  # noqa: E402
from dominion.selfplay.loop import Collector  # noqa: E402
from dominion.selfplay.net import SIZES, EntityTransformer, to_torch  # noqa: E402
from dominion.selfplay.ppo import Settings  # noqa: E402
from dominion.selfplay.search import SearchConfig, Searched  # noqa: E402
from dominion.selfplay.tokens import tokenize  # noqa: E402
from dominion.selfplay.tree import Tree  # noqa: E402
from dominion.selfplay.zero import Searcher, VisitLearner, leaves, results  # noqa: E402

QUIET = SearchConfig(simulations=16, noise_share=0)


def network(seed=1):
    torch.manual_seed(seed)
    net = EntityTransformer(SIZES["xxs"])
    for readout in (net.card_score, net.mode_scores, net.win):
        torch.nn.init.normal_(readout.weight, std=0.3)
    return net


@pytest.fixture(scope="module")
def decisions():
    """24 games 45 uniform decisions in, some with one legal action."""
    split_, rng = split(), np.random.default_rng(4)
    env = VecEnv(24, 4, kingdoms=[split_.draw(rng) for _ in range(24)], turn_limit=TURN_CAP)
    batch = env.reset()
    for _ in range(45):
        batch = env.step(np.array([rng.choice(np.flatnonzero(m)) for m in batch.mask]))
    return env, batch


def test_the_leaves_are_what_the_network_says_of_the_rows(decisions):
    _, batch = decisions
    net = network()
    got = leaves(net)(batch.obs, batch.mask)
    with torch.no_grad():
        want = net(to_torch(tokenize(batch.obs, batch.mask)))
    np.testing.assert_allclose(got.policy, want.policy.exp().numpy())
    np.testing.assert_allclose(got.value, want.value().numpy())
    np.testing.assert_allclose(got.policy.sum(1), 1, rtol=1e-5)


def test_the_searcher_answers_with_the_shares_of_the_tree_s_visits_and_the_search_s_value(decisions):
    env, batch = decisions
    net, rows, tokens = network(), np.arange(24), tokenize(batch.obs, batch.mask)
    answer = Searcher(net, QUIET, np.random.default_rng(5), threads=1).answer(tokens, rows, env)
    found = Tree(QUIET).run(env.sample_game, rows, leaves(net), int(np.random.default_rng(5).integers(2**63)))
    for share, value, root in zip(answer.policy, answer.value, found, strict=True):
        np.testing.assert_allclose(share[: len(root.visits)], root.visits / 16)
        assert not share[len(root.visits) :].any() and value == np.float32(root.value)


def test_the_searcher_draws_by_the_visits(decisions):
    env, batch = decisions
    row = int(batch.mask.sum(1).argmax())
    many = np.full(20_000, row)
    visits = np.zeros(batch.mask[row].sum(), np.int32)
    visits[[0, 2, 3]] = 4, 11, 1
    player = Searcher(network(), QUIET, np.random.default_rng(5))
    player.tree = SimpleNamespace(run=lambda roots, rows, evaluate, seed: [Searched(visits, 0.5)] * len(rows))
    answer = player.answer(tokenize(batch.obs[many], batch.mask[many]), many, env)
    assert layout.get(batch.obs[row], "turn_number") <= 20, "within the ten own turns that are drawn"
    drawn, p = np.bincount(answer.column, minlength=len(visits)) / len(many), visits / 16
    assert (abs(drawn - p) <= 5 * np.sqrt(p / len(many))).all()
    player.drawn = 0
    late = player.answer(tokenize(batch.obs[many[:9]], batch.mask[many[:9]]), many[:9], env)
    assert (late.column == 2).all(), "the most visited one"


class ByHand:
    """A search made by hand: three quarters of the visits on the last legal action and the rest on the first,
    and no search, so a NaN value, at every third row it is asked."""

    def answer(self, tokens, rows, roots):
        last = (tokens.action >= 0).sum(1) - 1
        policy = np.zeros(tokens.action.shape, np.float32)
        policy[:, 0] = 0.25
        policy[np.arange(len(rows)), last] += 0.75
        value = np.where(np.arange(len(rows)) % 3 == 0, np.nan, 0.5).astype(np.float32)
        return Answer(np.where(np.random.default_rng(len(rows)).random(len(rows)) < 0.75, last, 0), policy, value)


@pytest.fixture(scope="module")
def played():
    collector = Collector(6, 11, turn_cap=30)
    return collector.collect(ByHand(), 800), collector.played


def said(net, tokens):
    with torch.no_grad():
        out = net(to_torch(tokens))
    return out.policy.double().numpy(), torch.sigmoid(out.win).double().numpy()


def test_the_chance_to_win_is_taught_the_result_of_the_seat_that_decided(played):
    record, games = played
    target, seen = results(record).target, 0
    for p in games:
        won = p.replay().result[1]
        assert won[0] == -won[1]
        for seat in (0, 1):
            rows = (record.game == p.game) & (record.seat == seat)
            assert rows.any() and (target[rows] == (won[seat] + 1) / 2).all()
            seen += rows.sum()
    assert seen == len(target) and {0.0, 1.0} <= set(target.tolist())


def test_the_losses_are_the_cross_entropies_with_the_visits_and_the_results(played):
    record, _ = played
    net, n = network(2), len(record.column)
    policy, win = said(net, record.tokens)
    learned = results(record)
    settings = Settings(epochs=1, minibatch=n, part=100, entropy=0)
    got = VisitLearner(net, settings, np.random.default_rng(1)).learn(record, learned)
    searched = ~np.isnan(record.value)
    assert 0.5 < searched.mean() < 0.8
    each = -(record.policy * np.where(policy > -np.inf, policy, 0)).sum(1)
    np.testing.assert_allclose(got.policy, (each * searched).mean(), rtol=1e-4)
    t = learned.target
    np.testing.assert_allclose(got.win, -(t * np.log(win) + (1 - t) * np.log(1 - win)).mean(), rtol=1e-4)
    own = np.where(record.policy > 0, record.policy * np.log(np.maximum(record.policy, 1e-9)), 0).sum(1)
    np.testing.assert_allclose(got.drift, ((each + own) * searched).mean(), rtol=1e-3)


def test_the_policy_goes_to_the_shares_of_the_visits(played):
    record, _ = played
    net = network(2)
    learner = VisitLearner(net, Settings(minibatch=256, entropy=0, rate=3e-3), np.random.default_rng(1))
    drift = [learner.learn(record, results(record)).drift for _ in range(12)]
    assert drift[-1] < 0.1 * drift[0]


def small(tmp, updates, stop=None):
    config = runs.Config("xxs", 3, rows=4, settings=Settings(decisions=300, minibatch=128), search=3)
    run = runs.Run(config, "cpu")
    runs.go(run, tmp, 300 * updates, every=2, all_every=100, games=4, stop=[] if stop is None else stop)
    lines = [json.loads(line) for line in (tmp / "log.jsonl").read_text().splitlines()]
    return run, [{k: v for k, v in line.items() if k not in ("seconds", "load")} for line in lines]


def test_a_run_of_way_b_told_to_stop_goes_on_as_if_it_had_not(tmp_path):
    whole, lines = small(tmp_path / "whole", 3)
    assert len(lines) >= 2 and lines[0]["clipped"] == 0 < lines[0]["drift"]
    assert small(tmp_path / "parts", 3, stop=[])[1] == lines, "the same seed gives the same run"
    first = [True]
    (tmp_path / "again").mkdir()

    class Once(list):
        """Asks to stop after the first update, as a SIGTERM during it."""

        def __bool__(self):
            return bool(first) and len(run_lines()) == 1

    def run_lines():
        log = tmp_path / "again" / "log.jsonl"
        return log.read_text().splitlines() if log.exists() else []

    small(tmp_path / "again", 3, stop=Once())
    assert len(run_lines()) == 1
    first.clear()
    parts, again = small(tmp_path / "again", 3)
    assert again == lines
    for a, b in zip(whole.net.state_dict().values(), parts.net.state_dict().values(), strict=True):
        assert torch.equal(a, b)
