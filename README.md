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

Build and test it from a fresh clone. You need a Rust toolchain (`cargo`) and [uv](https://docs.astral.sh/uv/); uv installs Python 3.12, NumPy, pytest and maturin itself.

```
git clone https://github.com/kayoshii-eve/dominion_ai.git
cd dominion_ai/python
uv sync --locked
uv run --locked pytest -q
uv run --locked python examples/match.py --games 10000 --rows 512 --seed 1
```

`uv sync` builds the engine and the binding in release mode with maturin and installs the package into `python/.venv`. The last line plays a uniform random agent against a money-buying agent over 10,000 complete games with seats alternating, and prints the result table.

Two agents in one batch:

```python
import dominion as dm
from dominion.policies import BigMoney, Uniform

env = dm.VecEnv(n=512, seed=1)  # ten random kingdom cards per game; kingdom=[...] fixes them
batch = env.reset()
a, b = BigMoney(seed=2), Uniform(seed=3)
for _ in range(1000):
    # each agent receives only the obs and mask rows of the games where it decides
    batch = env.step(dm.act(batch, a, b), out=batch)
    # batch.done marks rows whose game ended; batch.outcome is 1, 0 or -1 by seat
```

A policy is `policy(obs, mask) -> actions`: `obs` is the deciding player's observation (`int16`, laid out by `dominion.layout`), `mask` its legal entries of the 792-entry action space. For search, `dm.Game(kingdom, seed)` and `env.game(i, seed)` give a handle with `clone(seed)`, `observe(viewer)`, `legal_mask()`, `step(action)` and `determinize(viewer, seed)`.

## Disclaimer

This is an unofficial, non-commercial research project. It is not affiliated with, endorsed by, or sponsored by Rio Grande Games, Donald X. Vaccarino, or Shuffle iT. Dominion is a trademark of its respective owner. This repository does not contain card text or card images, and it does not include a client for humans to play the game.

## License

The code in this repository is released under the [MIT License](LICENSE).
