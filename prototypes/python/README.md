# Pure-Python prototype (throwaway)

This prototype is a measurement instrument for choosing the engine language (`docs/brief.md`, section 言語の決め方). It implements the game subset that the M0 prototype contract fixes for both the Rust and the Python prototype: two players, the basic cards and Potion, and Cellar, Moat, Village, Militia, Smithy, Throne Room, Witch, Caravan, Band of Misfits, and Possession. It is not the first version of the engine.

It uses CPython 3.12 and the standard library only. It has no native extensions and no dependencies.

## Run

Every command runs from this directory (`prototypes/python`). `uv` creates the virtual environment on first use and installs Python 3.12 if it is missing.

```sh
uv sync --locked
uv run selfcheck --games 20000 --seed 1
uv run bench-games --games 5000 --seed 1
uv run bench-clone --games 200 --seed 1 --every 10 --reps 100
uv run bench-pystep --games 5000 --seed 1
```

`bench-clone` also takes `--method manual|pickle|deepcopy` (default `manual`) to compare ways of copying the state.

The CI check runs from the repository root:

```sh
bash ci/checks/21-prototype-python.sh
```

Each program prints one JSON object on the last line of stdout. `selfcheck` exits non-zero when any count is not zero.

## Python API

```python
from dominion_proto import Game, END, BUY, NAME, KIND_NAMES

g = Game(seed)
while not g.done:
    g.decider            # player who chooses (the Possession player during a possessed turn)
    KIND_NAMES[g.kind]   # kind of decision
    g.legal              # tuple of legal actions
    g.step(g.legal[0])   # raises ValueError for an action not in g.legal
copy = g.clone()         # independent copy at any decision point
g.scores(), g.winner()   # winner() is -1 for a tie
```

Actions are integers. A card id plays, discards, reveals, or chooses that card. `BUY + id` buys that pile. `END` ends a phase, stops Cellar, or declines Moat and Throne Room. `NAME[id]` gives the card name.

## Files

- `src/dominion_proto/engine.py` holds the state, the turn loop, decisions, clone, randomness, and every card.
- `src/dominion_proto/cli.py` holds `selfcheck`, `bench-games`, and `bench-clone`.
- `src/dominion_proto/pystep.py` holds `bench-pystep`, which imports only the public API.
- `NOTES.md` covers the design, rule assumptions, what Python made hard, clone options, and measurements.
- `EFFORT.md` gives lines of code and minutes per card.
