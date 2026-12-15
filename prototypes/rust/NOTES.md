# Notes on the Rust prototype

## Design

The whole game is one plain value, `Game` in `engine/src/game.rs`. It derives `Clone`, `PartialEq`, `Eq` and `Debug`. `clone` is the derived deep copy. `selfcheck` compares whole states with `==`.

- A card is `Card(u16)`: the card kind in the high byte and a serial number in the low byte. Every physical card has an identity, which the "stays in play" rule needs and the lose-track rules of later sets will need. The kind needs no lookup table.
- A zone (deck, hand, discard, play area, trash) is a `Vec<Card>`. The supply is a count per kind, because the cards of one pile are interchangeable. A card gets its identity when it leaves the supply.
- The paused position is `stack: Vec<Frame>` plus `decision: Option<Decision>` and `legal: Vec<Action>`. `Frame` is a `Copy` enum of small integers: turn phases (`ActionPhase`, `BuyPhase`, `Cleanup`), effects (`Play(kind)`, `Duration(kind)`), and card continuations with their locals (`Cellar { discarded }`, `Attack { kind, next, immune, asking }`, `MilitiaDiscard { victim }`, `ThroneRoom`, `BandOfMisfits`).
- `advance` pops and runs frames until a frame asks a decision. A frame that asks pushes itself back and sets `decision`. `step(action)` pops that frame and hands it the action. Every decision goes through one function (`ask`), and every gain through one function (`gain`).
- `Host(card)` frames mark which physical card hosts the effects above it on the stack. When Caravan sets up its next-turn effect, every `Host` on the stack goes to the player's `staying` list: the Caravan itself, a Throne Room that played it, or a Band of Misfits that played it from the supply. Clean-up keeps the cards in `staying` and discards the rest of the play area.
- Possession pushes `(next player, possessor)` onto `extra_turns`. `Turn` carries `controller` and `possessed`. `ask` reports the controller as the deciding player for the possessed player's decisions, and `gain` sends the possessed player's gains to the controller.
- Randomness is a wyrand generator stored in `Game`. The agents use a separate generator.

## No execution state holds a paused position

```
$ rg -n 'async|await|yield|Coroutine|Generator|thread|spawn|Box<dyn|dyn Fn|impl Fn|FnMut|FnOnce|Rc<|RefCell|Arc<|Mutex' engine/src py/src
$ echo $?
1
```

`rg` finds no match. The only closures in the engine are iterator adapters and a `retain` predicate that run to completion inside one call. Nothing stores them. `Frame` is `Copy`, so it cannot own a closure or a heap value. `Game` derives `PartialEq`, which a stored `dyn Fn` would not allow. Selfcheck replays each game from seed and actions, and resumes a mid-game clone with the recorded remaining actions. Both reach states equal to the original with `==`.

## Rule assumptions and doubts

I worked from my own knowledge of the current rules. I did not read the dominiontabs `extra` field or any other source.

1. Moat's reveal happens when the Attack is played, before any of its effects (Witch's +2 Cards, Militia's +2 coins). A Throne-Roomed Attack offers the reveal on each play.
2. Band of Misfits has no decline action, because its play is not optional. When no Supply pile has an eligible card, it does nothing and no decision is created.
3. "Costs less than Band of Misfits" means fewer than 5 coins and no Potion in the cost, so Possession is never eligible.
4. Throne Room with no Action card in hand still asks, with Decline as the only legal action.
5. Each Possession play gives one extra turn. Extra turns run first in, first out, after the current turn and before the next normal turn. A Possession played during a Possession turn gives the player to the left of the possessed player an extra turn controlled by the possessed player.
6. A Possession turn is a turn of the possessed player: that player's Caravan effects resolve at its start, and it draws a new hand at its Clean-up.
7. During a Possession turn, only the possessed player's gains go to the possessor. Curses that the possessed player's Witch gives to the other player are gained normally.
8. No card in this subset trashes, so the rule that sets aside the possessed player's trashed cards has no code path. It is not implemented.
9. Start-of-turn effects resolve automatically. All of them are Caravan's +1 Card here, so their order does not matter. The full engine needs a decision for their order.
10. A Throne Room or Band of Misfits stays in play when any card it played, directly or through another Throne Room or Band of Misfits, sets up a next-turn effect. The prototype keeps every hosting card on the stack. The full engine needs a per-card flag, because cards such as Golem do not stay.
11. The game-end check runs after every turn, Possession turns included. The 500-turn cap counts normal turns only. A capped game counts as neither a win nor a tie in `bench-games`.
12. Militia's victim with 3 or fewer cards in hand gets no decision.

## What Rust made hard or easy

- Paused position as data. An explicit frame stack with a `match` on `(frame, action)` was natural to write. The compiler checks that `run` covers every frame. It does not check that each frame's `answer` arm covers every action its decision can offer. A missed pair becomes an `unreachable!` panic, which selfcheck counts as a failure.
- Throne Room with Caravan was the hardest rule. It needed card identity and the `Host` marker. Once those existed, the Caravan row was 44 engine lines, including the clean-up and invariant changes.
- Possession was smaller than expected (27 engine lines). Every decision already passed through `ask` and every gain through `gain`, so control and gain redirection were one branch each.
- Band of Misfits fell out of an earlier split: the caller moves a card, and `Play(kind)` only resolves its effect. Playing a Supply card without moving it is one `Play` frame.
- Decisions outside the player's turn (Moat, Militia) needed a deciding player separate from the subject player, and one `Attack` frame with a stage counter for the reaction windows.
- The borrow checker cost little. Disjoint field borrows (`self.rng.shuffle(&mut self.players[p].deck)`) and destructuring `Player` in Clean-up were enough. The code has no `unsafe`, `Rc` or `RefCell`.
- `derive(Clone, PartialEq)` gave the clone and the equality check selfcheck needs for free.

## Python binding

Boundary chosen for a training loop: one crossing per decision. `Game.step(action)` validates the action and returns the next decision's legal actions as a `list[int]`, so the loop needs no second call to read them. Actions are `int` codes (`tag << 8 | card`). `player` and `kind` are getters. `clone`, `is_over` and `result` complete the API. The binding holds the GIL during each call and keeps no Python objects inside the game.

Per-call costs, from `.venv/bin/python python/call_costs.py`, 3 runs of 1,000,000 calls each, on a state with 7 legal actions:

| call | ns per call (range of 3 runs) |
|---|---|
| empty `timeit` loop | 4.1 to 4.3 |
| getter `g.player` | 17.2 to 18.0 |
| `g.legal_actions()`, 7 ints | 109.5 to 111.6 |
| `g.clone()` | 319.0 to 331.5 |
| `g.clone().step(a)` | 531.5 to 554.7 |
| `random.Random.randrange(7)` | 133.1 to 136.5 |

One `step` costs about 210 to 235 ns. That is inferred by subtracting the clone line from the clone-and-step line, not measured alone. Building the returned list is most of it.

`bench_pystep.py --games 2000 --seed 1 --native-baseline`, 5 runs: 362.4 to 365.0 ns per step through Python, against 38.4 to 38.8 ns per step when Rust replays the same games and actions natively. The overhead is 323.6 to 326.6 ns per step. About 135 to 170 ns of it is the Python agent's own `randrange` call, which a real agent replaces with its own cost. The rest is the crossing, argument conversion, the legality check, and building the returned list (inferred from the table above).

A training loop that needs less overhead should step many games per call and exchange NumPy buffers (a legal-action mask over a fixed action space). That was not built.

## Performance (preliminary)

The machine is shared with other agents (load average 2.6 to 5.3 on 16 cores during the runs). Treat every number here as preliminary.

| program | command | 5 runs | median |
|---|---|---|---|
| bench-games | `--games 20000 --seed 1` | 39080 to 39683 games/s | 39572 games/s |
| bench-clone | `--games 200 --seed 1 --every 50 --reps 1000` | median 283.1 to 287.7 ns | 286.9 ns |
| bench-pystep | `--games 2000 --seed 1 --native-baseline` | 362.4 to 365.0 ns per step | 363.1 ns |

The game checksum was the same in all 5 bench-games runs. The spread inside one series is small, but the spread between series is not. Four bench-pystep runs taken 8 minutes later, at load average 5.3 to 5.7, gave 380.3 to 409.0 ns per step through Python and 38.9 to 41.4 ns natively. Compare the two prototypes only from interleaved runs.

What bounds the numbers, from one run of macOS `sample` on each program (profiled runs not used for the numbers above):

- bench-games is CPU-bound on one core inside the engine. Of about 3800 samples, legal-action generation (`ask`) had about 35%, the inlined step, answer and agent in `main` 26%, `draw` (with shuffle) 14%, and `advance` 13%. The allocator had under 4%. Random games are long (618 decisions and 189 normal turns per game, mean of 20000 games), so a game costs about 25 microseconds.
- bench-clone is bound by the allocator. One clone makes one `malloc` and one `free` per non-empty `Vec` (about 10). Of about 3000 samples, malloc and free had about 68%. That includes `mach_absolute_time`, which the call tree shows is called from macOS's `_xzm_free`. Copying had about 17%.

Allocator option, measured: with `cargo build --release --features mimalloc`, 5 runs interleaved with the default build, the clone median was 121.1 to 123.4 ns against 283.9 to 294.2 ns, and bench-games was 40224 to 41070 games/s against 38606 to 39579 games/s. The checksums were identical, so both builds did the same work. The default build keeps the system allocator. The full engine should remove the per-zone allocations (one arena, or zones with inline capacity), which no allocator choice does. That layout was not tried.

## Capped games and coverage

`bench-games --games 20000 --seed 1` reported `capped_games: 0`.

Uniform random play rarely buys expensive cards. In `selfcheck --games 20000 --seed 1` (counts printed to stderr), the agent played Witch 52 times and Band of Misfits 43 times. It never bought Possession, and revealed Moat 103 times. `selfcheck --games 20000 --seed 1 --agent greedy` passes the same checks and played Possession 17727 times, Band of Misfits 133878 times, Caravan 172540 times and Throne Room 193674 times, with 95113 Moat reveals. Three unit tests (`cargo test --release -p engine`) pin the observable rules for Throne Room with Caravan, Band of Misfits with a Supply Caravan, and Possession's control and gains. Each test was run once against a mutant that breaks its rule, and failed: Throne Room not kept in play, Band of Misfits not kept in play, the possessed player's gains not redirected, and the possessed player deciding for itself.

## What the design must change to cover every expansion

- Card identity: kind and serial need more than 8 bits each (about 600 kinds, and serials that keep growing when cards return to the supply). Use `u32`. The action code needs more than 8 bits for the card too.
- Per-card code: the `Frame` enum and the `match` arms grow with every card. Split them into per-card modules with a static dispatch table indexed by kind. A function pointer in static code is fine. One stored in the state is not.
- Durations need data (the card Haven set aside, how many times an effect repeats) and a player-ordered start-of-turn decision. Whether a card stays in play with the Duration it played needs a per-card flag.
- Reactions beyond Moat (on gain, on trash, on discard) need general trigger windows as frames. The `Attack` frame is the first instance of that shape.
- Supply piles with different cards (split piles, Knights, Ruins) need ordered piles, not counts.
- Possession needs the trash set-aside, and every gain source must pass through `gain`. Extra-turn rules (Outpost, Mission, Voyage) need their own ordering in the extra-turn queue.
- Observation and hidden-information sampling are not in the prototype.
- Clone cost: replace per-zone `Vec`s with one arena or inline storage, since allocation is the measured limiter.
