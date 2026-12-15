# Notes

This prototype is throwaway. It exists to measure Python against Rust for the engine (`docs/brief.md`, 言語の決め方). Every number below is preliminary. The runs used one Apple M4 Max with 16 cores that other agents share, at a load average of about 4.5 to 5, on CPython 3.12.10.

## Design

The state is one `Game` object with `__slots__`. Every field holds an `int`, a `bool`, a list of ints, or tuples of ints.

- Cards are small integer ids. Static card data lives in parallel module-level lists (`COST`, `TYPES`, `ON_PLAY`, and so on).
- Each player has five card lists: `deck` (top is the end), `hand`, `discard`, `play`, and `dur` (cards that stay in play from an earlier turn). `at_start` holds frames that run at the start of that player's next turn.
- The paused position is `stack`, a list of frames. A frame is a tuple of ints whose first element is an opcode. `RUN[op]` runs a frame. A frame that needs a choice pushes itself back, sets `decider`, `kind`, and `legal`, and returns. `step(action)` pops that frame and calls `ANS[op]` with the action, then runs frames until the next decision.
- A multi-step effect is a frame that pushes its own successor. Cellar pushes `(OP_CELLAR, player, discarded_so_far)`. Militia pushes `(OP_MILITIA, target)` until the hand has 3 cards. Throne Room pushes an `(OP_PLAY, ...)` frame for the second play before it runs the first play, so the first play's decisions resolve on top of it.
- Attacks share one reaction frame, `(OP_REACT, attacker, card, next_offset, immune_mask)`. It walks the other players in turn order, asks each Moat holder, and then runs the card's attack body with the bitmask of players who revealed.
- For durations, a play frame carries the index of the physical card in `play` and a tuple of the indices of the cards that played it (`chain`). Caravan marks its physical card and its whole chain in `keep`. Clean-up moves kept cards to `dur`. Throne Room on Caravan and Band of Misfits as Caravan or as Throne Room therefore need no special code.
- Band of Misfits calls the chosen Supply card's play function with its own physical index. The Supply is untouched.
- For Possession, `pending_extra` holds the Possession player. The next turn starts for the player to their left with `possessor` set. `ask` maps a decision for the current player to the possessor, and `gain` redirects the current player's gains to the possessor.
- The random generator is SplitMix64 in pure Python, and its whole state is the int `rng`. Shuffle is Fisher-Yates with a multiply-shift bounded index.

## No paused execution state

No generator, coroutine, async function, thread, or stored closure holds a paused position. The evidence follows.

- `grep -nE '\byield\b|\basync\b|\bawait\b|thread|asyncio|lambda|partial' src/dominion_proto/*.py` finds two `lambda`s and nothing else. One is the sort key for `BUY_ORDER`, evaluated once at import. The other is the `pickle` option of `bench-clone`. Neither is stored in a `Game`.
- Every function in `engine.py` is module-level or a method of `Game`. Frames hold opcodes, not function references.
- `selfcheck` serializes the paused state with `json.dumps` at one random decision point per game and counts a failure as an invariant failure. A function, closure, or generator anywhere in the state raises `TypeError` there. Called directly on a state with a `lambda` pushed onto its stack, the check returned false. The 20000-game run passed it.
- A walk over a mid-game state (seed 3, 400 steps) found only `int`, `bool`, `list`, and `tuple` in every slot.

## Rule assumptions

The rulings notes in `sumpfork/dominiontabs` (`card_db_src/en_us/cards_en_us.json`, field `extra`) settled Militia, Witch order, Moat timing, Cellar, and Caravan. I read them through `gh api` and printed them only. Nothing from them is saved. The rest are my readings:

1. I read Possession's current wording as "an extra turn, but not a second extra turn in a row", and read "in a row" game-wide. A Possession played during any extra turn does nothing. Several Possessions in one turn (Throne Room) give one extra turn. The contract says only "the next player takes an extra turn after this one".
2. No card in the subset trashes, so Possession's clause about trashed cards has no reachable path. The engine has no trash zone and no trash function.
3. The possessed turn is the possessed player's turn. Their Caravan from an earlier turn draws at its start. A Caravan they play during it draws at the start of their following turn.
4. During a possessed turn, the possessor decides for the possessed player. Each other player decides for themselves, so the possessor decides its own Militia discards and Moat reveals during the possessed turn.
5. Band of Misfits under Throne Room chooses again on each play. The contract's Command wording plays a Supply card each time. The dominiontabs note describes the older Band of Misfits, which chose once.
6. Band of Misfits must choose when any eligible pile is not empty. There is no decline. With no eligible pile it does nothing and poses no decision. Empty piles are not eligible.
7. A card costs less than Band of Misfits when it costs fewer than 5 coins and no Potion.
8. Moat gets one reveal decision per Attack play for each other player with at least one Moat in hand, even when the Attack would not affect them. A player is never offered a second reveal for the same play.
9. A Militia target with 3 or fewer cards in hand gets no decision.
10. Throne Room's target is optional. With no Action card in hand it still poses a decision whose only action is decline.
11. Cellar discards one card per decision straight to the discard pile, then draws after the stop action. The discard pile's order is not observable in this subset, so this matches discarding all at once.
12. Several Caravan draws at the start of a turn resolve without a decision, because they are identical.
13. Capped games are scored like other games for `wins_p0`, `wins_p1`, and `ties`, and are also counted in `capped_games`.
14. The shuffle's bounded index has a bias of at most n / 2^64 per draw. It is not exactly uniform.

## What Python made hard or easy

Python made these parts easy:

- Frames as int tuples. A tuple is immutable, so `stack[:]` is a complete copy of the paused position, and clones can share `legal`. A new frame type is one `op(run, ans)` line and two short functions.
- Possession. Decision ownership is one expression in `ask`, and the gain redirect is two lines in `gain`. Decisions outside the current player's turn (Moat, Militia) use the same `ask` with a different player.
- Throne Room with Caravan, and Band of Misfits as Caravan or Throne Room. The `phys` and `chain` arguments carry the play relationship as data, and tuple concatenation builds the chain.

Python made these parts hard:

- Each multi-step effect is a hand-written resumable frame with a pose half and an answer half. A generator would be shorter, but it cannot be cloned (ADR 0004). Cellar is 16 lines and Militia 22, against 3 lines for Smithy.
- Frame layouts are positional tuples that nothing checks. A wrong index or a frame with the wrong arity fails only at runtime, or silently. I caught one such bug only by reading the code. An attack frame read the card id from the play area, which is wrong for Band of Misfits. A type checker over tuples would not have caught it.
- Speed. One step costs about 1.8 µs and one clone 1.5 to 2.3 µs. The interpreter bounds both, not any one function (see Measurements). Each new card adds Python-level work per step. CPython's cyclic GC adds about 50% to clone cost when clones stay alive, as they do in a search tree.

## What the design would need for every expansion

- Card instances with stable ids. The index into `play` works here because nothing leaves play mid-turn. In the full game, cards leave play (trashing themselves, returning to a pile), and "this card" must follow the card.
- A per-game card table that maps the kingdom and its extras to local ids, so static tables and dispatch stay small.
- Triggers that run as frames, such as when-gain, when-trash, when-discard, reactions other than Moat, and start-of-turn and clean-up effects. Simultaneous triggers need a decision for their order. Here the only simultaneous triggers are identical Caravan draws, which need no order.
- A trash zone and Possession's set-aside zone, cost modifiers, Debt, Coffers, Villagers, tokens, and the other shared states (Projects, Ways, Allies) as plain fields.
- General extra-turn rules (Outpost, Mission, Possession together) instead of one `pending_extra` slot.
- Per-player observations and hidden-information sampling. This prototype has neither.
- The multi-card decision granularity decided by the architect step. Here every multi-card choice is a sequence of single-card decisions.

## Measurements

Commands as in `README.md`. One run each unless stated.

| Program | Result |
| --- | --- |
| `selfcheck --games 20000 --seed 1` | 0 / 0 / 0 failures, 96 s wall (`time`) |
| `bench-games --games 5000 --seed 1` | 917 games/s, 568,026 decisions/s, 619.5 decisions and 189.8 normal turns per game, 0 capped |
| `bench-clone --games 200 --seed 1 --every 10 --reps 100` | median 2,293 ns, mean 2,768 ns, p95 4,242 ns, 12,557 samples |
| `bench-pystep --games 5000 --seed 1` | 864 games/s, 1,871 ns per step |

### Clone options

| Method | Median ns per clone | How measured |
| --- | ---: | --- |
| Hand-written `Game.clone` (adopted) | 2,293 | `bench-clone`, GC on, one run |
| Hand-written `Game.clone`, GC off | 1,484 | `bench-clone` with `gc.disable()`, one run |
| `pickle` round trip | 10,145 | `bench-clone --method pickle`, one run |
| `copy.deepcopy` | 36,572 | `bench-clone --games 50 --reps 20 --method deepcopy`, one run |
| Hand-written, one state, created and freed in a loop | 1,117 | `timeit`, median of 5 repeats of 20,000, seed 5 after 300 steps |
| Lists only, one flat list of all zones | 775 | same `timeit` setup; a layout sketch, not a full clone |
| Hand-written with the two players unrolled | 936 | same `timeit` setup |

All three `bench-clone` methods printed the same checksum on the same seeds, so the clones read the same values.

`bench-clone` reads 2.3 µs where `timeit` reads 1.1 µs because `bench-clone` keeps 100 clones alive per sample, and the new containers trigger CPython's cyclic GC. With GC off the median is 1,484 ns and p95 1,540 ns, against 2,293 ns and 4,242 ns with GC on. State size adds about 10% (median 2,075 ns for states with fewer than 50 player cards, 2,283 ns for the rest, 50 games). The remaining cost is allocating one `Game` and 22 lists.

A flat layout would save about 30% of clone time, and unrolling the two players about 16%. I kept the readable per-player lists because the decision between languages does not turn on either margin.

### What limits bench-games

`cProfile` over 300 games, taken before the buy-scan change below, shows no single hot spot. `shuffle` (the pure-Python PRNG) takes 12% of the time spent inside functions and `run_buy` 12%. The rest spreads over `step`, `_run`, the phase frames, and list methods. The limiter is CPython bytecode dispatch on one core. One fix was worth taking. Scanning Supply piles in cost order and stopping at the first unaffordable one raised the rate from a median of 529,124 to 572,288 decisions/s (5 alternating runs each, 400 games, seed 3, ranges 522,248 to 530,060 and 570,153 to 586,541).

### bench-games and bench-pystep

Both call the same public API (`legal`, `step`, `done`). In Python the "native loop" and the "Python-facing API" are the same code. They differ only in the agent. `bench-games` creates one `random.Random` per game and picks with `int(random() * n)`. `bench-pystep` imports only the public API, uses one `random.Random(seed)` for the run, and picks with `randrange(n)`, as a training script would. The gap is 111 ns per step (1,760 against 1,871 ns, one run each). `randrange(7)` costs 137 ns and `int(random() * 7)` 50 ns (`timeit`, median of 5 repeats of 1,000,000), so the chooser explains 87 ns of it. The rest is within run-to-run noise, which I did not measure for these two programs.

### Capped games and game length

0 of 5,000 games in `bench-games` were capped. In 2,000 uniform random games (seed 1), no game ended on Provinces. 1,077 ended on Copper, Estate, and Curse, 470 on Copper, Curse, and Moat, and 453 on Copper, Curse, and Cellar. The longest game had 305 normal turns, under the cap of 500. The median was 189.

`wins_p1` exceeds `wins_p0` (2,645 against 1,996). On the same 5,000 seeds, 395 of player 1's wins came from the fewer-turns tie-break, and player 0 won none that way. That leaves 2,250 against 1,996 on score, which I did not explain. My guess, which I did not measure, is that the extra turn player 0 often takes buys a Curse more often than a Victory card.

## Selfcheck agent

Uniform random play almost never reaches the expensive cards. In 1,000 uniform games, Possession was played 0 times, Witch 3 times, and Band of Misfits 5 times. `selfcheck` therefore alternates two random agents by game index. Even games choose uniformly. Odd games choose uniformly too, except that in the Buy phase they choose among Treasure plays while any is legal. Over the 20,000 selfcheck games (first pass only), cards were played this many times: Moat 239,336, Cellar 235,961, Village 95,782, Militia 34,639, Smithy 34,463, Throne Room 34,045, Caravan 32,199, Witch 9,161, Band of Misfits 8,522, Possession 73. The engine posed 13,645 Moat reveal decisions and 410 decisions inside possessed turns.

For each game, `selfcheck`:

1. plays the game with the invariant check after every step (per-card totals across all zones equal the starting totals, no negative Supply count, a decision always has a decider and at least one action);
2. replays it from the seed and the recorded actions and compares the final state;
3. at one random decision point of the replay, serializes the state to JSON, clones it, plays clone 1 with the recorded actions and requires the original's final state, checks the original is unchanged, plays clone 2 with new random actions under the invariant check, checks the original is still unchanged, then finishes the original and checks neither clone changed.

Three planted bugs each failed it: a clone that shares the hand lists, a shuffle that is not deterministic, and a clean-up that drops one card.
