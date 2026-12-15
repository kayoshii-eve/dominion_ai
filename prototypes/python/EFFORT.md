# Effort

These are agent work times, not human times. One agent (Claude Opus 5.5) wrote the prototype in one session on 2026-12-16 (JST). Each row's start and end come from `date` at the start and end of that row's work. A row ends when `selfcheck --games 500 --seed 1` passed and the row was committed.

## How lines were counted

Each row is one commit on branch `m0/proto-python`. "Lines" counts the non-blank, non-comment lines that the commit added to `src/dominion_proto/engine.py`:

```sh
git diff -U0 <commit>~1 <commit> -- prototypes/python/src/dominion_proto/engine.py \
  | grep -E '^\+[^+]' | sed 's/^+//' | grep -vE '^\s*$' | grep -vE '^\s*#' | wc -l
```

The core was designed for all ten kingdom cards before it was written. Some core lines therefore exist only for one card. "Core lines for this card" counts them, using `grep` for the state each card owns in the core commit `ed4023b`:

- Possession owns `possessor`, `extra_turn`, and `pending_extra`. Its lines are the gain redirect, the decider mapping, extra-turn scheduling, and their init and clone lines.
- Caravan owns `dur`, `at_start`, `keep`, and `OP_DRAW`. Its lines are the clean-up that keeps cards in play, start-of-turn effects, and their init and clone lines.
- Throne Room owns `OP_PLAY`, the frame for a second play.

These lines are counted inside the core row and are not added again to the card rows.

## Table

| Row | Lines | Core lines for this card | Start | End | Minutes |
| --- | ---: | ---: | --- | --- | ---: |
| Core: state, turn loop, decisions, clone, randomness, basic cards and Potion | 314 | | 00:16:58 | 00:20:17 | 3.3 |
| Village | 4 | 0 | 00:20:25 | 00:20:34 | 0.2 |
| Smithy | 3 | 0 | 00:20:45 | 00:20:51 | 0.1 |
| Cellar | 16 | 0 | 00:20:51 | 00:21:06 | 0.3 |
| Moat (+2 Cards only) | 3 | 0 | 00:21:06 | 00:21:18 | 0.2 |
| Militia, with the Moat reaction window | 38 | 0 | 00:21:18 | 00:21:53 | 0.6 |
| Witch | 10 | 0 | 00:21:53 | 00:22:18 | 0.4 |
| Throne Room | 19 | 3 | 00:22:18 | 00:22:41 | 0.4 |
| Caravan | 9 | 23 | 00:22:41 | 00:23:06 | 0.4 |
| Band of Misfits | 17 | 0 | 00:23:06 | 00:23:33 | 0.5 |
| Possession | 4 | 18 | 00:23:33 | 00:24:09 | 0.6 |

The Militia row includes the reaction window that every Attack uses (the `OP_REACT` frame and the Moat reveal decision, 16 of its 38 lines). Moat's reaction cannot run without an Attack, so it was written with the first Attack.

## Outside the rows

| Work | Lines | Start | End | Minutes |
| --- | ---: | --- | --- | ---: |
| Reading the contract, brief, ADR 0004, rulings notes, and uv docs; designing the frame model | 0 | 00:11:00 | 00:16:58 | 6.0 |
| `selfcheck` (written inside the core row's time) | 80 in `cli.py` | | | |
| Benchmark programs and the treasure-first selfcheck agent | 86 net in `cli.py`, 28 in `pystep.py` | 00:24:09 | 00:25:31 | 1.4 |
| Later engine changes: cost-sorted buy scan (+5, -2), dropping the unused trash zone (+1, -5) | net -1 | | | |

The 00:11:00 start is the `date` printed when the branch was created. The per-card minutes are short because the design time sits in that first span and in the core row. Read the per-card minutes as the cost of adding a card to a design that already anticipated it, not the cost of discovering the design.

The final `engine.py` has 436 non-blank, non-comment lines. The whole package has 639 (`engine.py` 436, `cli.py` 173, `pystep.py` 28, `__init__.py` 2).
