# Effort

Agent work times, not human times. Each start and end is the output of `date` at the start and end of the row's work, on 2026-12-16 JST. A row ends when `selfcheck --games 2000 --seed 1` passed with the card in place and the row was committed.

| row | engine lines | program, binding and build lines | test lines | start | end | minutes |
|---|---|---|---|---|---|---|
| Reading and design, before the core | 0 | 0 | 0 | 00:11:00 | 00:15:14 | 4.23 |
| Core: state, turn loop, decisions, clone, randomness, basic cards, the three Rust programs | 425 | 197 | 0 | 00:15:14 | 00:20:03 | 4.82 |
| Village | 30 | 7 | 0 | 00:20:03 | 00:20:44 | 0.68 |
| Smithy | 3 | 0 | 0 | 00:20:44 | 00:21:00 | 0.27 |
| Cellar | 21 | 0 | 0 | 00:21:00 | 00:21:11 | 0.18 |
| Moat | 4 | 0 | 0 | 00:21:12 | 00:21:25 | 0.22 |
| Militia | 58 | 0 | 0 | 00:21:25 | 00:22:28 | 1.05 |
| Witch | 9 | 26 | 0 | 00:22:28 | 00:23:15 | 0.78 |
| Throne Room | 17 | 0 | 0 | 00:23:15 | 00:23:41 | 0.43 |
| Caravan | 44 | 0 | 38 | 00:23:41 | 00:25:09 | 1.47 |
| Band of Misfits | 22 | 0 | 18 | 00:25:09 | 00:25:54 | 0.75 |
| Possession | 27 | 0 | 20 | 00:25:54 | 00:26:27 | 0.55 |
| Python binding and bench-pystep (extra row) | 1 | 181 | 0 | 00:28:24 | 00:29:57 | 1.55 |
| Later tooling: CI check, rustfmt config, this line counter, mimalloc feature (not timed) | 0 | 54 | 0 | | | not measured |
| total | 661 | 465 | 76 | | | |

## How the lines were counted

`python3 tools/effort_loc.py` from `prototypes/rust/` runs `git blame --line-porcelain HEAD` on every tracked `.rs`, `.py` and `.toml` file. It attributes each line to the commit that last changed it, and each row above is one commit. It skips blank lines and lines that start with `//` (Rust) or `#` (Python, TOML) after indentation. Test lines are the lines from `#[cfg(test)]` to the end of a Rust file. Engine lines are `engine/src/cards.rs`, `game.rs` and `rng.rs`. Everything else (`engine/src/lib.rs` helpers, `engine/src/bin/`, `py/`, `python/`, `tools/`, TOML files) is in the second column. `Cargo.lock`, the Markdown files and `ci/checks/20-prototype-rust.sh` are not counted.

A line that a later row changed counts toward the later row. For example, Witch changed the Militia arm to `MILITIA | WITCH`.

## What the numbers leave out

- The architecture for all ten cards (frame stack, host markers, the attack frame with reaction windows, the turn controller for Possession) was reasoned out in one pass before the core timer started. That pass is the first row, together with reading the contract, `docs/brief.md`, ADR 0004 and the PyO3 and maturin documentation. The card rows mostly measure editing, building and running selfcheck, so they understate design time.
- Moat's row covers only its Action part. Its reaction needs an Attack to react to, so the reaction window was written in the Militia row and counts there.
- Village's row carries the play-from-hand path (`Frame::Play`) that every later Action card uses, and a 10-line `describe` helper for selfcheck's action counts.
- Witch's row includes the greedy coverage agent (`--agent greedy`), which is the 26 program lines.
- Militia's row includes one failed build (an iterator return type) and its fix. Band of Misfits' row includes fixing a wrong expected hand size in its own unit test.
- Benchmark runs, profiling, the allocator experiment, and these documents are outside every row.
