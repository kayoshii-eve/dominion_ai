"""One seed reproduces a whole run (design rule 8).

Promised: the same seed, batch size and answers give the same arrays at every call, byte for
byte. Across batch sizes, game ``g`` gives the same rows in the same order and the same result
when each game's answers depend on that game's rows alone: the game's kingdom, chance outcomes
and seats come from the seed and ``g``, never from the row it lands in.
"""

import hashlib

import numpy as np

import dominion as dm
from dominion.policies import Uniform

SEED = 7


def call_hashes(n: int, seed: int, calls: int) -> list[str]:
    env, policy = dm.VecEnv(n, seed), Uniform(11)
    batch = env.reset()
    out = []
    for _ in range(calls):
        out.append(hashlib.sha256(b"".join(a.tobytes() for a in batch.arrays())).hexdigest())
        batch = env.step(policy(batch.obs, batch.mask))
    return out


def test_the_same_seed_writes_the_same_bytes_at_every_call():
    one, two = call_hashes(16, SEED, 400), call_hashes(16, SEED, 400)
    assert one == two
    assert len(set(one)) == len(one)


def test_another_seed_is_another_run():
    assert call_hashes(4, SEED, 5) != call_hashes(4, SEED + 1, 5)


def per_game(n: int, seed: int, games: int) -> dict[int, str]:
    """Plays until games 0..games-1 have ended; answers drawn from a stream per game."""
    env = dm.VecEnv(n, seed)
    batch = env.reset()
    streams: dict[int, np.random.Generator] = {}
    rows: dict = {}
    ended: dict[int, str] = {}
    for _ in range(200_000):
        if all(g in ended for g in range(games)):
            break
        actions = np.zeros(n, np.int64)
        for i, g in enumerate(batch.game.tolist()):
            h = rows.setdefault(g, hashlib.sha256())
            h.update(batch.obs[i].tobytes() + batch.mask[i].tobytes() + bytes([batch.seat[i], batch.seat_a[i]]))
            rng = streams.setdefault(g, np.random.default_rng([seed, g]))
            actions[i] = rng.choice(np.flatnonzero(batch.mask[i]))
        batch = env.step(actions)
        for i in np.flatnonzero(batch.done):
            g = int(batch.ended_game[i])
            rows[g].update(batch.score[i].tobytes() + batch.outcome[i].tobytes())
            ended[g] = rows[g].hexdigest()
    return {g: ended.get(g) for g in range(games)}


def test_each_game_plays_the_same_at_every_batch_size():
    runs = [per_game(n, SEED, 12) for n in (1, 5, 16)]
    assert None not in runs[0].values(), "every game awaited ended"
    assert runs[0] == runs[1] == runs[2]
