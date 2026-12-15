# Rust prototype (throwaway)

A measurement instrument for choosing the engine's language, built to `.orchestrate/dominion-engine/briefs/m0-proto-contract.md`. It is not the first version of the engine.

## Layout

- `engine/`: the game (`src/game.rs`, `src/cards.rs`, `src/rng.rs`) and three programs in `src/bin/`.
- `py/`: the PyO3 binding, built with maturin into the module `dominion_proto`.
- `python/bench_pystep.py`: the fourth program. `python/call_costs.py` times single binding calls.
- `tools/effort_loc.py`: produces the line counts in `EFFORT.md` from `git blame`.

## Build

From `prototypes/rust/`:

```sh
cargo build --release
```

`cargo build --release --features mimalloc` builds the same programs with mimalloc as the global allocator. `NOTES.md` compares the two.

## Programs

Each program prints one JSON object on the last line of stdout.

```sh
./target/release/selfcheck --games 20000 --seed 1
./target/release/bench-games --games 20000 --seed 1
./target/release/bench-clone --games 200 --seed 1 --every 50 --reps 1000
```

`selfcheck` also accepts `--agent greedy`. That agent plays every card it can and buys the most expensive card it can afford, so it reaches Witch, Band of Misfits and Possession, which uniform random play almost never buys. The default agent is the contract's uniform random agent. `selfcheck` prints how often each action was taken to stderr. `invariant_failures` counts every panic in a game, including invariant assertions.

## Python binding and bench-pystep

From `prototypes/rust/`, with uv on PATH:

```sh
uv venv --python 3.12 .venv
VIRTUAL_ENV=$PWD/.venv uv pip install 'maturin>=1.9.4,<2.0'
VIRTUAL_ENV=$PWD/.venv .venv/bin/maturin develop --release -m py/Cargo.toml
.venv/bin/python python/bench_pystep.py --games 2000 --seed 1 --native-baseline
.venv/bin/python python/call_costs.py
```

`--native-baseline` replays the same games (same seeds, same actions chosen by the Python agent) in a native Rust loop. It adds `native_seconds`, `native_ns_per_step`, `overhead_ns_per_step`, and `same_games`, which is true when both runs reach the same final scores and decision count.

Python API:

```python
import dominion_proto as dp
g = dp.Game(dp.game_seed(1, 0))
legal = g.legal_actions()      # list[int]; empty when the game is over
legal = g.step(legal[0])       # returns the legal actions of the next decision
g.player, g.kind               # deciding player and decision kind, None when over
c = g.clone()                  # independent copy
g.is_over(), g.result()        # result: (outcome, winner or None, vp0, vp1)
```

An action is an `int`: `tag << 8 | card`. The tags are 0 End, 1 Play, 2 Buy, 3 Pick, 4 Decline, 5 Reveal. The card is the index in `engine/src/cards.rs`. Decision kinds are 0 Action phase, 1 Buy phase, 2 Cellar discard, 3 Moat reveal, 4 Militia discard, 5 Throne Room target, 6 Band of Misfits target.

## Checks

```sh
cargo test --release -p engine
cargo fmt --all --check
python3 tools/effort_loc.py
```

From the repository root, `bash ci/checks/20-prototype-rust.sh` builds the programs in release mode and runs `selfcheck --games 2000 --seed 1`.
