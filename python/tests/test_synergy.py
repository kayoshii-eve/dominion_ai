"""bench/synergy.py: what it calls a synergy, the games it teaches with, and its networks. Needs PyTorch."""

import importlib.util
import sys
from pathlib import Path

import numpy as np
import pytest

torch = pytest.importorskip("torch")

from dominion.selfplay import net  # noqa: E402
from dominion.selfplay.kingdoms import Split, split  # noqa: E402
from dominion.selfplay.loop import Collector  # noqa: E402

_spec = importlib.util.spec_from_file_location("synergy", Path(__file__).parents[1] / "bench" / "synergy.py")
synergy = sys.modules["synergy"] = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(synergy)


def test_a_network_that_adds_has_slope_0_and_one_that_says_the_truth_has_slope_1():
    rng = np.random.default_rng(1)
    true = np.zeros((len(synergy.PAIRS), 4, 2, 2))
    true[..., 0] = rng.random((len(synergy.PAIRS), 4, 2))
    sums = true[..., 0].copy()
    sums[:, 3] = sums[:, 1] + sums[:, 2] - sums[:, 0]
    for said, slope in ((true[..., 0], 1), (sums, 0)):
        assert {round(v["slope"], 6) for v in synergy.compare(said, true).values()} == {slope}


@pytest.mark.parametrize("kind", ["chunk", "rich"])
def test_no_taught_game_holds_a_held_pair_or_a_kingdom_kept_for_judging(kind):
    taught = synergy.Taught(3, kind)
    for _ in range(200):
        kingdom = taught.next().kingdom
        assert not any(set(pair) <= set(kingdom) for pair in synergy.HELD)
        assert kingdom not in split().new_sets


def test_the_coins_of_a_turn_stand_at_its_first_decision():
    c = Collector(8, 1, starts=synergy.Taught(1, "chunk"), kingdoms=Split(split().train, (), ()))
    d = c.collect(synergy.Ruled(c), 1500)
    coins, scene = synergy.coins_of_turns(d), d.tokens.scene_numbers
    marked = np.flatnonzero(~np.isnan(coins))
    assert len(marked) > 200
    for i in marked:
        turn = np.flatnonzero((d.game == d.game[i]) & (d.seat == d.seat[i]) & (scene[:, 0] == scene[i, 0]) & (scene[:, 5] == 1))
        assert turn[0] == i
        paying = [j for j in turn if d.tokens.phase[j] == synergy._BUY and scene[j, 4] == 0]
        assert coins[i] == scene[paying[0], 3]


def test_the_block_of_the_bench_is_the_product_s_when_nothing_is_changed():
    ours, theirs = synergy.Block(64), net.Block(64)
    ours.load_state_dict(theirs.state_dict())
    x, seen = torch.randn(3, 9, 64), torch.ones(3, 9, dtype=torch.bool)
    seen[1, 5:] = False
    torch.testing.assert_close(ours(x, seen), theirs(x, seen))


def test_without_attention_every_row_is_given_the_same_and_absent_rows_give_nothing():
    block = synergy.Block(64, plain=True)
    x, seen = torch.randn(1, 6, 64), torch.tensor([[True] * 4 + [False] * 2])
    x[:, 1] = x[:, 0]
    out = block(x, seen)
    torch.testing.assert_close(out[:, 1], out[:, 0])
    x[:, 5] += 1
    torch.testing.assert_close(block(x, seen)[:, :4], out[:, :4])
