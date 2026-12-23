"""``dominion.learn.search`` and examples/search_solitaire.py: what a search reads, which choices
it tries, a decision with one plainly best choice, and a resumed run."""

from __future__ import annotations

import importlib.util
from pathlib import Path

import numpy as np
import pytest

torch = pytest.importorskip("torch")

import dominion as dm  # noqa: E402
from dominion import STOP, layout, solitaire  # noqa: E402
from dominion.learn.net import NetConfig, PolicyValueNet  # noqa: E402
from dominion.learn.search import Log, Player, Root, Settings, buying, net_player, play, search  # noqa: E402
from dominion.policies import choice_of  # noqa: E402

KINGDOM = solitaire.SETS["First Game"]
PROVINCE, GOLD, SILVER = (choice_of(n) for n in ("Province", "Gold", "Silver"))


def money() -> Player:
    """Buys Province, Gold, Silver or nothing, in that order, and takes the first legal entry of
    every other decision, which in the Treasure phase plays every Treasure."""
    worth = np.zeros(dm.ACTIONS, np.float32)
    worth[[PROVINCE, GOLD, SILVER, STOP]] = 4, 3, 2, 1

    def act(obs: np.ndarray, mask: np.ndarray, u: np.ndarray) -> np.ndarray:
        return np.where(buying(obs), (mask * worth).argmax(1), mask.argmax(1))

    return Player(act, lambda obs, mask: np.where(mask, worth, -np.inf))


def rows_where(condition, seed: int = 3):
    """An environment the money player has brought to a row for which ``condition`` holds, and
    that row's number and batch."""
    env = dm.VecEnv(8, seed, kingdom=KINGDOM)
    player, batch = money(), env.reset()
    for _ in range(2000):
        for i in np.flatnonzero(condition(batch.obs, batch.mask)):
            return env, int(i), batch
        batch = env.step(player.act(batch.obs, batch.mask, np.zeros(8)), out=batch)
    raise AssertionError("no row holds the condition")


def choosing(cards: int):
    return lambda obs, mask: buying(obs) & (mask.sum(1) >= cards) & (layout.get(obs, "turn_number") >= 7)


def same(a, b) -> None:
    assert a.choice == b.choice
    for x, y in zip(a[1:], b[1:]):
        np.testing.assert_array_equal(x, y)


@pytest.mark.parametrize("how", ["sampled", "random-actions"])
def test_two_games_equal_to_the_player_s_eye_give_the_same_verdict(how):
    env, i, batch = rows_where(choosing(5))
    seat = int(batch.seat[i])
    truth = env.debug_true_game(i, 0)
    others = (truth.determinize(seat, s) for s in range(100))
    other = next(g for g in others if g.debug_true_state() != truth.debug_true_state())
    torch.manual_seed(0)
    player = net_player(PolicyValueNet(NetConfig(own_output=True)), how)
    verdicts = [
        search(
            [Root(batch.obs[i], batch.mask[i], lambda s, g=g: g.determinize(seat, s), 17)],
            player,
            Settings(first=2, most=4, cap=12),
        )[0]
        for g in (truth, other)
    ]
    same(*verdicts)


def test_every_legal_choice_is_tried_and_two_stay_to_the_end():
    env, i, batch = rows_where(choosing(13))
    root = Root(batch.obs[i], batch.mask[i], lambda s: env.sample_game(i, s), 5)
    [verdict] = search([root], money(), Settings(first=4, most=16))
    legal = np.flatnonzero(batch.mask[i])
    np.testing.assert_array_equal(verdict.actions, legal)
    assert sorted(verdict.samples.tolist()) == [4] * 6 + [8] * 3 + [16] * 4  # 13, then 7, then 4
    assert np.isfinite(verdict.mean).all()
    assert verdict.choice in verdict.actions[verdict.samples == 16]


def test_the_purchase_that_reaches_the_goal_at_once_is_chosen():
    def last_province(obs, mask):
        gone = 8 - (layout.get(obs, "known")[:, layout.ZONES.index("supply"), :] * (layout.get(obs, "card") == dm.card_number("Province"))).sum(1)
        return buying(obs) & (gone == 3) & mask[:, PROVINCE]

    env, i, batch = rows_where(last_province)
    root = Root(batch.obs[i], batch.mask[i], lambda s: env.sample_game(i, s), 9)
    [verdict] = search([root], money(), Settings(first=8, most=32))
    turn = solitaire.own_turn_of(layout.get(batch.obs, "turn_number")[[i]], batch.seat[[i]])[0]
    assert verdict.choice == PROVINCE
    mean = dict(zip(verdict.actions.tolist(), verdict.mean.tolist()))
    assert mean.pop(PROVINCE) == turn
    assert min(mean.values()) > turn


def test_a_stopped_and_resumed_run_plays_the_same_games(tmp_path):
    path = Path(__file__).parent.parent / "examples" / "search_solitaire.py"
    spec = importlib.util.spec_from_file_location("search_solitaire", path)
    example = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(example)

    def run(log: Log | None = None, stop_after: int = 0) -> Log:
        steps = iter(range(stop_after, 0, -1))
        done = (lambda log: next(steps) == 1) if stop_after else (lambda log: False)
        return play(money(), KINGDOM, 11, 4, "buy", Settings(first=2, most=4), log, rows=4, step_done=done)

    whole = run()
    first = run(stop_after=30)
    assert first.decisions and len(first.turns) < 4
    example.save(tmp_path, first)
    again = run(example.resumed(tmp_path))
    assert again.turns == whole.turns and again.buys == whole.buys
    for name, array in whole.arrays().items():
        np.testing.assert_array_equal(again.arrays()[name], array, err_msg=name)
