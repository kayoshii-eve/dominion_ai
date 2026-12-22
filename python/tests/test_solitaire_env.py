"""``dominion.solitaire_env``: the learner's decisions with their rewards and ends, checked
against what ``solitaire.Driver`` records for the same games, and ``advantages`` against a plain
recursion."""

from collections import defaultdict

import numpy as np
import pytest
from test_solitaire import example, trashing_provinces

import dominion as dm
from dominion import bots, evolved, layout, solitaire, solitaire_env
from dominion.evaluate import evaluate
from dominion.layout import FIELDS
from dominion.policies import choice_of
from dominion.solitaire_env import Resolved, SolitaireEnv, TurnMeter, actions_played, advantages

FIRST_GAME = solitaire.SETS["First Game"]
IMPROVEMENTS = solitaire.SETS["Improvements"]
SILVER_AND_GOLD = solitaire.SETS["Silver & Gold"]
_TURN_NUMBER = FIELDS["turn_number"].offset


def own_turn(obs):
    return (int(obs[_TURN_NUMBER]) + 1) // 2


def fixed(name, kingdom):
    """A learner of examples/solitaire.py whose every answer depends on its row alone."""
    policy = example.learner_of(name, kingdom, 0)
    policy.uniform = lambda obs, mask: solitaire.decline(mask)[0]
    return policy


class Episodes:
    """Plays ``env`` until games 0 to ``games`` - 1 of the seed stream have ended their episode,
    keeping every decision handed out and everything resolved."""

    def __init__(self, env, policy, games):
        self.obs, self.actions, self.game, self.parts, self.ends_per_step = [], [], [], [], []
        over = set()
        while not over >= set(range(games)):
            assert len(self.parts) < 5_000, f"games {sorted(set(range(games)) - over)} never ended their episode"
            assert np.array_equal(env.ids, np.arange(len(self.game), len(self.game) + len(env.ids)))
            self.obs.extend(env.obs)
            self.game.extend(env.game.tolist())
            actions = policy(env.obs, env.mask)
            self.actions.extend(actions.tolist())
            resolved = env.step(actions)
            self.parts.append(resolved)
            ended = resolved.next < 0
            assert np.array_equal(ended, resolved.terminated | resolved.truncated)
            assert not (resolved.terminated & resolved.truncated).any()
            self.ends_per_step.append(int(ended.sum()))
            over.update(resolved.game[ended].tolist())
        self.all = Resolved.concat(self.parts)
        self.of = {int(i): k for k, i in enumerate(self.all.id)}
        assert len(self.of) == len(self.all.id), "a decision was resolved twice"
        self.chains = self._chains(games)

    def _chains(self, games):
        """Game number to the positions in ``all`` of its episode's decisions, in order."""
        ids = defaultdict(list)
        for i, game in enumerate(self.game):
            ids[game].append(i)
        chains = {}
        for game in range(games):
            chain = [self.of[i] for i in ids[game]]
            assert self.all.game[chain].tolist() == [game] * len(chain)
            assert self.all.next[chain].tolist() == [*ids[game][1:], -1]
            chains[game] = chain
        return chains

    def returns(self):
        return {g: float(self.all.reward[c].sum()) for g, c in self.chains.items()}

    def terminated(self):
        return {g: bool(self.all.terminated[c[-1]]) for g, c in self.chains.items()}


def driven(n, seed, kingdom, limit, policy, games):
    """The ``Ended`` of games 0 to ``games`` - 1 as ``solitaire.Driver`` records them."""
    driver = solitaire.Driver(dm.VecEnv(n, seed, kingdom=kingdom, turn_limit=2 * limit))
    found = {}
    while len(found) < games:
        actions = policy(driver.obs, driver.mask) if len(driver.rows) else np.zeros(0, np.int64)
        found.update((e.game, e) for e in driver.step(actions) if e.game < games)
    return found


def goal_turn(ended, goal):
    return solitaire.GOALS[goal].turn(ended)


@pytest.mark.parametrize(
    "kingdom, goal, learner, limit",
    [
        (FIRST_GAME, 1, "money", 17),
        (FIRST_GAME, 2, "money", 26),
        (FIRST_GAME, 3, "piles", 35),
        (IMPROVEMENTS, 1, "witch", 17),
        (IMPROVEMENTS, 2, "witch", 28),
        (IMPROVEMENTS, 3, "piles", 35),
    ],
)
def test_an_episode_returns_minus_the_turns_the_driver_records_or_minus_the_limit(kingdom, goal, learner, limit):
    games = 64
    played = Episodes(SolitaireEnv(16, 5, kingdom, goal, limit), fixed(learner, kingdom), games)
    ended = driven(16, 5, kingdom, limit, fixed(learner, kingdom), games)
    turns = {g: goal_turn(e, goal) for g, e in ended.items()}
    assert played.terminated() == {g: t is not None for g, t in turns.items()}
    assert played.returns() == {g: -(limit if t is None else t) for g, t in turns.items()}
    assert 0 < sum(played.terminated().values()) < games, "one kind of end was not reached"


@pytest.mark.parametrize("goal", [1, 2, 4, 5])
def test_an_episode_of_games_that_trash_ends_when_the_driver_says_so(goal):
    policy, limit, games = trashing_provinces("First Game"), 60, 64
    played = Episodes(SolitaireEnv(16, 5, FIRST_GAME, goal, limit), policy, games)
    ended = driven(16, 5, FIRST_GAME, limit, policy, games)
    turns = {g: goal_turn(e, goal) for g, e in ended.items()}
    assert played.returns() == {g: -(limit if t is None else t) for g, t in turns.items()}
    if goal == 4:
        assert any(e.held.get(4) != e.taken.get(4) for e in ended.values()), "trashing changed no game"


@pytest.mark.parametrize("goal, learner, limit", [(2, "piles", 60), (3, "money", 45)])
def test_a_game_that_ends_by_its_rules_short_of_the_goal_returns_minus_the_limit(goal, learner, limit):
    played = Episodes(SolitaireEnv(16, 5, FIRST_GAME, goal, limit), fixed(learner, FIRST_GAME), 64)
    ended = driven(16, 5, FIRST_GAME, limit, fixed(learner, FIRST_GAME), 64)
    short = [g for g, e in ended.items() if not e.limited and goal_turn(e, goal) is None]
    assert short
    for g in short:
        assert played.returns()[g] == -limit and not played.terminated()[g]
        assert played.all.truncated[played.chains[g][-1]]


def test_a_goal_reached_on_the_turn_the_game_is_cut_ends_the_episode_reached():
    limit, games = 17, 128
    played = Episodes(SolitaireEnv(16, 5, FIRST_GAME, 1, limit), fixed("money", FIRST_GAME), games)
    province = choice_of("Province")
    bought_last = 0
    for game, chain in played.chains.items():
        ids = played.all.id[chain].tolist()
        buys = [i for i in ids if played.actions[i] == province]
        assert played.terminated()[game] == (len(buys) >= 4), f"game {game}"
        bought_last += len(buys) == 4 and buys[-1] == ids[-1] and own_turn(played.obs[ids[-1]]) == limit
    assert bought_last > 0, "no game was cut on the answer that reached the goal"


def test_the_minus_one_of_a_turn_goes_to_the_decision_that_passed_it():
    played = Episodes(SolitaireEnv(8, 2, FIRST_GAME, 1), fixed("money", FIRST_GAME), 16)
    for chain in played.chains.values():
        turns = [own_turn(played.obs[i]) for i in played.all.id[chain]]
        assert turns[0] == 1
        expected = [-1.0] + [0.0] * (len(chain) - 1)
        for k in range(len(chain) - 1):
            expected[k] -= turns[k + 1] - turns[k]
        assert played.all.reward[chain].tolist() == expected


class Watched(dm.VecEnv):
    """A ``VecEnv`` that keeps its last batch and notes the games that ended on an answer of the
    idle seat."""

    def reset(self, out=None):
        self.batch = super().reset(out)
        self.ended_on_idle = []
        Watched.last = self
        return self.batch

    def step(self, actions, out=None):
        idle = self.batch.seat != self.batch.seat_a
        self.batch = super().step(actions, out)
        self.ended_on_idle += self.batch.ended_game[self.batch.done & idle].tolist()
        return self.batch


def test_only_the_learners_rows_are_handed_out(monkeypatch):
    monkeypatch.setattr(solitaire_env, "VecEnv", Watched)
    env = SolitaireEnv(8, 5, FIRST_GAME, 1, limit=30)
    money = fixed("money", FIRST_GAME)
    hidden = 0
    for _ in range(600):
        batch = Watched.last.batch
        rows = [int(np.flatnonzero(batch.game == g)[0]) for g in env.game]
        assert len(set(rows)) == len(rows) > 0
        assert (batch.seat[rows] == batch.seat_a[rows]).all()
        assert np.array_equal(env.obs, batch.obs[rows]) and np.array_equal(env.mask, batch.mask[rows])
        hidden += int((batch.seat == batch.seat_a).sum()) - len(rows)
        env.step(money(env.obs, env.mask))
    assert hidden > 0 and env.ruled > 0, "no learner row of a finished episode was hidden"


def test_a_game_cut_on_the_idle_seats_answer_ends_its_episode_and_so_do_several_at_once(monkeypatch):
    monkeypatch.setattr(solitaire_env, "VecEnv", Watched)
    env = SolitaireEnv(32, 7, FIRST_GAME, 2, limit=10)
    played = Episodes(env, fixed("money", FIRST_GAME), 64)
    on_idle = [g for g in Watched.last.ended_on_idle if g < 64]
    assert 0 < len(on_idle) < 64
    assert played.returns() == {g: -10.0 for g in range(64)}
    assert not any(played.terminated().values())
    assert max(played.ends_per_step) > 1


@pytest.mark.parametrize("goal, learner, limit", [(1, "witch", 17), (2, "witch", 28), (3, "piles", 35)])
def test_a_games_episode_is_the_same_however_many_games_run_side_by_side(goal, learner, limit):
    def episodes(n):
        env = SolitaireEnv(n, 1, IMPROVEMENTS, goal, limit)
        played = Episodes(env, fixed(learner, IMPROVEMENTS), 24)
        a = played.all
        return {
            g: [(played.obs[a.id[i]].tobytes(), a.reward[i], a.terminated[i], a.truncated[i]) for i in chain]
            for g, chain in played.chains.items()
        }

    alone = episodes(1)
    assert alone == episodes(5) == episodes(32)


def plain_advantages(window, values, gamma, lam):
    """The recursion that defines the estimate, one decision at a time."""
    at = {int(i): k for k, i in enumerate(window.id)}

    def of(k):
        following = int(window.next[k])
        delta = float(window.reward[k]) - values[window.id[k]]
        if following < 0:
            return delta
        delta += gamma * values[following]
        return delta + gamma * lam * of(at[following]) if following in at else delta

    out = np.array([of(k) for k in range(len(window.id))])
    return out, out + values[window.id]


@pytest.mark.parametrize("lam", [0.0, 0.95, 1.0])
@pytest.mark.parametrize("gamma", [1.0, 0.9])
def test_advantages_and_returns_equal_the_plain_recursion_on_rollouts_cut_mid_episode(gamma, lam):
    played = Episodes(SolitaireEnv(8, 3, FIRST_GAME, 1, limit=20), fixed("money", FIRST_GAME), 24)
    values = np.random.default_rng(0).normal(-10.0, 5.0, len(played.game))
    steps, cut, ended = 37, 0, 0
    for start in range(0, len(played.parts), steps):
        window = Resolved.concat(played.parts[start : start + steps])
        cut += int(((window.next >= 0) & ~np.isin(window.next, window.id)).sum())
        ended += int((window.next < 0).sum())
        first = int(window.id.min())
        got = advantages(window, values[first:], gamma, lam, first_id=first)
        want = plain_advantages(window, values, gamma, lam)
        np.testing.assert_allclose(got[0], want[0], rtol=0, atol=1e-9)
        np.testing.assert_allclose(got[1], want[1], rtol=0, atol=1e-9)
    assert cut > 0 and ended > 0


def test_values_that_do_not_cover_a_window_are_refused():
    env = SolitaireEnv(4, 3, FIRST_GAME, 2)
    money = fixed("money", FIRST_GAME)
    window = Resolved.concat([env.step(money(env.obs, env.mask)) for _ in range(20)])
    values = np.zeros(int(env.ids.max()) + 1)
    with pytest.raises(ValueError, match="values holds"):
        advantages(window, values, 1.0, 0.95, first_id=int(window.id.min()) + 1)
    with pytest.raises(ValueError, match="values holds"):
        advantages(window, values[: int(window.next.max())], 1.0, 0.95)


def test_a_call_that_cannot_be_answered_is_refused_and_moves_nothing():
    env = SolitaireEnv(4, 3, FIRST_GAME, 2)
    ids, obs = env.ids.copy(), env.obs.copy()
    with pytest.raises(ValueError, match="integer actions"):
        env.step(np.zeros(len(ids) + 1, np.int64))
    with pytest.raises(dm.IllegalActionError):
        env.step(np.full(len(ids), dm.ACTIONS - 1))
    assert np.array_equal(env.ids, ids) and np.array_equal(env.obs, obs)
    env.step(fixed("money", FIRST_GAME)(env.obs, env.mask))


@pytest.mark.parametrize(
    "kingdom, goal, limit, message",
    [
        (FIRST_GAME, 8, 100, "goal"),
        (FIRST_GAME, 2, 0, "limit"),
        ((*FIRST_GAME[:9], "Outpost"), 2, 100, "extra turns"),
    ],
)
def test_a_task_the_environment_cannot_count_is_refused(kingdom, goal, limit, message):
    with pytest.raises(ValueError, match=message):
        SolitaireEnv(4, 1, kingdom, goal, limit)


def rows_of(kingdom, seed, policy, games, cap):
    """Every learner row of games 0 to ``games`` - 1, by game, one game at a time."""
    driver = solitaire.Driver(dm.VecEnv(1, seed, kingdom=kingdom, turn_limit=2 * cap))
    rows = defaultdict(list)
    ended = set()
    while not ended >= set(range(games)):
        actions = np.zeros(0, np.int64)
        if len(driver.rows):
            rows[int(driver.game[0])].append(driver.obs[0])
            actions = policy(driver.obs, driver.mask)
        ended.update(e.game for e in driver.step(actions))
    return rows


def turn_of(obs):
    return (int(obs[_TURN_NUMBER]) + 1 - int(layout.get(obs, "viewer"))) // 2


@pytest.mark.parametrize("goal, kingdom", [(6, FIRST_GAME), (7, SILVER_AND_GOLD)])
def test_a_strength_goal_ends_the_episode_on_the_first_turn_that_shows_it(goal, kingdom, monkeypatch):
    # 16 coins is beyond these bots; 6 takes a Silver, so no game's first decision shows it.
    monkeypatch.setattr(solitaire_env, "COINS_GOAL", 6)
    games, cap = 12, 30
    # Chapel trashes the deck down to 5 cards or fewer, so a turn starts with all of it in hand:
    # the decision before the one that shows it is then of the turn before.
    thin = bots.FixedBot(
        (bots.Rule("Chapel", bots.OwnAtMost("Chapel", 0)), bots.Rule("Silver", bots.OwnAtMost("Silver", 1))), ("Chapel",)
    )
    bot = lambda: fixed("money", kingdom) if goal == 6 else thin

    def shows(obs):
        if int(layout.get(obs, "turn_player")) != int(layout.get(obs, "viewer")):
            return False
        if goal == 6:
            return int(layout.get(obs, "turn_coins")) >= 6
        size, viewer = layout.get(obs, "size"), int(layout.get(obs, "viewer"))
        return not sum(int(size[dm.layout.ZONES.index(f"{z}{viewer}")]) for z in ("deck", "discard"))

    rows = rows_of(kingdom, 3, bot(), games, cap)
    first = [next((turn_of(o) for o in rows[g] if shows(o)), None) for g in range(games)]
    episodes = Episodes(SolitaireEnv(4, 3, kingdom, goal, cap), bot(), games)
    assert [-episodes.returns()[g] for g in range(games)] == [cap if t is None else t for t in first]
    assert [episodes.terminated()[g] for g in range(games)] == [t is not None for t in first]
    assert any(t is not None for t in first)
    assert evaluate(bot(), kingdom, goal, 3, games, cap=cap, rows=4).values.tolist() == [cap if t is None else t for t in first]


def test_each_turns_measures_are_those_of_its_own_game():
    """Smithy draws 3, so a turn that plays one Smithy and nothing else has 8 cards in hand and in
    play; the first turn has 5 cards, 5 left to draw and as many coins as Coppers in hand."""
    games, cap = 24, 30
    meters = [TurnMeter(games, cap) for _ in range(2)]
    smithy = bots.FixedBot(bots.BigSmithy.RULES, ("Smithy",))
    for meter, rows in zip(meters, (1, 8)):
        evaluate(smithy, FIRST_GAME, 2, 3, games, cap=cap, rows=rows, meter=meter)
    assert np.array_equal(meters[0].table, meters[1].table)
    actions, coins, cards, deck = (meters[1].table[:, :, i] for i in range(4))
    assert (actions[:, 1] == 0).all() and (cards[:, 1] == 5).all() and (deck[:, 1] == 5).all()
    assert ((coins[:, 1] >= 2) & (coins[:, 1] <= 5)).all()
    assert (coins[:, 1] + coins[:, 2] == 7).all(), "the first two turns see the 7 Coppers once"
    assert (actions == 1).sum() > games and (cards[actions == 1] == 8).mean() > 0.9
    assert (cards[actions == 0] == 5).all()
    means = meters[1].means(np.full(games, 2))
    assert means["actions"] == 0 and means["cards"] == 5 and means["coins"] == 3.5


def hand_row(turn, phase, *, hand, in_play=(), deck=(), trash=(), played=(), viewer=0, turn_player=0):
    """A row written by hand: the zones of seat 0 and the trash as lists of card names, at seat
    0's own turn ``turn``."""
    names = ("Copper", "Estate", "Silver", "Smithy")
    obs = np.zeros(dm.OBS_LEN, np.int16)
    layout.get(obs, "card")[: len(names)] = [dm.card_number(n) for n in names]
    zones = {"hand0": hand, "in_play0": in_play, "deck0": deck, "trash": trash}
    for zone, cards in zones.items():
        at = layout.ZONES.index(zone)
        layout.get(obs, "known")[at, : len(names)] = [cards.count(n) for n in names]
        layout.get(obs, "size")[at] = len(cards)
    layout.get(obs, "turn_played")[: len(names)] = [played.count(n) for n in names]
    obs[_TURN_NUMBER] = 2 * turn - 1
    obs[FIELDS["phase"].offset] = layout.PHASES.index(phase)
    obs[FIELDS["viewer"].offset] = viewer
    obs[FIELDS["turn_player"].offset] = turn_player
    return obs


def test_an_action_played_twice_counts_twice_and_a_treasure_not_at_all():
    row = hand_row(3, "action", hand=["Copper"], played=["Smithy", "Smithy", "Silver"])
    assert actions_played(np.stack([row])).tolist() == [2]


def test_the_trash_the_share_of_the_deck_seen_and_the_actions_of_a_hand_written_game():
    meter = TurnMeter(2, 10)
    rows = [
        # Game 0, turn 1: an Estate and a Silver are trashed; 5 of the 8 cards are in hand or play.
        (0, hand_row(1, "action", hand=["Copper"] * 5, deck=["Copper"] * 5)),
        (0, hand_row(1, "buy", hand=["Copper"] * 3, in_play=["Smithy"] * 2, deck=["Copper"] * 3, trash=["Estate", "Silver"])),
        # Turn 2: two Coppers more, one Smithy played, all 6 cards in hand or play.
        (0, hand_row(2, "buy", hand=["Copper"] * 5, in_play=["Smithy"], played=["Smithy"], trash=["Estate", "Copper", "Copper", "Silver"])),
        # Game 1, turn 1: nothing trashed, 5 of 10 seen.
        (1, hand_row(1, "buy", hand=["Copper"] * 5, deck=["Estate"] * 5)),
    ]
    for game, row in rows:
        meter.see(np.array([game]), row[None])
    means = meter.means(np.array([2, 1]))
    assert means["junk_trashed"] == (3 + 0) / 2
    assert means["deck_seen"] == pytest.approx((5 / 8 + 6 / 6 + 5 / 10) / 3)
    assert means["actions"] == pytest.approx(1 / 3)
    # Up to turn 1 only, the second turn's trash is not there yet.
    assert meter.means(np.array([1, 1]))["junk_trashed"] == (1 + 0) / 2
