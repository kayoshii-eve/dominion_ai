"""The memo written before the first turn and the end foreseen at every decision (dominion.selfplay.net,
.ending, .ppo)."""

import numpy as np
import pytest

torch = pytest.importorskip("torch", reason="PyTorch is in the dependency group learn: uv sync --group learn")

from dominion import card_name, layout  # noqa: E402
from dominion.selfplay.ending import endings  # noqa: E402
from dominion.selfplay.loop import Collector  # noqa: E402
from dominion.selfplay.net import EntityTransformer, NetConfig, to_torch  # noqa: E402
from dominion.selfplay.ppo import Learner, Sampler, Settings, estimate  # noqa: E402
from dominion.selfplay.tokens import NO_CARD, Tokens  # noqa: E402

SEED = 20261224
PLAIN = NetConfig(32, 2)
PLANNER = NetConfig(32, 2, memo=3, reads=2, foresee=True)
POINTS = {"Estate": 1, "Duchy": 3, "Province": 6, "Curse": -1}


def network(config=PLANNER, seed=1):
    """A network whose readouts are drawn too: what it says then depends on its input."""
    torch.manual_seed(seed)
    net = EntityTransformer(config)
    for name in ("card_score", "mode_scores", "win", "last_cards", "last_turn"):
        if hasattr(net, name):
            torch.nn.init.normal_(getattr(net, name).weight, std=0.3)
    return net


@pytest.fixture(scope="module", params=[200, 30], ids=["to the end", "cut"])
def played(request):
    collector = Collector(6, SEED, turn_cap=request.param)
    return collector.collect(Sampler(network(), np.random.default_rng(1)), 2000), collector.played


def test_what_came_is_what_the_games_replayed_one_by_one_show(played):
    record, games = played
    came = endings(record, games)
    for p in games:
        game, seen = p.position.determinize(p.position.decision[0], p.seed), []
        for action in p.acts:
            seat = game.decision[0]
            views = [game.observe(s)[0][None] for s in (0, 1)]
            seen.append((seat, int(layout.get(views[seat], "turn_number")[0])))
            game.step(int(action))
        score, _, last, cut = game.result
        assert cut == p.capped
        last -= cut  # the turn past the limit, which nobody plays
        if not cut:
            views = [game.observe(s)[0][None] for s in (0, 1)]
        for seat in (0, 1):
            rows = (record.game == p.game) & (record.seat == seat)
            card, cards = record.tokens.card[rows][0], np.rint(10 * came.cards[rows][0]).astype(int)
            for who, points in ((0, score[seat]), (1, score[1 - seat])):
                own = {card_name(int(c)): int(n) for c, n in zip(card, cards[:, who]) if c != NO_CARD}
                gardens = own.get("Gardens", 0) * (sum(own.values()) // 10)
                total = sum(POINTS.get(c, 0) * n for c, n in own.items()) + gardens
                assert total == points or (cut and abs(total - points) <= 6)  # a cut game's last action is not seen
            assert (came.cards[rows] == came.cards[rows][0]).all()
            # Turn t is seat 0's when it is odd.
            ahead = [sum(t % 2 != seat for t in range(now + 1, last + 1)) for s, now in seen if s == seat]
            np.testing.assert_allclose(came.turns[rows] * 10, ahead, atol=1e-5)
        cards = [card_name(int(c)) if c >= 0 else "" for c in layout.get(views[0], "card")[0]]
        left = layout.get(views[0], "known")[0, layout.ZONES.index("supply"), cards.index("Province")]
        assert (came.provinces[record.game == p.game] == (left == 0)).all()


def test_the_options_leave_the_other_weights_as_they_are_without_them():
    plain, planner = network(PLAIN).state_dict(), network().state_dict()
    torch.manual_seed(1)
    a = EntityTransformer(PLAIN).state_dict()
    torch.manual_seed(1)
    b = EntityTransformer(PLANNER).state_dict()
    assert set(plain) < set(planner) and all(torch.equal(a[name], b[name]) for name in a)


def test_the_kept_memos_are_those_of_the_network_and_belong_to_the_kingdom(played):
    record, _ = played
    net, tokens = network(), record.tokens
    player = Sampler(net, np.random.default_rng(1))
    for part in (slice(0, 5), slice(3, 700), slice(0, None)):  # kingdoms met before and new ones
        some = Tokens(*(x[part] for x in tokens))
        with torch.no_grad():
            want = net(to_torch(some))
        got = player.answer(some, np.arange(len(some.card)), None)
        np.testing.assert_allclose(got.policy, want.policy.exp().numpy(), atol=1e-5)
        np.testing.assert_allclose(got.value, want.value().numpy(), atol=1e-5)
    memo = player.memo(tokens.card).numpy()
    other = np.flatnonzero((tokens.card != tokens.card[0]).any(1))
    assert (memo[record.game == record.game[0]] == memo[0]).all() and abs(memo[other] - memo[0]).max((1, 2)).min() > 1e-3
    with torch.no_grad():
        moved = net(to_torch(tokens), torch.from_numpy(np.roll(memo, len(memo) // 2, 0))).value() - net(to_torch(tokens)).value()
    assert abs(moved).max() > 1e-3, "nothing reads the memo"


def test_the_memo_learns_from_every_decision_as_if_it_were_written_anew_for_each(played):
    """One plain gradient step over everything, in parts and with one memo a kingdom, against the
    losses written out over a network that writes the memo of every row."""
    record, games = played
    n, learned = len(record.column), estimate(record, 0.99)._replace(ending=endings(record, games))
    net, other = network(), network()
    learner = Learner(net, Settings(epochs=1, minibatch=n, part=300, norm=1e9, foresee=0.5), np.random.default_rng(1))
    learner.optimizer = torch.optim.SGD(net.parameters(), 1)
    losses = learner.learn(record, learned)

    out, came = other(to_torch(record.tokens)), [torch.from_numpy(x) for x in learned.ending]
    T, f = torch.from_numpy, torch.nn.functional
    gain = T((learned.advantage - learned.advantage.mean()) / learned.advantage.std())
    policy = -(out.policy.gather(1, T(record.column)[:, None])[:, 0].exp() / T(record.policy[np.arange(n), record.column]) * gain).mean()
    entropy = -(out.policy.exp() * out.policy.masked_fill(out.policy == -torch.inf, 0)).sum() / n
    win = f.binary_cross_entropy_with_logits(out.win, T(learned.target))
    square = lambda x: torch.where(x.abs() < 1, x**2 / 2, x.abs() - 0.5).sum() / n
    ending = square(out.ending.cards - came[0]) + square(out.ending.turns - came[2])
    ending = ending + f.binary_cross_entropy_with_logits(out.ending.provinces, came[1])
    (policy + win - 0.01 * entropy + 0.5 * ending).backward()
    np.testing.assert_allclose(losses.ending, ending.item(), rtol=1e-4)
    for (name, start), end in zip(network().named_parameters(), net.parameters(), strict=True):
        step, want = start - end, dict(other.named_parameters())[name].grad
        assert torch.allclose(step, want, rtol=0.02, atol=1e-4), name
        assert name == "given.weight" or want.abs().max() > 0, name


def test_the_end_is_foreseen_better_by_a_network_that_was_taught_it(played):
    record, games = played
    learned = estimate(record, 0.99)._replace(ending=endings(record, games))
    learner = Learner(network(PLANNER), Settings(minibatch=256), np.random.default_rng(1))
    first = learner.learn(record, learned).ending
    for _ in range(4):
        last = learner.learn(record, learned).ending
    assert last < 0.5 * first
