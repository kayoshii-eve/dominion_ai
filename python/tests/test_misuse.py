"""Misuse raises the documented exception and leaves the environment usable."""

import hashlib

import numpy as np
import pytest

import dominion as dm
from dominion.policies import Uniform

SEED = 3
KINGDOM = ["Village", "Smithy", "Militia", "Moat", "Market", "Cellar", "Chapel", "Library", "Witch", "Mine"]


def digest(batch: dm.Batch) -> str:
    return hashlib.sha256(b"".join(a.tobytes() for a in batch.arrays())).hexdigest()


def first_legal(batch: dm.Batch) -> np.ndarray:
    return batch.mask.argmax(axis=1)


def test_an_illegal_action_names_its_row_and_game_and_moves_nothing():
    env = dm.VecEnv(4, SEED)
    batch = env.reset()
    before = [env.debug_true_state(i) for i in range(4)]
    actions = first_legal(batch)
    actions[2] = int(np.flatnonzero(~batch.mask[2])[0])
    with pytest.raises(dm.IllegalActionError, match=rf"row 2 \(game {batch.game[2]}\): action {actions[2]} "):
        env.step(actions, out=dm.Batch.empty(4))
    assert [env.debug_true_state(i) for i in range(4)] == before
    good = env.step(first_legal(batch))
    fresh = dm.VecEnv(4, SEED)
    assert digest(good) == digest(fresh.step(first_legal(fresh.reset()))), "the refused call left no trace"
    assert issubclass(dm.IllegalActionError, ValueError)


def test_actions_of_the_wrong_length_shape_or_range_are_refused():
    env = dm.VecEnv(3, SEED)
    batch = env.reset()
    before = digest(batch)
    with pytest.raises(ValueError, match=r"actions has shape \(2,\), needs \(3,\)"):
        env.step(first_legal(batch)[:2])
    with pytest.raises(ValueError, match="needs"):
        env.step(np.zeros((3, 1), np.int64))
    assert digest(batch) == before
    env.step(first_legal(batch))


def test_an_action_outside_the_action_space_raises_what_a_handle_raises():
    env = dm.VecEnv(3, SEED)
    batch = env.reset()
    before = digest(batch)
    g = dm.Game(KINGDOM, SEED)
    for bad in (-1, 792, 5000, 70000):
        with pytest.raises(dm.IllegalActionError, match=rf"^row 1: action {bad} is outside 0\.\.792$"):
            env.step(np.array([0, bad, 0]))
        with pytest.raises(dm.IllegalActionError, match=rf"^action {bad} is outside 0\.\.792"):
            g.step(bad)
    assert digest(batch) == before
    env.step(first_legal(batch))


def test_a_bool_is_not_an_integer_argument():
    g = dm.Game(KINGDOM, SEED)
    before = g.debug_true_state()
    for call in (lambda: g.step(True), lambda: g.observe(False), lambda: g.clone(True), lambda: dm.card_name(True)):
        with pytest.raises(TypeError, match="must be an integer, not a bool"):
            call()
    with pytest.raises(TypeError, match="not a bool"):
        dm.VecEnv(True, SEED)
    assert g.debug_true_state() == before
    g.step(int(np.flatnonzero(g.legal_mask())[0]))


def test_actions_of_a_non_integer_dtype_are_refused():
    env = dm.VecEnv(3, SEED)
    batch = env.reset()
    with pytest.raises(TypeError, match="actions must be integers"):
        env.step(first_legal(batch).astype(np.float64))
    with pytest.raises(TypeError, match="actions must be integers"):
        env.step(np.ones(3, np.bool_))
    env.step(first_legal(batch).astype(np.uint16))


def test_out_arrays_of_the_wrong_dtype_or_shape_are_refused():
    env = dm.VecEnv(3, SEED)
    batch = env.reset()
    wrong = dm.Batch.empty(3)
    wrong.obs = wrong.obs.astype(np.int32)
    with pytest.raises(TypeError, match="out.obs"):
        env.step(first_legal(batch), out=wrong)
    short = dm.Batch.empty(3)
    short.mask = short.mask[:2]
    with pytest.raises(ValueError, match="out.mask"):
        env.step(first_legal(batch), out=short)
    strided = dm.Batch.empty(3)
    strided.score = np.zeros((3, 4), np.int16)[:, ::2]
    with pytest.raises(ValueError, match="C-contiguous"):
        env.step(first_legal(batch), out=strided)
    env.step(first_legal(batch))


def test_the_native_layer_refuses_a_wrong_dtype_itself():
    native = dm.VecEnv(2, SEED)._env
    out = dm.Batch.empty(2)
    native.reset(*out.arrays())
    arrays = out.arrays()
    with pytest.raises(TypeError):
        native.step(np.zeros(2, np.int64), *arrays)
    arrays[0] = np.zeros((2, dm.OBS_LEN), np.int32)
    with pytest.raises(TypeError):
        native.step(np.zeros(2, np.uint16), *arrays)


def test_step_before_reset_and_bad_construction():
    env = dm.VecEnv(2, SEED)
    with pytest.raises(RuntimeError, match="call reset first"):
        env.step(np.zeros(2, np.int64))
    with pytest.raises(ValueError):
        dm.VecEnv(0, SEED)
    with pytest.raises(ValueError, match="^kingdom: no card named 'No Such Card'$"):
        dm.VecEnv(2, SEED, kingdom=["Village", "No Such Card"])
    with pytest.raises(ValueError, match="^kingdom: Inheritance is not a kingdom pile$"):
        dm.VecEnv(2, SEED, kingdom=["Inheritance"])
    env.reset()


def test_a_finished_game_refuses_a_step_and_stays_readable():
    g = dm.Game(KINGDOM, SEED)
    policy = Uniform(1)
    while not g.over:
        g.step(int(policy(None, g.legal_mask()[None])[0]))
    with pytest.raises(dm.GameOverError):
        g.step(dm.STOP)
    with pytest.raises(dm.GameOverError):
        g.legal_mask()
    assert g.decision is None
    (s0, s1), (o0, o1), turns, limited = g.result
    assert o0 + o1 == 0 or o0 == o1 == 0
    assert not limited
    obs, mask = g.observe(0)
    assert obs[0] == dm.ENCODING_VERSION and not mask.any()
    assert issubclass(dm.GameOverError, RuntimeError)


def test_a_handle_refuses_an_illegal_action_and_stays_where_it_was():
    g = dm.Game(KINGDOM, SEED)
    before = g.debug_true_state()
    illegal = int(np.flatnonzero(~g.legal_mask())[0])
    with pytest.raises(dm.IllegalActionError):
        g.step(illegal)
    with pytest.raises(dm.IllegalActionError):
        g.step(5000)
    with pytest.raises(ValueError):
        g.observe(2)
    assert g.debug_true_state() == before
    g.step(int(np.flatnonzero(g.legal_mask())[0]))


def test_every_call_before_reset_works_or_raises_runtime_error():
    env = dm.VecEnv(2, SEED)
    for call in (
        lambda: env.step(np.zeros(2, np.int64)),
        lambda: env.debug_true_game(0, 1),
        lambda: env.sample_game(0, 1),
        lambda: env.debug_true_state(0),
    ):
        with pytest.raises(RuntimeError, match="^no games are running: call reset first$"):
            call()
    assert env.timing()["steps"] == 0 and env.n == 2 and env.turn_limit == dm.DEFAULT_TURN_LIMIT
    with pytest.raises(ValueError, match=r"^row 2 is outside 0\.\.2$"):
        env.reset() and env.sample_game(2, 1)
    env.sample_game(1, 1)


def test_the_true_state_handle_has_a_debug_name_only():
    env = dm.VecEnv(2, SEED)
    env.reset()
    assert not hasattr(env, "game") and not hasattr(env._env, "game")
    assert isinstance(env.debug_true_game(0, 1), dm.Game)


def test_out_of_range_integers_raise_the_batch_calls_exceptions():
    g = dm.Game(KINGDOM, SEED)
    before = g.debug_true_state()
    for action in (-1, dm.ACTIONS, 65536, 2**70, 2**127, -(2**127) - 1, 2**200, -(2**200)):
        with pytest.raises(dm.IllegalActionError, match=rf"^action {action} is outside 0\.\.792"):
            g.step(action)
    with pytest.raises(dm.IllegalActionError, match=r"^action .* is outside 0\.\.792"):
        g.step(10**5000)
    for viewer in (-1, 2, 256, 2**70):
        with pytest.raises(ValueError, match=r"^viewer "):
            g.observe(viewer)
        with pytest.raises(ValueError, match=r"^viewer "):
            g.determinize(viewer, 1)
    for seed in (-1, 2**64):
        with pytest.raises(ValueError, match=r"^seed "):
            g.clone(seed)
        with pytest.raises(ValueError, match=r"^seed "):
            dm.Game(KINGDOM, seed)
        with pytest.raises(ValueError, match=r"^seed "):
            dm.VecEnv(2, seed)
    for number in (-1, 783, 2**70):
        with pytest.raises(ValueError, match=r"^card number "):
            dm.card_name(number)
    for n in (-1, 0):
        with pytest.raises(ValueError, match=r"^n "):
            dm.VecEnv(n, SEED)
    for limit in (0, -1, dm.MAX_TURN_LIMIT + 1):
        with pytest.raises(ValueError, match=r"^turn_limit "):
            dm.VecEnv(2, SEED, turn_limit=limit)
        with pytest.raises(ValueError, match=r"^turn_limit "):
            dm.Game(KINGDOM, SEED, turn_limit=limit)
    with pytest.raises(ValueError, match=r"^game "):
        dm.game_seeds(1, -1)
    with pytest.raises(TypeError):
        g.step(1.5)
    assert g.debug_true_state() == before
    assert dm.card_name(0) == dm.card_name(np.int64(0))
    g.step(int(np.flatnonzero(g.legal_mask())[0]))


def test_a_kingdom_names_ten_cards():
    for names in ([], KINGDOM[:9], KINGDOM + ["Gardens"]):
        with pytest.raises(ValueError, match=rf"^kingdom: names {len(names)} kingdom cards, not ten$"):
            dm.Game(names, SEED)
        with pytest.raises(ValueError, match="not ten"):
            dm.VecEnv(2, SEED, kingdom=names)
    with pytest.raises(ValueError, match="^kingdom: Village is named twice$"):
        dm.Game(KINGDOM[:9] + ["Village"], SEED)


def test_join_refuses_answers_that_are_not_integers():
    batch = dm.VecEnv(8, SEED).reset()
    rows_a, rows_b = dm.split(batch)
    with pytest.raises(TypeError, match="answers must be integers"):
        dm.join(8, rows_a, np.full(len(rows_a), 1.9), rows_b, np.zeros(len(rows_b), np.int64))
    with pytest.raises(TypeError, match="answers must be integers"):
        dm.act(batch, lambda obs, mask: mask.argmax(axis=1) + 0.5, lambda obs, mask: mask.argmax(axis=1))


def test_answers_are_checked_against_what_the_engine_offered_not_the_caller_s_arrays():
    env = dm.VecEnv(4, SEED)
    batch = env.reset()
    illegal = int(np.flatnonzero(~batch.mask[1])[-1])
    legal_at = dm.layout.FIELDS["legal"].offset
    batch.obs[1, dm.layout.FIELDS["legal_len"].offset] = 1
    batch.obs[1, legal_at] = illegal
    batch.mask[1] = False
    batch.mask[1, illegal] = True
    actions = first_legal(dm.VecEnv(4, SEED).reset())
    actions[1] = illegal
    with pytest.raises(dm.IllegalActionError, match=rf"row 1 \(game 1\): action {illegal} "):
        env.step(actions, out=batch)


def test_the_checked_actions_are_a_private_copy_of_the_callers_array():
    """The array the step reads is not the caller's: a thread writing the caller's array cannot
    change it after the check, whatever its dtype (a uint16 array is the case that needs no
    conversion, so only an explicit copy separates the two)."""
    from dominion.batch import _actions

    for dtype in (np.uint16, np.int64):
        mine = np.zeros(5, dtype)
        checked = _actions(mine, 5)
        assert checked.dtype == np.uint16 and not np.shares_memory(checked, mine)
        mine[:] = 5000
        assert (checked == 0).all()
