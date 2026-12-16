//! Many games stepped per call, for the Python training loop (`python/`).
//!
//! One call answers the decision of every game, runs each to its next decision, replaces the
//! games that ended, and writes one row per game into caller-owned arrays. Each row is built
//! from the observation of the player who decides in that game, at that decision, and from
//! nothing else (`actor_row`): no other player's observation and no log is ever written.
//!
//! Seeds: game `g` of a run takes its kingdom, its chance outcomes and its seats from
//! `game_seeds(seed, g)` alone, so its play does not depend on the batch size or on the row it
//! lands in. Rows ask for new games in ascending row order, so with the same seed and the same
//! answers a whole run repeats byte for byte.
//!
//! The binding borrows NumPy arrays as the slices of `Buffers` and releases the GIL for `step`.

use std::time::Instant;

use crate::chance::Rng;
use crate::decision::{Choice, GameResult};
use crate::encode::{self, Kinds};
use crate::ids::{CardId, Player, CARD_COUNT};
use crate::setup::{Kingdom, KingdomRule, SetupError, UniformKingdom};
use crate::state::{Rules, State};

pub struct VecEnv {
    rows: Vec<Row>,
    n: usize,
    rule: Box<dyn KingdomRule + Send + Sync>,
    rules: Rules,
    seed: u64,
    next_game: u64,
    ended: Vec<Ended>,
    timing: Timing,
}

/// One game, its own chance source, and what the last row written for it offered. The `Rng`
/// sits next to the state, not inside it, so `State` holds no future.
struct Row {
    state: State,
    chance: Rng,
    kinds: Kinds,
    game: u64,
    seat_a: Player,
    offered: Offered,
}

/// The action indices of the decision last written for a row, so that answers are checked
/// against what the row offered whatever the caller did to its copy of the mask.
#[derive(Clone, Copy)]
struct Offered([u64; Choice::SPACE.div_ceil(64)]);

impl Offered {
    const NONE: Offered = Offered([0; Choice::SPACE.div_ceil(64)]);

    /// The choices listed in an encoded row.
    fn of(row: &[i16]) -> Offered {
        let mut o = Offered::NONE;
        for &i in encode::legal_indices(row) {
            o.0[i as usize / 64] |= 1 << (i as usize % 64);
        }
        o
    }

    fn has(&self, action: u16) -> bool {
        let i = action as usize;
        i < Choice::SPACE && self.0[i / 64] >> (i % 64) & 1 == 1
    }
}

/// Output arrays, one row per game, laid out row-major. Lengths: `obs` n * `encode::LEN`,
/// `mask` n * `Choice::SPACE`, `score` and `outcome` n * 2, the rest n.
pub struct Buffers<'a> {
    /// The observation of the deciding player (`encode`).
    pub obs: &'a mut [i16],
    /// The deciding player's legal choices over the action space.
    pub mask: &'a mut [bool],
    /// The deciding player: 0 is the player who took the first turn.
    pub seat: &'a mut [u8],
    /// The seat agent A takes in this row's game (`game_seeds`); agent B takes the other.
    pub seat_a: &'a mut [u8],
    /// The game number in the run's seed stream of the game the row shows.
    pub game: &'a mut [u64],
    /// The step ended this row's game; the row now shows the first decision of a new game.
    pub done: &'a mut [bool],
    /// By seat, the final victory points of the game that ended; 0 where `done` is false.
    pub score: &'a mut [i16],
    /// By seat, 1 win, 0 tie, -1 loss in the game that ended; 0 where `done` is false.
    pub outcome: &'a mut [i8],
    /// The game number of the game that ended; 0 where `done` is false.
    pub ended_game: &'a mut [u64],
    /// The seat agent A took in the game that ended; 0 where `done` is false.
    pub ended_seat_a: &'a mut [u8],
}

impl Buffers<'_> {
    fn check(&self, n: usize) -> Result<(), BatchError> {
        let want = [
            ("obs", self.obs.len(), n * encode::LEN),
            ("mask", self.mask.len(), n * Choice::SPACE),
            ("seat", self.seat.len(), n),
            ("seat_a", self.seat_a.len(), n),
            ("game", self.game.len(), n),
            ("done", self.done.len(), n),
            ("score", self.score.len(), n * 2),
            ("outcome", self.outcome.len(), n * 2),
            ("ended_game", self.ended_game.len(), n),
            ("ended_seat_a", self.ended_seat_a.len(), n),
        ];
        match want.into_iter().find(|&(_, got, expected)| got != expected) {
            Some((what, got, expected)) => Err(BatchError::Shape { what, expected, got }),
            None => Ok(()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchError {
    /// Row `row`, which shows game `game`, was answered with an action its decision did not
    /// offer. No game was stepped.
    Illegal { row: usize, game: u64, action: u16 },
    /// An array of the wrong length. Nothing was changed.
    Shape { what: &'static str, expected: usize, got: usize },
    /// Game `game` could not be set up. Call `reset` before stepping again.
    Setup { game: u64, error: SetupError },
    /// `step` before the first `reset`.
    NotReset,
}

/// A game that ended in the last `step`, with its final state, for a developer and for tests.
#[derive(Clone, Copy, Debug)]
pub struct Ended {
    pub row: usize,
    pub game: u64,
    pub state: State,
}

/// Where the time of the calls so far went: stepping the engine, starting new games, and
/// writing rows (observing, encoding, the mask).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timing {
    pub steps: u64,
    pub rows_written: u64,
    pub games_started: u64,
    pub engine_ns: u64,
    pub start_ns: u64,
    pub write_ns: u64,
}

/// What game `g` of a run takes from the run's seed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameSeeds {
    /// Seeds the `Rng` handed to `KingdomRule::generate`.
    pub kingdom: u64,
    /// Seeds the game's chance source.
    pub chance: u64,
    /// The seat agent A takes. Seats alternate from one game number to the next, starting from
    /// a bit of the run's seed, so agent A goes first in every other game.
    pub seat_a: Player,
}

fn mix(x: u64) -> u64 {
    Rng::new(x).next_u64()
}

pub fn game_seeds(seed: u64, game: u64) -> GameSeeds {
    let run = mix(seed);
    let mut r = Rng::new(mix(run ^ mix(game)));
    let kingdom = r.next_u64();
    let chance = r.next_u64();
    let seat_a = if (game ^ run) & 1 == 0 { Player::P0 } else { Player::P1 };
    GameSeeds { kingdom, chance, seat_a }
}

/// One kingdom for every game.
pub struct FixedKingdom(pub Kingdom);

impl KingdomRule for FixedKingdom {
    fn generate(&self, _rng: &mut Rng) -> Result<Kingdom, SetupError> {
        Ok(self.0)
    }
}

/// The kingdom cards setup accepts today: each one alone makes a valid kingdom.
pub fn accepted_kingdom_cards() -> Vec<CardId> {
    (0..CARD_COUNT as u16)
        .filter_map(|n| match Choice::from_index(Choice::FIRST_CARD + n) {
            Some(Choice::Card(c)) => Some(c),
            _ => None,
        })
        .filter(|c| Kingdom::from_names(&[c.name()], &[]).is_ok())
        .collect()
}

/// Ten kingdom cards at random from those setup accepts, each set of ten equally likely.
pub fn random_kingdoms() -> UniformKingdom {
    UniformKingdom { pool: accepted_kingdom_cards() }
}

/// Writes the observation of the player deciding in `state`, at that decision, into `obs`
/// (`encode::LEN` entries) and its legal choices into `mask` (`Choice::SPACE` entries): the
/// mask marks the choices the row lists. The one way a row is written, by `VecEnv` and by the
/// single-game handle. `None`, writing nothing, when the game is over.
pub fn actor_row(state: &State, kinds: &Kinds, obs: &mut [i16], mask: &mut [bool]) -> Option<Player> {
    let actor = state.decision()?.actor;
    encode::encode(&state.observe(actor), kinds, obs);
    mask.fill(false);
    for &i in encode::legal_indices(obs) {
        mask[i as usize] = true;
    }
    Some(actor)
}

/// By seat: 1 for the winner, -1 for the loser, 0 for both on a tie. The winner is the engine's
/// (`GameResult::winner`): most points, then fewer turns, else shared (Dominion2nd p.6).
pub fn outcome(r: &GameResult) -> [i8; Player::COUNT] {
    match r.winner {
        Some(w) => {
            let mut o = [-1; Player::COUNT];
            o[w.index()] = 1;
            o
        }
        None => [0; Player::COUNT],
    }
}

impl VecEnv {
    /// `n` games stepped together. `rules` applies to every game, `rule` chooses each game's
    /// kingdom. No game starts before `reset`.
    pub fn new(
        n: usize,
        seed: u64,
        rules: Rules,
        rule: Box<dyn KingdomRule + Send + Sync>,
    ) -> Result<VecEnv, BatchError> {
        if n == 0 {
            return Err(BatchError::Shape { what: "games", expected: 1, got: 0 });
        }
        Ok(VecEnv {
            rows: Vec::new(),
            n,
            rule,
            rules,
            seed,
            next_game: 0,
            ended: Vec::new(),
            timing: Timing::default(),
        })
    }

    /// Games stepped together, one per row.
    pub fn rows(&self) -> usize {
        self.n
    }

    fn start(&self, game: u64) -> Result<Row, BatchError> {
        let s = game_seeds(self.seed, game);
        let setup = |error| BatchError::Setup { game, error };
        let kingdom = self.rule.generate(&mut Rng::new(s.kingdom)).map_err(setup)?;
        let mut chance = Rng::new(s.chance);
        let state = kingdom.start(self.rules, &mut chance).map_err(setup)?;
        let kinds = Kinds::of(&state.observe(Player::P0));
        Ok(Row { state, chance, kinds, game, seat_a: s.seat_a, offered: Offered::NONE })
    }

    /// Starts games 0 to n - 1 of the seed stream, the same games every time, and writes their
    /// first decisions.
    pub fn reset(&mut self, out: &mut Buffers<'_>) -> Result<(), BatchError> {
        out.check(self.n)?;
        let t = Instant::now();
        self.rows = (0..self.n as u64).map(|g| self.start(g)).collect::<Result<_, _>>()?;
        self.timing.start_ns += t.elapsed().as_nanos() as u64;
        self.timing.games_started += self.n as u64;
        self.next_game = self.n as u64;
        self.ended.clear();
        out.done.fill(false);
        out.score.fill(0);
        out.outcome.fill(0);
        out.ended_game.fill(0);
        out.ended_seat_a.fill(0);
        self.write(out);
        Ok(())
    }

    /// Applies `actions[i]` (a `Choice::index`) to the game in row `i`, runs each game to its
    /// next decision, replaces the games that ended with the next games of the seed stream, and
    /// writes every row. Every action is checked before any game moves: on `Err` nothing changed.
    pub fn step(&mut self, actions: &[u16], out: &mut Buffers<'_>) -> Result<(), BatchError> {
        if self.rows.is_empty() {
            return Err(BatchError::NotReset);
        }
        if actions.len() != self.n {
            return Err(BatchError::Shape { what: "actions", expected: self.n, got: actions.len() });
        }
        out.check(self.n)?;
        if let Some((row, (r, &action))) =
            self.rows.iter().zip(actions).enumerate().find(|(_, (r, &a))| !r.offered.has(a))
        {
            return Err(BatchError::Illegal { row, game: r.game, action });
        }
        self.ended.clear();
        let t = Instant::now();
        let mut start = 0u64;
        for (i, &action) in actions.iter().enumerate() {
            let row = &mut self.rows[i];
            let c = Choice::from_index(action).expect("an offered index names a choice");
            row.state.step(c, &mut row.chance).expect("an offered choice is legal");
            let Some(result) = row.state.status().over() else {
                out.done[i] = false;
                out.score[2 * i..2 * i + 2].fill(0);
                out.outcome[2 * i..2 * i + 2].fill(0);
                out.ended_game[i] = 0;
                out.ended_seat_a[i] = 0;
                continue;
            };
            out.done[i] = true;
            out.score[2 * i..2 * i + 2].copy_from_slice(&result.vp);
            out.outcome[2 * i..2 * i + 2].copy_from_slice(&outcome(&result));
            out.ended_game[i] = row.game;
            out.ended_seat_a[i] = row.seat_a.index() as u8;
            self.ended.push(Ended { row: i, game: row.game, state: row.state });
            let t = Instant::now();
            self.rows[i] = self.start(self.next_game)?;
            self.next_game += 1;
            self.timing.games_started += 1;
            start += t.elapsed().as_nanos() as u64;
        }
        self.timing.engine_ns += (t.elapsed().as_nanos() as u64).saturating_sub(start);
        self.timing.start_ns += start;
        self.timing.steps += 1;
        self.write(out);
        Ok(())
    }

    fn write(&mut self, out: &mut Buffers<'_>) {
        let t = Instant::now();
        let (len, space) = (encode::LEN, Choice::SPACE);
        for (i, row) in self.rows.iter_mut().enumerate() {
            let obs = &mut out.obs[i * len..(i + 1) * len];
            let mask = &mut out.mask[i * space..(i + 1) * space];
            let actor = actor_row(&row.state, &row.kinds, obs, mask).expect("a game in a row is at a decision");
            row.offered = Offered::of(obs);
            out.seat[i] = actor.index() as u8;
            out.seat_a[i] = row.seat_a.index() as u8;
            out.game[i] = row.game;
        }
        self.timing.rows_written += self.n as u64;
        self.timing.write_ns += t.elapsed().as_nanos() as u64;
    }

    /// The true state of the game in row `i`, hidden cards and all: for a developer, and to copy
    /// a training position into a search. Never a policy's input.
    pub fn state(&self, i: usize) -> &State {
        &self.rows[i].state
    }

    /// The kinds of the game in row `i`, for encoding its observations elsewhere.
    pub fn kinds(&self, i: usize) -> &Kinds {
        &self.rows[i].kinds
    }

    /// The games that ended in the last `step`, with their final states.
    pub fn ended(&self) -> &[Ended] {
        &self.ended
    }

    pub fn timing(&self) -> Timing {
        self.timing
    }
}

/// The checks behind the design document's claims, driven through the public API only. Each
/// returns counts and the first failure; `examples/batch.rs check` runs them at full size and
/// the unit tests at a small one.
pub mod check {
    use std::collections::HashMap;
    use std::fmt;

    use super::{actor_row, game_seeds, outcome, random_kingdoms, Buffers, VecEnv};
    use crate::chance::{Chance, DrawEvent, DrawPick, FateDeck, Rng};
    use crate::decision::Choice;
    use crate::encode::{self, Decoded, Kinds};
    use crate::ids::Player;
    use crate::selfcheck::random_kingdom;
    use crate::setup::KingdomRule;
    use crate::state::{Rules, State};

    const P0: Player = Player::P0;
    const P1: Player = Player::P1;
    /// Decisions after which a check gives up on a game. No base-set game in the self-check's
    /// runs comes near it.
    const DECISION_CAP: u32 = 100_000;
    /// Calls per row per game waited for, after which a check that waits for games to end stops
    /// and fails. A base-set game ends within a few thousand decisions, so only a game that
    /// never ends, or an end the arrays do not mark, reaches it.
    const CALLS_PER_GAME: u64 = 20_000;

    fn call_cap(games: u64, n: usize) -> u64 {
        (games / n as u64 + 2) * CALLS_PER_GAME
    }
    const FNV: u64 = 0xcbf2_9ce4_8422_2325;

    fn mix(x: u64) -> u64 {
        Rng::new(x).next_u64()
    }

    fn fnv(h: &mut u64, v: u64) {
        *h = (*h ^ v).wrapping_mul(0x100_0000_01b3);
    }

    /// A uniform pick among the entries `mask` allows, as a policy reading the arrays would.
    pub fn uniform(mask: &[bool], rng: &mut Rng) -> u16 {
        let n = mask.iter().filter(|&&m| m).count() as u32;
        assert!(n > 0, "a row with no legal choice");
        let k = rng.below(n) as usize;
        mask.iter().enumerate().filter(|(_, &m)| m).nth(k).map(|(i, _)| i as u16).expect("k < n")
    }

    /// Owned arrays for `n` rows, lent to `VecEnv` as `Buffers`.
    pub struct Arrays {
        pub obs: Vec<i16>,
        pub mask: Vec<bool>,
        pub seat: Vec<u8>,
        pub seat_a: Vec<u8>,
        pub game: Vec<u64>,
        pub done: Vec<bool>,
        pub score: Vec<i16>,
        pub outcome: Vec<i8>,
        pub ended_game: Vec<u64>,
        pub ended_seat_a: Vec<u8>,
    }

    impl Arrays {
        pub fn new(n: usize) -> Arrays {
            Arrays {
                obs: vec![0; n * encode::LEN],
                mask: vec![false; n * Choice::SPACE],
                seat: vec![0; n],
                seat_a: vec![0; n],
                game: vec![0; n],
                done: vec![false; n],
                score: vec![0; 2 * n],
                outcome: vec![0; 2 * n],
                ended_game: vec![0; n],
                ended_seat_a: vec![0; n],
            }
        }

        pub fn buffers(&mut self) -> Buffers<'_> {
            Buffers {
                obs: &mut self.obs,
                mask: &mut self.mask,
                seat: &mut self.seat,
                seat_a: &mut self.seat_a,
                game: &mut self.game,
                done: &mut self.done,
                score: &mut self.score,
                outcome: &mut self.outcome,
                ended_game: &mut self.ended_game,
                ended_seat_a: &mut self.ended_seat_a,
            }
        }

        pub fn obs(&self, i: usize) -> &[i16] {
            &self.obs[i * encode::LEN..(i + 1) * encode::LEN]
        }

        pub fn mask(&self, i: usize) -> &[bool] {
            &self.mask[i * Choice::SPACE..(i + 1) * Choice::SPACE]
        }

        /// FNV-1a over every array, for comparing runs byte for byte.
        pub fn hash(&self, h: &mut u64) {
            self.obs.iter().for_each(|&v| fnv(h, v as u16 as u64));
            self.mask.iter().for_each(|&v| fnv(h, v as u64));
            self.seat.iter().for_each(|&v| fnv(h, v as u64));
            self.seat_a.iter().for_each(|&v| fnv(h, v as u64));
            self.game.iter().for_each(|&v| fnv(h, v));
            self.done.iter().for_each(|&v| fnv(h, v as u64));
            self.score.iter().for_each(|&v| fnv(h, v as u16 as u64));
            self.outcome.iter().for_each(|&v| fnv(h, v as u8 as u64));
            self.ended_game.iter().for_each(|&v| fnv(h, v));
            self.ended_seat_a.iter().for_each(|&v| fnv(h, v as u64));
        }
    }

    /// Losslessness: every reader of every observation equals its value rebuilt from the row.
    #[derive(Clone, Debug, Default)]
    pub struct Lossless {
        pub games: u64,
        pub capped: u64,
        /// Observations of the deciding player at its decision.
        pub own: u64,
        /// Observations of the other player at the same decisions.
        pub other: u64,
        /// Observations of either player after the end.
        pub over: u64,
        pub differences: u64,
        pub first: Option<String>,
    }

    impl Lossless {
        pub fn failed(&self) -> bool {
            self.differences > 0 || self.capped > 0
        }
    }

    impl fmt::Display for Lossless {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(
                f,
                "lossless games={} capped={} own={} other={} over={} differences={}",
                self.games, self.capped, self.own, self.other, self.over, self.differences
            )?;
            if let Some(e) = &self.first {
                write!(f, "\nfirst_difference {e}")?;
            }
            Ok(())
        }
    }

    /// Random games over random base-set kingdoms, uniform choices, `Rules::auto_single` on in
    /// even games and off in odd ones. At every decision both players' observations are encoded
    /// and compared with the row, and both again after the end.
    pub fn lossless(games: u64, seed: u64) -> Lossless {
        let mut r = Lossless { games, ..Lossless::default() };
        let mut row = vec![0i16; encode::LEN];
        for g in 0..games {
            let mut pick = Rng::new(mix(seed ^ mix(g)));
            let mut chance = Rng::new(pick.next_u64());
            let kingdom = random_kingdom(&mut pick);
            let rules = Rules { auto_single: g % 2 == 0 };
            let mut s = kingdom.start(rules, &mut chance).expect("a base-set kingdom");
            let kinds = Kinds::of(&s.observe(P0));
            let mut decisions = 0;
            loop {
                let actor = s.decision().map(|d| d.actor);
                for viewer in [P0, P1] {
                    let view = s.observe(viewer);
                    encode::encode(&view, &kinds, &mut row);
                    match actor {
                        None => r.over += 1,
                        Some(a) if a == viewer => r.own += 1,
                        Some(_) => r.other += 1,
                    }
                    if let Some(d) = encode::difference(&view, &row) {
                        r.differences += 1;
                        r.first.get_or_insert_with(|| format!("game {g} decision {decisions} viewer {viewer:?}: {d}"));
                    }
                }
                if actor.is_none() {
                    if Kinds::of(&s.observe(P1)) != kinds {
                        r.differences += 1;
                        r.first.get_or_insert_with(|| format!("game {g}: the kinds at the end differ from the start"));
                    }
                    break;
                }
                if decisions == DECISION_CAP {
                    r.capped += 1;
                    break;
                }
                let legal = s.legal();
                let c = legal.as_slice()[pick.below(legal.len() as u32) as usize];
                s.step(c, &mut chance).expect("legal");
                decisions += 1;
            }
        }
        r
    }

    /// No hidden information at the level of the arrays.
    #[derive(Clone, Debug, Default)]
    pub struct TwoWorlds {
        /// Pairs compared: a real state and a state dealt from the deciding player's observation.
        pub sampled: u64,
        /// Pairs compared: two games whose first player drew the same cards and whose second
        /// player drew different ones, at the first decision.
        pub opening: u64,
        /// Pairs whose two states differ.
        pub states_differ: u64,
        /// Pairs whose rows and masks are byte-equal.
        pub rows_equal: u64,
        pub first_failure: Option<String>,
    }

    impl TwoWorlds {
        pub fn failed(&self) -> bool {
            self.rows_equal != self.sampled + self.opening
        }
    }

    impl fmt::Display for TwoWorlds {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(
                f,
                "two_worlds sampled={} opening={} states_differ={} rows_equal={}",
                self.sampled, self.opening, self.states_differ, self.rows_equal
            )?;
            if let Some(e) = &self.first_failure {
                write!(f, "\nfirst_failure {e}")?;
            }
            Ok(())
        }
    }

    /// A chance source with one stream per player, so two worlds can share one player's cards.
    struct PerPlayer {
        p0: Rng,
        p1: Rng,
    }

    impl Chance for PerPlayer {
        fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
            if ev.player() == P0 { &mut self.p0 } else { &mut self.p1 }.card(ev)
        }

        fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8 {
            self.p0.fate(deck, remaining)
        }
    }

    fn rows_of(s: &State, kinds: &Kinds) -> Option<(Player, Vec<i16>, Vec<bool>)> {
        let mut obs = vec![0i16; encode::LEN];
        let mut mask = vec![false; Choice::SPACE];
        let actor = actor_row(s, kinds, &mut obs, &mut mask)?;
        Some((actor, obs, mask))
    }

    fn compare(r: &mut TwoWorlds, what: &dyn Fn() -> String, a: &State, b: &State, kinds: &Kinds) {
        r.states_differ += (a != b) as u64;
        let (x, y) = (rows_of(a, kinds), rows_of(b, kinds));
        if x.is_some() && x == y {
            r.rows_equal += 1;
            return;
        }
        if r.first_failure.is_some() {
            return;
        }
        let at = match (&x, &y) {
            (Some(x), Some(y)) => (0..encode::LEN).find(|&i| x.1[i] != y.1[i]).map_or_else(
                || "the masks".to_string(),
                |i| {
                    let f = encode::FIELDS.iter().find(|f| (f.offset..f.offset + f.len).contains(&i));
                    format!("entry {i} of field {}", f.map_or("?", |f| f.name))
                },
            ),
            _ => "a game over".to_string(),
        };
        r.first_failure = Some(format!("{}: the rows differ at {at}", what()));
    }

    /// `sampled` pairs: random games over random base-set kingdoms; at about one decision in
    /// eight, the real state and a state dealt by `determinize` from the deciding player's
    /// observation. The two differ only in what that player cannot know, so `actor_row` must
    /// write the same bytes for both. `opening` pairs: one per game, two games of one kingdom
    /// whose first player's cards come from one stream and second player's from two.
    pub fn two_worlds(sampled: u64, opening: u64, seed: u64) -> TwoWorlds {
        let mut r = TwoWorlds::default();
        let mut g = 0u64;
        while r.sampled < sampled {
            let mut pick = Rng::new(mix(seed ^ mix(g)));
            let mut chance = Rng::new(pick.next_u64());
            let mut deal = Rng::new(pick.next_u64());
            let kingdom = random_kingdom(&mut pick);
            let mut s = kingdom.start(Rules { auto_single: g % 2 == 0 }, &mut chance).expect("a base-set kingdom");
            let kinds = Kinds::of(&s.observe(P0));
            let mut decisions = 0;
            while let Some(d) = s.decision() {
                if pick.below(8) == 0 && r.sampled < sampled {
                    let sample = s.observe(d.actor).determinize(&mut deal);
                    r.sampled += 1;
                    compare(&mut r, &|| format!("game {g} decision {decisions}"), &s, &sample, &kinds);
                }
                if decisions == DECISION_CAP {
                    break;
                }
                let legal = s.legal();
                s.step(legal.as_slice()[pick.below(legal.len() as u32) as usize], &mut chance).expect("legal");
                decisions += 1;
            }
            g += 1;
        }
        for g in 0..opening {
            let mut pick = Rng::new(mix(seed ^ mix(g) ^ 0x0be1));
            let kingdom = random_kingdom(&mut pick);
            let rules = Rules { auto_single: g % 2 == 0 };
            let shared = pick.next_u64();
            let mut one = PerPlayer { p0: Rng::new(shared), p1: Rng::new(pick.next_u64()) };
            let mut two = PerPlayer { p0: Rng::new(shared), p1: Rng::new(pick.next_u64()) };
            let a = kingdom.start(rules, &mut one).expect("a base-set kingdom");
            let b = kingdom.start(rules, &mut two).expect("a base-set kingdom");
            r.opening += 1;
            compare(&mut r, &|| format!("opening {g}"), &a, &b, &Kinds::of(&a.observe(P0)));
        }
        r
    }

    /// Every row a `VecEnv` writes is the observation of the player deciding in that row's game.
    #[derive(Clone, Debug, Default)]
    pub struct ActorRows {
        pub rows: u64,
        pub done: u64,
        pub mismatches: u64,
        pub first: Option<String>,
    }

    impl fmt::Display for ActorRows {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "actor_rows rows={} done={} mismatches={}", self.rows, self.done, self.mismatches)?;
            if let Some(e) = &self.first {
                write!(f, "\nfirst_mismatch {e}")?;
            }
            Ok(())
        }
    }

    fn fail(r: &mut ActorRows, e: String) {
        r.mismatches += 1;
        r.first.get_or_insert(e);
    }

    /// Steps `n` games `steps` times with uniform answers. After every call, each row must name
    /// the deciding player of its game as viewer and as seat, equal a fresh `actor_row` of the
    /// game's state, mark exactly the game's legal choices, and, where `done`, carry the results
    /// of the game that ended in it.
    pub fn actor_rows(n: usize, steps: u64, seed: u64) -> ActorRows {
        let mut r = ActorRows::default();
        let mut env = VecEnv::new(n, seed, Rules::default(), Box::new(random_kingdoms())).expect("n > 0");
        let mut a = Arrays::new(n);
        env.reset(&mut a.buffers()).expect("random kingdoms set up");
        let mut pick = Rng::new(mix(seed));
        for step in 0..=steps {
            if step > 0 {
                let actions: Vec<u16> = (0..n).map(|i| uniform(a.mask(i), &mut pick)).collect();
                env.step(&actions, &mut a.buffers()).expect("answers from the masks");
            }
            for i in 0..n {
                r.rows += 1;
                let s = env.state(i);
                let actor = s.decision().expect("a row's game is at a decision").actor;
                let row = Decoded::new(a.obs(i));
                if row.viewer() != actor || a.seat[i] != actor.index() as u8 || row.decision() != s.decision() {
                    let e =
                        format!("step {step} row {i}: viewer {:?} seat {} actor {actor:?}", row.viewer(), a.seat[i]);
                    fail(&mut r, e);
                }
                let fresh = rows_of(s, env.kinds(i)).expect("at a decision");
                if fresh.1 != a.obs(i) || fresh.2 != a.mask(i) {
                    fail(&mut r, format!("step {step} row {i}: the row is not its game's actor_row"));
                }
                let mut legal = vec![false; Choice::SPACE];
                s.legal().as_slice().iter().for_each(|c| legal[c.index() as usize] = true);
                if legal != a.mask(i) {
                    fail(&mut r, format!("step {step} row {i}: the mask is not the game's legal choices"));
                }
                if a.done[i] {
                    r.done += 1;
                    let ended = env.ended().iter().find(|e| e.row == i);
                    let ok = ended.and_then(|e| Some((e, e.state.status().over()?))).is_some_and(|(e, res)| {
                        a.ended_game[i] == e.game
                            && a.ended_seat_a[i] == game_seeds(seed, e.game).seat_a.index() as u8
                            && a.game[i] > e.game
                            && a.score[2 * i..2 * i + 2] == res.vp
                            && a.outcome[2 * i..2 * i + 2] == outcome(&res)
                    });
                    if !ok {
                        fail(&mut r, format!("step {step} row {i}: done without the ended game's results"));
                    }
                } else if a.score[2 * i..2 * i + 2] != [0, 0] || a.outcome[2 * i..2 * i + 2] != [0, 0] {
                    fail(&mut r, format!("step {step} row {i}: results on a row that is not done"));
                }
            }
            let ended_rows = a.done.iter().filter(|&&d| d).count();
            if step > 0 && ended_rows != env.ended().len() {
                fail(&mut r, format!("step {step}: {ended_rows} rows done, {} games ended", env.ended().len()));
            }
        }
        r
    }

    /// Answers drawn per game: each game's answers come from its own stream, keyed by the run's
    /// seed and the game number, and read only that game's rows. A policy of this kind gives
    /// every game the same answers whatever the batch size.
    struct PerGame {
        seed: u64,
        streams: Vec<(u64, Rng)>,
    }

    impl PerGame {
        fn new(seed: u64, n: usize) -> PerGame {
            PerGame { seed, streams: vec![(u64::MAX, Rng::new(0)); n] }
        }

        fn answer(&mut self, i: usize, game: u64, mask: &[bool]) -> u16 {
            if self.streams[i].0 != game {
                self.streams[i] = (game, Rng::new(mix(self.seed ^ 0xa45e ^ mix(game))));
            }
            uniform(mask, &mut self.streams[i].1)
        }
    }

    /// `VecEnv` against `State::step`, game by game.
    #[derive(Clone, Debug, Default)]
    pub struct Equivalence {
        pub games: u64,
        pub equal: u64,
        pub first_failure: Option<String>,
    }

    impl fmt::Display for Equivalence {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "equivalence games={} equal={}", self.games, self.equal)?;
            if let Some(e) = &self.first_failure {
                write!(f, "\nfirst_failure {e}")?;
            }
            Ok(())
        }
    }

    /// Steps `n` games of random base-set kingdoms until `games` have ended, recording each
    /// game's answers; then plays each ended game alone from `game_seeds` with `State::step` and
    /// the same answers, and compares the final states.
    pub fn equivalence(n: usize, games: u64, seed: u64, rules: Rules) -> Equivalence {
        let mut env = VecEnv::new(n, seed, rules, Box::new(random_kingdoms())).expect("n > 0");
        let mut a = Arrays::new(n);
        env.reset(&mut a.buffers()).expect("random kingdoms set up");
        let mut policy = PerGame::new(seed, n);
        let mut answers: HashMap<u64, Vec<u16>> = HashMap::new();
        let mut finals: Vec<(u64, State)> = Vec::new();
        let mut calls = 0;
        while (finals.len() as u64) < games && calls < call_cap(games, n) {
            calls += 1;
            let actions: Vec<u16> = (0..n).map(|i| policy.answer(i, a.game[i], a.mask(i))).collect();
            for (i, &x) in actions.iter().enumerate() {
                answers.entry(a.game[i]).or_default().push(x);
            }
            env.step(&actions, &mut a.buffers()).expect("answers from the masks");
            finals.extend(env.ended().iter().map(|e| (e.game, e.state)));
        }
        let rule = random_kingdoms();
        let mut r = Equivalence::default();
        for (game, end) in finals.into_iter().take(games as usize) {
            r.games += 1;
            let s = game_seeds(seed, game);
            let kingdom = rule.generate(&mut Rng::new(s.kingdom)).expect("the same kingdom");
            let mut chance = Rng::new(s.chance);
            let mut alone = kingdom.start(rules, &mut chance).expect("set up");
            for &x in &answers[&game] {
                alone.step(Choice::from_index(x).expect("an index"), &mut chance).expect("the same answers are legal");
            }
            if alone == end {
                r.equal += 1;
            } else if r.first_failure.is_none() {
                r.first_failure = Some(format!("game {game}: the final states differ"));
            }
        }
        r
    }

    /// One seed, one run.
    #[derive(Clone, Debug, Default)]
    pub struct Reproducible {
        /// Calls of two runs with the same seed and size whose arrays hashed the same.
        pub calls_equal: u64,
        pub calls: u64,
        /// Games whose rows hashed the same at every batch size.
        pub games_equal: u64,
        pub games: u64,
        pub first_failure: Option<String>,
    }

    impl fmt::Display for Reproducible {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(
                f,
                "reproducible calls={} calls_equal={} games={} games_equal={}",
                self.calls, self.calls_equal, self.games, self.games_equal
            )?;
            if let Some(e) = &self.first_failure {
                write!(f, "\nfirst_failure {e}")?;
            }
            Ok(())
        }
    }

    /// Per call, the hash of every array; per game, the hash of its rows in order and its results.
    fn run(n: usize, seed: u64, calls: u64, until_game: u64) -> (Vec<u64>, HashMap<u64, u64>) {
        let mut env = VecEnv::new(n, seed, Rules::default(), Box::new(random_kingdoms())).expect("n > 0");
        let mut a = Arrays::new(n);
        env.reset(&mut a.buffers()).expect("random kingdoms set up");
        let mut policy = PerGame::new(seed, n);
        let mut per_call = Vec::new();
        let mut per_game: HashMap<u64, u64> = HashMap::new();
        let mut ended: Vec<u64> = Vec::new();
        let mut call = 0;
        loop {
            let mut h = FNV;
            a.hash(&mut h);
            per_call.push(h);
            for i in 0..n {
                if a.done[i] {
                    let g = per_game.entry(a.ended_game[i]).or_insert(FNV);
                    for v in [a.score[2 * i], a.score[2 * i + 1]] {
                        fnv(g, v as u16 as u64);
                    }
                    for v in [a.outcome[2 * i], a.outcome[2 * i + 1]] {
                        fnv(g, v as u8 as u64);
                    }
                    ended.push(a.ended_game[i]);
                }
                let g = per_game.entry(a.game[i]).or_insert(FNV);
                a.obs(i).iter().for_each(|&v| fnv(g, v as u16 as u64));
                a.mask(i).iter().for_each(|&m| fnv(g, m as u64));
                fnv(g, a.seat[i] as u64);
                fnv(g, a.seat_a[i] as u64);
            }
            call += 1;
            if call > calls && (0..until_game).all(|g| ended.contains(&g)) || call > calls + call_cap(until_game, n) {
                break;
            }
            let actions: Vec<u16> = (0..n).map(|i| policy.answer(i, a.game[i], a.mask(i))).collect();
            env.step(&actions, &mut a.buffers()).expect("answers from the masks");
        }
        per_game.retain(|g, _| ended.contains(g));
        (per_call, per_game)
    }

    /// Two runs of `n` rows with the same seed write the same bytes at every call. Games
    /// `0..games` play the same at every size in `sizes`: the same rows in the same order and the
    /// same results, when each game's answers depend on that game alone.
    pub fn reproducible(n: usize, calls: u64, sizes: &[usize], games: u64, seed: u64) -> Reproducible {
        let mut r = Reproducible::default();
        let (one, _) = run(n, seed, calls, 0);
        let (two, _) = run(n, seed, calls, 0);
        r.calls = one.len().min(two.len()) as u64;
        r.calls_equal = one.iter().zip(&two).filter(|(x, y)| x == y).count() as u64;
        if r.calls_equal != r.calls || one.len() != two.len() {
            r.first_failure = Some(format!("same seed, {n} rows: the arrays differ between two runs"));
        }
        let runs: Vec<(usize, HashMap<u64, u64>)> = sizes.iter().map(|&k| (k, run(k, seed, 0, games).1)).collect();
        for g in 0..games {
            r.games += 1;
            let first = runs[0].1.get(&g);
            if first.is_some() && runs.iter().all(|(_, h)| h.get(&g) == first) {
                r.games_equal += 1;
            } else if r.first_failure.is_none() {
                let sizes: Vec<String> = runs.iter().map(|(k, h)| format!("{k}:{:?}", h.get(&g))).collect();
                r.first_failure = Some(format!("game {g} differs across batch sizes: {}", sizes.join(" ")));
            }
        }
        r
    }

    /// Seats: agent A's seat flips from each game number to the next, so over consecutive games
    /// agent A goes first exactly every other time.
    pub fn seats_alternate(seed: u64, games: u64) -> bool {
        (0..games).all(|g| game_seeds(seed, g).seat_a != game_seeds(seed, g + 1).seat_a)
    }
}

#[cfg(test)]
mod tests {
    use super::check::{self, Arrays};
    use super::*;
    use crate::decision::Status;

    const SEED: u64 = 20261216;

    fn env(n: usize, seed: u64) -> (VecEnv, Arrays) {
        let mut env = VecEnv::new(n, seed, Rules::default(), Box::new(random_kingdoms())).expect("n > 0");
        let mut a = Arrays::new(n);
        env.reset(&mut a.buffers()).expect("set up");
        (env, a)
    }

    fn first_legal(a: &Arrays, i: usize) -> u16 {
        a.mask(i).iter().position(|&m| m).expect("a legal choice") as u16
    }

    #[test]
    fn every_row_is_the_deciding_player_s_observation_and_done_rows_carry_results() {
        let r = check::actor_rows(16, 400, SEED);
        println!("{r}");
        assert_eq!(r.mismatches, 0, "{r}");
        assert!(r.done >= 5, "the run ends games: {r}");
    }

    #[test]
    fn a_row_gives_back_every_reader_of_both_players_observations() {
        let r = check::lossless(2, SEED);
        println!("{r}");
        assert!(!r.failed(), "{r}");
        assert!(r.own > 300 && r.other > 300 && r.over == 4, "{r}");
    }

    /// At the end of a game between a buyer and a uniform player, the uniform player often owns no
    /// Province while every Province hides in the buyer's hand, deck and discard pile: a kind
    /// only `unknown` counts. `Kinds::of` must still list it.
    #[test]
    fn the_kinds_include_a_kind_the_viewer_can_only_count_as_unknown() {
        use crate::encode::{Kinds, ZONES};
        use crate::selfcheck::{choose, Agent};
        let mut pick = Rng::new(SEED);
        let mut only_unknown = 0;
        for _ in 0..40 {
            let mut chance = Rng::new(pick.next_u64());
            let k = crate::selfcheck::random_kingdom(&mut pick);
            let mut s = k.start(Rules::default(), &mut chance).expect("set up");
            let kinds = Kinds::of(&s.observe(Player::P0));
            while let Some(d) = s.decision() {
                let agent = if d.actor == Player::P0 { Agent::Greedy } else { Agent::Uniform };
                s.step(choose(agent, d, &s.legal(), &mut pick), &mut chance).expect("legal");
            }
            let view = s.observe(Player::P1);
            assert_eq!(Kinds::of(&view), kinds);
            only_unknown += kinds
                .as_slice()
                .iter()
                .filter(|&&c| view.unknown(c) > 0 && ZONES.iter().all(|&z| view.known(z, c) == 0))
                .count();
        }
        assert!(only_unknown > 0, "some game ends with a kind the viewer can only count as unknown");
    }

    #[test]
    fn vec_env_plays_each_game_as_state_step_does() {
        for auto_single in [true, false] {
            let r = check::equivalence(8, 30, SEED, Rules { auto_single });
            println!("{r}");
            assert_eq!((r.games, r.equal), (30, 30), "{r}");
        }
    }

    #[test]
    fn one_seed_repeats_the_run_and_each_game_at_every_batch_size() {
        let r = check::reproducible(6, 40, &[1, 4, 9], 10, SEED);
        println!("{r}");
        assert_eq!(r.calls_equal, r.calls, "{r}");
        assert!(r.calls > 40);
        assert_eq!((r.games, r.games_equal), (10, 10), "{r}");
    }

    #[test]
    fn a_row_holds_the_same_bytes_in_worlds_its_player_cannot_tell_apart() {
        let r = check::two_worlds(300, 30, SEED);
        println!("{r}");
        assert!(!r.failed(), "{r}");
        assert!(r.states_differ * 2 > r.sampled + r.opening, "most pairs are different states: {r}");
    }

    #[test]
    fn an_illegal_action_names_its_row_and_game_and_moves_nothing() {
        let (mut e, mut a) = env(4, SEED);
        let before: Vec<State> = (0..4).map(|i| *e.state(i)).collect();
        let mut actions: Vec<u16> = (0..4).map(|i| first_legal(&a, i)).collect();
        let bad = a.mask(2).iter().position(|&m| !m).expect("an action not offered") as u16;
        actions[2] = bad;
        let game = a.game[2];
        assert_eq!(e.step(&actions, &mut a.buffers()), Err(BatchError::Illegal { row: 2, game, action: bad }));
        assert!((0..4).all(|i| *e.state(i) == before[i]), "no game moved");
        actions[2] = Choice::SPACE as u16;
        assert!(matches!(e.step(&actions, &mut a.buffers()), Err(BatchError::Illegal { row: 2, .. })));
        actions[2] = first_legal(&a, 2);
        e.step(&actions, &mut a.buffers()).expect("the legal answers step");
        let (mut fresh, mut b) = env(4, SEED);
        fresh.step(&actions, &mut b.buffers()).expect("legal");
        let (mut h1, mut h2) = (0, 0);
        a.hash(&mut h1);
        b.hash(&mut h2);
        assert_eq!(h1, h2, "the refused calls left no trace");
    }

    #[test]
    fn wrong_lengths_are_refused_before_anything_moves() {
        let mut e = VecEnv::new(3, SEED, Rules::default(), Box::new(random_kingdoms())).expect("n > 0");
        let mut a = Arrays::new(3);
        assert_eq!(e.step(&[0, 0, 0], &mut a.buffers()), Err(BatchError::NotReset));
        let mut short = Arrays::new(2);
        assert!(matches!(e.reset(&mut short.buffers()), Err(BatchError::Shape { what: "obs", .. })));
        e.reset(&mut a.buffers()).expect("set up");
        let before: Vec<State> = (0..3).map(|i| *e.state(i)).collect();
        assert_eq!(
            e.step(&[first_legal(&a, 0)], &mut a.buffers()),
            Err(BatchError::Shape { what: "actions", expected: 3, got: 1 })
        );
        let actions: Vec<u16> = (0..3).map(|i| first_legal(&a, i)).collect();
        let mut b = Arrays::new(3);
        b.score.pop();
        assert_eq!(e.step(&actions, &mut b.buffers()), Err(BatchError::Shape { what: "score", expected: 6, got: 5 }));
        assert!((0..3).all(|i| *e.state(i) == before[i]));
        assert!(matches!(
            VecEnv::new(0, SEED, Rules::default(), Box::new(random_kingdoms())),
            Err(BatchError::Shape { .. })
        ));
    }

    #[test]
    fn a_setup_error_names_the_game() {
        let mut e = VecEnv::new(2, SEED, Rules::default(), Box::new(crate::setup::RatedKingdom)).expect("n > 0");
        let mut a = Arrays::new(2);
        assert_eq!(
            e.reset(&mut a.buffers()),
            Err(BatchError::Setup { game: 0, error: crate::setup::SetupError::RuleUnknown })
        );
    }

    #[test]
    fn each_game_has_its_own_seeds_and_seats_alternate() {
        let seeds: std::collections::HashSet<u64> =
            (0..10_000).flat_map(|g| [game_seeds(SEED, g).kingdom, game_seeds(SEED, g).chance]).collect();
        assert_eq!(seeds.len(), 20_000, "no two games share a kingdom or chance seed");
        assert!(check::seats_alternate(SEED, 1000));
        assert!(check::seats_alternate(0, 1000));
        assert_ne!(game_seeds(1, 0).seat_a, game_seeds(2, 0).seat_a, "the first seat follows the seed");
        let (e, a) = env(16, SEED);
        assert!((0..16).all(|i| a.seat_a[i] == game_seeds(SEED, a.game[i]).seat_a.index() as u8));
        let distinct: std::collections::HashSet<&[i16]> = (0..16).map(|i| a.obs(i)).collect();
        assert!(distinct.len() > 8, "games of one batch differ: {} distinct first rows", distinct.len());
        assert_eq!((0..16).map(|i| a.game[i]).collect::<Vec<_>>(), (0..16).collect::<Vec<_>>());
        assert_eq!(e.rows(), 16);
    }

    /// The rulebook's rule (Dominion2nd p.6), read from points and the final turn number: most
    /// points wins; on equal points the player with fewer turns wins, and P0 takes the odd
    /// turns, so P1 wins when the last turn was odd; equal turns share. Base-set games have no
    /// extra turns.
    fn rulebook(r: &GameResult) -> [i8; 2] {
        match r.vp[0].cmp(&r.vp[1]) {
            core::cmp::Ordering::Greater => [1, -1],
            core::cmp::Ordering::Less => [-1, 1],
            core::cmp::Ordering::Equal if r.turns % 2 == 1 => [-1, 1],
            core::cmp::Ordering::Equal => [0, 0],
        }
    }

    #[test]
    fn the_outcome_is_the_rulebook_s_including_ties_broken_by_turns() {
        let mut seen = [0u32; 3];
        let mut pick = Rng::new(SEED);
        let mut g = 0;
        while seen[1] == 0 || seen[2] == 0 {
            g += 1;
            assert!(g < 20_000, "no game with equal points in 20,000: {seen:?}");
            let mut chance = Rng::new(pick.next_u64());
            let k = crate::selfcheck::random_kingdom(&mut pick);
            let mut s = k.start(Rules::default(), &mut chance).expect("set up");
            while let Status::Decide(_) = s.status() {
                let legal = s.legal();
                s.step(legal.as_slice()[pick.below(legal.len() as u32) as usize], &mut chance).expect("legal");
            }
            let r = s.status().over().expect("over");
            assert_eq!(outcome(&r), rulebook(&r), "game {g}: {r:?}");
            seen[0] += 1;
            if r.vp[0] == r.vp[1] {
                seen[if r.turns % 2 == 1 { 1 } else { 2 }] += 1;
            }
        }
        println!(
            "outcomes checked: games={} equal points, P1 fewer turns={} equal turns={}",
            seen[0], seen[1], seen[2]
        );
    }
}
