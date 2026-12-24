"""The self-play loop (``dominion.selfplay.loop``): what it records against the same games replayed one
by one with ``Game``."""

import pickle

import numpy as np
import pytest

from dominion import Game, layout
from dominion._core import ACTIONS, OBS_LEN, card_number
from dominion.selfplay.collect import Answer, Opponents, Start
from dominion.selfplay.kingdoms import HELD_OUT_CARDS, Split, split
from dominion.selfplay.loop import Collector
from dominion.selfplay.tokens import CARD_NUMBERS, FACTS, NO_CARD, SCENE_NUMBERS, tokenize

SEED = 20261224


class Hashed:
    """A trivial player whose answer to a row is a fixed function of that row's tokens: the same at
    any place in any batch, and as good as uniform over the legal actions. It reads what a network
    without ``NetConfig.facts`` reads, so a column of ``FACTS`` does not change the games played here."""

    def __init__(self, salt=0, value=0.0):
        self.salt, self.value = salt, value

    def columns(self, tokens):
        legal = (tokens.action >= 0).sum(1)
        rng = np.random.default_rng(1)
        cards, scene = CARD_NUMBERS.index("owed"), SCENE_NUMBERS.index("answered_0")
        read = tokens.card_numbers[..., :cards] * np.array([name not in FACTS for name in CARD_NUMBERS[:cards]])
        numbers = read @ rng.integers(1, 1000, cards).astype(np.float64)
        key = np.rint(10 * (numbers * (1 + tokens.card) * (tokens.card != NO_CARD)).sum(1)).astype(np.uint64)
        key += np.rint(100 * tokens.scene_numbers[:, :scene] @ rng.integers(1, 1000, scene)).astype(np.uint64)
        key += (1000 * tokens.phase + 37 * tokens.step + self.salt).astype(np.uint64)
        key *= np.uint64(0x9E3779B97F4A7C15)
        return ((key >> np.uint64(33)) % legal.astype(np.uint64)).astype(np.int64)

    def answer(self, tokens, rows, roots):
        legal = tokens.action >= 0
        policy = (legal / legal.sum(1, keepdims=True)).astype(np.float32)
        return Answer(self.columns(tokens), policy, np.full(len(rows), self.value, np.float32))

    def action(self, game):
        """The action it takes at ``game``'s decision, asked alone."""
        obs, mask = game.observe(game.decision[0])
        tokens = tokenize(obs[None], mask[None])
        return int(tokens.action[0, self.columns(tokens)[0]])


def walk(played):
    """The replayed game and the seat of each of its decisions."""
    game = played.position.determinize(played.position.decision[0], played.seed)
    actors = []
    for action in played.acts:
        actors.append(game.decision[0])
        game.step(int(action))
    return game, np.array(actors)


def taken(record):
    return record.tokens.action[np.arange(len(record.column)), record.column]


def agrees_with_replay(record, played):
    """Every game of ``record`` is in ``played``, and its rows are what the replay of it says."""
    games = {p.game: p for p in played}
    assert set(record.game.tolist()) <= set(games)
    for number, p in games.items():
        game, actors = walk(p)
        score, outcome, _, capped = game.result
        assert (score, capped) == (p.score, p.capped)
        for seat in (0, 1):
            rows = np.flatnonzero((record.game == number) & (record.seat == seat))
            if seat not in p.seats:
                assert not len(rows), "a past self's decision is recorded"
                continue
            assert taken(record)[rows].tolist() == p.acts[actors == seat].tolist()
            assert (record.result[rows] == outcome[seat]).all()
            assert (record.margin[rows] == score[seat] - score[1 - seat]).all()
            assert (record.capped[rows] == capped).all()


@pytest.mark.parametrize("turn_cap, capped", [(200, False), (24, True)])
def test_the_record_holds_the_outcomes_of_the_games_replayed_one_by_one(turn_cap, capped):
    collector = Collector(8, SEED, turn_cap=turn_cap)
    games = 0
    for _ in range(3):
        record = collector.collect(Hashed(), 2000)
        assert len(record.column) >= 2000
        assert record.capped.all() if capped else record.capped.mean() < 0.5
        agrees_with_replay(record, collector.played)
        assert np.unique(record.result).size > 1
        games += len(collector.played)
    assert games >= 16


def one_at_a_time(games, seed):
    player, rng, lengths = Hashed(), np.random.default_rng(seed), []
    for i in range(games):
        game = Game(list(split().draw(rng)), seed + i, turn_limit=200)
        length = 0
        while not game.over:
            game.step(player.action(game))
            length += 1
        lengths.append(length)
    return np.array(lengths)


def test_no_game_is_dropped_however_long_and_lengths_are_those_of_games_played_alone():
    """Every call ends in the middle of games. The first six games of every row are chosen by their
    number, not by which ended first."""
    rows, each = 8, 6
    collector = Collector(rows, SEED)
    wanted = {i + rows * k for i in range(rows) for k in range(each)}
    lengths, recorded = {}, {}
    for _ in range(200):  # each call finishes a game or more
        if wanted <= set(lengths):
            break
        record = collector.collect(Hashed(), 1)
        for p in collector.played:
            row, k = p.game % rows, p.game // rows
            assert k == sum(n % rows == row for n in lengths), "a game left its row without being recorded"
            lengths[p.game] = len(p.acts)
        for number, count in zip(*np.unique(record.game, return_counts=True)):
            recorded[int(number)] = int(count)
    assert not collector.stopped and recorded == lengths
    assert wanted <= set(lengths), "a game never came out"
    loop = np.array([lengths[number] for number in wanted])
    alone = one_at_a_time(len(wanted), 7)
    assert abs(loop.mean() / alone.mean() - 1) < 0.08, (loop.mean(), alone.mean())
    assert abs(np.quantile(loop, 0.9) / np.quantile(alone, 0.9) - 1) < 0.1


class Kept:
    """``Starts`` that gives ``start`` every time and keeps what it is told."""

    def __init__(self, start):
        self.start, self.told = start, []

    def next(self):
        return self.start

    def ended(self, start, result):
        assert start is self.start
        self.told.append(tuple(result))


def test_a_game_with_too_many_decisions_in_a_turn_is_stopped_and_replays_to_the_same_place():
    starts = Kept(Start(split().train[:10]))
    collector = Collector(8, SEED, starts=starts, turn_decisions=12)
    player, records, played = Hashed(), [], []
    for _ in range(60):
        if len(collector.stopped) >= 5 and len(records) >= 2:
            break
        records.append(collector.collect(player, 200))
        played += collector.played
        agrees_with_replay(records[-1], collector.played)
    assert len(collector.stopped) >= 5
    recorded = {int(number) for record in records for number in record.game}
    assert collector.longest_turn == 12 and len(starts.told) == len(played)
    for p in collector.stopped[:5]:
        assert p.score is None and p.game not in recorded
        game = p.position.determinize(p.position.decision[0], p.seed)
        turns = []
        for action in p.acts:
            turns.append(layout.get(game.observe(game.decision[0])[0][None], "turn_number")[0])
            assert player.action(game) == action, "the replay left the game's own path"
            game.step(int(action))
        assert not game.over and turns[-12:] == [turns[-1]] * 12
        assert (p.replay().observe(game.decision[0])[0] == game.observe(game.decision[0])[0]).all()


class OthersAs(Hashed):
    """``Hashed()`` in row 0 and another player in every other row."""

    def answer(self, tokens, rows, roots):
        mine, others = super().answer(tokens, rows, roots), Hashed(self.salt).columns(tokens)
        return mine._replace(column=np.where(rows == 0, Hashed().columns(tokens), others))


def of_row_0(collector, player, games):
    """Of the first ``games`` games of row 0: what was played and the rows of the record."""
    seen = {}
    for _ in range(60):
        record = collector.collect(player, 1)
        for p in collector.played:
            if p.game % collector.n == 0 and len(seen) < games:
                i = np.flatnonzero(record.game == p.game)
                k = int((record.tokens.card[i] != NO_CARD).sum(1).max())
                columns = (taken(record), record.seat, record.result, record.margin, record.value)
                columns += (record.tokens.card[:, :k], record.tokens.card_numbers[:, :k], record.tokens.scene_numbers)
                wide = int((record.tokens.action[i] >= 0).sum(1).max())
                columns += (record.policy[:, :wide],)
                seen[p.game] = (p.seed, p.start, p.acts.tolist()), [c[i] for c in columns]
        if len(seen) == games:
            return list(seen.values())
    raise AssertionError("row 0 did not finish its games")


def same(a, b):
    for (played, rows), (other, others) in zip(a, b, strict=True):
        assert played == other
        for x, y in zip(rows, others, strict=True):
            assert np.array_equal(x, y)


def test_a_game_s_record_does_not_depend_on_its_neighbours():
    """The other rows' games go another way, so rows end in another order; and a game alone."""
    a, b = Collector(5, SEED), Collector(5, SEED)
    same(of_row_0(a, OthersAs(), 3), of_row_0(b, OthersAs(3), 3))
    assert [len(x) for x in a._acts] != [len(x) for x in b._acts], "the neighbours did not differ"
    same(of_row_0(Collector(1, SEED), Hashed(), 1), of_row_0(Collector(5, SEED), Hashed(), 1))


def test_the_same_seed_and_players_give_the_same_record_byte_for_byte():
    def run():
        collector = Collector(16, SEED, past=Hashed(9), turn_cap=30)
        records = [collector.collect(Hashed(), 1500) for _ in range(2)]
        return [x.tobytes() for r in records for x in (*r.tokens, *r[1:])]

    assert run() == run()


def test_a_collector_goes_on_from_its_state_as_if_it_had_never_stopped():
    """With a past self, games cut at the cap and games stopped for a long turn, which some of the
    states find in the middle of that turn; the states go through bytes."""

    def made():
        return Collector(9, SEED, past=Hashed(9), turn_cap=60, turn_decisions=5)

    whole, parts = made(), made()
    stops = 0  # of ``whole``, up to the last state
    for calls in (0, 2, *[1] * 6, 2):
        for _ in range(calls):
            a, b = whole.collect(Hashed(value=0.25), 100), parts.collect(Hashed(value=0.25), 100)
            assert [x.tobytes() for x in (*a.tokens, *a[1:])] == [x.tobytes() for x in (*b.tokens, *b[1:])]
            assert [(p.game, p.seats, p.acts.tolist()) for p in whole.played] == [(p.game, p.seats, p.acts.tolist()) for p in parts.played]
            assert whole.ages.tolist() == parts.ages.tolist()
        for p, q in zip(whole.stopped[stops:], parts.stopped, strict=True):
            assert p.game == q.game and (p.replay().observe(0)[0] == q.replay().observe(0)[0]).all()
        stops = len(whole.stopped)
        state = pickle.loads(pickle.dumps(parts.state()))
        parts = made()
        parts.restore(state)
    assert whole.stopped and any(p.capped for p in whole.played)
    assert whole.longest_turn == parts.longest_turn


def test_a_decision_s_age_is_the_calls_of_collect_since_the_one_it_was_answered_in():
    """A player that writes the call in which it was asked into its value: few decisions a call, so
    that games last many of them."""
    collector, player = Collector(4, SEED, turn_cap=60), Hashed()
    oldest = 0
    for call in range(8):
        player.value = call / 100
        record = collector.collect(player, 100)
        answered = np.rint(100 * record.value).astype(int)
        assert collector.ages.tolist() == (call - answered).tolist()
        oldest = max(oldest, collector.ages.max())
    assert oldest > 1


def test_the_state_of_another_collector_is_refused():
    state = Collector(4, SEED).state()
    with pytest.raises(ValueError, match="made the same"):
        Collector(4, SEED + 1).restore(state)
    with pytest.raises(ValueError, match="Starts"):
        Collector(4, SEED, starts=Kept(Start(split().train[:10]))).state()


def test_a_past_self_plays_a_seeded_share_of_games_and_is_not_recorded():
    collector = Collector(16, SEED, past=Hashed(9, value=-0.5), turn_cap=12)
    seats = []
    for _ in range(12):
        record = collector.collect(Hashed(value=0.5), 1000)
        assert (record.value == 0.5).all()
        agrees_with_replay(record, collector.played)
        seats += [p.seats for p in collector.played]
    against = [s for s in seats if len(s) == 1]
    assert 0.12 < len(against) / len(seats) < 0.28 and set(against) == {(0,), (1,)}

    mixed = Collector(4, SEED, past=Hashed(9), opponents=Opponents(0.0, 1.0), turn_cap=200)
    record = mixed.collect(Hashed(), 500)
    differs = 0
    for p in mixed.played:
        game, actors = walk(p)
        replayed = p.position.determinize(p.position.decision[0], p.seed)
        for action, actor in zip(p.acts, actors):
            differs += Hashed().action(replayed) != action
            assert (Hashed() if actor in p.seats else Hashed(9)).action(replayed) == action
            replayed.step(int(action))
    assert differs, "the past self answered as the learner does"


def test_shares_are_checked():
    with pytest.raises(ValueError, match="needs one"):
        Collector(2, SEED, opponents=Opponents())
    with pytest.raises(ValueError, match="sum to 1"):
        Collector(2, SEED, past=Hashed(), opponents=Opponents(0.8, 0.3))


def test_a_kingdom_kept_out_of_training_is_never_played():
    """A split whose training pool has eleven cards and whose evaluation sets take ten of the eleven
    kingdoms: one kingdom is left to draw."""
    pool = split().train[:11]
    kingdoms = [tuple(c for c in pool if c != left) for left in pool]
    only = Collector(4, SEED, kingdoms=Split(pool, tuple(kingdoms[1:]), ()), turn_cap=12)
    record = only.collect(Hashed(), 1000)
    seen = {int(c) for c in record.tokens.card.ravel()}
    assert {card_number(c) for c in kingdoms[0]} <= seen and card_number(pool[0]) not in seen
    assert {p.start.kingdom for p in only.played} == {kingdoms[0]}

    usual = Collector(64, SEED, turn_cap=12)
    seen = {int(c) for c in usual.collect(Hashed(), 4000).tokens.card.ravel()}
    assert card_number("Village") in seen and not seen & {card_number(c) for c in HELD_OUT_CARDS}

    for kingdom in (split().new_sets[0], split().new_cards[0]):
        with pytest.raises(ValueError, match="kept out of training"):
            Collector(2, SEED, starts=Kept(Start(kingdom))).collect(Hashed(), 1)


def test_games_start_from_the_positions_given():
    kingdom = split().train[:10]
    position, player = Game(list(kingdom), 5, turn_limit=200), Hashed()
    for _ in range(60):
        position.step(player.action(position))
    seen = position.observe(position.decision[0])[0]
    starts = Kept(Start(kingdom, "a test", position))
    collector = Collector(4, SEED, starts=starts)
    record = collector.collect(player, 1000)
    agrees_with_replay(record, collector.played)
    assert starts.told == [walk(p)[0].result[1] for p in collector.played]
    assert len({p.seed for p in collector.played}) == len(collector.played)
    assert (position.observe(position.decision[0])[0] == seen).all(), "the kept position moved"
    turn = layout.get(seen[None], "turn_number")[0]
    own = record.tokens.scene_numbers[:, SCENE_NUMBERS.index("own_turn")]
    assert turn > 2 and own.min() == pytest.approx((turn + 1) // 2 / 10), "a game went back before its start"
    assert record.tokens.action.max() < ACTIONS and seen.shape == (OBS_LEN,)
