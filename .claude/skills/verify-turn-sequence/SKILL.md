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
  `verify_turns::natural`) plays the self-check's games over all 32 accepted kingdom cards, with
  both agents and both `auto_single` settings, and compares the engine at every turn boundary
  with the same `Spec`. It sees what the arrangement fixes, but only along the games its seeds
  play: in its full run no turn returned nothing (`jumps=0`), and a planted queue capacity of 2
  passed it, so no three turns waited at once.
- **The Kani proofs** (`#[cfg(kani)] mod proofs` at the end of `engine/src/turn.rs`) cover
  `ExtraTurns::end_turn` and `ExtraTurns::take` over every queue of up to four entries, every
  pair of turns earned and every previous turn, reachable or not. They say nothing about cards,
  Clean-up, A1, the end or which turns the documents leave waiting.

`Spec` in `verify_turns.rs` is the one statement of the documents' rule that the exploration and
the oracle both compare with: the next turn and what stays waiting, the hand drawn, the Caravan
draws owed, the cards Ratcatchers trash at a turn's start, what stays in play, the tie rule and
who answers in a possessed turn. The design, the numbers and the planted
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
4. The Clean-up draws three cards after a turn that played Outpost, five otherwise, or every
   card deck and discard pile hold when they hold fewer; cards a possessed turn set aside are not
   there yet, and come back after that Clean-up (`Spec::drawn`). At its owner's next turn, of
   whatever kind and whoever took the turns between, each play of Caravan draws one more card
   while deck and discard pile hold one, returned cards included, and each Ratcatcher the
   player calls in that turn's start-of-turn window while its hand holds a card trashes one, in
   whatever order the player puts the calls and the draws (`Spec::start_hand`). Both
   players hold five at the game's first decision (`Spec::FIRST_HAND`). Every decision of a
   possessed turn is answered by the possessor. Harm: wrong hand sizes; the possessed player
   controls their own turn. Each comparison is for equality, with the counts of hand, deck,
   discard pile and set-aside cards read at the moment it compares. Draws only move cards among
   them. At a turn's start the oracle also takes off the cards set aside since the turn began
   (a call's trash in a possessed turn; no other card of the 31 sets one aside before the window
   closes) and adds back the cards the calls trashed, so that the sum is what the player had
   when the turn began. What each check compares:
   - The Clean-up hand, at the next decision, when the next turn is another player's: both.
   - The hand at the first decision of a turn past its start-of-turn window (Caravan's draws and
     Ratcatcher's calls are made by then), against `Spec::start_hand` of what the player held
     when the turn began, the draws its own record of plays says it is owed (`Spec::owed`),
     never the engine's pending entries, and the calls the oracle saw trash a card
     (`Spec::trashes`, counted when the hand held a card at the call). What it held: its
     Clean-up hand (`Spec::drawn`) when the turn before was its own;
     otherwise, in the exploration, its hand as the harness left it that transition (`Node::owed`
     carries the draws), and in the oracle, its hand at the last decision before the turn began.
   - The oracle skips, and counts, three kinds of hand it cannot know: a turn that began from a
     step out of another player's Start or Action phase, which may have changed the hand unseen
     (`start_hands_unseen`, 15 in the full run over the 31 cards, 27 over the 30 before Band of Misfits, 24 over the 29 before Ratcatcher);
     the turns after a silent one (also
     `start_hands_unseen`); and the hands after a possessed turn whose last step left its Start or
     Action phase, which may have set cards aside after the oracle last counted them
     (`set_aside_unseen`, 0 in the full run). The cases a hand can differ by, each with a test
     built from plays and a planted break, are in the design document's table.
   - Who answers: both.
5. After each Clean-up, the turn player has in play what the documents say stays: an Outpost
   exactly when its turn comes next, each Caravan, and each Throne Room once when it played
   directly at least one Duration card that stays (whatever else it played; not when it played
   only a Throne Room that did). Harm: cards leave the deck cycle, or come back early.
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

Oracle: two players, ten of the 31 cards in `selfcheck::KINGDOM_CARDS` per game, Outpost and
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
| 4 | `engine/src/cards/seaside/outpost.rs`: `play`; `engine/src/cards/seaside/caravan.rs`: `play`, `NextTurn::resume`; `engine/src/cards/adventures/ratcatcher.rs`: `call`, `TrashOne`; `turn.rs`: `cleanup_discard`, `Step::CleanupDraw`, `Step::Draw` in `run_step` and `shuffle_first` (D1), `start_turn` (`Turn::controller`, the pending entries it keeps, the start-of-turn window), `end_turn` (the set-aside cards' return), `Window`, `fire` and `call` (a Tavern card called from the window), `trash_for` in `zones.rs`; `engine/src/frame.rs`: `State::actor`; `engine/src/setup.rs`: the first hands; `engine/src/cards/adventures/royal_carriage.rs`: `call`; `turn.rs`: `Step::Replay` (a called Carriage replays a Caravan once more) | exploration, oracle (Ratcatcher and Royal Carriage: oracle only) |
| 5 | `engine/src/zones.rs`: `Zones::staying`, `Zones::cleanup`; `outpost.rs`: `play`; `engine/src/cards/seaside/caravan.rs`: `play`; `engine/src/cards/dominion/throne_room.rs`: `Choose::resume`; `turn.rs`: `Step::Play` and `Step::Replay` (the called Carriage keeps its target, `Zones::keep`) in `run_step`, `start_turn`, `end_turn`; `royal_carriage.rs`: `call` | exploration, oracle (Royal Carriage: oracle only) |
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
  run its full size, and check in its output that the games reach the case: its third line
  prints `max_turn` (the latest turn), `max_discard` (the largest discard pile) and `min_deck`
  (the shortest deck) seen at any boundary, and its second `short_hands`. To search more games,
  set `NATURAL_SEED` (decimal or `0x` hexadecimal; the default is `0x7475726e`) and, for the
  full run, `NATURAL_GAMES` (games per agent). If they do not reach it, add a unit test that
  builds the case with `selfcheck::kit::Game`, as `natural::tests` does for nested Throne Rooms.

The diff below compares the working tree, uncommitted edits included, with the sync commit.
At the sync commit it lists nothing.

```bash
git diff --stat 49ccc14ab647a08b69e3a6592c544776a2d9ea19 -- engine/src/turn.rs engine/src/frame.rs engine/src/zones.rs engine/src/state.rs engine/src/setup.rs engine/src/cards/seaside/outpost.rs engine/src/cards/seaside/caravan.rs engine/src/cards/alchemy/possession.rs engine/src/cards/dominion/throne_room.rs engine/src/cards/adventures/ratcatcher.rs engine/src/cards/adventures/royal_carriage.rs
```

## The commands

The exploration and the oracle, in one command:

```bash
cd engine && cargo test --release --locked --lib verify_turns -- --include-ignored --nocapture
```

It runs 31 tests. Once, at 56e3e28, with the release build already made, on a shared Apple M4 Max
at a one-minute load average of 20.2 at the start and 15.1 at the end (other jobs were running;
the engine gate allowed 8 threads), it printed `finished in 30.15s` and `/usr/bin/time -p` printed
`real 30.47`; the oracle's full run is most of it (`seconds=30.1`). At 2d37061, over 32 cards, at a load average of 16.7 at the start and 9.6 at the end (the gate allowed 12 threads), it printed `finished in 36.79s` (29 tests); after the record's fix round (31 tests), at a load average of 13.9 at the start and 12.0 at the end (the gate allowed 7 threads), `finished in 37.82s`, with `carriage_calls=22194 calls_unseen=0` in the full run. Every one must pass.
Plain `cargo test` builds tests at `opt-level = 1` (`[profile.test]` in `engine/Cargo.toml`); there
the reduced exploration printed `seconds=0.3` and `0.5` and the small oracle `seconds=0.1`, with
the same counts as in release. Keep `--release` for this command: the full runs are sized for it.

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
- Seven `natural::tests` built from plays (nested Throne Rooms on Outposts and Caravans, and a
  Royal Carriage called after a Caravan, after a Throne Room, after the turn's first Outpost,
  and after a Throne Room whose Vassal's play may have ended unseen): what `Tracker` reads and
  `Spec::in_play_after` says stays against what the engine keeps. `Tracker` takes the card a
  call replays from `selfcheck::Resolving`, its own record of the plays not yet over, never
  from the engine's frames. When the record cannot tell which play a window ends, the call is
  unknown: the run counts it in `calls_unseen` and stops comparing that game. The record's own
  tests are in `selfcheck::tests`, with 20,000 random kit turns of Throne Room, Vassal, Band of
  Misfits, Caravan, Outpost and Carriages compared with the engine's play counts (under a
  second).
- Seventeen `natural::tests` that run the oracle's own loop (`Game::run`) over a game they build
  with `selfcheck::kit::Game` and scripted choices (`scripted`), one per way a hand at a turn's
  first decision can differ (the design document's table): short Clean-up hands, Outpost's three
  from a short deck, Caravan draws that shuffle or find nothing, cards set aside and returned,
  a Caravan played in a possessed turn, Militia, Bureaucrat, Harbinger and Artisan before a
  turn, a Ratcatcher called at a turn's start that trashes a card, one called from an empty
  hand before a Caravan draw, one called in a possessed turn while a Caravan draw comes up
  short, and the three skips. Plain `cargo test` runs them.

Each exploration prints `keys`, `witnesses`, `transitions`, `key_mismatches` and `seconds`, then
one line per property with `checked=` and `violations=`. Each oracle run prints its seed, then
per agent and for both three lines: `games`, `boundaries`, `jumps`, `outpost_turns`,
`possessed_turns`, `lapsed`, `ends`, `ends_with_turns_waiting`, `ties`, `wrong`; then `hands`,
`short_hands`, `start_hands`, `owed_draws`, `owed_after_another_turn`, `start_hands_unseen`,
`in_play`, `thrones_unseen`, `decisions`, `possessed_decisions`; then `max_turn`,
`max_discard`, `min_deck`; then how often each case of the design document's table occurred:
`short_outpost_hands`, `short_caravan_draws`, `short_several_draws`, `set_aside_returns`,
`short_with_set_aside`, `draws_from_returned`, `owed_from_possessed`, `changed_before_start`,
`set_aside_unseen`, `start_trashes` (cards Ratcatchers called at a compared turn's start
trashed), `carriages_staying` (turn ends after which the documents keep a called Royal
Carriage in play), `carriage_calls` and `calls_unseen` (calls whose replayed play the record
could not tell). It fails on any difference, and on a zero in a count that says the games
never reached a case. The small run requires a nonzero `games`, `boundaries`, `outpost_turns`,
`possessed_turns`, `possessed_decisions`, `owed_draws`, `owed_after_another_turn` and
`changed_before_start`, and `start_trashes` when the pool holds Ratcatcher: over sixteen seeds
(`NATURAL_SEED` unset and 1 to 15) at 40 games per agent over the 30 cards, their smallest
values were 80, 7440, 103, 12 (seed 11), 58, 102, 97, 251 and 168 (seed 3), so the smallest
margin above the guard's zero is `possessed_turns`' 12 (it was 9, seed 8, over the 29 cards
before Ratcatcher). `lapsed`, `ends_with_turns_waiting`, `ties`, `short_hands` and
`set_aside_returns` fell to 2, 0, 0, 0 and 2 there, so only the full run requires them. So does
`carriages_staying` when the pool holds Royal Carriage: over the same sixteen seeds and the 32
cards it ranged from 0 (seeds 6, 9 and 12) to 9, 7 at the default seed, with `wrong=0` at every
seed; the full run gave 1683. Since the small run may see no Carriage stay, the guard of the
stay in plain `cargo test` is the three Carriage tests built from plays
(`a_called_carriage_stays_exactly_while_the_card_it_replayed_stays`,
`a_carriage_called_after_the_first_outpost_stays_with_it`,
`a_throne_room_replayed_after_its_vassal_s_window_stays_for_its_caravan`), which cost the same
at every seed.
`NATURAL_BIAS=1` makes the full run's games hold Possession, Chapel, Caravan,
Outpost, Militia and Throne Room, with Chapel trashing whenever it may, to search the short-hand
cases (the design document gives three seeds of it). `NATURAL_POOL=29` draws every kingdom from
the 29 cards accepted before Ratcatcher, so that both runs play the games the units before it
played; a change that does not touch Ratcatcher must leave their count lines as they were.

The Kani proofs, run by hand (CI does not run them: the runner has no Kani):

```bash
cd engine && cargo kani
```

Kani 0.68.0 is installed on this machine (`.orchestrate/tools/README.md`); do not install it
anywhere else. Once, at 27be577 after `cargo clean`, at a load average of 9.6 to 7.3 (other
runs of this unit were going), it printed `Verification Time: 42.024147s` for `take` and
`9.014655s` for `end_turn`, and `real 60.75`. Each harness must print `VERIFICATION:- SUCCESSFUL`,
and the summary `Complete - 2 successfully verified harnesses, 0 failures, 2 total.` A run of one harness:
`cargo kani --harness take_hands_out_only_what_the_limits_allow`.

## Reading a failure

The exploration prints `counterexample (<readings>):`, a sequence of turns in the game's words, for example
`P0's normal turn plays Outpost, Possession; P0's Outpost turn plays nothing; then ...`. The oracle
prints one line per kind of difference (`the next turn`, `the turns left waiting`, `the hand`,
`the hand at a turn's start`, `what stays in play`, `the end`, `the tie rule`, `who answers`, `turns per step`) with its count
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
- Every failure names the open questions its property's statement rests on: the exploration's
  `counterexample (...)`, each oracle line's `(P<n>, ...)` (`READINGS` in `verify_turns.rs`, the
  oracle's `KINDS`), and the Kani messages `(reading of Q-0011)` and
  `(readings of Q-0017, Q-0018)`. A failure that names none is not about a reading.
- Five open questions are encoded as readings. Each reading was flipped in a copy of `engine/`
  (`scratch/tools/plants3.py` of the unit that wrote this, untracked), with what failed:

  | Question and the reading flipped | Places edited | What failed (reduced exploration; oracle at 40 / 20,000 games per agent) |
  |---|---|---|
  | Q-0011 (order of waiting turns), to the user's answer: the whole queue in the order reserved | 1: `first` in `Spec::next` is the head of `pool` alone | P1 576 and 576 violations (off, on), P3 576 (on); oracle passes at 40, `the turns left waiting` 1 at 20,000 |
  | Q-0016 (Outpost stays until its turn's Clean-up), to B: it leaves at its own Clean-up | 1: `outpost` in `Spec::in_play_after` | P5 864 and 864; `what stays in play` 141 / 66864 |
  | Q-0017 (a row counted in the order turns are taken), to B: in the player's own turns | 4, all in `Spec`: a field `last: [u8; 2]`, its value in `Spec::start`, its update in `Spec::then`, and `P => self.last[t.0 as usize] == N` in `Spec::allowed` | P2 216 and 864, P3 216 and 1080; `the next turn` 1 / 413 |
  | Q-0018 (a possessed turn is its player's turn), to B: no Outpost turn right after its player's possessed turn | 1: the `O` arm of `Spec::allowed` | P2 864 and 864, P3 864 and 1728; `the next turn` 1 / 449 |
  | Q-0026 (a Carriage that replayed a Throne Room which played a Duration card), to B: it stays while that Throne Room stays | 3: a `Carriage` variant naming the Throne Room, its arm in `Spec::in_play_after`, and `Tracker::replay` giving it (flipped by the Royal Carriage unit's part B, at 32 cards) | the exploration does not play the Carriage; `a_called_carriage_stays_exactly_while_the_card_it_replayed_stays` fails; oracle passes at 40, `what stays in play` 8 at 20,000 |

  Q-0017 cannot be one place: the record of each player's last turn is not part of the state
  under the current reading, and kept there it makes witnesses that the key rightly merges
  differ. With only the record added (the first three edits, reading A), the full exploration
  printed `key_mismatches=10695` and `9101`. Under B the engine would need such a record too
  (inferred, not built), and `Key` with it.

  The Kani proofs state Q-0011 in the "previous player first" assertion and Q-0017 and Q-0018 in
  `forbidden`; flipping a reading there is a change to the proofs too.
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

`49ccc14ab647a08b69e3a6592c544776a2d9ea19`, the merge of main into the record-capacity unit's branch (pull request 34): the last commit that changed a file of the diff command's list. It joins two lines, each with its own sync commit, recorded below: `2d37061` on main (Royal Carriage) and `7981446` on the branch (the record table). Of the listed files, the merge changed `setup.rs` (both sides' tests; the deepest chain allows the replay of a called Royal Carriage and no other), `zones.rs` (the comment of `Zones::keep`) and `turn.rs` (a comment of `Step::Replay`). Royal Carriage's code is main's, unchanged: `Step::Replay` calls `Zones::keep(target, carriage)`, which fills the target's `by` when it has no keeper, else the Carriage's `kept`. A call is a record of its own and keeps one card, so the assertion in `keep` is not reached. `Zones::staying` follows `by` and `kept` one step, as it followed `keeps`, so property 5 reads the same stays. `Spec`, the properties, `Key` and the proofs read none of the representation. At `49ccc14` the 31 tests of `verify_turns` passed with `wrong=0` (23.0 s in the test run, 30.4 s with the build), `cargo kani` printed `Complete - 2 successfully verified harnesses, 0 failures, 2 total.` (30.11 s for `take`, 5.37 s for `end_turn`), and the self-check at CI's size (`selfcheck 2000 200 20261216 1000`) printed the same lines as main's but `seconds`. The commits after it on the same branch change only this
skill, the design documents, and files outside the diff command's list; a commit cannot name its
own hash, so the sync commit is never the head that records it. Move it forward only after you have read every change to the covered code since this
commit, confirmed that `Spec`, the properties, `Key` and the proofs still describe the code at the
new commit, and seen the commands pass there. When covered code changed without these checks, use
the pstack skill `/maintain-formal-verification-skill`.

The two sync commits the merge joined:

`2d370614ca1446e398dc20fdfe5634a0827bbb76`, on the Royal Carriage unit's branch (pull request 32, part B): the last commit that changed a file of the diff command's list, which now names `royal_carriage.rs`. Since the previous sync commit (`56e3e28`): pull request 33 (on main, `070767c`) changed `zones.rs` and `setup.rs` so a played card settles once neither it nor its player is busy or a host; its reviewer ran these commands at `f845ac5` with 28 of 28 passing, `wrong=0`, and Kani 2 of 2. Royal Carriage (`18ad9e1`, `efd0dc6`) added `Step::Replay` to `turn.rs`: the called Carriage joins its target's `keeps`, then the target is played once more inside its `ActionResolved` window. The merge `468d639` set the Carriage's `RUNS` row in `setup.rs` to `pins(1)`. `2d37061` changed only a comment in `turn.rs` (Q-0026). The queue of extra turns and the Kani proofs read none of this; `Spec` gained the replay (a Caravan draws once more, an Outpost counts, a Throne Room asks once more) and the called Carriage's stay (`Carriage`, Q-0026), with `Tracker` taking the replayed card from `selfcheck::Resolving`, not from the engine's frames. Five plants in `Step::Replay` and `Zones::cleanup` (no replay, two replays, the Carriage replayed instead, no `keep` or `lasts=false`, the Carriage kept after its card left) each made the small oracle run fail. At `2d37061` the 29 tests of `verify_turns` passed with `wrong=0` in both runs and `cargo kani` printed `Complete - 2 successfully verified harnesses, 0 failures, 2 total.` The first fix round of pull request 32 changed `selfcheck::Resolving` (the oracles' own record of the plays not yet over), `verify_natural.rs` and this skill, none of them in the diff command's list, so the sync commit stays; the 31 tests passed there with `wrong=0`, and Kani 2 of 2. A seventh plant, a replay of the card the resolving Throne Room played instead of the Throne Room, fails the self-check at CI's size and four constant-cost tests, not the small oracle run. The commits after it on that branch changed only this skill, the design documents, and files outside the diff command's list.

`79814462c39ad1d26ee81c362753297ebd03f4c3`, on the record-capacity unit's branch (pull request 34, its first fix round): the last commit that changed a file of the diff command's list. Since the previous sync commit (`56e3e28`), the listed files changed in `zones.rs`, `state.rs` and `setup.rs` (the record table: each record's `keeps` bit set became two indices, `by` and `kept`; live and busy records moved to bit sets; the capacities became 256), in `turn.rs` (comments and the tests that fill the table) and in `caravan.rs` (a comment), and, from main, in `zones.rs` (a played card and its player settle once neither is busy or a host). `Zones::staying` and `Zones::cleanup` read `by` and `kept` where they read `keeps`: a host's keeper stays with it (`by`), and a record that replays a host stays (`kept`, which no card of the tree fills). The queue of extra turns (`ExtraTurns`, `Step::ExtraTurn`), `start_turn`, `end_turn`, `cleanup_discard`, `score`, Outpost, Possession and Throne Room's code are unchanged, so property 5 is the only one the diff can move; the exploration's and the oracle's checks of it read `staying` through real plays. At `7981446` the 28 tests of `verify_turns` passed with `wrong=0` (`cargo test --release --locked --lib verify_turns -- --include-ignored`, 23.58 s in the test run, 30.8 s with the build, at a load average of 12 to 16) and `cargo kani` printed `Complete - 2 successfully verified harnesses, 0 failures, 2 total.` (30.98 s for `take`, 5.58 s for `end_turn`). The commits after it on that branch changed only this skill, the design documents, and files outside the diff command's list.
