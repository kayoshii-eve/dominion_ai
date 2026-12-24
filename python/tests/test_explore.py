"""Games that begin near their end or without some starting cards, and the runs that begin them so."""

import json

import numpy as np
import pytest

torch = pytest.importorskip("torch", reason="PyTorch is in the dependency group learn: uv sync --group learn")

from dominion import STOP, Game, card_name, layout  # noqa: E402
from dominion.policies import choice_of  # noqa: E402
from dominion.selfplay import explore as ways  # noqa: E402
from dominion.selfplay import run as way_a  # noqa: E402
from dominion.selfplay.collect import Answer  # noqa: E402
from dominion.selfplay.explore import Backward  # noqa: E402
from dominion.selfplay.loop import Collector  # noqa: E402
from dominion.selfplay.net import SIZES, EntityTransformer  # noqa: E402
from dominion.selfplay.tokens import SCENE_NUMBERS, tokenize  # noqa: E402
from dominion.selfplay.ppo import Sampler, Settings  # noqa: E402

SEED = 20261224
POINTS = [SCENE_NUMBERS.index("my_points"), SCENE_NUMBERS.index("other_points")]
KINGDOM = ("Cellar", "Chapel", "Market", "Merchant", "Mine", "Moat", "Smithy", "Village", "Witch", "Workshop")


def zones(game, *names, seat=None):
    """The cards of the zones ``names`` together, by name, as ``seat`` sees them, or the player on move."""
    obs = game.observe(game.decision[0] if seat is None else seat)[0][None]
    known = layout.get(obs, "known")[0][[layout.ZONES.index(z) for z in names]].sum(0)
    return {card_name(int(c)): int(n) for c, n in zip(layout.get(obs, "card")[0], known) if n}


def test_a_game_taken_up_later_holds_the_cards_named():
    decks = ([("Copper", 5), ("Village", 3), ("Smithy", 2)], [("Copper", 7), ("Estate", 3), ("Province", 2)])
    for turn, seat in ((9, 0), (10, 1)):
        game = Game.later(list(KINGDOM), 5, turn, decks, [("Estate", 3), ("Copper", 2)])
        assert game.decision[0] == seat
        obs = game.observe(seat)[0][None]
        assert layout.get(obs, "turn_number")[0] == turn
        assert zones(game, f"hand{seat}", f"deck{seat}") == dict(decks[seat])
        assert zones(game, "trash") == {"Estate": 3, "Copper": 2}
        supply = zones(game, "supply")
        assert (supply["Village"], supply["Smithy"], supply["Province"], supply["Copper"]) == (7, 8, 6, 46)
    with pytest.raises(ValueError, match="does not have"):
        Game.later(list(KINGDOM), 5, 9, ([("Village", 6)], [("Village", 5)]))


def test_a_drawn_game_nears_its_end_with_the_distance():
    rng = np.random.default_rng(1)
    left = {d: [zones(ways.midway(rng, KINGDOM, s, d, 200), "supply")["Province"] for s in range(60)] for d in (1, 5, ways.FAR)}
    assert set(left[1]) == {1} and 2 <= min(left[5]) and max(left[5]) <= 5 and min(left[ways.FAR]) == 8


def test_at_distance_0_the_player_on_move_wins_by_buying_the_last_province():
    rng, buy, seats = np.random.default_rng(1), choice_of("Province"), set()
    for seed in range(40):
        game = ways.midway(rng, KINGDOM, seed, 0, 200)
        mover, treasures = game.decision[0], [choice_of(c) for c in ("Gold", "Silver", "Copper")]
        seats.add(mover)
        for _ in range(12):
            mask = game.legal_mask()
            if mask[buy]:
                break
            phase = layout.PHASES[game.decision[3]]
            game.step(STOP if phase == "action" else next(c for c in treasures if mask[c]))
        game.step(buy)
        assert game.result[1][mover] == 1
    assert seats == {0, 1}


def test_the_backward_order_goes_farther_when_the_farthest_games_are_mastered_or_patience_ends():
    order, n = Backward(), 2 * Backward.SEATS
    moves, half = np.arange(n) % 2 == 0, np.full(n, 0.5)
    order.saw(np.zeros(n), moves, half, np.where(np.arange(n) % 10 < 4, 1.0 - moves, moves))
    assert order.reach == 0
    order.saw(np.zeros(n), moves, half, moves * 1.0)
    assert order.reach == 1
    order.saw(np.ones(n), moves, moves * 0.6 + 0.2, moves * 1.0)
    order.saw(np.ones(n), moves, moves * 0.8 + 0.1, moves * 1.0)
    assert order.reach == 1
    order.saw(np.ones(n), moves, moves * 0.7 + 0.15, moves * 1.0)
    assert order.reach == 2
    for _ in range(Backward.PATIENCE[1]):
        assert order.reach == 2
        order.saw(np.full(n, 2), moves, half, moves * 1.0)
    assert order.reach == 3


def test_a_thinned_game_begins_like_a_new_one_without_the_same_starting_cards_of_both():
    rng, gone = np.random.default_rng(1), set()
    for seed in range(300):
        game = ways.lean(rng, KINGDOM, seed, 200)
        decks = [zones(game, f"hand{s}", f"deck{s}", seat=s) for s in (0, 1)]
        assert decks[0] == decks[1] and set(decks[0]) <= {"Copper", "Estate"}
        lost = 7 - decks[0]["Copper"], 3 - decks[0].get("Estate", 0)
        assert zones(game, "trash") == {c: 2 * n for c, n in zip(("Copper", "Estate"), lost) if n}
        supply = zones(game, "supply")
        assert (supply["Copper"], supply["Estate"], supply["Province"], supply["Village"]) == (46, 8, 8, 10)
        assert game.decision[0] == 0 and sum(zones(game, "hand0").values()) == min(5, 10 - sum(lost))
        gone.add(lost)
    assert gone == {(c, e) for c in range(5) for e in range(4)} - {(0, 0)}


def test_the_shares_of_the_rows_begin_as_told():
    def turn_and_cards(game):
        obs = game.observe(game.decision[0])[0][None]
        return int(layout.get(obs, "turn_number")[0]), sum(zones(game, "hand0", "deck0", seat=0).values())

    collector = Collector(8, SEED, backward=0.25, thinned=0.5)
    collector.collect(Buyer(), 1)
    begun = [turn_and_cards(g[2]) for g in collector._games]
    assert all(turn > 1 for turn, _ in begun[:2])
    assert all(turn == 1 and cards < 10 for turn, cards in begun[2:6])
    assert begun[6:] == [(1, 10)] * 2
    with pytest.raises(ValueError, match="shared out"):
        Collector(8, SEED, backward=0.75, thinned=0.5)


def net(seed=2):
    torch.manual_seed(seed)
    made = EntityTransformer(SIZES["xxs"])
    torch.nn.init.normal_(made.card_score.weight, std=0.3)
    return made


def test_a_run_that_stopped_goes_on_as_if_it_had_not(tmp_path):
    settings = Settings(decisions=500, minibatch=256)
    config = way_a.Config("xxs", 3, KINGDOM, rows=4, settings=settings, foresee=True, backward=0.5, thinned=0.25)

    def played(name, *lengths):
        for updates in lengths:
            run = way_a.Run(config, "cpu")
            way_a.go(run, tmp_path / name, 500 * updates, every=2, all_every=100, games=4, stop=[])
        lines = map(json.loads, (tmp_path / name / "log.jsonl").read_text().splitlines())
        return run, [{k: v for k, v in line.items() if k not in ("seconds", "load", "against")} for line in lines]

    (whole, lines), (parts, again) = played("whole", 6), played("parts", 3, 6)
    assert again == lines
    assert all(torch.equal(a, b) for a, b in zip(whole.net.state_dict().values(), parts.net.state_dict().values()))
    assert any(0 < line["drawn_share"] < 1 for line in lines)


class Buyer:
    """Plays a Treasure or buys a Province when it can, else draws."""

    def __init__(self):
        self.rng = np.random.default_rng(3)

    def answer(self, tokens, rows, roots):
        legal = tokens.action >= 0
        wanted = np.isin(tokens.action, [choice_of(c) for c in ("Silver", "Gold", "Province")])
        column = np.where(legal, self.rng.random(legal.shape) + wanted, -1).argmax(1)
        return Answer(column, (legal / legal.sum(1, keepdims=True)).astype(np.float32), np.zeros(len(rows), np.float32))


def test_a_game_from_drawn_decks_is_decided_by_its_points_when_its_turns_are_over():
    collector = Collector(6, SEED, backward=1.0)
    collector.reach = 2
    record = collector.collect(Buyer(), 3000)
    cut = 0
    for p in collector.played:
        begun, distance = p.position.determinize(p.position.decision[0], p.seed), int(p.start.situation)
        first, game = int(layout.get(begun.observe(begun.decision[0])[0][None], "turn_number")[0]), p.replay()
        mine = record.result[record.game == p.game][0], record.seat[record.game == p.game][0]
        assert mine[0] == np.sign(p.score[mine[1]] - p.score[1 - mine[1]]) or not p.capped
        if p.capped:
            cut += 1
            seat = game.decision[0]
            obs, mask = game.observe(seat)
            assert layout.get(obs[None], "turn_number")[0] == first + ways.turns_left(distance)
            points = np.rint(10 * tokenize(obs[None], mask[None]).scene_numbers[0, POINTS]).astype(int)
            assert (points[seat], points[1 - seat]) == p.score
        else:
            assert game.over and game.result[0] == p.score and game.result[2] < first + ways.turns_left(distance)
    assert 0 < cut < len(collector.played)
