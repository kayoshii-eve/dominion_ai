"""The solitaire example (candidate (a) of docs/design/one-player-form.md): the idle seat
declines, the learner's Provinces are counted the way the engine scores them."""

import importlib.util
import sys
from pathlib import Path

import numpy as np

import dominion as dm
from dominion.policies import BigMoney

_PATH = Path(__file__).resolve().parents[1] / "examples" / "solitaire.py"
_SPEC = importlib.util.spec_from_file_location("solitaire_example", _PATH)
assert _SPEC is not None and _SPEC.loader is not None
solitaire = importlib.util.module_from_spec(_SPEC)
sys.modules[_SPEC.name] = solitaire
_SPEC.loader.exec_module(solitaire)


def test_decline_answers_stop_where_offered_and_the_lowest_entry_elsewhere():
    mask = np.zeros((2, dm.ACTIONS), np.bool_)
    mask[0, [dm.STOP, dm.FIRST_CARD + 3]] = True
    mask[1, [dm.FIRST_CARD + 5, dm.FIRST_CARD + 2]] = True
    actions, forced = solitaire.decline(mask)
    assert actions.tolist() == [dm.STOP, dm.FIRST_CARD + 2]
    assert forced.tolist() == [False, True]


def test_big_money_alone_reaches_both_province_goals_and_the_idle_seat_never_has_to_act():
    env = dm.VecEnv(16, 7, kingdom=solitaire.SETS["First Game"])
    result = solitaire.run(env, BigMoney(7), 48, province_points=True)
    assert (result.games, result.limited, result.forced) == (48, 0, 0)
    four, eight = (np.array(result.provinces[k]) for k in (4, 8))
    assert len(four) == len(eight) == 48 and result.piles == []
    assert (four >= 5).all() and (eight > four.min()).all()
    assert result.idle_points == [3] * 48


def test_the_pile_buyer_ends_every_game_on_three_empty_piles():
    kingdom = solitaire.SETS["First Game"]
    env = dm.VecEnv(16, 7, kingdom=kingdom)
    result = solitaire.run(env, solitaire.learner_of("piles", kingdom, 7), 32)
    assert (result.games, result.limited, len(result.piles)) == (32, 0, 32)
    assert min(result.piles) >= 28


def test_every_recommended_set_is_a_kingdom_the_engine_plays():
    for name, kingdom in solitaire.SETS.items():
        assert len(set(kingdom)) == 10 and set(kingdom) <= set(dm.kingdom_cards()), name
        dm.VecEnv(1, 1, kingdom=kingdom).reset()
