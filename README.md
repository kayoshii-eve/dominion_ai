# dominion_ai

An unofficial research project to build an AI that plays Dominion at the level of top human players. The first step is a headless rules engine built for self-play and search: it pauses at every decision, clones whole game states, and exposes per-player observations.

Status: M0 (setup) is done. M1 (base set and probe cards) is in progress. The plan and decisions are written in Japanese in [docs/brief.md](docs/brief.md) and [docs/adr/](docs/adr/).

## Repository layout

- `docs/`: the brief, decisions (`docs/adr/`), research, development process (`docs/dev-process/`), and rules rewritten in our own words (`docs/rules/`).
- `data/cards/`: machine-readable card specifications.
- `tools/`: developer tools.
- `prototypes/`: throwaway language prototypes for measuring.
- `ci/`: the CI entry point and its checks. See [ci/README.md](ci/README.md).
- `sources/`: external material, local only and never committed ([ADR 0007](docs/adr/0007-external-sources-stay-local.md)).

## Python package

`python/` holds the package `dominion`: many games stepped per call into NumPy arrays for self-play, and a single-game handle for search. The design, the encoding table and the measurements are in [docs/design/batch-and-python.md](docs/design/batch-and-python.md) (Japanese).

### Build and test

You need a Rust toolchain, version 1.85 or later (`cargo`; `rust-version` in both manifests), and [uv](https://docs.astral.sh/uv/); uv installs Python 3.12, NumPy, pytest and maturin itself. From a fresh clone:

```
git clone https://github.com/kayoshii-eve/dominion_ai.git
cd dominion_ai/python
uv sync --locked
uv run --locked pytest -q
uv run --locked python examples/match.py --games 10000 --rows 512 --seed 1
```

`uv sync` builds the engine and the binding in release mode with maturin and installs the package into `python/.venv`. The last line plays a uniform random agent against a money-buying agent over 10,000 complete games with seats alternating, and prints the result table.

To use the package from another project, install it into that project's environment: `uv pip install --python <project>/.venv/bin/python -e <clone>/python` (the build needs the same Rust toolchain). Then `import dominion as dm` gives `dm.VecEnv`, `dm.Game`, `dm.act`, `dm.play`, `dm.layout` and `dm.policies`.

### Two agents in one batch

```python
import dominion as dm

env = dm.VecEnv(n=64, seed=1)  # ten random kingdom cards per game; kingdom=[...] fixes them
a, b = dm.policies.BigMoney(seed=2), dm.policies.Uniform(seed=3)
batch = env.reset()
for _ in range(200):
    # each agent receives only the obs and mask rows of the games where it decides
    batch = env.step(dm.act(batch, a, b), out=batch)
    wins_a = (batch.agent_outcome[batch.done & ~batch.ended_limit, 0] == 1).sum()
```

A policy is `policy(obs, mask) -> actions`. `obs` is the deciding player's encoded observation (`int16`, one row per game), `mask` its legal entries of the 792-entry action space; the answer is one action index per row. Read fields of `obs` by name with `dm.layout.get(obs, "known")`, never by a fixed position: the layout belongs to `dm.ENCODING_VERSION`, and version 2 is planned.

What these arrays mean, and how not to corrupt a training signal with them:

- `out=batch` reuses and overwrites the arrays of the previous call. Copy what you keep (`batch.obs.copy()`) before the next call; without `out=`, every call returns new arrays.
- A row with `done` already holds the next game's first decision: the finished game's last observation is never returned. Its result is in `score` and `outcome` (by seat: seat 0 took the first turn) and in `agent_score` and `agent_outcome` (column 0 is agent A); use the per-agent arrays rather than indexing by seat.
- Every game ends. A game whose turn number passes `turn_limit` (default 1000) ends there with `ended_limit` set. Such a game has no result yet: its score and outcome are 0, which is not a tie, because the engine gives no public reader of the points of a game in progress.
- `env.reset()` and `dm.play()` start games 0 to n-1 of the seed stream again; a second run replays the same games.
- `dm.act` hands each policy a different subset of rows on every call: position `j` of its arguments is not the same game from one call to the next. A policy with memory keys it by game number.
- Never give a policy another player's observation, a true-state handle (below), or the number of calls between its rows: that count tells how many decisions the other player made, which the player may not know.

Transitions (observation, action, reward, next observation) for each player, across `done` rows. A player's next observation is its own next row in the same game, which may come several calls later; the rows in between belong to the other player:

```python
import dominion as dm

env = dm.VecEnv(n=8, seed=4)
policy = dm.policies.Uniform(seed=5)
batch = env.reset()
pending = {}  # (game, seat) -> (obs, action) waiting for that player's next row
transitions = []
for _ in range(1500):
    actions = policy(batch.obs, batch.mask)
    for i in range(env.n):
        pending[(int(batch.game[i]), int(batch.seat[i]))] = (batch.obs[i].copy(), int(actions[i]))
    batch = env.step(actions, out=batch)
    for i in range(env.n):
        if batch.done[i]:  # neither player has a next observation of the game that ended
            for seat in (0, 1):
                if (key := (int(batch.ended_game[i]), seat)) in pending:
                    obs, action = pending.pop(key)
                    reward = 0 if batch.ended_limit[i] else int(batch.outcome[i, seat])
                    transitions.append((obs, action, reward, None))
        if (key := (int(batch.game[i]), int(batch.seat[i]))) in pending:
            obs, action = pending.pop(key)
            transitions.append((obs, action, 0, batch.obs[i].copy()))
```

A policy that remembers each game, with row and game numbers passed by `act`:

```python
import numpy as np
import dominion as dm


class Remembers:
    def __init__(self):
        self.seen = {}  # game number -> decisions this agent made in that game

    def __call__(self, obs, mask, rows, games):
        for g in games.tolist():
            self.seen[g] = self.seen.get(g, 0) + 1
        return mask.argmax(axis=1)


env = dm.VecEnv(n=16, seed=6)
a, b = Remembers(), Remembers()
batch = env.reset()
for _ in range(100):
    batch = env.step(dm.act(batch, a, b, with_ids=True), out=batch)
```

`dm.split(batch)` and `dm.join(...)` do the same routing by hand: `split` returns the row indices of agent A and agent B, `join` refuses a missing, doubled or non-integer answer.

### What encoding version 1 does not carry

The row holds what the observation's public readers return (the table in the design document). It does not hold, and so a policy without memory cannot know from the row:

- the turn's counters: Actions, Buys and coins left, and Potions. Only the Buy decision's mask shows what is affordable;
- tokens, effects waiting for a later time, and landscapes;
- the actor's own selection in progress during a set pick (Cellar, Chapel): after picking a card the next row can be byte-equal to the one before, so the policy cannot tell what it has already picked;
- who has seen which deck position, and what the other player knows of the viewer's own cards.

Version 2 is planned to add these; it will move fields, which is why `obs` is read through `dm.layout` by name.

### Search and the referee

`env.sample_game(i, seed)` returns a handle on a game dealt at random from what the deciding player of row `i` knows: what a search for that player starts from. Its observation for that player equals the row. A handle has `clone(seed)`, `observe(viewer)`, `legal_mask()`, `step(action)`, `determinize(viewer, seed)`, `over` and `result`; it ends at its `turn_limit` as a batch game does.

`dm.Game(kingdom, seed)` and `env.debug_true_game(i, seed)` hold the true state, hidden cards and all. That is the referee's object: whoever holds it gives each agent only `observe` of that agent's own seat. After `determinize` or `sample_game` for a viewer who is not deciding, step the sample by its own `legal_mask()`, not the true game's.

Every row of `VecEnv` and `Game.legal_mask` go through one function, `batch::actor_row`, which observes for the deciding player. `Game.observe(viewer)` encodes the viewer its caller names.

## Disclaimer

This is an unofficial, non-commercial research project. It is not affiliated with, endorsed by, or sponsored by Rio Grande Games, Donald X. Vaccarino, or Shuffle iT. Dominion is a trademark of its respective owner. This repository does not contain card text or card images, and it does not include a client for humans to play the game.

## License

The code in this repository is released under the [MIT License](LICENSE).
