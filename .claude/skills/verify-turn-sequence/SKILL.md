---
name: verify-turn-sequence
description: Exhaustive check of the engine's turn sequence with extra turns, run on real engine states. Use for any change to the extra-turn queue (ExtraTurns, ThisTurn, Step::ExtraTurn), the start or end of a turn (start_turn, cleanup_discard, end_turn, Zones::staying), Outpost, Possession, Caravan, Throne Room's keeps, the tie rule (score), rule A1 of State::step (run_with, Turn::return_first), or a new card that gives or limits extra turns.
---

# Verify the turn sequence

`engine/src/verify_turns.rs` drives real `State`s through real plays of Outpost, Possession,
Caravan and Throne Room, one turn per transition, for both settings of `Rules::auto_single`. It
merges states on a key, runs until no new key appears, and checks eight properties on every
transition. Because the reachable set is closed, a pass holds for plays of any length within the
scope below. The design, the numbers and the findings are in
`docs/design/formal-verification.md` (Japanese).

## What it promises

Each property, with the harm if it breaks:

1. The extra-turn queue never passes its capacity of 4 and holds exactly the turns the documents
   leave waiting. Harm: a player loses an extra turn the rules give, or gets one they do not.
2. No possessed turn is its player's second extra turn in a row, and no Outpost turn is its
   player's third turn in a row (2023 errata, Q-0017 option A). Harm: a player gets turns the
   errata forbid.
3. The next turn is one that `docs/rules/turn-structure.md` 1.2 and 1.3 name: the last turn's
   player's waiting turns first, then the other player's, then the normal order. Harm: the wrong
   player moves.
4. A turn that plays Outpost draws a next hand of three; every decision of a possessed turn is
   answered by the possessor. Harm: wrong hand sizes; the possessed player controls their own turn.
5. After each Clean-up, the turn player has in play what the documents say stays: an Outpost
   exactly when its turn comes next, each Caravan, and a Throne Room only when it played a
   Duration card directly that stays. Harm: cards leave the deck cycle, or come back early.
6. Every `step` returns a decision or the end of the game, and starts at most two turns (rule A1).
   Harm: a caller hangs, or misses a turn's decisions.
7. The game is over once the turn that met its end condition is over, whatever turns wait, and no
   turn starts after it. Harm: extra turns after the end change the result.
8. The tie rule counts normal turns only. Harm: the wrong winner on a tie.

## Scope

Two players. Kingdom: Outpost, Possession, Caravan, Throne Room, and Village (a marker that is
never played), with the Potion pile. In every turn of any kind, the turn's player (or the
possessor) plays one of 64 sets, in this order: Outpost 0, 1 or 2 times or Throne Room on one;
Possession the same; Caravan 0 or 1, Throne Room on one, or Throne Room on Throne Room on two
Caravans. Any turn may end the game by emptying the Province pile. With `auto_single`, the next
hands either hold a Village (the next turn returns its Action decision) or not (the next turn
answers every choice itself and returns nothing).

Outside: three players, every other card (setup refuses them, or they are not in this kingdom),
the order of plays inside one turn, buying and gaining, Treasures, the third-pile end condition.

## Does my change touch it?

Coverage record. Run the check when a diff from the sync commit touches any of these:

| Property | Code |
|---|---|
| 1 | `engine/src/turn.rs`: `ExtraTurns`, `ExtraTurns::end_turn`, `ExtraTurns::take`, `ThisTurn`, `Step::ExtraTurn` in `run_step` |
| 2 | `turn.rs`: `ExtraTurns::take`, `previous_was_mine`, `start_turn` |
| 3 | `turn.rs`: `ExtraTurns::take`, `start_turn` (the normal player from `Tokens::normal_turns`), `end_turn` |
| 4 | `engine/src/cards/seaside/outpost.rs`: `play`; `turn.rs`: `cleanup_discard`, `Step::CleanupDraw`, `start_turn` (`Turn::controller`); `engine/src/frame.rs`: `State::actor` |
| 5 | `engine/src/zones.rs`: `Zones::staying`, `Zones::cleanup`; `outpost.rs`: `play`; `engine/src/cards/seaside/caravan.rs`: `play`; `engine/src/cards/dominion/throne_room.rs`: `Choose::resume`; `turn.rs`: `Step::Play` in `run_step`, `start_turn`, `end_turn` |
| 6 | `frame.rs`: `State::step`, `State::run_with`; `turn.rs`: `start_turn` (`Turn::return_first`) |
| 7 | `turn.rs`: `end_turn`; `frame.rs`: `State::run_with` |
| 8 | `turn.rs`: `score`, `start_turn` |

Also run it when new code writes `State::extra`, `Turn::player`, `Turn::kind`,
`Turn::previous_was_mine` or `Tokens::normal_turns`: those are the key (below).

The diff below compares the working tree, uncommitted edits included, with the sync commit.
Today it lists only `engine/src/zones.rs` (the test-only `Zones::set_supply`).

```bash
git diff --stat 6f26ff77f515ce7d7f621519a0ac35ff201b94cb -- engine/src/turn.rs engine/src/frame.rs engine/src/zones.rs engine/src/cards/seaside/outpost.rs engine/src/cards/seaside/caravan.rs engine/src/cards/alchemy/possession.rs engine/src/cards/dominion/throne_room.rs
```

## The command

```bash
cd engine && cargo test --release --locked --lib verify_turns -- --include-ignored --nocapture
```

It runs four tests: 23.5 seconds in release, once, on a shared Apple M4 Max with a load average of
18, after the build. Without `--release` the same command took 508 seconds. Every one must
pass.

- `the_turn_sequence_holds_in_the_reduced_scope`: the same plays with 3 witnesses per key. It is
  the one that plain `cargo test` (and so CI) runs: its two explorations printed `seconds=2.8` and
  `seconds=4.4` in the test profile.
- `the_turn_sequence_holds_for_every_order_of_plays`: the full run, 64 witnesses per key.
- `the_check_catches_each_component_left_out_of_the_key`: leaves out each key component in turn
  and requires the check to fail.
- `reviewer_a_s_closure_in_this_harness`: merges on pull request 21's reviewer key and prints
  `keys=433 transitions=41568`, the review's numbers.

Each exploration prints a line with `keys`, `witnesses`, `transitions`,
`keys_with_several_witnesses`, `witness_pairs`, `outcomes_compared`, `key_mismatches` and
`seconds`, then one line per property with `checked=` and `violations=`, and the load average.

## Reading a failure

A property that fails prints `counterexample:`, a sequence of turns in the game's words, for
example `P0's normal turn plays Outpost, Possession; P0's Outpost turn plays nothing; then ...`.
Replay it as a unit test with `selfcheck::kit::Game` before deciding anything.

- The engine is wrong when the documents (`docs/rules/turn-structure.md`,
  `docs/rules/cards/seaside.md`, `docs/rules/cards/alchemy.md`, `docs/rules/open-questions.md`)
  still say what `Spec` and the property say. Report it as a bug. Do not edit the check to pass.
- The check needs updating when the rule changed on purpose: the change also edits those
  documents (or an ADR or an answered question) and its tests. Then update `Spec` or the property
  from the new text, cite it in the commit, and plant the new rule's break to show the check still
  fails on it.
- `panicked` under P6 names the engine's or the harness's panic. A `harness:` message means the
  turn could not be played as the scope says (a decision did not come); read it as a change in
  the turn's decisions, not as a pass.
- `key mismatch` means two states that share a key acted differently. The key misses something
  the change made matter. Add that part of `State` to `Key` and to `COMPONENTS`, add its
  omission to the omission test, and rerun.

## Extending the scope

A new card that gives, limits or keeps extra turns, or stays in play:

1. Add it to `KINGDOM` and a part for it to `Plays` (`cards`, `Display`, `drive`).
2. Write its rule into `Spec` from the documents, not from the engine code.
3. Derive the queue's capacity again. `ExtraTurns::queue` holds 4; the run prints
   `longest_queue` (3 today). If the new rule can make it longer, change the capacity in its own
   pull request with the derivation.
4. Plant the new rule's break in a copy of `engine/` and see the check fail on it.
5. Update the coverage record and the scope above.

## Showing that it can fail

Plant one break in the real code, run the command, and drop it. For example, make the turn after
a turn that returned nothing skip its first decision too:

```bash
sed -i.bak 's/return_first: prev.number > 0 .*!prev.returned,/return_first: false,/' engine/src/turn.rs
cd engine && cargo test --release --locked --lib verify_turns::tests::the_turn_sequence_holds_in_the_reduced_scope -- --nocapture; cd ..
mv engine/src/turn.rs.bak engine/src/turn.rs && git diff --exit-code engine/src/turn.rs
```

The run fails with P6 violations (`1000 cards drawn in one transition`); after the `mv`, `git
diff` prints nothing and the test passes again. The design document lists the other planted
breaks and the counterexample each printed.

## Sync commit

`6f26ff77f515ce7d7f621519a0ac35ff201b94cb` (origin/main at which the covered code was read and
the check passed). Move it forward only after you have read every change to the covered code
since this commit, confirmed that `Spec`, the properties and `Key` still describe the code at the
new commit, and seen the command pass there. When covered code changed without this check, use
the pstack skill `/maintain-formal-verification-skill`.
