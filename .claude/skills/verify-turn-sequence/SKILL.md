---
name: verify-turn-sequence
description: Checks of the engine's turn sequence with extra turns, run on real engine states, with a Kani proof of the extra-turn queue. Use for any change to the extra-turn queue (ExtraTurns, ThisTurn, Step::ExtraTurn), the start or end of a turn (start_turn, cleanup_discard, end_turn, Zones::staying), Outpost, Possession, Caravan, Throne Room's keeps, the tie rule (score), rule A1 of State::step (run_with, Turn::return_first), or a new card that gives or limits extra turns.
---

# Verify the turn sequence

Three checks, each covering a gap the others leave. None is complete alone.

- **The exploration** (`engine/src/verify_turns.rs`) drives real `State`s through real plays of
  Outpost, Possession, Caravan and Throne Room, one turn per transition, for both settings of
  `Rules::auto_single`. It merges states on a key, runs until no new key appears, and checks
  eight properties on every transition. It reaches every order of plays in its scope, silent
  turns and the longest queue, but it arranges every state it explores (see "The arrangement").
- **The oracle over natural games** (`engine/src/verify_natural.rs`, module
  `verify_turns::natural`) plays the self-check's games over all 29 accepted kingdom cards, with
  both agents and both `auto_single` settings, and compares the engine at every turn boundary
  with the same `Spec`. It sees what the arrangement fixes, but only along the games its seeds
  play: in its full run no turn returned nothing (`jumps=0`), and a planted queue capacity of 2
  passed it, so no three turns waited at once.
- **The Kani proofs** (`#[cfg(kani)] mod proofs` at the end of `engine/src/turn.rs`) cover
  `ExtraTurns::end_turn` and `ExtraTurns::take` over every queue of up to four entries, every
  pair of turns earned and every previous turn, reachable or not. They say nothing about cards,
  Clean-up, A1, the end or which turns the documents leave waiting.

`Spec` in `verify_turns.rs` is the one statement of the documents' rule that the exploration and
the oracle both compare with: the next turn and what stays waiting, the hand drawn, what stays in
play, the tie rule and who answers in a possessed turn. The design, the numbers and the planted
breaks are in `docs/design/formal-verification.md` (Japanese).

## What it promises

Each property, with the harm if it breaks:

1. No extra turn is dropped, and the queue holds exactly the turns the documents leave waiting.
   The exploration shows that nothing is dropped and that the longest queue in its scope is 3; a
   capacity of 3 would pass it too. Kani shows that `end_turn` never holds more than 4 and counts
   in `dropped` exactly the turns that do not fit. Harm: a player loses an extra turn the rules
   give, or gets one they do not.
2. No possessed turn is its player's second extra turn in a row, and no Outpost turn is its
   player's third turn in a row (2023 errata, Q-0017 option A). Harm: a player gets turns the
   errata forbid.
3. The next turn is one that `docs/rules/turn-structure.md` 1.2 and 1.3 name: the last turn's
   player's waiting turns first, then the other player's, then the normal order. Harm: the wrong
   player moves.
4. A turn that plays Outpost draws a next hand of three (five otherwise, plus Caravan's draws,
   fewer only when deck and discard pile are both empty); every decision of a possessed turn is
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

Exploration: two players. Kingdom: Outpost, Possession, Caravan, Throne Room, and Village (a
marker that is never played), with the Potion pile. In every turn of any kind, the turn's player
(or the possessor) plays one of 64 sets, in this order: Outpost 0, 1 or 2 times or Throne Room on
one; Possession the same; Caravan 0 or 1, Throne Room on one, or Throne Room on Throne Room on two
Caravans. Any turn may end the game by emptying the Province pile. With `auto_single`, the next
hands either hold a Village (the next turn returns its Action decision) or not (the next turn
answers every choice itself and returns nothing).

Oracle: two players, ten of the 29 cards in `selfcheck::KINGDOM_CARDS` per game, Outpost and
Possession forced in three games of four; the agents `Uniform` and `Greedy`; any play order the
agents choose. It checks properties 1 (the queue against `Spec`, not the capacity), 2 and 3 (the
next turn and the turns left waiting), 4, 5, 7 and 8, and that one step starts at most two turns.

Outside every check: three players, every other card, gains (so "gains go to the possessor" is
not checked), and whether the documents' readings themselves are right.

### The arrangement

To choose what each turn plays, the exploration writes to the state before every transition
(`first_node` and `Run::prep`). It fixes:

- hands: the turn player's hand becomes exactly the cards the set needs; with a Village chosen,
  the next hands hold one;
- decks: every Action and Treasure outside play is trashed and each deck is the rest, reshuffled;
  draws (`Draws`) take a card that is neither Action nor Treasure, so a deck never runs short;
- discard piles: emptied into the decks;
- Actions: 20;
- the Supply: restored to its counts at the start (`Zones::set_supply`), with no Copper or Curse;
- points: 28 each, so every end is a tie;
- the first node's `Turn::phase` and top frame, set to P0's Action phase of turn 1.

A pass of the exploration covers plays of any length within the scope only for code that reads
nothing outside the key (`Key`: the queue, `Turn::player`, `Turn::kind`,
`Turn::previous_was_mine`, whether P0 has more `Tokens::normal_turns`) and the parts the witnesses
vary (`shade`: in-play Outpost, Caravan, Throne Room and Possession, hand and deck sizes, Caravan
draws and holds waiting, the decision type). It never varies the turn number, discard piles,
decks and hands as dealt by play, the Supply, tokens other than the normal-turn count, or the
set-aside zone of a possessed turn. A change that reads one of those can pass the exploration and
still be wrong; the review of pull request 22 planted three (a possessed turn refused after turn
12, an Outpost turn refused on a discard pile of 20, Outpost's hand drawn without a shuffle), and
only the oracle caught them.

## Does my change touch it?

Coverage record. Run the checks when a diff from the sync commit touches any of these:

| Property | Code | Checked by |
|---|---|---|
| 1 | `engine/src/turn.rs`: `ExtraTurns`, `ExtraTurns::end_turn`, `ExtraTurns::take`, `ThisTurn`, `Step::ExtraTurn` in `run_step`; `engine/src/cards/alchemy/possession.rs`: `play`; `engine/src/state.rs`: `Inline` | exploration, oracle, Kani |
| 2 | `turn.rs`: `ExtraTurns::take`, `previous_was_mine`, `start_turn` | exploration, oracle, Kani (`take` only) |
| 3 | `turn.rs`: `ExtraTurns::take`, `start_turn` (the normal player from `Tokens::normal_turns`), `end_turn`; `possession.rs`: `play` | exploration, oracle, Kani (`take` only) |
| 4 | `engine/src/cards/seaside/outpost.rs`: `play`; `turn.rs`: `cleanup_discard`, `Step::CleanupDraw`, `start_turn` (`Turn::controller`); `engine/src/frame.rs`: `State::actor` | exploration, oracle |
| 5 | `engine/src/zones.rs`: `Zones::staying`, `Zones::cleanup`; `outpost.rs`: `play`; `engine/src/cards/seaside/caravan.rs`: `play`; `engine/src/cards/dominion/throne_room.rs`: `Choose::resume`; `turn.rs`: `Step::Play` in `run_step`, `start_turn`, `end_turn` | exploration, oracle |
| 6 | `frame.rs`: `State::step`, `State::run_with`; `turn.rs`: `start_turn` (`Turn::return_first`) | exploration |
| 7 | `turn.rs`: `end_turn`; `frame.rs`: `State::run_with` | exploration, oracle |
| 8 | `turn.rs`: `score`, `start_turn` | exploration, oracle |

Also run them when new code writes `State::extra`, `Turn::player`, `Turn::kind`,
`Turn::previous_was_mine` or `Tokens::normal_turns`: those are the key.

When the change reads a part the exploration never varies (the list under "The arrangement"),
the exploration's pass says nothing about it. Decide which of these applies, and say which in the
pull request:

- A part the arrangement does not write (a new token, a new field of `Turn` or `ExtraTurns`, the
  possessed player's set-aside zone): add it to `Key` and `COMPONENTS` with its omission in
  `the_check_catches_each_component_left_out_of_the_key`, or to `shade`, and rerun. The
  exploration then covers it.
- A part the arrangement writes (hands, decks, discard piles, Actions, the Supply) or the turn
  number: the exploration cannot vary it without dropping the arrangement. Rely on the oracle,
  run its full size, and check in its output that the games reach the case (for example
  `short_hands`, or a turn number past the one the code tests). If they do not, add a unit test
  that builds the case with `selfcheck::kit::Game`.

The diff below compares the working tree, uncommitted edits included, with the sync commit.
At the sync commit it lists nothing.

```bash
git diff --stat 7022ef0974f11679ebd25aa9cee502e570566575 -- engine/src/turn.rs engine/src/frame.rs engine/src/zones.rs engine/src/state.rs engine/src/cards/seaside/outpost.rs engine/src/cards/seaside/caravan.rs engine/src/cards/alchemy/possession.rs engine/src/cards/dominion/throne_room.rs
```

## The commands

The exploration and the oracle, in one command:

```bash
cd engine && cargo test --release --locked --lib verify_turns -- --include-ignored --nocapture
```

It runs six tests. Once, after the build, on a shared Apple M4 Max at a load average of 9.5 to
10.2, it printed `finished in 29.64s` and `/usr/bin/time -p` printed `real 30.02`; the oracle's
full run is most of it (`seconds=29.6`). Every one must pass.

- `the_turn_sequence_holds_in_the_reduced_scope`: all 64 sets of plays with at most 3 witnesses
  per key. Plain `cargo test` (and so CI) runs it.
- `the_turn_sequence_holds_for_every_order_of_plays`: the same plays, at most 64 witnesses per key.
- `the_check_catches_each_component_left_out_of_the_key`: leaves out each key component in turn
  and requires the check to fail.
- `reviewer_a_s_closure_in_this_harness`: merges on pull request 21's reviewer key and prints
  `keys=433 transitions=41568`, the review's numbers.
- `natural::tests::the_turn_sequence_holds_in_natural_games`: 40 games per agent. Plain
  `cargo test` (and so CI) runs it.
- `natural::tests::the_turn_sequence_holds_in_many_natural_games`: 20,000 games per agent.

Each exploration prints `keys`, `witnesses`, `transitions`, `key_mismatches` and `seconds`, then
one line per property with `checked=` and `violations=`. Each oracle run prints, per agent and for
both, `games`, `boundaries`, `jumps`, `outpost_turns`, `possessed_turns`, `lapsed`, `ends`,
`ends_with_turns_waiting`, `ties` and `wrong`, then `hands`, `short_hands`, `in_play` and
`possessed_decisions`. It fails on any difference, and on a zero in `games`, `boundaries`,
`outpost_turns`, `possessed_turns`, `lapsed`, `ends_with_turns_waiting`, `ties` or
`possessed_decisions` (and `short_hands` in the full run).

The Kani proofs, run by hand (CI does not run them: the runner has no Kani):

```bash
cd engine && cargo kani
```

Kani 0.68.0 is installed on this machine (`.orchestrate/tools/README.md`); do not install it
anywhere else. Once, after `cargo clean`, it printed `Verification Time: 41.509075s` for `take`
and `9.007509s` for `end_turn`, and `real 57.64` with the build. Each harness must print `VERIFICATION:- SUCCESSFUL`, and the
summary `Complete - 2 successfully verified harnesses, 0 failures, 2 total.` A run of one harness:
`cargo kani --harness take_hands_out_only_what_the_limits_allow`.

## Reading a failure

The exploration prints `counterexample:`, a sequence of turns in the game's words, for example
`P0's normal turn plays Outpost, Possession; P0's Outpost turn plays nothing; then ...`. The oracle
prints one line per kind of difference (`the next turn`, `the turns left waiting`, `the hand`,
`what stays in play`, `the end`, `the tie rule`, `who answers`, `turns per step`) with its count
and the first game: its number, agent, `auto_single`, its last four turns with their numbers, and what differed. Replay
either as a unit test with `selfcheck::kit::Game` before deciding anything. Kani prints
`VERIFICATION:- FAILED` and `Failed Checks:` with the assertion message that failed;
`cargo kani -Z concrete-playback --harness <name> --concrete-playback=print` prints a unit test
with the values of a failing case (the flag is unstable in Kani 0.68.0 and needs the `-Z`).

- The engine is wrong when the documents (`docs/rules/turn-structure.md`,
  `docs/rules/cards/seaside.md`, `docs/rules/cards/alchemy.md`, `docs/rules/open-questions.md`)
  still say what `Spec`, the property or the proof says. Report it as a bug. Do not edit the
  check to pass.
- The check needs updating when the rule changed on purpose: the change also edits those
  documents (or an ADR or an answered question) and its tests. Then update `Spec`, the property
  or the proof from the new text, cite it in the commit, and plant the new rule's break to show
  the check still fails on it.
- Four open questions are encoded as readings, each in one place:
  - Q-0011 (the order of waiting turns): `Spec::next`, the last turn's player's turns first.
    The proof's "previous player first" assertion in `take_hands_out_only_what_the_limits_allow`
    states the same reading.
  - Q-0016 (Outpost stays until its turn's Clean-up): `Spec::in_play_after`.
  - Q-0017 (a row counted in the order turns are taken): `Spec::allowed`, and `forbidden` in the
    proofs.
  - Q-0018 (a possessed turn is its player's turn, so an Outpost turn after it is taken):
    `Spec::allowed` and `Spec::reserve`.
- `panicked` under P6 names the engine's or the harness's panic. A `harness:` message means the
  turn could not be played as the scope says (a decision did not come); read it as a change in
  the turn's decisions, not as a pass.
- `key mismatch` means two states that share a key acted differently. The key misses something
  the change made matter. Add that part of `State` to `Key` and to `COMPONENTS`, add its
  omission to the omission test, and rerun.
- An oracle failure with the exploration passing means the change depends on something the
  arrangement fixes (see "Does my change touch it?").
- A Kani failure with both others passing means the break is in a queue no game reaches (a full
  queue, for example). It is still a break of the queue's own contract.

## Extending the scope

A new card that gives, limits or keeps extra turns, or stays in play:

1. Add it to `KINGDOM` and a part for it to `Plays` (`cards`, `Display`, `drive`), and to
   `Played` and `natural::Tracker` if `Spec` must read it.
2. Write its rule into `Spec` from the documents, not from the engine code.
3. Derive the queue's capacity again. `ExtraTurns::queue` holds 4; the run prints
   `longest_queue` (3 today). If the new rule can make it longer, change the capacity in its own
   pull request with the derivation, and the bound in `any_queue` of the proofs.
4. If it joins `selfcheck::KINGDOM_CARDS`, the oracle plays it; force it into some kingdoms in
   `natural::kingdom` if the agents seldom buy it.
5. Plant the new rule's break in a copy of `engine/` and see the checks fail on it.
6. Update the coverage record and the scope above.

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
breaks, for each check, and what each printed.

## Sync commit

`7022ef0974f11679ebd25aa9cee502e570566575`, the last commit that changed the engine, at which the
three checks were read against the code and passed. The commits after it on the same branch change
only this skill and the design document; a commit cannot name its own hash, so the sync commit is
never the head that records it. Move it forward only after you have read every change to the covered code since this
commit, confirmed that `Spec`, the properties, `Key` and the proofs still describe the code at the
new commit, and seen the commands pass there. When covered code changed without these checks, use
the pstack skill `/maintain-formal-verification-skill`.
