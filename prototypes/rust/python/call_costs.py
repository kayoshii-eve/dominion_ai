import json
import random
import timeit

import dominion_proto as dp

N = 1_000_000
g = dp.Game(dp.game_seed(1, 0))
rng = random.Random(2)
legal = g.legal_actions()
while len(legal) < 6:
    legal = g.step(legal[rng.randrange(len(legal))])
randrange = random.Random(1).randrange
env = {"g": g, "legal": legal, "randrange": randrange, "n": len(legal), "a": legal[-1]}

costs = {
    "legal_len": len(legal),
    "empty_loop": timeit.timeit("pass", number=N),
    "randrange": timeit.timeit("randrange(n)", globals=env, number=N),
    "getter_player": timeit.timeit("g.player", globals=env, number=N),
    "legal_actions": timeit.timeit("g.legal_actions()", globals=env, number=N),
    "clone": timeit.timeit("g.clone()", globals=env, number=N),
    "clone_then_step": timeit.timeit("g.clone().step(a)", globals=env, number=N),
}
print(json.dumps({k: (round(v * 1e9 / N, 1) if k != "legal_len" else v) for k, v in costs.items()}))
