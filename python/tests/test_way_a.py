"""Way A's learner (dominion.selfplay.ppo) and its run (dominion.selfplay.run)."""

import json
import subprocess
import sys
from dataclasses import replace

import numpy as np
import pytest

torch = pytest.importorskip("torch", reason="PyTorch is in the dependency group learn: uv sync --group learn")

from dominion import FIRST_CARD, card_name, layout  # noqa: E402
from dominion.policies import choice_of  # noqa: E402
from dominion.selfplay import run as way_a  # noqa: E402
from dominion.selfplay.collect import Answer, Decisions, Opponents  # noqa: E402
from dominion.selfplay.kingdoms import split  # noqa: E402
from dominion.selfplay.loop import Collector  # noqa: E402
from dominion.selfplay.net import SIZES, EntityTransformer, to_torch  # noqa: E402
from dominion.selfplay.ppo import Estimate, Learner, Sampler, Settings, estimate  # noqa: E402
from dominion.selfplay.tokens import Tokens, tokenize  # noqa: E402

SEED = 20261224
KINGDOM = ("Cellar", "Chapel", "Market", "Merchant", "Mine", "Moat", "Smithy", "Village", "Witch", "Workshop")


def direct(chances, result, trace):
    """The advantages of one seat's decisions in one game, from the definition: every later change of
    the chance to win, the last one to the result, weighed by ``trace`` to the power of its distance."""
    path = [*chances, result]
    return [sum(trace ** (k - i) * (path[k + 1] - path[k]) for k in range(i, len(chances))) for i in range(len(chances))]


def made(*seats):
    """``Decisions`` of ``(game, seat, chances, result as a share, capped)``, one seat of one game each."""
    many = [len(s[2]) for s in seats]
    n = sum(many)
    game, seat, result, capped = (np.repeat([s[i] for s in seats], many) for i in (0, 1, 3, 4))
    value = 2 * np.concatenate([s[2] for s in seats]) - 1
    zero = np.zeros(n)
    return Decisions(None, zero, zero, value.astype(np.float32), game, seat, (2 * result - 1).astype(np.float32), zero, capped)


def test_a_seat_s_last_decision_is_judged_by_its_result_and_the_others_by_what_came_next():
    got = estimate(made((0, 0, (0.5, 0.7, 0.4), 1.0, False)), 0.5)
    np.testing.assert_allclose(got.advantage, (0.2 + 0.5 * (-0.3) + 0.25 * 0.6, -0.3 + 0.5 * 0.6, 0.6), atol=1e-6)
    np.testing.assert_allclose(got.target, (0.7, 0.7, 1.0), atol=1e-6)


@pytest.mark.parametrize("trace", [0.0, 0.9, 0.99, 1.0])
def test_the_estimate_is_the_direct_sum_over_each_seat_of_each_game(trace):
    """A win and its loss, a tie, a game at the cap, a seat with one decision, and neighbours of the
    same seat in two games, as games against a past self leave them."""
    seats = (
        (4, 0, (0.5, 0.6, 0.9), 1.0, False), (4, 1, (0.5, 0.3), 0.0, False), (7, 0, (0.2, 0.4, 0.4, 0.8), 0.5, False),
        (7, 1, (0.9,), 0.5, False), (9, 1, (0.1, 0.6), 1.0, True), (12, 1, (0.7, 0.2, 0.3), 0.0, False), (13, 1, (0.55,), 1.0, False),
    )  # fmt: skip
    got = estimate(made(*seats), trace)
    want = np.concatenate([direct(s[2], s[3], trace) for s in seats])
    np.testing.assert_allclose(got.advantage, want, atol=1e-6)
    np.testing.assert_allclose(got.target, want + np.concatenate([s[2] for s in seats]), atol=1e-6)
    assert got.target.min() >= -1e-6 and got.target.max() <= 1 + 1e-6


class Guesser:
    """Draws its answers from a seed, so a seat often answers several times in a row, and says a chance
    to win that follows from the row."""

    def __init__(self):
        self.rng = np.random.default_rng(3)

    @staticmethod
    def chance(tokens):
        return (0.5 + 0.4 * np.sin(100 * tokens.scene_numbers.sum(1) + tokens.card_numbers.sum((1, 2)))).astype(np.float32)

    def answer(self, tokens, rows, roots):
        legal = tokens.action >= 0
        column = (self.rng.random(len(rows)) * legal.sum(1)).astype(np.int64)
        return Answer(column, (legal / legal.sum(1, keepdims=True)).astype(np.float32), 2 * self.chance(tokens) - 1)


@pytest.mark.parametrize("cap, opponents", [(200, None), (30, Opponents(0.5, 0.5))])
def test_the_estimate_of_the_loop_s_record_is_that_of_the_games_replayed_one_by_one(cap, opponents):
    collector = Collector(6, SEED, past=opponents and Guesser(), opponents=opponents, turn_cap=cap)
    record = collector.collect(Guesser(), 3000)
    got, seen, in_a_row = estimate(record, 0.97), 0, 0
    for p in collector.played:
        game, chances, before = p.position.determinize(p.position.decision[0], p.seed), ([], []), None
        for action in p.acts:
            seat = game.decision[0]
            obs, mask = game.observe(seat)
            chances[seat].append(float(Guesser.chance(tokenize(obs[None], mask[None]))[0]))
            in_a_row += seat == before
            before = seat
            game.step(int(action))
        for seat in p.seats:
            rows = (record.game == p.game) & (record.seat == seat)
            won = (game.result[1][seat] + 1) / 2
            np.testing.assert_allclose(got.advantage[rows], direct(chances[seat], won, 0.97), atol=1e-5)
            seen += rows.sum()
    assert seen == len(got.advantage) and in_a_row > seen / 2
    assert {1, -1} <= set(record.result.tolist()) and record.capped.any() == (cap == 30)


def test_the_target_with_a_share_of_the_margin_written_out_by_hand():
    """A fifth of the outcome is the margin, 5 points counting tanh(1): a win by 1, a tie, a loss by 20,
    each counted 1, 0, -1 and tanh, then brought into 0..1. tanh(0.2) = 0.197375, tanh(4) = 0.999329."""
    seats = ((0, 0, (0.5,), 1.0, False), (1, 0, (0.5,), 0.5, False), (2, 0, (0.5,), 0.0, False))
    record = made(*seats)._replace(margin=np.array([1, 0, -20], np.float32))
    mixed = (0.8 * 1 + 0.2 * 0.197375, 0.0, 0.8 * -1 + 0.2 * -0.999329)
    np.testing.assert_allclose(estimate(record, 0.99, 0.2, 5.0).target, [(x + 1) / 2 for x in mixed], atol=1e-6)
    np.testing.assert_allclose(estimate(record, 0.99).target, (1.0, 0.5, 0.0), atol=1e-6)


def network(seed=1):
    torch.manual_seed(seed)
    net = EntityTransformer(SIZES["xxs"])
    for readout in (net.card_score, net.mode_scores, net.win):
        torch.nn.init.normal_(readout.weight, std=0.3)
    return net


@pytest.fixture(scope="module")
def record():
    return Collector(4, SEED, turn_cap=30).collect(Sampler(network(2), np.random.default_rng(1)), 600)


def said(net, tokens):
    with torch.no_grad():
        out = net(to_torch(tokens))
    return out.policy.double().numpy(), torch.sigmoid(out.win).double().numpy()


def test_the_losses_are_those_of_ppo(record):
    """One step over everything, by a network that has moved since it played: some ratios are clipped."""
    net, n = network(2), len(record.column)
    with torch.no_grad():
        for readout in (net.card_score, net.mode_scores, net.win):
            readout.weight.mul_(0.7)
    policy, win = said(net, record.tokens)
    learned = Estimate(np.random.default_rng(1).normal(0.3, 2, n).astype(np.float32), np.random.default_rng(2).random(n).astype(np.float32))
    got = Learner(net, Settings(epochs=1, minibatch=n, part=100), np.random.default_rng(1)).learn(record, learned)
    gain = (learned.advantage - learned.advantage.mean()) / learned.advantage.std()
    ratio = np.exp(policy[np.arange(n), record.column]) / record.policy[np.arange(n), record.column]
    assert 0.1 < got.clipped < 0.9
    np.testing.assert_allclose(got.clipped, (abs(ratio - 1) > 0.2).mean())
    np.testing.assert_allclose(got.policy, -np.minimum(ratio * gain, np.clip(ratio, 0.8, 1.2) * gain).mean(), rtol=1e-4)
    t = learned.target
    np.testing.assert_allclose(got.win, -(t * np.log(win) + (1 - t) * np.log(1 - win)).mean(), rtol=1e-4)
    np.testing.assert_allclose(got.entropy, -np.where(policy > -np.inf, np.exp(policy) * np.nan_to_num(policy), 0).sum(1).mean(), rtol=1e-4)
    np.testing.assert_allclose(got.drift, (ratio - 1 - np.log(ratio)).mean(), rtol=1e-3)


def test_the_parts_of_a_minibatch_do_not_change_the_step(record):
    """With plain gradient steps: Adam's hardly depend on the size of the gradient."""
    nets = []
    for part in (64, 10_000):
        net = network()
        learner = Learner(net, Settings(minibatch=256, part=part, norm=1e9), np.random.default_rng(4))
        learner.optimizer = torch.optim.SGD(net.parameters(), 0.05)
        learner.learn(record, estimate(record, 0.99))
        nets.append(torch.cat([p.detach().ravel() for p in net.parameters()]))
    assert torch.allclose(*nets, atol=1e-4) and not torch.allclose(nets[0], torch.cat([p.detach().ravel() for p in network().parameters()]), atol=1e-4)


def test_an_update_is_ppo_under_its_settings(record):
    """Against the same update written out here: every epoch a new order, whole minibatches from its
    front and the rest left out, the mean loss of a minibatch, its gradient limited, a step of AdamW.
    Every setting is away from its default.

    AdamW gives a weight with hardly any gradient a whole step whose direction rounding decides, so the
    two are held together as vectors: how far apart they end over how far the weights went.
    Measured: at most 2e-4 with other parts, threads or kernels, at least 0.05 with a planted fault."""
    s = Settings(epochs=3, minibatch=256, part=100, clip=0.01, entropy=0.3, rate=3e-3, decay=0.5, norm=0.5, win=0.5)
    learned, n = estimate(record, 0.99), len(record.column)
    net, plain = network(2), network(2)
    got_losses = Learner(net, s, np.random.default_rng(4)).learn(record, learned)

    rng, adam = np.random.default_rng(4), torch.optim.AdamW(plain.parameters(), s.rate, weight_decay=s.decay)
    gain = torch.from_numpy((learned.advantage - learned.advantage.mean()) / learned.advantage.std())
    target, column = torch.from_numpy(learned.target), torch.from_numpy(record.column)
    before = torch.from_numpy(record.policy[np.arange(n), record.column]).log()
    assert n % s.minibatch
    norms, encoder = [], []  # of the whole gradient and of the first block's, before each step
    for _ in range(s.epochs):
        for rows in rng.permutation(n)[: n - n % s.minibatch].reshape(-1, s.minibatch):
            out = plain(to_torch(Tokens(*(x[rows] for x in record.tokens))))
            ratio = (out.policy[np.arange(len(rows)), column[rows]] - before[rows]).exp()
            policy = -torch.minimum(ratio * gain[rows], ratio.clamp(1 - s.clip, 1 + s.clip) * gain[rows])
            win = torch.nn.functional.binary_cross_entropy_with_logits(out.win, target[rows], reduction="none")
            entropy = -(out.policy.exp() * torch.where(out.policy > -torch.inf, out.policy, 0)).sum(1)
            adam.zero_grad()
            (policy + s.win * win - s.entropy * entropy).mean().backward()
            encoder.append(float(torch.cat([p.grad.ravel() for p in plain.blocks[0].parameters()]).norm()))
            norms.append(float(torch.nn.utils.clip_grad_norm_(plain.parameters(), s.norm)))
            adam.step()

    assert got_losses.steps == len(norms)
    watched = np.array_split(np.random.default_rng(4).permutation(n)[: s.minibatch], 3)[0]
    was, now = (said(x, Tokens(*(t[watched] for t in record.tokens)))[0] for x in (network(2), plain))
    legal = was > -np.inf
    kl = (np.exp(was[legal]) * (was[legal] - now[legal])).sum() / len(watched)
    np.testing.assert_allclose(got_losses.moved, kl, rtol=5e-2)
    np.testing.assert_allclose(got_losses.norm, np.mean(norms), rtol=2e-2)
    np.testing.assert_allclose(got_losses.blocks["blocks.0"], np.mean(encoder), rtol=2e-2)
    assert got_losses.limited == np.mean(np.array(norms) > s.norm) > 0
    first, got, want = (torch.nn.utils.parameters_to_vector(x.parameters()).detach() for x in (network(2), net, plain))
    assert (got - want).norm() / (want - first).norm() < 5e-3
    logs = (said(x, record.tokens)[0] for x in (network(2), net))
    start, after = (-(np.exp(q) * q).sum(1).mean() for q in (np.where(p > -np.inf, p, 0) for p in logs))
    assert after > start


def test_an_action_that_did_better_grows_likelier_and_the_chance_goes_to_its_target(record):
    net, n = network(2), len(record.column)
    many = (record.tokens.action >= 0).sum(1) > 1
    good = record.tokens.action[np.arange(n), record.column] < FIRST_CARD
    before, _ = said(net, record.tokens)
    learner = Learner(net, Settings(minibatch=256), np.random.default_rng(1))
    for _ in range(4):
        learner.learn(record, Estimate(good.astype(np.float32), np.full(n, 0.9, np.float32)))
    after, win = said(net, record.tokens)
    moved = (np.exp(after) - np.exp(before))[np.arange(n), record.column]
    assert moved[many & good].mean() > 0.02 and moved[many & ~good].mean() < -0.02
    assert abs(win.mean() - 0.9) < 0.1


def test_the_sampler_draws_as_the_policy_says(record):
    net = network()
    j = int((record.tokens.action >= 0).sum(1).argmax())
    tokens = Tokens(*(np.repeat(x[j : j + 1], 20_000, 0) for x in record.tokens))
    answer = Sampler(net, np.random.default_rng(5)).answer(tokens, np.arange(20_000), None)
    policy, win = said(net, tokens)
    p = np.exp(policy[0])
    share = np.bincount(answer.column, minlength=len(p)) / 20_000
    assert (abs(share - p) <= 5 * np.sqrt(p / 20_000)).all() and len(p) > 5
    np.testing.assert_allclose(answer.policy[0], p, atol=1e-6)
    np.testing.assert_allclose(answer.value, 2 * win - 1, atol=1e-6)


def small(tmp, name, updates, stop=None, foresee=False):
    """A run of ``updates`` updates of some 500 decisions, evaluated and saved after every second."""
    config = way_a.Config("xxs", 3, KINGDOM, rows=4, settings=Settings(decisions=500, minibatch=256), foresee=foresee)
    run = way_a.Run(config, "cpu")
    way_a.go(run, tmp / name, 500 * updates, every=2, all_every=100, games=4, stop=[] if stop is None else stop)
    lines = [json.loads(line) for line in (tmp / name / "log.jsonl").read_text().splitlines()]
    return run, [{k: v for k, v in line.items() if k not in ("seconds", "load")} for line in lines]


@pytest.mark.parametrize("foresee", [False, True])
def test_a_run_killed_or_told_to_stop_goes_on_as_if_it_had_not(tmp_path, monkeypatch, foresee):
    whole, lines = small(tmp_path, "whole", 5, foresee=foresee)
    assert (lines[-1]["ending"] > 0) == foresee
    assert len(lines) >= 4 and "against" in lines[1] and "against" not in lines[0]
    calls, stop = [], []

    def interrupted(*args):
        calls.append(1)
        if len(calls) == 1:
            stop.append(True)  # as a SIGTERM during the first update
        if len(calls) == 4:  # the third line is written, but not saved
            raise KeyboardInterrupt
        return estimate(*args)

    monkeypatch.setattr(way_a, "estimate", interrupted)
    assert small(tmp_path, "parts", 5, stop, foresee)[1] == lines[:1]
    with pytest.raises(KeyboardInterrupt):
        small(tmp_path, "parts", 5, foresee=foresee)
    parts, again = small(tmp_path, "parts", 5, foresee=foresee)
    assert again == lines
    for a, b in zip(whole.net.state_dict().values(), parts.net.state_dict().values(), strict=True):
        assert torch.equal(a, b)
    with pytest.raises(ValueError, match="was started as"):
        way_a.go(way_a.Run(way_a.Config("xxs", 4), "cpu"), tmp_path / "parts", 1e4, 2, 2, 4, [])


def test_a_run_whose_card_vectors_start_from_their_effects_goes_on_from_its_save(tmp_path):
    settings = Settings(decisions=500, minibatch=256)
    config = way_a.Config("xxs", 3, KINGDOM, rows=4, settings=settings, card_vectors="effects")
    way_a.go(way_a.Run(config, "cpu"), tmp_path, 1000, every=2, all_every=100, games=4, stop=[])
    run = way_a.Run(config, "cpu")
    way_a.go(run, tmp_path, 1500, every=2, all_every=100, games=4, stop=[])
    assert run.decisions >= 1500 and run.net.card_map is not None
    plain = way_a.Run(way_a.Config("xxs", 3, KINGDOM, rows=4, settings=settings), "cpu")
    assert plain.net.card_map is None
    with pytest.raises(ValueError, match="was started as"):
        way_a.go(plain, tmp_path, 2000, every=2, all_every=100, games=4, stop=[])


def test_the_buys_are_those_of_the_games_replayed():
    collector = Collector(4, SEED)
    record = collector.collect(Guesser(), 3000)
    offers, bought = {}, {}
    for p in collector.played:
        game = p.position.determinize(p.position.decision[0], p.seed)
        for action in p.acts:
            obs, mask = game.observe(game.decision[0])
            if layout.get(obs[None], "asker_kind")[0] == 0 and layout.get(obs[None], "asker")[0] == layout.PHASES.index("buy"):
                cards = [card_name(int(a) - FIRST_CARD) for a in np.flatnonzero(mask) if a >= FIRST_CARD]
                for card in ["Province"] if "Province" in cards else cards:
                    offers[card] = offers.get(card, 0) + 1
                    bought[card] = bought.get(card, 0) + (choice_of(card) == action)
            game.step(int(action))
    got = way_a.buys(record, estimate(record, 0.99))
    assert {c: b["offers"] for c, b in got.items()} == offers and {c: b["bought"] for c, b in got.items()} == bought
    assert offers["Province"] and offers["Gold"] and bought["Silver"]
    assert all(0 < b["probability"] < 1 and 0 < b["said"] < 1 for b in got.values())


def short():
    """A run whose updates are of some 500 decisions on one kingdom."""
    return way_a.Run(way_a.Config("xxs", 3, KINGDOM, rows=4, settings=Settings(decisions=500, minibatch=256)), "cpu")


def test_matches_between_two_updates_do_not_change_what_is_learned():
    weights = []
    for measured in (False, True):
        run = short()
        run.update()
        if measured:
            run.evaluate(["uniform"], games=4)
        run.update()
        weights.append(run.net.state_dict().values())
    assert all(map(torch.equal, *weights))


def test_the_trace_of_the_command_line_is_the_one_a_run_estimates_with(tmp_path, monkeypatch):
    asked = []

    def one_update(run, *_):
        run.config = replace(run.config, settings=replace(run.config.settings, decisions=500))
        run.update()

    monkeypatch.setattr(way_a, "go", one_update)
    monkeypatch.setattr(way_a, "estimate", lambda played, trace, *rest: asked.append(trace) or estimate(played, trace, *rest))
    monkeypatch.setattr(way_a.signal, "signal", lambda *_: None)
    monkeypatch.setattr(sys, "argv", ["run", str(tmp_path), "--size", "xxs", "--rows", "4", "--trace", "0.5"])
    way_a.main()
    assert asked == [0.5]


def test_the_seconds_of_a_run_leave_out_the_time_its_process_stood_still():
    """A process that stops itself for four seconds in the middle of an update."""
    code = """
import os, signal, subprocess, time
from dominion.selfplay import run as way_a
from dominion.selfplay.ppo import Settings

def stood_still(*args):
    subprocess.Popen(["sh", "-c", f"sleep 4; kill -CONT {os.getpid()}"])
    os.kill(os.getpid(), signal.SIGSTOP)
    return estimate(*args)

estimate, way_a.estimate = way_a.estimate, stood_still
run = way_a.Run(way_a.Config("xxs", 3, rows=4, settings=Settings(decisions=500, minibatch=256)), "cpu")
start = time.monotonic()
said = run.update()["seconds"]
print(said, time.monotonic() - start - said)
"""
    said, left_out = map(float, subprocess.run([sys.executable, "-c", code], capture_output=True, text=True, check=True, timeout=120).stdout.split())
    assert said > 0 and left_out > 2.5


def test_a_run_is_measured_against_every_fixed_player_on_kingdoms_that_hold_its_cards(monkeypatch):
    played_on, versus = [], way_a.versus
    monkeypatch.setattr(way_a, "versus", lambda player, bot, kingdoms, *a: played_on.extend(kingdoms) or versus(player, bot, kingdoms, *a))
    run = way_a.Run(way_a.Config("xxs", 1), "cpu")
    out = run.evaluate(list(way_a.RIVALS), games=8, kingdoms=2)
    assert set(played_on) <= set(split().new_sets), "a run that draws its kingdoms is measured only where it never trains"
    assert set(out) == set(way_a.RIVALS)
    for result in out.values():
        assert result["games"] == 8 and result["kingdoms"] == 2 and 0 <= result["low"] <= result["rate"] <= result["high"] <= 1
    assert out["witch"]["rate"] < 0.5, "an untrained network beats two Witches"
    plain = tuple(c for c in KINGDOM if c != "Witch") + ("Bandit",)
    assert "witch" not in way_a.Run(way_a.Config("xxs", 1, plain), "cpu").evaluate(["witch"], games=4)
