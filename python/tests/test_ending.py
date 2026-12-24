"""The end of the game foreseen at every decision (dominion.selfplay.ending, .net, .ppo)."""

import numpy as np
import pytest

torch = pytest.importorskip("torch", reason="PyTorch is in the dependency group learn: uv sync --group learn")

from dominion import STOP, card_name, layout  # noqa: E402
from dominion.policies import choice_of  # noqa: E402
from dominion.selfplay.collect import Answer  # noqa: E402
from dominion.selfplay.ending import endings  # noqa: E402
from dominion.selfplay.loop import Collector  # noqa: E402
from dominion.selfplay.net import EntityTransformer, NetConfig, to_torch  # noqa: E402
from dominion.selfplay.ppo import Learner, Sampler, Settings, estimate  # noqa: E402
from dominion.selfplay.tokens import CARD_NUMBERS, NO_CARD  # noqa: E402

SEED = 20261224
PLAIN = NetConfig(32, 2)
SEER = NetConfig(32, 2, foresee=True)
POINTS = {"Estate": 1, "Duchy": 3, "Province": 6, "Curse": -1}


def new(config):
    torch.manual_seed(1)
    return EntityTransformer(config)


def network():
    """A network whose readouts are drawn too: what it says then depends on its input."""
    net = new(SEER)
    for readout in (net.card_score, net.mode_scores, net.win, net.last_cards, net.last_turn):
        torch.nn.init.normal_(readout.weight, std=0.3)
    return net


class Money:
    """Buys Province, Gold or Silver: its games end with the Province pile."""

    WANTED = [*(choice_of(card) for card in ("Province", "Gold", "Silver")), 0, STOP]  # 0: every Treasure

    def answer(self, tokens, rows, roots):
        rank = np.select([tokens.action == a for a in self.WANTED], range(len(self.WANTED)), len(self.WANTED))
        column = np.where(tokens.action >= 0, rank, 99).argmin(1)
        return Answer(column, (tokens.action >= 0).astype(np.float32), np.zeros(len(rows), np.float32))


@pytest.fixture(scope="module", params=["three piles", "Provinces", "cut"])
def played(request):
    collector = Collector(6, SEED, turn_cap=30 if request.param == "cut" else 200)
    player = Money() if request.param == "Provinces" else Sampler(network(), np.random.default_rng(1))
    record = collector.collect(player, 2000)
    assert endings(record, collector.played).provinces.all() == (request.param == "Provinces")
    return record, collector.played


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


def test_the_other_weights_are_the_same_with_the_prediction_and_without_it():
    a, b = new(PLAIN).state_dict(), new(SEER).state_dict()
    assert set(b) - set(a) == {f"{name}.{part}" for name in ("last_cards", "last_turn") for part in ("weight", "bias")}
    assert all(torch.equal(a[name], b[name]) for name in a)


def test_an_untrained_network_says_that_everybody_ends_with_what_is_owned_now(played):
    record, _ = played
    with torch.no_grad():
        said = new(SEER)(to_torch(record.tokens)).ending
    numbers = record.tokens.card_numbers
    own = sum(numbers[:, :, CARD_NUMBERS.index(f"me_{place}")] for place in ("hand", "deck", "discard", "in_play", "aside"))
    other = sum(numbers[:, :, CARD_NUMBERS.index(f"other_{place}")] for place in ("hand", "deck", "discard", "in_play", "aside", "unknown"))
    np.testing.assert_allclose(said.cards.numpy(), np.stack([own, other], 2), atol=1e-6)
    assert own.sum() > 0 and other.sum() > 0


def test_the_prediction_adds_its_part_to_the_losses(played):
    """One plain gradient step over everything, in parts, against the losses written out."""
    record, games = played
    with torch.no_grad():
        record = record._replace(policy=network()(to_torch(record.tokens)).policy.exp().numpy())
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
    learner = Learner(network(), Settings(minibatch=256), np.random.default_rng(1))
    first = learner.learn(record, learned).ending
    for _ in range(4):
        last = learner.learn(record, learned).ending
    assert last < 0.5 * first
