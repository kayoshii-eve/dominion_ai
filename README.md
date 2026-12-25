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

### Build and test

You need a Rust toolchain, version 1.85 or later (`cargo`), and [uv](https://docs.astral.sh/uv/); uv installs Python 3.12, NumPy, pytest and maturin itself. `python/Cargo.toml` states `rust-version = "1.85"`. `engine/Cargo.toml` states none, but the engine needs the same compiler: its build dependency `toml` declares 1.85. Measured: `cargo +1.85 check --locked --all-targets` passes in both `engine/` and `python/` (`rustc 1.85.1`); a compiler older than 1.85 was not tried. From a fresh clone:

```
git clone https://github.com/kayoshii-eve/dominion_ai.git
cd dominion_ai/python
uv sync --locked
uv run --locked pytest -q -rs
uv run --locked python examples/match.py --games 10000 --rows 512 --seed 1
```

`uv sync` builds the engine and the binding in release mode with maturin and installs the package into `python/.venv`. The last line plays a uniform random agent against a money-buying agent over 10,000 complete games with seats alternating, and prints the result table.

The planned learner (`docs/design/stage1-learner.md`) needs PyTorch, which `uv sync --locked` does not install: `uv sync --locked --group learn` does.

To use the package from another project, install it into that project's environment: `uv pip install --python <project>/.venv/bin/python -e <clone>/python` (the build needs the same Rust toolchain). Then `import dominion as dm` gives `dm.VecEnv`, `dm.Game`, `dm.act`, `dm.play`, `dm.layout` and `dm.policies`.

### Two agents in one batch

```python
import dominion as dm

env = dm.VecEnv(n=64, seed=1)  # ten random kingdom cards per game; kingdom=[...] fixes them
a, b = dm.policies.BigMoney(seed=2), dm.policies.Uniform(seed=3)
batch = env.reset()
for _ in range(200):
    # each agent receives only the obs and mask rows of the games where it decides
    batch = env.step(dm.act(batch, a, b), out=batch)
    wins_a = (batch.agent_outcome[batch.done & ~batch.ended_limit, 0] == 1).sum()
```

A policy is `policy(obs, mask) -> actions`. `obs` is the deciding player's encoded observation (`int16`, one row per game), `mask` its legal entries of the 792-entry action space; the answer is one action index per row. Read fields of `obs` by name with `dm.layout.get(obs, "known")`, never by a fixed position: the layout belongs to `dm.ENCODING_VERSION` (7 today), and a later version moves fields.

What these arrays mean, and how not to corrupt a training signal with them:

- `out=batch` reuses and overwrites the arrays of the previous call. Copy what you keep (`batch.obs.copy()`) before the next call; without `out=`, every call returns new arrays.
- A row with `done` already holds the next game's first decision: the finished game's last observation is never returned. Its result is in `score` and `outcome` (by seat: seat 0 took the first turn) and in `agent_score` and `agent_outcome` (column 0 is agent A); use the per-agent arrays rather than indexing by seat. Its final Supply and trash, which both players see, are in `ended_card`, `ended_supply` and `ended_trash`, by the card slots of the game that ended.
- Every game ends. A game whose turn number passes `turn_limit` (default 1000) ends there with `ended_limit` set. The rules did not end that game: its `score` is the points as they stood at the cut and its `outcome` who led on them (level points are a tie: the number of turns breaks a tie only in a game the rules ended). Whether that is a result is yours to decide. To count only games the rules ended, as a reward or as a statistic, select `done & ~ended_limit` first; `dm.Tally` counts the cut games in their own row and in no win, tie or points.
- `dm.VecEnv(n, seed, kingdoms=[[...], ...])` draws every game's kingdom from that list of ten-card kingdoms and no other, so kingdoms kept for evaluation stay out of training.
- `env.place(rows, games, seeds, out=batch)` puts the positions of `dm.Game` handles into rows, in place of the games there. The cards the deciding player cannot place are dealt again from each seed, so the row equals the handle's own `observe` for that player and holds nothing hidden. Other rows do not change. Placed games are numbered from `dm.FIRST_PLACED_GAME`, outside the seed stream.
- `env.reset()` and `dm.play()` start games 0 to n-1 of the seed stream again; a second run replays the same games.
- `dm.act` hands each policy a different subset of rows on every call: position `j` of its arguments is not the same game from one call to the next. A policy with memory keys it by game number. That number (`batch.game`, `with_ids=True`) is a key for memory and never a model input: with the run's seed, `dm.game_seeds` and a second `reset` replay the same games, so a model that sees the number can memorize those deals instead of learning to play.
- Never give a policy another player's observation, a true-state handle (below), or the number of calls between its rows: that count tells how many decisions the other player made, which the player may not know.
- In a turn possessed by the other player (Possession), the possessor makes every decision: the row is the possessor's observation, `seat` is the possessor, `dm.act` asks the possessor's agent, and `subject` and `turn_player` name the possessed player. Results stay by seat: what the possessor gains in that turn counts for the possessor.

Transitions (observation, action, reward, next observation) for each player, across `done` rows. A player's next observation is its own next row in the same game, which may come several calls later; the rows in between belong to the other player. The rules did not end a game cut off by the turn limit, and its last observation is not returned, so this example drops the last transition of each player in such a game; a learner that takes the points at the cut for the result keeps it, with `outcome` as the reward. Its earlier transitions stay. The example keys a row by `seat`, the deciding player, so turns of other kinds need nothing more: after an Outpost turn the same player's rows simply continue; a player who possesses the other has transitions from its own turn into the possessed turn and back out, with reward 0, and the possessed player, who decides nothing in that turn, has one transition that spans it:

```python
import dominion as dm

env = dm.VecEnv(n=8, seed=4)
policy = dm.policies.Uniform(seed=5)
batch = env.reset()
pending = {}  # (game, seat) -> (obs, action) waiting for that player's next row
transitions = []
for _ in range(1500):
    actions = policy(batch.obs, batch.mask)
    for i in range(env.n):
        pending[(int(batch.game[i]), int(batch.seat[i]))] = (batch.obs[i].copy(), int(actions[i]))
    batch = env.step(actions, out=batch)
    for i in range(env.n):
        if batch.done[i]:  # neither player has a next observation of the game that ended
            for seat in (0, 1):
                if (key := (int(batch.ended_game[i]), seat)) in pending:
                    obs, action = pending.pop(key)
                    if not batch.ended_limit[i]:  # cut off by the turn limit, not ended by the rules
                        transitions.append((obs, action, int(batch.outcome[i, seat]), None))
        if (key := (int(batch.game[i]), int(batch.seat[i]))) in pending:
            obs, action = pending.pop(key)
            transitions.append((obs, action, 0, batch.obs[i].copy()))
```

A policy that remembers each game, with row and game numbers passed by `act`:

```python
import numpy as np
import dominion as dm


class Remembers:
    def __init__(self):
        self.seen = {}  # game number -> decisions this agent made in that game

    def __call__(self, obs, mask, rows, games):
        for g in games.tolist():
            self.seen[g] = self.seen.get(g, 0) + 1
        return mask.argmax(axis=1)


env = dm.VecEnv(n=16, seed=6)
a, b = Remembers(), Remembers()
batch = env.reset()
for _ in range(100):
    batch = env.step(dm.act(batch, a, b, with_ids=True), out=batch)
```

`dm.split(batch)` and `dm.join(...)` do the same routing by hand: `split` returns the row indices of agent A and agent B, `join` refuses a missing, doubled or non-integer answer.

### A named kingdom with landscapes

`kingdom` names ten kingdom piles. A pile of several kinds goes by its first card alone: `Settlers` (with Bustling Village), `Patrician` (with Emporium), `Humble Castle` (the eight Castles), `Dame Anna` (the ten Knights). The Ruins pile comes with `Cultist` and is not named. `landscapes` names its Events, Ways, Landmarks and the Ally a Liaison needs, `mouse` the card Way of the Mouse sets aside, and `traits` maps each Trait to the pile it is on (an Action or Treasure pile, one Trait a pile). `dm.Game` and `dm.VecEnv` take the same arguments; `dominion.solitaire` takes only the ten piles. A game with Druid, Werewolf, Skulk, Cursed Village, Fool, Island, Haven, Archive, Gear, Crypt, Native Village, Highway, Bridge, Inventor, Watchtower, Tunnel or Den of Sin, or with a card that gives victory tokens (Tomb, Chariot Race, Sacrifice, Dominate, Ritual, Wedding, Salt the Earth, Monument, Bishop, Collection, Groundskeeper), with Haggler, Hoard, Galleria, Tracker, Tiara, Way of the Seal or Travelling Fair (no field holds what they do on a gain), with the Ally Trappers' Lodge (no field names the card its window asks about), with a pile of several kinds (`Cultist` brings the Ruins), with Priest (no field holds how often it acts on a trash), with Swamp Hag, Lighthouse, Enchantress, Monkey, Guardian, Haunted Woods, Corsair or Frigate (no field holds an effect that lasts until a player's next turn), with Hireling, Samurai, Abundance, Secluded Shrine or Road Network (no field holds an effect that lasts for the rest of the game or until an event), with Procession (no field holds the trash and the gain that wait for a play to end), Specialist (no field names the card a question is about), Crown or Crystal Ball (a row is not checked with an Action played in the Buy phase), or with Obelisk, the Event Desperation (no field says it was bought this turn) or the Event Asceticism (no field holds the number of coins agreed to so far), is refused: the engine runs them, but a row has no field for victory tokens, for Druid's three Boons, for Obelisk's pile, for what is known of a pile of several kinds, for the States a player holds, for the mats for cards that wait set aside or for the cost reduction of Highway, Bridge and Inventor. In a row, `pile_trait` gives the Trait of each kind slot, in the order of the `card` field:

```python
import dominion as dm

piles = ["Village", "Smithy", "Militia", "Moat", "Market", "Cellar", "Chapel", "Library", "Witch", "Gardens"]
game = dm.Game(piles, seed=7, traits={"Cheap": "Village", "Reckless": "Smithy"})
row, _ = game.observe(0)
slot = list(dm.layout.get(row, "card")).index(dm.card_number("Village"))
assert dm.card_name(int(dm.layout.get(row, "pile_trait")[slot])) == "Cheap"
```

### One learner alone

`dominion.solitaire` is the one-player form the first learner trains on. It is a two-seat game in which the other seat never plays a card: it answers Stop, else its lowest legal entry. `dm.solitaire.SETS` names six recommended kingdoms of the base-set rulebook. The goals, in the table `dm.solitaire.GOALS`, are the learner's own turn on which it takes its 4th and 8th Province from the Supply (1 and 2), of the end of a game on three or more empty Supply piles (3), and on which it first holds 4 and 8 Provinces at once (4 and 5). Lower is better.

`dm.solitaire.run(env, policy, games)` asks `policy(obs, mask)` about the learner's rows only and returns those turns. `dm.solitaire.Driver(env)` is the step it is built on, for a caller with its own loop: `rows`, `obs`, `mask` and `game` are the learner's, and `step(actions)` returns the games that ended. A game cut at the turn limit is reported as cut and never reaches the three-pile goal. `run` collects the first `games` games to end, so its means lean towards short games and move with `env.n`; to measure a fixed set, collect games 0 to N-1 from a `Driver`. The turn count is exact only in kingdoms without extra turns.

To play a fixed buy rule, from `python/`:

```
uv run --locked python examples/solitaire.py --games 2000 --rows 256 --seed 1 --learner piles
```

### Threads

Use one environment from one thread. `VecEnv.reset` and `VecEnv.step` release the GIL while the engine runs, so another thread of yours keeps running. The arrays passed to a call (`actions`, and every array of `out`) must not be written by another thread until the call returns. Writing them is outside what the package supports: the engine holds the output arrays as mutable slices, so a second writer is a data race in Rust's memory model, and the package promises nothing about the result.

What was measured, not promised. In the repository's tests, a second thread wrote `actions`, or a column of `obs`, from early in a step of 8,192 to 32,768 games until it ended, and no crash and no inconsistent game were observed. With `actions` written, every array equals that of the same step with nobody writing, or the step refused the copy it had made half old and half new with `IllegalActionError` and moved nothing. With `obs` written, the next step still accepted the answers the engine had offered. The step copies `actions` in each layer, so twice per `VecEnv.step`: the Python method copies and checks the copy, and the native call copies again before it releases the GIL. It checks and applies that copy, and it takes the legal answers from its own record, never from the `obs` or `mask` you hold. What is not guaranteed is what the arrays hold afterwards: a write that lands during the call can be overwritten by the engine's row or can survive it.

These tests need a second thread to run at the right moment, so each decides from what it measured in its own run. It passes when it saw the situation it tests and the code behaved, fails when it saw the situation and the code misbehaved, and is skipped, with the reason printed by `pytest -rs`, when the machine did not give it the situation (a stalled process, a thread that never ran). A skipped run proves nothing about the code. The design document says what each decides from.

### What encoding version 8 does not carry

The row holds what the observation's public readers return (the table in the design document): each player's Debt, the game's landscapes, the card Way of the Mouse sets aside, whether each player bought Inheritance and the card under that player's Estate token, the Projects each player has a cube on, who holds each Artifact, the two zones that hold the cards a possessed player trashed, the Trait on each pile, and the turn in progress (Actions, Buys, coins and Potions left, the plays made, and whether it is an ordinary turn, Outpost's extra turn or a turn under Possession). Of the decision in progress it holds the cards already picked, how often the player chose each mode in the effect that asks, and the plays still owed by Throne Room and its like, in their order; and it holds what the other player knows of the viewer's hand, discard pile and the top of both decks. In a game of the base set no fact a decision depends on is known to be missing. The engine's observation holds more than those readers give, and the row does not carry it. A policy without memory cannot know any of the following from the row alone; a policy with memory can only rebuild some of it from the rows it saw. Each group names the engine's own types in brackets.

- The turn (`Turn`, `returned`, `return_first`): the marks of rule A1 that tell whether the turn before returned no decision. They are the engine's bookkeeping, not a fact a player at the table reads. Also how much Highway and Bridge have lowered the costs this turn (`cheaper`).
- Tokens and effects waiting (`Tokens`, `Pending`): victory point tokens, States, the Boons kept until Clean-up, which Events were used, the number of ordinary turns each player has taken (the tie-breaker), and effects that run at a later time. The cards in play are in the row, but not which of them stay through the Clean-up (Caravan, Outpost, and a Throne Room, King's Court or King's Cache that played one) or that Caravan draws a card at the start of its owner's next turn. A policy cannot see that an effect will fire at the start of its next turn. Of the kingdom cards a row can encode, Cobbler, Raider, Merchant, Caravan, Outpost, Fishing Village, Merchant Ship, Wharf, Sea Witch, Tactician, Tide Pools, Astrolabe, Barge, Rope, Longship, Enlarge, Dungeon, Amulet and Ghost Town make waiting entries. So does The River's Gift, which Bard, Idol and Pixie can bring.
- What is known about the decks (`Seen`, `own_unseen`): how the viewer's own deck splits between cards with no fixed order yet and positions already fixed by a shuffle that nobody has seen, and whether the other player has seen a card deeper than 15 from the top of a deck.
- The frames (`Stack`, `unreached`): what the paused card effects hold beside `picked`, `answered`, `plays_owed` and `owed_at`. The largest cost a gain may have (the legal choices show it), how far an effect that handles its cards one by one has come, and which card's play or move a window is about. Nor does the row hold which card in play played which. `Observation::unreached` counts the frame fields the observation could not hide: 0 at every decision of the cards setup accepts, and the batch check fails otherwise.
- Extra turns waiting (`ExtraTurns`): the queue of extra turns, and the mark that a Possession played this turn has earned one. Outpost and Possession make these. The kind of the turn in progress is in `turn_kind`, and `outpost_played` says whether an Outpost's own instructions were followed this turn (0 for an Outpost used for a Way).
- Piles of other card kinds (`FateDecks`): the Boon and Hex piles and their discard piles. A policy cannot count which Boons or Hexes remain. Of the cards the engine runs, Druid, Werewolf, Skulk, Cursed Village, Bard, Idol, Pixie and Fool use them. A game with Bard, Idol or Pixie is encoded; one with any of the other five is refused. Nor the pile Obelisk drew at setup (`Observation::obelisk`): a game with Obelisk is refused too. Nor the order of the cards in a pile of several kinds (`Observation::pile`): a game with the pile of Settlers, Patrician, Humble Castle or Dame Anna, or with Cultist, who brings the Ruins, is refused.

A later version adds these at the end of the row. `obs` is read through `dm.layout` by name and never by fixed position. The row's first entry is its encoding version (`dm.ENCODING_VERSION`); a reader of another version must refuse the row. `dm.layout.get` refuses a row of another length and does not read that entry, so a caller that takes rows from another build compares `obs[..., 0]` with `dm.ENCODING_VERSION` itself.

### Search and the referee

`env.sample_game(i, seed)` returns a handle on a game dealt at random from what the deciding player of row `i` knows: what a search for that player starts from. Its observation for that player equals the row. A handle has `clone(seed)`, `observe(viewer)`, `legal_mask()`, `step(action)`, `determinize(viewer, seed)`, `over` and `result`; it ends at its `turn_limit` as a batch game does.

`dm.Game(kingdom, seed)` and `env.debug_true_game(i, seed)` hold the true state, hidden cards and all. That is the referee's object: whoever holds it gives each agent only `observe` of that agent's own seat. After `determinize` or `sample_game` for a viewer who is not deciding, step the sample by its own `legal_mask()`, not the true game's.

Every row of `VecEnv` and `Game.legal_mask` go through one function, `batch::actor_row`, which observes for the deciding player. `Game.observe(viewer)` encodes the viewer its caller names.

## Disclaimer

This is an unofficial, non-commercial research project. It is not affiliated with, endorsed by, or sponsored by Rio Grande Games, Donald X. Vaccarino, or Shuffle iT. Dominion is a trademark of its respective owner. This repository does not contain card text or card images, and it does not include a client for humans to play the game.

## License

The code in this repository is released under the [MIT License](LICENSE).
