"""``dominion.solitaire``, the one-player form (candidate (a) of docs/design/one-player-form.md):
the idle seat declines, the learner's Provinces are counted the way the engine scores them, and a
policy is handed the learner's rows alone. The learners are those of examples/solitaire.py."""

import importlib.util
import sys
from collections import Counter
from pathlib import Path

import numpy as np
import pytest

import dominion as dm
from dominion import solitaire
from dominion.bots import BigMoneyGreening, FixedBot, OwnAtMost, Rule, View
from dominion.layout import FIELDS, PHASES, ZONES
from dominion.policies import BigMoney, choice_of

_PATH = Path(__file__).resolve().parents[1] / "examples" / "solitaire.py"
_SPEC = importlib.util.spec_from_file_location("solitaire_example", _PATH)
assert _SPEC is not None and _SPEC.loader is not None
example = importlib.util.module_from_spec(_SPEC)
sys.modules[_SPEC.name] = example
_SPEC.loader.exec_module(example)


def test_decline_answers_stop_where_offered_and_the_lowest_entry_elsewhere():
    mask = np.zeros((2, dm.ACTIONS), np.bool_)
    mask[0, [dm.STOP, dm.FIRST_CARD + 3]] = True
    mask[0, dm.STOP - 1] = True
    mask[1, [dm.FIRST_CARD + 5, dm.FIRST_CARD + 2]] = True
    actions, forced = solitaire.decline(mask)
    assert actions.tolist() == [dm.STOP, dm.FIRST_CARD + 2]
    assert forced.tolist() == [False, True]


def test_big_money_alone_reaches_both_province_goals_and_the_idle_seat_never_has_to_act():
    env = dm.VecEnv(16, 7, kingdom=solitaire.SETS["First Game"])
    result = solitaire.run(env, BigMoney(7), 48, province_points=True)
    assert (result.games, result.limited, result.forced) == (48, 0, 0)
    four, eight = (np.array(result.taken[k]) for k in (4, 8))
    assert len(four) == len(eight) == 48 and result.piles == []
    assert (four >= 5).all() and (eight > four.min()).all()
    assert 15 <= four.mean() <= 19 and 23 <= eight.mean() <= 29
    assert result.idle_points == [3] * 48


def test_the_pile_buyer_ends_every_game_on_three_empty_piles():
    kingdom = solitaire.SETS["First Game"]
    env = dm.VecEnv(16, 7, kingdom=kingdom)
    result = solitaire.run(env, example.learner_of("piles", kingdom, 7), 32)
    assert (result.games, result.limited, len(result.piles)) == (32, 0, 32)
    assert min(result.piles) >= 28


def test_every_recommended_set_is_a_kingdom_the_engine_plays():
    for name, kingdom in solitaire.SETS.items():
        assert len(set(kingdom)) == 10 and set(kingdom) <= set(dm.kingdom_cards()), name
        dm.VecEnv(1, 1, kingdom=kingdom).reset()


_TURN_NUMBER = FIELDS["turn_number"].offset
_ASKER = FIELDS["asker"].offset
_ASKER_KIND = FIELDS["asker_kind"].offset


class Recorder:
    """Wraps a learner on a one-row environment and keeps, per game, the turn number and the
    answer of each of its decisions: the counting of the example, redone from the decisions."""

    def __init__(self, learner):
        self.learner = learner
        self.games: list[list[tuple[int, int, bool]]] = []
        self.last = 1 << 30

    def __call__(self, obs, mask):
        actions = self.learner(obs, mask)
        turn = int(obs[0, _TURN_NUMBER])
        if turn < self.last:
            self.games.append([])
        self.last = turn
        buy = obs[0, _ASKER_KIND] == 0 and obs[0, _ASKER] == PHASES.index("buy")
        self.games[-1].append((turn, int(actions[0]), bool(buy)))
        return actions

    def own_turns(self, game):
        """The learner's own turn at each decision: how many different turn numbers it has
        decided in so far."""
        seen: list[int] = []
        for turn, _, _ in game:
            if turn not in seen:
                seen.append(turn)
            yield len(seen)

    def province_turns(self, game, k):
        """The learner's own turn of its k-th Province bought, or None."""
        province, count = choice_of("Province"), 0
        for own, (_, action, buy) in zip(self.own_turns(game), game):
            count += buy and action == province
            if count == k:
                return own
        return None


def test_own_turn_counts_the_learners_turns_from_one():
    turns = np.arange(1, 9)
    odd, even = turns[0::2], turns[1::2]
    assert solitaire.own_turn_of(odd, np.zeros(4, np.int64)).tolist() == [1, 2, 3, 4]
    assert solitaire.own_turn_of(even, np.ones(4, np.int64)).tolist() == [1, 2, 3, 4]


def test_the_turns_of_the_goals_equal_a_count_of_the_learners_own_turns_game_by_game():
    kingdom = solitaire.SETS["First Game"]
    env = dm.VecEnv(1, 3, kingdom=kingdom)
    money = Recorder(BigMoney(3))
    result = solitaire.run(env, money, 12, province_points=True)
    assert len(money.games) == 12
    for k in (4, 8):
        assert result.taken[k] == [money.province_turns(g, k) for g in money.games]
    env = dm.VecEnv(1, 3, kingdom=kingdom)
    piles = Recorder(example.learner_of("piles", kingdom, 3))
    result = solitaire.run(env, piles, 6)
    assert result.piles == [list(piles.own_turns(g))[-1] for g in piles.games]


def test_a_final_province_is_not_read_as_a_pile_ending_without_the_final_score():
    kingdom = solitaire.SETS["First Game"]
    by_score = solitaire.run(dm.VecEnv(16, 7, kingdom=kingdom), BigMoney(7), 48, province_points=True)
    by_piles = solitaire.run(dm.VecEnv(16, 7, kingdom=kingdom), BigMoney(7), 48, province_points=False)
    assert by_piles.piles == [] and by_piles.taken == by_score.taken


def test_an_ending_with_the_provinces_gone_and_three_empty_piles_reaches_both_goals():
    kingdom = solitaire.SETS["Improvements"]
    env = dm.VecEnv(64, 1, kingdom=kingdom)
    result = solitaire.run(env, example.learner_of("witch", kingdom, 1), 256, province_points=True)
    assert result.limited == 0 and len(result.taken[8]) == 256
    assert 0 < len(result.piles) < 256
    assert not Counter(result.piles) - Counter(result.taken[8])


def junk_then_remodel(obs, mask):
    """Buys Provinces and, before turn 60, Gold and Silver, then empties Copper and Curse, so
    that a buy decision with no coin has Stop alone and is answered unseen. Cellar discards the
    Treasures and Remodel turns what it can into Provinces."""
    row, legal = obs[0], mask[0]
    cards, left = solitaire.get(row, "card"), solitaire.get(row, "known")[solitaire.ZONES.index("supply")]
    pile = {int(c): int(n) for c, n in zip(cards, left) if c >= 0}

    def first(*names):
        wanted = (choice_of(name) for name in names)
        return next((a for a in wanted if legal[a]), None)

    def has(name, more_than=0):
        return pile[dm.card_number(name)] > more_than

    asker_kind, asker, step = (row[FIELDS[f].offset] for f in ("asker_kind", "asker", "step"))
    answer = None
    if asker_kind == 1 and asker == dm.card_number("Remodel") and step == 0:
        answer = first("Province", "Gold", "Curse", "Estate", "Copper")
    elif asker_kind == 1 and asker == dm.card_number("Remodel"):
        offered = [int(a) - dm.FIRST_CARD for a in np.flatnonzero(legal) if a >= dm.FIRST_CARD]
        sign = -1 if has("Copper") or has("Curse") else 1
        answer = first("Province")
        if answer is None:
            answer = dm.FIRST_CARD + min(offered, key=lambda c: (sign * pile[c], c))
    elif asker_kind == 1 and asker == dm.card_number("Cellar"):
        answer = first("Copper", "Silver", "Curse", "Estate")
    elif asker_kind == 0 and asker == PHASES.index("action"):
        answer = first("Cellar", "Remodel")
    elif asker_kind == 0 and asker == PHASES.index("buy"):
        wanted = ["Province"]
        wanted += ["Remodel"] if has("Remodel", 7) else []
        wanted += ["Cellar"] if has("Cellar", 6) else []
        wanted += ["Gold", "Silver"] if row[FIELDS["turn_number"].offset] < 60 else []
        answer = first(*wanted, "Copper", "Curse")
    else:
        answer = first("Gold", "Silver", "Copper")
    if answer is None:
        answer = dm.STOP if legal[dm.STOP] else int(legal.argmax())
    return np.array([answer])


def the_first_game_to_end(seed, turn_limit=1000):
    env = dm.VecEnv(1, seed, kingdom=solitaire.SETS["First Game"], turn_limit=turn_limit)
    driver = solitaire.Driver(env)
    while True:
        actions = junk_then_remodel(driver.obs, driver.mask) if len(driver.rows) else np.zeros(0, np.int64)
        if ended := driver.step(actions):
            return ended[0]


def test_a_pile_emptied_by_the_last_asked_gain_ends_the_game():
    # Remodel gains the last Cellar on turn 145, and the buy decision after it has Stop alone.
    ended = the_first_game_to_end(9)
    assert not ended.limited and ended.piles == 73


def test_a_province_gained_by_the_last_asked_decision_before_the_cut_is_counted():
    # Remodel gains the fourth Province on turn 126, the last within the limit.
    ended = the_first_game_to_end(215, turn_limit=126)
    assert ended.limited and ended.taken == {4: 63}


SEEDS_THAT_TRASH = 100


def trashing_provinces(kingdom):
    """A rule that buys Provinces and every trasher of ``kingdom``, and on every other turn
    trashes the Provinces it can: Remodel then takes something else."""
    trashers = [c for c in ("Chapel", "Sentry", "Remodel") if c in solitaire.SETS[kingdom]]
    rules = (Rule("Province"), Rule("Gold"), *(Rule(c, OwnAtMost(c, 0)) for c in trashers), Rule("Silver"))
    bot, province = FixedBot(rules, tuple(trashers)), choice_of("Province")

    def policy(obs, mask):
        actions = bot(obs, mask)
        odd = obs[:, FIELDS["turn_number"].offset] % 4 < 2
        asker = np.where(obs[:, FIELDS["asker_kind"].offset] == 1, obs[:, FIELDS["asker"].offset], -1)
        step = obs[:, FIELDS["step"].offset]
        deck = solitaire.get(obs, "deck_position")[np.arange(len(obs)), obs[:, FIELDS["viewer"].offset]]
        for i in np.flatnonzero(odd):
            if asker[i] == dm.card_number("Chapel") and mask[i, province]:
                actions[i] = province
            elif asker[i] == dm.card_number("Remodel") and step[i] == 0 and mask[i, province]:
                actions[i] = province
            elif asker[i] == dm.card_number("Remodel") and step[i] == 1 and mask[i, choice_of("Estate")]:
                actions[i] = choice_of("Estate")
            elif asker[i] == dm.card_number("Sentry") and step[i] == 0 and deck[i, 0] == dm.card_number("Province"):
                actions[i] = int(mask[i].argmax())  # the first mode trashes
        return actions

    return policy


def test_the_province_goals_of_games_that_trash_equal_a_count_of_the_cards():
    """Each game has an uncut twin, answered alike, whose true position gives the cards the
    learner holds and has trashed after every step, the one that cuts the game too."""
    seen = Counter()
    for kingdom in ("First Game", "Size Distortion", "Silver & Gold"):
        policy, cards = trashing_provinces(kingdom), solitaire.SETS[kingdom]
        for seed in range(SEEDS_THAT_TRASH):
            cut, twin = dm.VecEnv(1, seed, kingdom=cards, turn_limit=50), dm.VecEnv(1, seed, kingdom=cards)
            driver, other = solitaire.Driver(cut), twin.reset()
            seat = int(other.seat_a[0])
            taken, held, now, ended = {}, {}, 0, []
            while not ended:
                turn = int(solitaire.own_turn_of(other.obs[:, FIELDS["turn_number"].offset], other.seat_a)[0])
                if len(driver.rows):
                    answers = policy(driver.obs, driver.mask)
                    theirs = answers
                else:
                    answers, theirs = np.zeros(0, np.int64), solitaire.decline(other.mask)[0]
                before = twin.debug_true_game(0, 0)
                other = twin.step(theirs, out=other)
                [*ended] = driver.step(answers)
                if other.done[0]:
                    before.step(int(theirs[0]))
                    position = before
                else:
                    position = twin.debug_true_game(0, 0)
                obs = position.observe(seat)[0][None]
                count = int(View(obs).own_count("Province")[0])
                trash = solitaire.get(obs, "known")[0, ZONES.index("trash")]
                gone = count + int(trash[solitaire.get(obs, "card")[0] == dm.card_number("Province")].sum())
                seen["fell"] += count < now
                now = count
                for k in solitaire.PROVINCE_GOALS:
                    if count >= k:
                        held.setdefault(k, turn)
                    if gone >= k:
                        taken.setdefault(k, turn)
            [game] = ended
            assert (game.taken, game.held) == (taken, held), (kingdom, seed)
            seen["cut with a count the trash lowers"] += game.limited and now < 4 <= gone
            seen["lost after being held"] += 4 in held and now < 4
    for name in ("fell", "cut with a count the trash lowers", "lost after being held"):
        assert seen[name] > 0, (name, seen)


def last_estate_before_militia(obs, mask):
    """Builds an engine until turn 50, then empties Copper and Curse and leaves one card in every
    other pile. Workshop takes the last Estate only with Militia and no Treasure in hand, and
    Militia is played after it."""
    answers = []
    for row, legal in zip(obs, mask, strict=True):
        cards, known = solitaire.get(row, "card"), solitaire.get(row, "known")
        own_hand = known[solitaire.ZONES.index(f"hand{row[FIELDS['actor'].offset]}")]
        pile = {int(c): int(n) for c, n in zip(cards, known[solitaire.ZONES.index("supply")], strict=True)}
        hand = {int(c): int(n) for c, n in zip(cards, own_hand, strict=True)}

        def left(name, pile=pile):
            return pile[dm.card_number(name)]

        def held(*names, hand=hand):
            return sum(hand.get(dm.card_number(name), 0) for name in names)

        def not_last(*names, left=left):
            return [name for name in names if left(name) > 1]

        asker_kind, asker, step = (int(row[FIELDS[f].offset]) for f in ("asker_kind", "asker", "step"))
        junk = [name for name in ("Copper", "Curse") if left(name) > 0]
        ready = not junk and left("Estate") <= 1 and held("Militia") > 0 and held("Copper", "Silver", "Gold") == 0
        if asker_kind == 0 and asker == PHASES.index("action"):
            wanted = ["Village", "Laboratory", "Market", "Festival", "Sentry", "Moneylender"]
            wanted += ["Workshop", "Militia"] if ready or junk else ["Remodel", "Workshop"]
        elif asker_kind == 0 and asker == PHASES.index("buy"):
            if row[FIELDS["turn_number"].offset] < 50:
                engine = ("Laboratory", "Festival", "Sentry", "Market", "Militia", "Village", "Workshop", "Moneylender")
                wanted = not_last(*engine)
            else:
                cheap = ("Estate", "Laboratory", "Village", "Workshop", "Militia", "Sentry", "Moneylender", "Remodel")
                wanted = junk or not_last(*cheap, "Duchy")
        elif asker_kind == 1 and asker == dm.card_number("Workshop"):
            cheap = ("Estate", "Village", "Militia", "Workshop", "Moneylender", "Remodel", "Silver")
            wanted = ["Estate"] if ready else junk or not_last(*cheap)
        elif asker_kind == 1 and asker == dm.card_number("Remodel") and step > 0:
            wanted = junk or not_last("Estate", "Village", "Workshop", "Militia", "Silver")
        elif asker_kind == 1:
            wanted = ["Copper", "Curse", "Silver", "Estate"]
        else:
            wanted = ["Copper", "Silver", "Gold"]
        fallback = dm.STOP if legal[dm.STOP] else int(legal.argmax())
        answers.append(next((a for a in map(choice_of, wanted) if legal[a]), fallback))
    return np.array(answers, np.int64)


NO_CARD_COSTS_TWO = (
    "Militia", "Workshop", "Village", "Festival", "Remodel", "Market", "Moneylender", "Sentry", "Laboratory", "Council Room"
)  # fmt: skip


def test_a_game_that_ends_after_the_idle_seats_answer_is_read():
    # Workshop gains the last Estate, Militia asks the idle seat, and the learner's buy decision
    # with two coins and no card that cheap has Stop alone and is answered unseen.
    env = Watched(32, 0, kingdom=NO_CARD_COSTS_TWO, turn_limit=3000)
    driver, seats = solitaire.Driver(env), set()
    for _ in range(100_000):
        idle, turn = env.batch.seat != env.batch.seat_a, env.batch.obs[:, FIELDS["turn_number"].offset].copy()
        actions = last_estate_before_militia(driver.obs, driver.mask) if len(driver.rows) else np.zeros(0, np.int64)
        ended = driver.step(actions)
        for row, e in zip(np.flatnonzero(env.batch.done), ended, strict=True):
            if idle[row]:
                seat = int(env.batch.ended_seat_a[row])
                assert turn[row] % 2 == 1 - seat, "the idle seat answered in the learner's turn"
                assert not e.limited and e.piles == (turn[row] + 1) // 2
                seats.add(seat)
        if seats == {0, 1}:
            return
    raise AssertionError(f"such an ending was reached with the learner in the seats {seats} only")


def test_a_province_gained_in_the_idle_seats_turn_stops_the_run(monkeypatch):
    def buys(mask):
        wanted = [choice_of(name) for name in ("Province", "Gold", "Silver", "Copper")] + [dm.STOP]
        actions = [next((a for a in wanted if legal[a]), int(legal.argmax())) for legal in mask]
        return np.array(actions, np.int64), np.zeros(len(mask), np.bool_)

    monkeypatch.setattr(solitaire, "decline", buys)
    with pytest.raises(AssertionError, match="in the idle seat's turn"):
        solitaire.run(dm.VecEnv(16, 7, kingdom=solitaire.SETS["First Game"]), never_buys, 16)


def test_the_last_province_gained_in_the_idle_seats_turn_stops_the_run(monkeypatch):
    env = dm.VecEnv(16, 7, kingdom=solitaire.SETS["First Game"])
    learner, driver = BigMoneyGreening(7), solitaire.Driver(env)
    supply, province = solitaire.ZONES.index("supply"), dm.card_number("Province")
    left_after = []

    def buys_the_last(mask):
        batch, actions = driver._batch, []
        for row, legal in zip(batch.obs[driver._idle], mask, strict=True):
            left = int(solitaire.get(row, "known")[supply][solitaire.get(row, "card") == province].sum())
            wanted = [choice_of(name) for name in (["Province"] if left == 1 else []) + ["Gold", "Silver", "Copper"]]
            actions.append(next((a for a in [*wanted, dm.STOP] if legal[a]), int(legal.argmax())))
            left_after.append(left - (left == 1 and actions[-1] == choice_of("Province")))
        return np.array(actions, np.int64), np.zeros(len(mask), np.bool_)

    monkeypatch.setattr(solitaire, "decline", buys_the_last)
    with pytest.raises(AssertionError, match="in the idle seat's turn"):
        for _ in range(20_000):
            driver.step(learner(driver.obs, driver.mask) if len(driver.rows) else np.zeros(0, np.int64))
    assert 0 in left_after


def test_a_kind_outside_the_supply_is_no_empty_pile():
    with_pooka = ("Pooka", "Cellar", "Market", "Militia", "Mine", "Moat", "Remodel", "Smithy", "Village", "Workshop")
    heirlooms = [dm.card_number(c) for c in ("Cursed Gold", "Goat", "Pasture")]
    for kingdom in (with_pooka, None):  # None: games of 17 and more kinds follow each other in a row
        env, learner, empties = Watched(32, 10001, kingdom=kingdom, turn_limit=200), BigMoneyGreening(10001), Counter()
        driver = solitaire.Driver(env)
        while empties.total() < 400:
            ended = driver.step(learner(driver.obs, driver.mask) if len(driver.rows) else np.zeros(0, np.int64))
            for row, e in zip(np.flatnonzero(env.batch.done), ended, strict=True):
                cards, left = env.batch.ended_card[row], env.batch.ended_supply[row]
                assert kingdom is None or heirlooms[0] in cards
                empty = int(((cards >= 0) & ~np.isin(cards, heirlooms) & (left == 0)).sum())
                assert e.limited or (e.piles is not None) == (empty >= 3)
                empties[min(empty, 3)] += not e.limited
        assert empties[2] > 0 and empties[3] > 0


def never_buys(obs, mask):
    return np.where(mask[:, dm.STOP], dm.STOP, mask.argmax(axis=1))


def test_games_cut_by_the_turn_limit_are_counted_apart_and_enter_no_mean():
    kingdom = solitaire.SETS["First Game"]
    env = dm.VecEnv(16, 7, kingdom=kingdom, turn_limit=30)
    result = solitaire.run(env, never_buys, 16)
    assert (result.games, result.limited) == (16, 16)
    assert result.taken == {4: [], 8: []} and result.piles == [] and result.idle_points == []
    env = dm.VecEnv(16, 7, kingdom=kingdom, turn_limit=70)
    result = solitaire.run(env, example.learner_of("piles", kingdom, 7), 64)
    assert 0 < len(result.piles) < 64 and result.limited + len(result.piles) == 64
    assert len(result.idle_points) == len(result.piles)
    assert max(result.piles) <= 35
    env = dm.VecEnv(16, 7, kingdom=kingdom, turn_limit=34)
    result = solitaire.run(env, BigMoney(7), 48, province_points=True)
    assert result.limited == 48 and result.taken[8] == [] and result.piles == []
    assert 0 < len(result.taken[4]) < 48 and max(result.taken[4]) <= 20


class Watched(dm.VecEnv):
    """A ``VecEnv`` that keeps the batch it last returned."""

    def reset(self, out=None):
        self.batch = super().reset(out)
        return self.batch

    def step(self, actions, out=None):
        self.batch = super().step(actions, out)
        return self.batch


def test_a_policy_receives_the_learners_rows_and_never_one_of_the_idle_seat():
    env = Watched(8, 5, kingdom=solitaire.SETS["First Game"])
    money = BigMoney(5)
    idle_rows = 0

    def policy(obs, mask):
        nonlocal idle_rows
        learner = env.batch.seat == env.batch.seat_a
        idle_rows += int((~learner).sum())
        assert np.array_equal(obs, env.batch.obs[learner])
        assert np.array_equal(mask, env.batch.mask[learner])
        return money(obs, mask)

    solitaire.run(env, policy, 16, province_points=True)
    assert idle_rows > 0


def games_below(env, policy, n):
    """The ``Ended`` of games 0 to n - 1 of ``env``'s seed stream, by game number."""
    driver = solitaire.Driver(env)
    found = {}
    for _ in range(1000 * n):
        actions = policy(driver.obs, driver.mask) if len(driver.rows) else np.zeros(0, np.int64)
        found.update((e.game, e) for e in driver.step(actions) if e.game < n)
        if len(found) == n:
            return found
    raise AssertionError(f"games never ended: {sorted(set(range(n)) - set(found))}")


def test_each_game_ends_the_same_however_many_games_run_side_by_side():
    kingdom = solitaire.SETS["Improvements"]
    for limit, learner in ((dm.DEFAULT_TURN_LIMIT, "witch"), (34, "money")):
        alone, few, many = (
            games_below(
                dm.VecEnv(rows, 1, kingdom=kingdom, turn_limit=limit), example.learner_of(learner, kingdom, 1), 24
            )
            for rows in (1, 5, 32)
        )
        assert alone == few == many
        assert sorted(alone) == list(range(24))
        reached = sum(4 in e.taken for e in alone.values())
        assert reached == 24 if learner == "witch" else 0 < reached < 24


def test_a_game_cut_at_the_limit_is_reported_as_cut_and_reaches_no_goal_it_had_not_reached():
    kingdom = solitaire.SETS["First Game"]
    cut = games_below(dm.VecEnv(16, 7, kingdom=kingdom, turn_limit=34), BigMoney(7), 48)
    for e in cut.values():
        assert (e.limited, e.piles, e.score, e.idle_score) == (True, None, None, None)
        assert set(e.taken) <= {4} and all(turn <= 20 for turn in e.taken.values())
    assert 0 < sum(4 in e.taken for e in cut.values()) < 48


def test_a_cut_game_keeps_the_goal_that_the_last_answer_reached():
    kingdom = solitaire.SETS["First Game"]
    for limit in (33, 34):  # the learner's answer is what gets cut: first seat at 33, second at 34
        money = Recorder(BigMoney(3))
        result = solitaire.run(dm.VecEnv(1, 3, kingdom=kingdom, turn_limit=limit), money, 48)
        assert result.limited == len(money.games) == 48
        for k in (4, 8):
            assert result.taken[k] == [t for g in money.games if (t := money.province_turns(g, k)) is not None]
        assert any(
            g[-1][0] == limit and money.province_turns(g, 4) == list(money.own_turns(g))[-1] for g in money.games
        )
