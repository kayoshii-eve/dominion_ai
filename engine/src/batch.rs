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
//! `VecEnv::place` puts a position of the caller's into a row in place of its game; such a game is
//! numbered from `FIRST_PLACED_GAME`, outside the seed stream.
//!
//! The binding borrows NumPy arrays as the slices of `Buffers` and releases the GIL for `step`.

use std::cmp::Ordering;
use std::fmt;
use std::time::Instant;

use crate::chance::Rng;
use crate::decision::{Choice, GameResult, Legal};
use crate::encode::{self, EncodeError, Kinds};
use crate::ids::{CardId, Player, CARD_COUNT};
use crate::observe::Zone;
use crate::setup::{Kingdom, KingdomRule, SetupError, UniformKingdom};
use crate::state::{Rules, State};
use crate::turn::score;

/// The turn limit a caller gets without choosing one.
pub const DEFAULT_TURN_LIMIT: u16 = 1000;
/// The largest turn limit. A row is written only for a game whose turn number is at most the
/// limit, and one step runs at most two turns before it returns (rule A1), so a game stands at
/// turn `limit + 2` at most when the limit is checked; the encoding holds turn numbers up to
/// `encode::MAX_TURN`.
///
/// Two assumptions hold the bound up, and a unit that adds turn kinds must recheck both:
/// - Every turn of any kind (a normal turn, an Outpost turn, a possessed turn) takes one turn
///   number and no turn takes two, so the number rises by one per turn; an extra turn that lapses
///   under the 2023 limits is not taken and takes no number.
/// - Rule A1 holds for every kind of turn: a step passes at most one turn that returns no
///   decision before it returns, so it starts two turns at most. Checked on the tree that runs
///   Caravan, Outpost and Possession: `a_step_through_an_outpost_turn_a_lapsed_turn_and_a_possessed_turn_starts_two_turns`
///   builds the longest runs by hand, `a_game_with_extra_turns_at_the_largest_limit_...` plays
///   Outpost and possessed turns up to this limit, and `batch turns` counts the turns each step
///   starts over random kingdoms of the kingdom cards setup accepts.
pub const MAX_TURN_LIMIT: u16 = encode::MAX_TURN - 2;

/// Whether `limit` is a turn limit `VecEnv` and the single-game handle accept.
pub fn turn_limit_ok(limit: u16) -> bool {
    (1..=MAX_TURN_LIMIT).contains(&limit)
}

/// The number of the first game `VecEnv::place` starts after a `reset`, and the first number no game
/// of the seed stream reaches. It fits in a signed 64-bit integer.
pub const FIRST_PLACED_GAME: u64 = 1 << 62;

pub struct VecEnv {
    /// Empty before the first `reset` and after a step that failed once games had moved.
    rows: Vec<Row>,
    n: usize,
    rule: Box<dyn KingdomRule + Send + Sync>,
    rules: Rules,
    turn_limit: u16,
    seed: u64,
    next_game: u64,
    next_placed: u64,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offered([u64; Choice::SPACE.div_ceil(64)]);

impl Offered {
    const NONE: Offered = Offered([0; Choice::SPACE.div_ceil(64)]);

    fn of(legal: &Legal) -> Offered {
        let mut o = Offered::NONE;
        for c in legal.as_slice() {
            let i = c.index() as usize;
            o.0[i / 64] |= 1 << (i % 64);
        }
        o
    }

    pub fn has(&self, action: u16) -> bool {
        let i = action as usize;
        i < Choice::SPACE && self.0[i / 64] >> (i % 64) & 1 == 1
    }
}

/// Output arrays, one row per game, laid out row-major. Lengths: `obs` n * `encode::LEN`,
/// `mask` n * `Choice::SPACE`, `ended_card`, `ended_supply` and `ended_trash` n * `encode::KINDS`,
/// `score` and `outcome` n * 2, the rest n.
pub struct Buffers<'a> {
    /// The observation of the deciding player (`encode`).
    pub obs: &'a mut [i16],
    /// The deciding player's legal choices over the action space.
    pub mask: &'a mut [bool],
    /// The deciding player: 0 is the player who took the first turn.
    pub seat: &'a mut [u8],
    /// The seat agent A takes in this row's game (`game_seeds`); agent B takes the other.
    pub seat_a: &'a mut [u8],
    /// The number of the game the row shows: its number in the run's seed stream, or one from
    /// `FIRST_PLACED_GAME` on for a game `VecEnv::place` started.
    pub game: &'a mut [u64],
    /// The step ended this row's game; the row now shows the first decision of a new game.
    pub done: &'a mut [bool],
    /// By seat, the victory points of the game that ended, as they stood at the cut where
    /// `ended_limit` is true (`cut_result`); 0 where `done` is false.
    pub score: &'a mut [i16],
    /// By seat, 1 win, 0 tie, -1 loss in the game that ended, on the points at the cut where
    /// `ended_limit` is true (`cut_result`); 0 where `done` is false.
    pub outcome: &'a mut [i8],
    /// The game number of the game that ended; 0 where `done` is false.
    pub ended_game: &'a mut [u64],
    /// The seat agent A took in the game that ended; 0 where `done` is false.
    pub ended_seat_a: &'a mut [u8],
    /// The game that ended passed the turn limit; false where `done` is false.
    pub ended_limit: &'a mut [bool],
    /// By card slot, the card numbers of the game that ended, as that game's rows had them in
    /// `card`: -1 past its kinds, and -1 everywhere where `done` is false.
    pub ended_card: &'a mut [i16],
    /// By the slots of `ended_card`, the cards of each kind left in the Supply when that game
    /// ended (public to both players); 0 where `done` is false.
    pub ended_supply: &'a mut [i16],
    /// By the slots of `ended_card`, the cards of each kind in the trash when that game ended
    /// (public to both players); 0 where `done` is false.
    pub ended_trash: &'a mut [i16],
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
            ("ended_limit", self.ended_limit.len(), n),
            ("ended_card", self.ended_card.len(), n * encode::KINDS),
            ("ended_supply", self.ended_supply.len(), n * encode::KINDS),
            ("ended_trash", self.ended_trash.len(), n * encode::KINDS),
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
    /// A turn limit outside `1..=MAX_TURN_LIMIT`.
    TurnLimit { got: u16 },
    /// A position `place` does not take for row `row`. No row was changed.
    Place { row: usize, why: &'static str },
    /// Game `game` could not be set up. Inside `step`, games had already moved: the environment
    /// holds no games until `reset`. Inside `reset`, nothing was started and the games that ran
    /// before the call stay.
    Setup { game: u64, error: SetupError },
    /// Row `row`'s game could not be encoded. Games had moved: the environment holds no games
    /// until `reset`. No game within the turn limit reaches it.
    Encode { row: usize, game: u64, error: EncodeError },
    /// `step` with no games: before the first `reset`, or after a `step` that failed once games
    /// had moved.
    NotReset,
}

/// A game that ended in the last `step`, with its final state, for a developer and for tests.
#[derive(Clone, Copy, Debug)]
pub struct Ended {
    pub row: usize,
    pub game: u64,
    pub state: State,
    /// The game passed the turn limit; its state is the first decision past it.
    pub limit: bool,
}

/// A position for `VecEnv::place`: the game of `state`, whose kinds are `kinds`, goes into row `row`
/// with its hidden cards and its chance outcomes from `seed`.
#[derive(Clone, Copy)]
pub struct Placed<'a> {
    pub row: usize,
    pub state: &'a State,
    pub kinds: &'a Kinds,
    pub seed: u64,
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

/// Each game's kingdom drawn from a list, every entry equally likely.
pub struct ListedKingdoms(Vec<Kingdom>);

impl ListedKingdoms {
    /// `None` for an empty list, which has nothing to draw.
    pub fn new(list: Vec<Kingdom>) -> Option<Self> {
        (!list.is_empty()).then_some(Self(list))
    }
}

impl KingdomRule for ListedKingdoms {
    fn generate(&self, rng: &mut Rng) -> Result<Kingdom, SetupError> {
        Ok(self.0[rng.below(self.0.len() as u32) as usize])
    }
}

/// The kingdom cards a game of the batch environment can have today: each one alone makes a
/// kingdom that setup accepts and whose observations a row can say (`encode::check_setup`, which
/// refuses Druid, Werewolf and the cards on a mat or set aside). A Liaison is none of them: a game
/// with one has an Ally, which a kingdom of piles alone does not name. Nor is an Omen, for its Prophecy.
pub fn accepted_kingdom_cards() -> Vec<CardId> {
    (0..CARD_COUNT as u16)
        .filter_map(|n| match Choice::from_index(Choice::FIRST_CARD + n) {
            Some(Choice::Card(c)) => Some(c),
            _ => None,
        })
        .filter(|c| {
            let start = |k: Kingdom| k.start(Rules::default(), &mut Rng::new(0));
            let game = Kingdom::from_names(&[c.name()], &[]).and_then(start);
            game.is_ok_and(|s| encode::check_setup(&s.observe(Player::P0)).is_ok())
        })
        .collect()
}

/// Ten kingdom cards at random from `accepted_kingdom_cards`, each set of ten equally likely.
pub fn random_kingdoms() -> UniformKingdom {
    UniformKingdom { pool: accepted_kingdom_cards() }
}

/// What `actor_row` wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Written {
    /// The deciding player, whose observation the row is.
    pub actor: Player,
    /// The turn number of the observation.
    pub turn: u16,
    /// The choices the row lists, built from the observation's legal list, not from the row.
    pub offered: Offered,
}

/// Writes the observation of the player deciding in `state`, at that decision, into `obs`
/// (`encode::LEN` entries) and its legal choices into `mask` (`Choice::SPACE` entries): the
/// mask marks the choices the observation lists. Every row `VecEnv` writes and the single-game
/// handle's `legal_mask` go through it; the handle's `observe` encodes the viewer its caller
/// names. `Ok(None)`, writing nothing, when the game is over.
pub fn actor_row(
    state: &State,
    kinds: &Kinds,
    obs: &mut [i16],
    mask: &mut [bool],
) -> Result<Option<Written>, EncodeError> {
    let Some(d) = state.decision() else { return Ok(None) };
    let view = state.observe(d.actor);
    encode::encode(&view, kinds, obs)?;
    let legal = view.legal().expect("the deciding player's observation lists its legal choices");
    mask.fill(false);
    for c in legal.as_slice() {
        mask[c.index() as usize] = true;
    }
    Ok(Some(Written { actor: d.actor, turn: view.turn_number(), offered: Offered::of(&legal) }))
}

/// By seat: 1 for the winner, -1 for the loser, 0 for both on a tie, by the winner `r` names. For a
/// game the rules ended that is most points, then fewer turns, else shared (Dominion2nd p.6); for a
/// cut game see `cut_result`.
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

/// The result of a game cut at the turn limit, `state` being the first decision past it. The rules
/// did not end that game, so only the engine's points decide it: level points are a tie, and the
/// number of turns has no say, at every limit and whatever turn the cut falls in.
pub fn cut_result(state: &State) -> GameResult {
    let r = score(state);
    let winner = match r.vp[0].cmp(&r.vp[1]) {
        Ordering::Greater => Some(Player::P0),
        Ordering::Less => Some(Player::P1),
        Ordering::Equal => None,
    };
    GameResult { winner, ..r }
}

/// How the game in a row stands after a step.
enum After {
    /// At a decision within the turn limit; the row is written.
    Decide(Written),
    /// Over by its own rules.
    Over(GameResult),
    /// At a decision past the turn limit.
    Limit,
}

impl fmt::Display for BatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BatchError::Illegal { row, game, action } => {
                write!(f, "row {row} (game {game}): action {action} is not legal there")
            }
            BatchError::Shape { what, expected, got } => write!(f, "{what}: {got} entries where {expected} are needed"),
            BatchError::TurnLimit { got } => write!(f, "turn limit {got} is outside 1..={MAX_TURN_LIMIT}"),
            BatchError::Place { row, why } => write!(f, "row {row}: {why}"),
            BatchError::Setup { game, .. } => write!(f, "game {game} could not be set up; reset before stepping"),
            BatchError::Encode { row, game, error } => {
                write!(f, "row {row} (game {game}): {error}; reset before stepping")
            }
            BatchError::NotReset => write!(f, "no games are running: call reset first"),
        }
    }
}

impl VecEnv {
    /// `n` games stepped together. `rules` applies to every game, `rule` chooses each game's
    /// kingdom. A game whose turn number passes `turn_limit` after a step ends there. No game
    /// starts before `reset`.
    pub fn new(
        n: usize,
        seed: u64,
        rules: Rules,
        rule: Box<dyn KingdomRule + Send + Sync>,
        turn_limit: u16,
    ) -> Result<VecEnv, BatchError> {
        if n == 0 {
            return Err(BatchError::Shape { what: "games", expected: 1, got: 0 });
        }
        if !turn_limit_ok(turn_limit) {
            return Err(BatchError::TurnLimit { got: turn_limit });
        }
        Ok(VecEnv {
            rows: Vec::new(),
            n,
            rule,
            rules,
            turn_limit,
            seed,
            next_game: 0,
            next_placed: FIRST_PLACED_GAME,
            ended: Vec::new(),
            timing: Timing::default(),
        })
    }

    /// Games stepped together, one per row.
    pub fn rows(&self) -> usize {
        self.n
    }

    pub fn turn_limit(&self) -> u16 {
        self.turn_limit
    }

    fn start(&self, game: u64) -> Result<Row, BatchError> {
        let s = game_seeds(self.seed, game);
        let setup = |error| BatchError::Setup { game, error };
        let kingdom = self.rule.generate(&mut Rng::new(s.kingdom)).map_err(setup)?;
        let mut chance = Rng::new(s.chance);
        let state = kingdom.start(self.rules, &mut chance).map_err(setup)?;
        encode::check_setup(&state.observe(Player::P0)).map_err(setup)?;
        let kinds = Kinds::of(&state.observe(Player::P0));
        Ok(Row { state, chance, kinds, game, seat_a: s.seat_a, offered: Offered::NONE })
    }

    /// Starts games 0 to n - 1 of the seed stream, the same games every time, and writes their
    /// first decisions. On `Shape` or `Setup` nothing was started or written and the games in the
    /// rows before the call stay. On `Encode` the new games had started: the environment holds no
    /// games until the next `reset`.
    pub fn reset(&mut self, out: &mut Buffers<'_>) -> Result<(), BatchError> {
        out.check(self.n)?;
        let t = Instant::now();
        let rows = (0..self.n as u64).map(|g| self.start(g)).collect::<Result<_, _>>()?;
        self.rows = rows;
        self.timing.start_ns += t.elapsed().as_nanos() as u64;
        self.timing.games_started += self.n as u64;
        self.next_game = self.n as u64;
        self.next_placed = FIRST_PLACED_GAME;
        self.ended.clear();
        let t = Instant::now();
        let written = (0..self.n).try_for_each(|i| {
            out.done[i] = false;
            out.ended_limit[i] = false;
            out.score[2 * i..2 * i + 2].fill(0);
            out.outcome[2 * i..2 * i + 2].fill(0);
            out.ended_game[i] = 0;
            out.ended_seat_a[i] = 0;
            clear_ended_supply(out, i);
            self.write_new(i, out)
        });
        self.timing.rows_written += self.n as u64;
        self.timing.write_ns += t.elapsed().as_nanos() as u64;
        written.inspect_err(|_| self.rows.clear())
    }

    /// Applies `actions[i]` (a `Choice::index`) to the game in row `i`, runs each game to its
    /// next decision, ends the games that are over or whose turn number passed the turn limit,
    /// replaces them with the next games of the seed stream, and writes every row. Every action
    /// is checked before any game moves: on `Illegal`, `Shape` or `NotReset` nothing changed.
    /// On `Setup` or `Encode` games had moved, and the environment holds no games until `reset`.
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
        for (row, &action) in self.rows.iter_mut().zip(actions) {
            let c = Choice::from_index(action).expect("an offered index names a choice");
            row.state.step(c, &mut row.chance).expect("an offered choice is legal");
        }
        self.timing.engine_ns += t.elapsed().as_nanos() as u64;
        self.timing.steps += 1;
        let t = Instant::now();
        let before = self.timing.start_ns;
        let written = (0..self.n).try_for_each(|i| self.write_stepped(i, out));
        self.timing.rows_written += self.n as u64;
        self.timing.write_ns += (t.elapsed().as_nanos() as u64).saturating_sub(self.timing.start_ns - before);
        written.inspect_err(|_| self.rows.clear())
    }

    /// Puts each position into its row in place of the game there, which is dropped without a
    /// result, and writes that row's `obs`, `mask`, `seat`, `seat_a` and `game`. Every other entry
    /// of `out` stays, the results of the last `step` in the same rows included. The cards the
    /// deciding player cannot place are dealt again from that player's observation, and the
    /// chance source goes on from there: what `Observation::determinize` and an `Rng` of `seed` give.
    /// The games are numbered from `FIRST_PLACED_GAME` in the order of `placed`, and
    /// `game_seeds` gives their `seat_a`. On `NotReset`, `Shape` or `Place` nothing changed; on
    /// `Encode` the environment holds no games until `reset`.
    pub fn place(&mut self, placed: &[Placed<'_>], out: &mut Buffers<'_>) -> Result<(), BatchError> {
        if self.rows.is_empty() {
            return Err(BatchError::NotReset);
        }
        out.check(self.n)?;
        let mut named = vec![false; self.n];
        for p in placed {
            let why = if p.row >= self.n {
                "no such row"
            } else if std::mem::replace(&mut named[p.row], true) {
                "named twice"
            } else if p.state.decision().is_none() {
                "the position is of a game that is over"
            } else if p.state.turn.number > self.turn_limit {
                "the position is past the turn limit of the environment"
            } else if p.state.rules != self.rules {
                "the position's game and the environment differ in auto_single"
            } else {
                continue;
            };
            return Err(BatchError::Place { row: p.row, why });
        }
        let t = Instant::now();
        for p in placed {
            let actor = p.state.decision().expect("checked above").actor;
            let mut chance = Rng::new(p.seed);
            let state = p.state.observe(actor).determinize(&mut chance);
            let game = self.next_placed;
            self.next_placed += 1;
            let seat_a = game_seeds(self.seed, game).seat_a;
            self.rows[p.row] = Row { state, chance, kinds: *p.kinds, game, seat_a, offered: Offered::NONE };
        }
        self.timing.games_started += placed.len() as u64;
        self.timing.start_ns += t.elapsed().as_nanos() as u64;
        let t = Instant::now();
        let written = placed.iter().try_for_each(|p| self.write_new(p.row, out));
        self.timing.rows_written += placed.len() as u64;
        self.timing.write_ns += t.elapsed().as_nanos() as u64;
        written.inspect_err(|_| self.rows.clear())
    }

    /// Writes row `i` after a step: its game's next decision, or the end of its game and the
    /// first decision of the next game of the seed stream.
    fn write_stepped(&mut self, i: usize, out: &mut Buffers<'_>) -> Result<(), BatchError> {
        let row = &self.rows[i];
        let (obs, mask) = row_slices(out, i);
        let encoded = |error| BatchError::Encode { row: i, game: row.game, error };
        let after = match actor_row(&row.state, &row.kinds, obs, mask).map_err(encoded)? {
            Some(w) if w.turn <= self.turn_limit => After::Decide(w),
            Some(_) => After::Limit,
            None => After::Over(row.state.status().over().expect("a game with no decision is over")),
        };
        let (result, limit) = match after {
            After::Decide(w) => {
                out.done[i] = false;
                out.ended_limit[i] = false;
                out.score[2 * i..2 * i + 2].fill(0);
                out.outcome[2 * i..2 * i + 2].fill(0);
                out.ended_game[i] = 0;
                out.ended_seat_a[i] = 0;
                clear_ended_supply(out, i);
                self.mark(i, w, out);
                return Ok(());
            }
            After::Over(r) => (r, false),
            After::Limit => (cut_result(&row.state), true),
        };
        let row = &self.rows[i];
        out.done[i] = true;
        out.ended_limit[i] = limit;
        out.score[2 * i..2 * i + 2].copy_from_slice(&result.vp);
        out.outcome[2 * i..2 * i + 2].copy_from_slice(&outcome(&result));
        out.ended_game[i] = row.game;
        out.ended_seat_a[i] = row.seat_a.index() as u8;
        write_ended_supply(&row.state, &row.kinds, out, i);
        self.ended.push(Ended { row: i, game: row.game, state: row.state, limit });
        let t = Instant::now();
        self.rows[i] = self.start(self.next_game)?;
        self.next_game += 1;
        self.timing.games_started += 1;
        self.timing.start_ns += t.elapsed().as_nanos() as u64;
        self.write_new(i, out)
    }

    /// Writes the first decision of the game just started or placed in row `i`. The turn limit is checked
    /// after steps, so a game's first decision is shown whatever its turn number.
    fn write_new(&mut self, i: usize, out: &mut Buffers<'_>) -> Result<(), BatchError> {
        let row = &self.rows[i];
        let (obs, mask) = row_slices(out, i);
        let w = actor_row(&row.state, &row.kinds, obs, mask)
            .map_err(|error| BatchError::Encode { row: i, game: row.game, error })?
            .expect("a game starts at a decision");
        self.mark(i, w, out);
        Ok(())
    }

    fn mark(&mut self, i: usize, w: Written, out: &mut Buffers<'_>) {
        let row = &mut self.rows[i];
        row.offered = w.offered;
        out.seat[i] = w.actor.index() as u8;
        out.seat_a[i] = row.seat_a.index() as u8;
        out.game[i] = row.game;
    }

    /// The true state of the game in row `i`, hidden cards and all: for a developer, and to copy
    /// a training position into a search. Never a policy's input. `None` when no game runs in
    /// row `i` (before `reset`, after a failed `step`, or `i` past the rows).
    pub fn state(&self, i: usize) -> Option<&State> {
        self.rows.get(i).map(|r| &r.state)
    }

    /// The kinds of the game in row `i`, for encoding its observations elsewhere; `None` as for
    /// `state`.
    pub fn kinds(&self, i: usize) -> Option<&Kinds> {
        self.rows.get(i).map(|r| &r.kinds)
    }

    /// The games that ended in the last `step`, with their final states.
    pub fn ended(&self) -> &[Ended] {
        &self.ended
    }

    pub fn timing(&self) -> Timing {
        self.timing
    }
}

fn ended_slices<'b>(out: &'b mut Buffers<'_>, i: usize) -> [&'b mut [i16]; 3] {
    let at = i * encode::KINDS..(i + 1) * encode::KINDS;
    [&mut out.ended_card[at.clone()], &mut out.ended_supply[at.clone()], &mut out.ended_trash[at]]
}

fn clear_ended_supply(out: &mut Buffers<'_>, i: usize) {
    let [card, supply, trash] = ended_slices(out, i);
    card.fill(-1);
    supply.fill(0);
    trash.fill(0);
}

/// The Supply and the trash are public, so either player's observation gives the same counts.
fn write_ended_supply(state: &State, kinds: &Kinds, out: &mut Buffers<'_>, i: usize) {
    clear_ended_supply(out, i);
    let view = state.observe(Player::P0);
    let [card, supply, trash] = ended_slices(out, i);
    for (((card, supply), trash), &c) in card.iter_mut().zip(supply).zip(trash).zip(kinds.as_slice()) {
        *card = c.index() as i16;
        *supply = i16::from(view.known(Zone::Supply, c));
        *trash = i16::from(view.known(Zone::Trash, c));
    }
}

fn row_slices<'b>(out: &'b mut Buffers<'_>, i: usize) -> (&'b mut [i16], &'b mut [bool]) {
    let (len, space) = (encode::LEN, Choice::SPACE);
    (&mut out.obs[i * len..(i + 1) * len], &mut out.mask[i * space..(i + 1) * space])
}

/// The checks behind the design document's claims, driven through the public API only. Each
/// returns counts and the first failure; `examples/batch.rs check` runs them at full size and
/// the unit tests at a small one.
pub mod check {
    use std::collections::HashMap;
    use std::fmt;

    use super::{actor_row, game_seeds, outcome, Buffers, VecEnv, DEFAULT_TURN_LIMIT};
    use crate::chance::{Chance, DrawEvent, DrawPick, FateDeck, Rng};
    use crate::decision::{Choice, Decision};
    use crate::encode::{self, Decoded, Kinds};
    use crate::ids::{id, info, CardId, Class, Player, Types};
    use crate::observe::{Observation, Zone};
    use crate::selfcheck::{self, choose, random_kingdom_of, random_kingdom_with, split_pool, with_ways, Agent};
    use crate::setup::{Kingdom, KingdomRule, SetupError, UniformKingdom};
    use crate::state::{Rules, State};
    use crate::turn::TurnKind;

    const P0: Player = Player::P0;
    const P1: Player = Player::P1;
    /// Decisions after which a check gives up on a game. A turn that never ends reaches it.
    const DECISION_CAP: u32 = 100_000;
    /// The share of `lossless`'s games, in percent, that may be cut at the turn limit. The
    /// measurement it rests on is in docs/research/capped-games.md.
    pub const MAX_LIMITED_PERCENT: u64 = 2;

    /// Where `lossless` stops a game that has not ended.
    #[derive(Clone, Copy, Debug)]
    pub struct Limits {
        /// A game whose turn number passes this is `limited`, as in `VecEnv`.
        pub turns: u16,
        /// A game that reaches this many decisions is `capped`, a failure.
        pub decisions: u32,
    }

    impl Default for Limits {
        fn default() -> Limits {
            Limits { turns: DEFAULT_TURN_LIMIT, decisions: DECISION_CAP }
        }
    }

    /// Calls per row per game waited for, after which a check that waits for games to end stops
    /// and fails. A game of random play ends within a few thousand decisions, so only a game that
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

    /// The kingdom cards of `pool`, ten at random per game, those a row has no field for too:
    /// `encode::check_setup` is what refuses them. Over
    /// `selfcheck::BASE_SET` it draws, seed for seed, the kingdoms `random_kingdoms` drew while
    /// setup accepted those 26 cards alone.
    pub fn pool_kingdoms(pool: &[&str]) -> PoolKingdoms {
        let (cards, ways) = split_pool(pool);
        let mut piles: Vec<CardId> = cards.iter().map(|n| CardId::by_name(n).expect("a card")).collect();
        piles.sort();
        PoolKingdoms {
            piles: UniformKingdom { pool: piles },
            cards: cards.into_iter().map(String::from).collect(),
            ways: ways.into_iter().map(String::from).collect(),
        }
    }

    /// Kingdoms drawn from a pool before `pool_refusal` gives up on meeting each of its cards.
    const POOL_DRAWS: u32 = 10_000;

    /// Why `accepts` refuses the pool: its first refusal among kingdoms drawn from the pool until
    /// each card and landscape of it was in one.
    fn pool_refusal(pool: &[&str], accepts: &Accepts) -> Option<SetupError> {
        let mut rule = pool_kingdoms(pool);
        // Every card of the pool, refused ones too: the rule of a game leaves those out.
        rule.piles.pool = split_pool(pool).0.iter().filter_map(|n| CardId::by_name(n)).collect();
        let mut rng = Rng::new(0);
        let mut unseen = pool.to_vec();
        for _ in 0..POOL_DRAWS {
            let s = rule.generate(&mut rng).and_then(|k| k.start(Rules::default(), &mut rng));
            let obs = s.expect("a kingdom of the pool").observe(P0);
            if let Err(e) = accepts(&obs) {
                return Some(e);
            }
            unseen.retain(|&n| {
                let c = CardId::by_name(n).expect("a card");
                obs.known(Zone::Supply, c) == 0 && !obs.landscapes().contains(&c)
            });
            if unseen.is_empty() {
                return None;
            }
        }
        panic!("{POOL_DRAWS} kingdoms of the pool have none with {unseen:?}")
    }

    /// The check of a game's first observation at setup, as `encode::check_setup` makes it.
    pub type Accepts = dyn Fn(&Observation) -> Result<(), SetupError>;

    /// Every card setup accepts (`selfcheck::EVERY_CARD`) less the ones `accepts` refuses in a game
    /// that holds them, and the refusals: computed, so that a card added to the engine is in it.
    pub fn full_pool(accepts: &Accepts) -> (Vec<&'static str>, Vec<SetupError>) {
        let mut pool = selfcheck::EVERY_CARD.to_vec();
        let mut refused = Vec::new();
        while let Some(e) = pool_refusal(&pool, accepts) {
            let SetupError::NotEncoded { card, .. } = e else { panic!("a refusal that names no card: {e:?}") };
            let before = pool.len();
            pool.retain(|&n| n != card.name());
            let has =
                |pool: &[&str], t: Types| pool.iter().any(|n| CardId::by_name(n).is_some_and(|c| info(c).types.has(t)));
            // An Ally is in a game only with a Liaison, and a Prophecy only with an Omen.
            for (card, landscape) in [(Types::LIAISON, Types::ALLY), (Types::OMEN, Types::PROPHECY)] {
                if !has(&pool, card) {
                    pool.retain(|&n| !has(&[n], landscape));
                }
            }
            assert!(pool.len() < before, "{e:?} names a card outside the pool");
            refused.push(e);
        }
        (pool, refused)
    }

    /// The kingdoms of `pool_kingdoms`: ten piles as `UniformKingdom` draws them, then, when the
    /// pool names landscapes, the Way and the Event as `selfcheck::random_kingdom_of` adds them.
    /// A pool without a landscape draws nothing more, so its games are the ones it played before
    /// the row carried landscapes.
    pub struct PoolKingdoms {
        piles: UniformKingdom,
        cards: Vec<String>,
        ways: Vec<String>,
    }

    impl KingdomRule for PoolKingdoms {
        fn generate(&self, rng: &mut Rng) -> Result<Kingdom, SetupError> {
            let piles = self.piles.generate(rng)?;
            let names: Vec<&str> = piles.piles().iter().map(|c| c.name()).collect();
            let cards: Vec<&str> = self.cards.iter().map(String::as_str).collect();
            let ways: Vec<&str> = self.ways.iter().map(String::as_str).collect();
            Ok(with_ways(rng, &names, &cards, &ways))
        }
    }

    /// `cards` in every game and the rest of ten from `pool`, each set equally likely, then the
    /// pool's landscapes as `pool_kingdoms` adds them: the games
    /// of a check that must reach the turns those cards make (Possession, Outpost), which a
    /// kingdom drawn from the whole pool seldom holds.
    pub struct WithCards {
        pub pool: &'static [&'static str],
        pub cards: &'static [&'static str],
    }

    impl KingdomRule for WithCards {
        fn generate(&self, rng: &mut Rng) -> Result<Kingdom, SetupError> {
            let (all, ways) = split_pool(self.pool);
            let mut names: Vec<&str> = all.iter().copied().filter(|n| !self.cards.contains(n)).collect();
            let n = (10 - self.cards.len()).min(names.len());
            for i in 0..n {
                let j = i + rng.below((names.len() - i) as u32) as usize;
                names.swap(i, j);
            }
            names.truncate(n);
            names.extend_from_slice(self.cards);
            Ok(with_ways(rng, &names, &all, &ways))
        }
    }

    /// The answer of a policy that reads its row: uniform over the mask, or the self-check's
    /// greedy agent on the decision the row names, with one answer in eight uniform so that
    /// every legal answer is tried.
    fn answer(agent: Agent, row: &[i16], mask: &[bool], s: &State, rng: &mut Rng) -> u16 {
        if agent == Agent::Uniform || rng.below(8) == 0 {
            return uniform(mask, rng);
        }
        let d: Decision = Decoded::new(row).decision().expect("a row at a decision");
        choose(Agent::Greedy, d, &s.legal(), rng).index()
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
        pub ended_limit: Vec<bool>,
        pub ended_card: Vec<i16>,
        pub ended_supply: Vec<i16>,
        pub ended_trash: Vec<i16>,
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
                ended_limit: vec![false; n],
                ended_card: vec![0; n * encode::KINDS],
                ended_supply: vec![0; n * encode::KINDS],
                ended_trash: vec![0; n * encode::KINDS],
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
                ended_limit: &mut self.ended_limit,
                ended_card: &mut self.ended_card,
                ended_supply: &mut self.ended_supply,
                ended_trash: &mut self.ended_trash,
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
            self.ended_limit.iter().for_each(|&v| fnv(h, v as u64));
            self.ended_card.iter().for_each(|&v| fnv(h, v as u16 as u64));
            self.ended_supply.iter().for_each(|&v| fnv(h, v as u16 as u64));
            self.ended_trash.iter().for_each(|&v| fnv(h, v as u16 as u64));
        }
    }

    /// Losslessness: every reader of every observation equals its value rebuilt from the row.
    #[derive(Clone, Debug, Default)]
    pub struct Lossless {
        pub games: u64,
        /// Games given up on without an end: a failure.
        pub capped: u64,
        /// Games cut at the turn limit.
        pub limited: u64,
        /// Games that began a turn after their end (`supply_ended`): a failure.
        pub past_end: u64,
        /// Observations of the deciding player at its decision.
        pub own: u64,
        /// Observations of the other player at the same decisions.
        pub other: u64,
        /// Observations of either player after the end.
        pub over: u64,
        pub differences: u64,
        /// Observations taken in a possessed turn, and in an Outpost turn.
        pub possessed_turn: u64,
        pub outpost_turn: u64,
        /// Observations whose `Zone::PossessedTrash` holds cards.
        pub possessed_trash: u64,
        /// Observations in which a player holds Debt, the game has Way of the Mouse's card, or a
        /// player has bought Inheritance: the cases the landscape fields carry.
        pub debt: u64,
        pub mouse: u64,
        pub inherited: u64,
        /// Observations whose `unreached` is not 0; the row has no field for it, and it is 0 in
        /// every game of the cards setup accepts, so any is a failure.
        pub unreached: u64,
        pub first: Option<String>,
    }

    impl Lossless {
        /// Adds the counts of a later range of games; the first difference stays the earliest.
        fn absorb(&mut self, later: Lossless) {
            let Lossless {
                games: _,
                capped,
                limited,
                past_end,
                own,
                other,
                over,
                differences,
                possessed_turn,
                outpost_turn,
                possessed_trash,
                debt,
                mouse,
                inherited,
                unreached,
                first,
            } = later;
            self.capped += capped;
            self.limited += limited;
            self.past_end += past_end;
            self.own += own;
            self.other += other;
            self.over += over;
            self.differences += differences;
            self.possessed_turn += possessed_turn;
            self.outpost_turn += outpost_turn;
            self.possessed_trash += possessed_trash;
            self.debt += debt;
            self.mouse += mouse;
            self.inherited += inherited;
            self.unreached += unreached;
            self.first = self.first.take().or(first);
        }

        pub fn failed(&self) -> bool {
            let too_many_limited = self.limited * 100 > self.games * MAX_LIMITED_PERCENT;
            self.differences > 0 || self.capped > 0 || self.unreached > 0 || self.past_end > 0 || too_many_limited
        }
    }

    impl fmt::Display for Lossless {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(
                f,
                "lossless games={} capped={} limited={} past_end={} own={} other={} over={} differences={}",
                self.games, self.capped, self.limited, self.past_end, self.own, self.other, self.over, self.differences
            )?;
            write!(
                f,
                "\nlossless_turns possessed_turn={} outpost_turn={} possessed_trash={} unreached={}",
                self.possessed_turn, self.outpost_turn, self.possessed_trash, self.unreached
            )?;
            write!(f, "\nlossless_landscapes debt={} mouse={} inherited={}", self.debt, self.mouse, self.inherited)?;
            if let Some(e) = &self.first {
                write!(f, "\nfirst_difference {e}")?;
            }
            Ok(())
        }
    }

    /// Random games over random kingdoms of `pool`, `Rules::auto_single` on in even games and off
    /// in odd ones. Games 0 and 1 of every four draw from the whole pool and choose uniformly;
    /// games 2 and 3 hold Possession, when the pool has it, and the greedy agent plays them, so
    /// that possessed turns occur. At every decision both players' observations are encoded and
    /// compared with the row, and both again after the end. A game stops at `limits` when it has
    /// not ended, and at the first decision of a turn that began after its end. Over
    /// `selfcheck::BASE_SET` these are the games the check played before the probe cards ran.
    pub fn lossless(games: u64, seed: u64, pool: &[&str], limits: Limits) -> Lossless {
        let threads = crate::par::threads();
        let mut r = Lossless { games, ..Lossless::default() };
        for part in crate::par::map(&crate::par::ranges(games, threads), threads, |range| {
            lossless_range(range, seed, pool, limits)
        }) {
            r.absorb(part);
        }
        r
    }

    /// The kinds of the Supply's piles, from the first observation of a game, when none is empty.
    /// Every pile the engine sets up holds one kind.
    pub(super) fn supply_piles(first: &Observation) -> Vec<CardId> {
        let kinds = Kinds::of(first);
        let in_supply = |c: &CardId| info(*c).class != Class::NonSupply && first.known(Zone::Supply, *c) > 0;
        kinds.as_slice().iter().copied().filter(in_supply).collect()
    }

    /// Whether the piles say the game is over once the turn is (Dominion2nd p.6): no Province, or
    /// three empty piles. Read from the observation, not from the engine's own end test, so that a
    /// mistake in that test shows.
    pub(super) fn supply_ended(piles: &[CardId], view: &Observation) -> bool {
        let empty = |c: CardId| view.known(Zone::Supply, c) == 0;
        empty(id::PROVINCE) || piles.iter().filter(|&&c| empty(c)).count() >= 3
    }

    /// The games `range` of `lossless`, whose counts are the sum of its games' counts.
    fn lossless_range(range: std::ops::Range<u64>, seed: u64, pool: &[&str], limits: Limits) -> Lossless {
        let mut r = Lossless::default();
        let mut row = vec![0i16; encode::LEN];
        'games: for g in range {
            let mut pick = Rng::new(mix(seed ^ mix(g)));
            let mut chance = Rng::new(pick.next_u64());
            let greedy = g % 4 >= 2 && pool.contains(&"Possession");
            let kingdom = if greedy {
                random_kingdom_with(&mut pick, pool, "Possession")
            } else {
                random_kingdom_of(&mut pick, pool)
            };
            let rules = Rules { auto_single: g % 2 == 0 };
            let mut s = kingdom.start(rules, &mut chance).expect("a kingdom of the pool");
            let first = s.observe(P0);
            let kinds = Kinds::of(&first);
            let piles = supply_piles(&first);
            let (mut turn, mut decisions) = (first.turn_number(), 0);
            loop {
                let actor = s.decision().map(|d| d.actor);
                for viewer in [P0, P1] {
                    let view = s.observe(viewer);
                    if let Err(e) = encode::encode(&view, &kinds, &mut row) {
                        r.capped += 1;
                        r.first.get_or_insert_with(|| format!("game {g} decision {decisions}: {e}"));
                        continue 'games;
                    }
                    match actor {
                        None => r.over += 1,
                        Some(a) if a == viewer => r.own += 1,
                        Some(_) => r.other += 1,
                    }
                    r.possessed_turn += u64::from(s.turn.kind == TurnKind::Possessed);
                    r.outpost_turn += u64::from(s.turn.kind == TurnKind::Outpost);
                    let aside = [P0, P1].map(|p| view.size(Zone::PossessedTrash(p)));
                    r.possessed_trash += u64::from(aside != [0, 0]);
                    r.debt += u64::from([P0, P1].iter().any(|&p| view.debt(p) > 0));
                    r.mouse += u64::from(view.mouse().is_some());
                    r.inherited += u64::from([P0, P1].iter().any(|&p| view.inherited(p).is_some()));
                    if view.unreached() > 0 {
                        r.unreached += 1;
                        r.first.get_or_insert_with(|| format!("game {g} decision {decisions}: unreached fields"));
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
                // The piles are read where a new turn is first seen, not where they ran out: play
                // goes on to the end of that turn, and a Trait can refill a pile at its Clean-up.
                // No card of the pools gains one before the first decision of a turn.
                if s.turn.number != turn {
                    turn = s.turn.number;
                    if supply_ended(&piles, &s.observe(P0)) {
                        r.past_end += 1;
                        r.first.get_or_insert_with(|| format!("game {g}: turn {turn} began after the game's end"));
                        break;
                    }
                }
                // Both observations of the first decision past the limit are compared above, as
                // `VecEnv` encodes that decision's row before it cuts the game.
                if s.turn.number > limits.turns {
                    r.limited += 1;
                    break;
                }
                if decisions == limits.decisions {
                    r.capped += 1;
                    r.first.get_or_insert_with(|| format!("game {g}: no end within {decisions} decisions"));
                    break;
                }
                let legal = s.legal();
                let c = match s.decision() {
                    Some(d) if greedy => choose(Agent::Greedy, d, &legal, &mut pick),
                    _ => legal.as_slice()[pick.below(legal.len() as u32) as usize],
                };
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
        let w = actor_row(s, kinds, &mut obs, &mut mask).expect("fits the encoding")?;
        Some((w.actor, obs, mask))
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

    /// `sampled` pairs: random games over random kingdoms of `pool`; at about one decision in
    /// eight, the real state and a state dealt by `determinize` from the deciding player's
    /// observation. The two differ only in what that player cannot know, so `actor_row` must
    /// write the same bytes for both. `opening` pairs: one per game, two games of one kingdom
    /// whose first player's cards come from one stream and second player's from two.
    pub fn two_worlds(sampled: u64, opening: u64, seed: u64, pool: &[&str]) -> TwoWorlds {
        let mut r = TwoWorlds::default();
        let mut g = 0u64;
        while r.sampled < sampled {
            let mut pick = Rng::new(mix(seed ^ mix(g)));
            let mut chance = Rng::new(pick.next_u64());
            let mut deal = Rng::new(pick.next_u64());
            let kingdom = random_kingdom_of(&mut pick, pool);
            let mut s = kingdom.start(Rules { auto_single: g % 2 == 0 }, &mut chance).expect("a kingdom of the pool");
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
            let kingdom = random_kingdom_of(&mut pick, pool);
            let rules = Rules { auto_single: g % 2 == 0 };
            let shared = pick.next_u64();
            let mut one = PerPlayer { p0: Rng::new(shared), p1: Rng::new(pick.next_u64()) };
            let mut two = PerPlayer { p0: Rng::new(shared), p1: Rng::new(pick.next_u64()) };
            let a = kingdom.start(rules, &mut one).expect("a kingdom of the pool");
            let b = kingdom.start(rules, &mut two).expect("a kingdom of the pool");
            r.opening += 1;
            compare(&mut r, &|| format!("opening {g}"), &a, &b, &Kinds::of(&a.observe(P0)));
        }
        r
    }

    /// No hidden information in the rows of possessed turns and after them.
    #[derive(Clone, Debug, Default)]
    pub struct PossessedWorlds {
        pub games: u64,
        /// Pairs taken at a decision of a possessed turn, where the possessor decides.
        pub possessor: u64,
        /// Pairs taken at a later decision of a player who was possessed earlier in the game.
        pub possessed_later: u64,
        pub worlds: TwoWorlds,
    }

    impl PossessedWorlds {
        pub fn failed(&self) -> bool {
            self.worlds.rows_equal != self.possessor + self.possessed_later
        }
    }

    impl fmt::Display for PossessedWorlds {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            let w = &self.worlds;
            write!(
                f,
                "possessed_worlds games={} possessor={} possessed_later={} states_differ={} rows_equal={}",
                self.games, self.possessor, self.possessed_later, w.states_differ, w.rows_equal
            )?;
            if let Some(e) = &w.first_failure {
                write!(f, "\nfirst_failure {e}")?;
            }
            Ok(())
        }
    }

    /// `pairs` pairs, half of them in possessed turns, the other half later: games of kingdoms
    /// with Possession from `pool`, played by the greedy agent, which buys and plays it. At about
    /// one decision in two of a possessed turn (the possessor decides) and one in four of a
    /// player possessed earlier in the game, the real state and a state dealt by `determinize`
    /// from the deciding player's observation: `actor_row` must write the same bytes for both.
    /// The possessor sees the possessed player's hand and not that player's discard pile or
    /// unseen deck, so those differ between the two. An empty report for a pool without
    /// Possession.
    pub fn possessed_worlds(pairs: u64, seed: u64, pool: &[&str]) -> PossessedWorlds {
        let mut r = PossessedWorlds::default();
        if !pool.contains(&"Possession") {
            return r;
        }
        let half = pairs / 2;
        let mut g = 0u64;
        while (r.possessor < half || r.possessed_later < pairs - half) && g < pairs.max(1) * 100 {
            let mut pick = Rng::new(mix(seed ^ mix(g) ^ 0x9055));
            let mut chance = Rng::new(pick.next_u64());
            let mut deal = Rng::new(pick.next_u64());
            let kingdom = random_kingdom_with(&mut pick, pool, "Possession");
            let mut s = kingdom.start(Rules { auto_single: g % 2 == 0 }, &mut chance).expect("a kingdom of the pool");
            let kinds = Kinds::of(&s.observe(P0));
            let mut was_possessed = [false; 2];
            r.games += 1;
            let mut decisions = 0;
            while let Some(d) = s.decision() {
                if s.turn.number > 400 {
                    break;
                }
                let inside = s.turn.kind == TurnKind::Possessed;
                if inside {
                    was_possessed[s.turn.player.index()] = true;
                }
                let possessor = inside && d.actor == s.turn.controller && r.possessor < half;
                let later = !inside && was_possessed[d.actor.index()] && r.possessed_later < pairs - half;
                if (possessor && pick.below(2) == 0) || (later && pick.below(4) == 0) {
                    let sample = s.observe(d.actor).determinize(&mut deal);
                    if possessor {
                        r.possessor += 1;
                    } else {
                        r.possessed_later += 1;
                    }
                    let what = || format!("game {g} decision {decisions} turn {} possessed {inside}", s.turn.number);
                    compare(&mut r.worlds, &what, &s, &sample, &kinds);
                }
                let c = choose(Agent::Greedy, d, &s.legal(), &mut pick);
                s.step(c, &mut chance).expect("legal");
                decisions += 1;
            }
            g += 1;
        }
        r.worlds.sampled = r.possessor + r.possessed_later;
        r
    }

    /// Every row a `VecEnv` writes is the observation of the player deciding in that row's game.
    #[derive(Clone, Debug, Default)]
    pub struct ActorRows {
        pub rows: u64,
        pub done: u64,
        pub mismatches: u64,
        /// The done rows whose game was cut at the turn limit.
        pub limited: u64,
        /// Rows written in a possessed turn, all of them the possessor's.
        pub possessed: u64,
        /// Rows written in an Outpost turn.
        pub outpost: u64,
        /// Rows whose deciding player is not the turn's player: a possessed turn, an attack, a
        /// reaction.
        pub actor_not_turn_player: u64,
        pub first: Option<String>,
    }

    impl fmt::Display for ActorRows {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(
                f,
                "actor_rows rows={} done={} limited={} mismatches={}",
                self.rows, self.done, self.limited, self.mismatches
            )?;
            write!(
                f,
                "\nactor_rows_turns possessed={} outpost={} actor_not_turn_player={}",
                self.possessed, self.outpost, self.actor_not_turn_player
            )?;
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

    /// Steps `n` games of kingdoms from `rule` `steps` times, `agent` answering from each row
    /// (`Agent::Uniform` reads the mask alone). After every call, each row must name the deciding
    /// player of its game as viewer and as seat, equal a fresh `actor_row` of the game's state
    /// and the encoding of that player's observation, mark exactly the game's legal choices, and,
    /// where `done`, carry the results of the game that ended in it: for a game cut at `turn_limit`,
    /// past which no row shows a game, the mark `ended_limit`, the points the self-check's own
    /// recount of the cards gives and the outcome those points alone give. In a possessed turn the
    /// deciding player is the possessor, so the row is the possessor's.
    pub fn actor_rows(
        n: usize,
        steps: u64,
        seed: u64,
        rule: Box<dyn KingdomRule + Send + Sync>,
        agent: Agent,
        turn_limit: u16,
    ) -> ActorRows {
        let mut r = ActorRows::default();
        let mut env = VecEnv::new(n, seed, Rules::default(), rule, turn_limit).expect("n > 0, a limit in range");
        let mut a = Arrays::new(n);
        env.reset(&mut a.buffers()).expect("the kingdoms set up");
        let mut pick = Rng::new(mix(seed));
        let mut view = vec![0i16; encode::LEN];
        for step in 0..=steps {
            if step > 0 {
                let actions: Vec<u16> = (0..n)
                    .map(|i| answer(agent, a.obs(i), a.mask(i), env.state(i).expect("a game"), &mut pick))
                    .collect();
                env.step(&actions, &mut a.buffers()).expect("answers from the masks");
            }
            for i in 0..n {
                r.rows += 1;
                let s = env.state(i).expect("a game in every row");
                let actor = s.decision().expect("a row's game is at a decision").actor;
                r.possessed += u64::from(s.turn.kind == TurnKind::Possessed);
                r.outpost += u64::from(s.turn.kind == TurnKind::Outpost);
                r.actor_not_turn_player += u64::from(actor != s.turn.player);
                let row = Decoded::new(a.obs(i));
                if row.viewer() != actor || a.seat[i] != actor.index() as u8 || row.decision() != s.decision() {
                    let e =
                        format!("step {step} row {i}: viewer {:?} seat {} actor {actor:?}", row.viewer(), a.seat[i]);
                    fail(&mut r, e);
                }
                let kinds = env.kinds(i).expect("a game");
                let fresh = rows_of(s, kinds).expect("at a decision");
                if fresh.1 != a.obs(i) || fresh.2 != a.mask(i) {
                    fail(&mut r, format!("step {step} row {i}: the row is not its game's actor_row"));
                }
                encode::encode(&s.observe(actor), kinds, &mut view).expect("fits");
                if view != a.obs(i) {
                    fail(&mut r, format!("step {step} row {i}: the row is not the deciding player's observation"));
                }
                let (mut card, mut supply) = (vec![-1i16; encode::KINDS], vec![0i16; encode::KINDS]);
                let mut trash = vec![0i16; encode::KINDS];
                if let Some(e) = env.ended().iter().find(|e| e.row == i) {
                    let last = e.state.observe(P0);
                    for (j, &c) in Kinds::of(&last).as_slice().iter().enumerate() {
                        card[j] = c.index() as i16;
                        supply[j] = i16::from(last.known(Zone::Supply, c));
                        trash[j] = i16::from(last.known(Zone::Trash, c));
                    }
                }
                let at = i * encode::KINDS..(i + 1) * encode::KINDS;
                let supplied = a.ended_card[at.clone()] == card[..] && a.ended_supply[at.clone()] == supply[..];
                if !supplied || a.ended_trash[at] != trash[..] {
                    fail(&mut r, format!("step {step} row {i}: not the final Supply and trash of the game that ended"));
                }
                let mut legal = vec![false; Choice::SPACE];
                s.legal().as_slice().iter().for_each(|c| legal[c.index() as usize] = true);
                if legal != a.mask(i) {
                    fail(&mut r, format!("step {step} row {i}: the mask is not the game's legal choices"));
                }
                if s.turn.number > turn_limit {
                    fail(&mut r, format!("step {step} row {i}: a row past the turn limit, turn {}", s.turn.number));
                }
                if a.ended_limit[i] && !a.done[i] {
                    fail(&mut r, format!("step {step} row {i}: ended_limit on a row that is not done"));
                }
                if a.done[i] {
                    r.done += 1;
                    let ended = env.ended().iter().find(|e| e.row == i);
                    r.limited += u64::from(ended.is_some_and(|e| e.limit));
                    let ok = ended.is_some_and(|e| {
                        let (score, won) = match (e.limit, e.state.status().over()) {
                            (false, Some(res)) => (res.vp, outcome(&res)),
                            (true, None) if e.state.turn.number > turn_limit => {
                                let vp = selfcheck::recount(&e.state);
                                let lead = (vp[0] - vp[1]).signum() as i8;
                                (vp, [lead, -lead])
                            }
                            _ => return false,
                        };
                        a.ended_limit[i] == e.limit
                            && a.ended_game[i] == e.game
                            && a.ended_seat_a[i] == game_seeds(seed, e.game).seat_a.index() as u8
                            && a.game[i] > e.game
                            && a.score[2 * i..2 * i + 2] == score
                            && a.outcome[2 * i..2 * i + 2] == won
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

    /// Steps `n` games of random kingdoms of `pool` until `games` have ended, recording each
    /// game's answers; then plays each ended game alone from `game_seeds` with `State::step` and
    /// the same answers, and compares the final states.
    pub fn equivalence(n: usize, games: u64, seed: u64, rules: Rules, pool: &[&str]) -> Equivalence {
        let mut env = VecEnv::new(n, seed, rules, Box::new(pool_kingdoms(pool)), DEFAULT_TURN_LIMIT).expect("n > 0");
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
        let rule = pool_kingdoms(pool);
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

    /// Per call, the hash of every array; per game, the hash of its rows in order, its results and
    /// whether it was cut.
    fn run(n: usize, seed: u64, calls: u64, until_game: u64, pool: &[&str]) -> (Vec<u64>, HashMap<u64, u64>) {
        let rule = Box::new(pool_kingdoms(pool));
        let mut env = VecEnv::new(n, seed, Rules::default(), rule, DEFAULT_TURN_LIMIT).expect("n > 0");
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
                    fnv(g, a.ended_limit[i] as u64);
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
    pub fn reproducible(n: usize, calls: u64, sizes: &[usize], games: u64, seed: u64, pool: &[&str]) -> Reproducible {
        let mut r = Reproducible::default();
        let (one, _) = run(n, seed, calls, 0, pool);
        let (two, _) = run(n, seed, calls, 0, pool);
        r.calls = one.len().min(two.len()) as u64;
        r.calls_equal = one.iter().zip(&two).filter(|(x, y)| x == y).count() as u64;
        if r.calls_equal != r.calls || one.len() != two.len() {
            r.first_failure = Some(format!("same seed, {n} rows: the arrays differ between two runs"));
        }
        let runs: Vec<(usize, HashMap<u64, u64>)> =
            sizes.iter().map(|&k| (k, run(k, seed, 0, games, pool).1)).collect();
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

    /// How many turns one `step` starts, for `MAX_TURN_LIMIT`.
    #[derive(Clone, Debug, Default)]
    pub struct TurnsPerStep {
        pub games: u64,
        /// Row steps, one per row per call.
        pub steps: u64,
        /// Row steps by the turns they started: 0, 1, 2, and more than 2.
        pub started: [u64; 4],
        pub widest: u16,
        /// Rows shown in an Outpost turn and in a possessed turn.
        pub outpost_rows: u64,
        pub possessed_rows: u64,
        pub limited: u64,
    }

    impl fmt::Display for TurnsPerStep {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            let s = &self.started;
            write!(
                f,
                "turns_per_step games={} steps={} started_0={} started_1={} started_2={} started_more={} widest={} \
                 outpost_rows={} possessed_rows={} limited={}",
                self.games,
                self.steps,
                s[0],
                s[1],
                s[2],
                s[3],
                self.widest,
                self.outpost_rows,
                self.possessed_rows,
                self.limited
            )
        }
    }

    /// Steps `n` games of random kingdoms of `pool` until `games` have ended, games of even
    /// number answered uniformly and the others by the greedy agent, and counts the turns each
    /// row's step started: the turn number after it (the final state's for a game that ended)
    /// less the turn number before it.
    pub fn turns_per_step(n: usize, games: u64, seed: u64, rules: Rules, pool: &[&str]) -> TurnsPerStep {
        let mut r = TurnsPerStep::default();
        let mut env = VecEnv::new(n, seed, rules, Box::new(pool_kingdoms(pool)), DEFAULT_TURN_LIMIT).expect("n > 0");
        let mut a = Arrays::new(n);
        env.reset(&mut a.buffers()).expect("the kingdoms set up");
        let mut pick = Rng::new(mix(seed ^ 0x7e57));
        let mut calls = 0;
        while r.games < games && calls < call_cap(games, n) {
            calls += 1;
            let before: Vec<u16> = (0..n).map(|i| env.state(i).expect("a game").turn.number).collect();
            let actions: Vec<u16> = (0..n)
                .map(|i| {
                    let agent = if a.game[i] % 2 == 0 { Agent::Uniform } else { Agent::Greedy };
                    answer(agent, a.obs(i), a.mask(i), env.state(i).expect("a game"), &mut pick)
                })
                .collect();
            env.step(&actions, &mut a.buffers()).expect("answers from the masks");
            for i in 0..n {
                let after = match env.ended().iter().find(|e| e.row == i) {
                    Some(e) => e.state.turn.number,
                    None => env.state(i).expect("a game").turn.number,
                };
                let w = after - before[i];
                r.steps += 1;
                r.started[usize::from(w.min(3))] += 1;
                r.widest = r.widest.max(w);
                let s = env.state(i).expect("a game");
                r.outpost_rows += u64::from(s.turn.kind == TurnKind::Outpost);
                r.possessed_rows += u64::from(s.turn.kind == TurnKind::Possessed);
            }
            r.games += env.ended().len() as u64;
            r.limited += env.ended().iter().filter(|e| e.limit).count() as u64;
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::check::{self, Arrays, WithCards};
    use super::*;
    use crate::decision::Status;
    use crate::ids::id;
    use crate::observe::{Observation, Zone};
    use crate::selfcheck::{pool, Agent, BASE_SET, KINGDOM_CARDS};
    use crate::turn::TurnKind;

    const SEED: u64 = 20261216;

    fn env(n: usize, seed: u64) -> (VecEnv, Arrays) {
        let mut env =
            VecEnv::new(n, seed, Rules::default(), Box::new(random_kingdoms()), DEFAULT_TURN_LIMIT).expect("n > 0");
        let mut a = Arrays::new(n);
        env.reset(&mut a.buffers()).expect("set up");
        (env, a)
    }

    fn first_legal(a: &Arrays, i: usize) -> u16 {
        a.mask(i).iter().position(|&m| m).expect("a legal choice") as u16
    }

    /// A capped game, a difference and an unreached observation each fail the check alone, and a
    /// tally of zeros does not. Games cut at the turn limit fail it only past their share.
    #[test]
    fn a_lossless_tally_fails_on_a_capped_game_a_difference_or_an_unreached_one() {
        assert!(!check::Lossless::default().failed());
        assert!(check::Lossless { capped: 1, ..check::Lossless::default() }.failed());
        assert!(check::Lossless { differences: 1, ..check::Lossless::default() }.failed());
        assert!(check::Lossless { unreached: 1, ..check::Lossless::default() }.failed());
        assert!(check::Lossless { past_end: 1, ..check::Lossless::default() }.failed());
        let of_200 = |limited| check::Lossless { games: 200, limited, ..check::Lossless::default() };
        let allowed = 200 * check::MAX_LIMITED_PERCENT / 100;
        assert!(!of_200(allowed).failed());
        assert!(of_200(allowed + 1).failed());
    }

    /// A game past the turn limit is counted once, as limited and not as capped, whichever
    /// thread played it: the games of a run add up.
    #[test]
    fn a_game_past_the_turn_limit_is_limited_in_the_lossless_tally() {
        let limits = check::Limits { turns: 2, ..check::Limits::default() };
        let r = check::lossless(12, SEED, &KINGDOM_CARDS, limits);
        println!("{r}");
        assert_eq!((r.games, r.limited, r.capped, r.over), (12, 12, 0, 0), "{r}");
        assert!(r.failed(), "every game limited is past the share: {r}");
    }

    /// The decision cap stands beside the turn limit: a game that stops making turns reaches it
    /// within the limit, and fails the check.
    #[test]
    fn a_game_at_the_decision_cap_within_the_turn_limit_is_capped_and_fails() {
        let limits = check::Limits { decisions: 3, ..check::Limits::default() };
        let r = check::lossless(12, SEED, &KINGDOM_CARDS, limits);
        println!("{r}");
        assert_eq!((r.capped, r.limited), (12, 0), "{r}");
        assert!(r.failed(), "{r}");
    }

    /// Both observations of the first decision past the limit are compared before the game is cut,
    /// and none is left out before it: at limit 0 that is the first decision of the game, and at
    /// limit 1 the first of turn 2, after at least one of turn 1.
    #[test]
    fn a_cut_game_is_compared_up_to_and_at_the_first_decision_past_the_limit() {
        let cut =
            |turns| check::lossless(12, SEED, &KINGDOM_CARDS, check::Limits { turns, ..check::Limits::default() });
        let (at_0, at_1) = (cut(0), cut(1));
        println!("{at_0}\n{at_1}");
        assert_eq!((at_0.limited, at_0.own, at_0.other), (12, 12, 12), "{at_0}");
        assert_eq!(at_1.limited, 12, "{at_1}");
        assert!(at_1.own >= 24, "a decision of turn 1 and the first of turn 2 in each game: {at_1}");
    }

    /// The end `lossless` reads from the piles holds in the last state of every game, whether the
    /// Provinces or three other piles ran out. That it holds where no turn begins is `past_end` 0 in
    /// the tests that run `lossless`.
    #[test]
    fn the_end_read_from_the_piles_holds_where_a_game_ends() {
        use crate::selfcheck::{choose, random_kingdom_of};
        let (mut by_province, mut by_piles) = (0, 0);
        for g in 0..40 {
            let mut rng = Rng::new(SEED + g);
            let kingdom = random_kingdom_of(&mut rng, &KINGDOM_CARDS);
            let mut s = kingdom.start(Rules::default(), &mut rng).expect("set up");
            let piles = check::supply_piles(&s.observe(Player::P0));
            while let Some(d) = s.decision() {
                assert!(s.turn.number <= DEFAULT_TURN_LIMIT, "game {g} has no end");
                let c = choose(Agent::Greedy, d, &s.legal(), &mut rng);
                s.step(c, &mut rng).expect("legal");
            }
            let view = s.observe(Player::P0);
            assert!(check::supply_ended(&piles, &view), "game {g} ended with piles left");
            match view.known(Zone::Supply, id::PROVINCE) {
                0 => by_province += 1,
                _ => by_piles += 1,
            }
        }
        println!("by_province={by_province} by_piles={by_piles}");
        assert!(by_province > 0 && by_piles > 0);
    }

    /// `full` of `examples/batch.rs`: every card setup accepts, less the refused ones.
    #[test]
    fn the_full_pool_is_every_card_but_the_refused() {
        let (pool, refused) = check::full_pool(&encode::check_setup);
        let mut left_out: Vec<&str> = crate::selfcheck::EVERY_CARD.into_iter().filter(|n| !pool.contains(n)).collect();
        left_out.sort_unstable();
        let want = [
            "Archive",
            "Asceticism",
            "Bishop",
            "Bridge",
            "Chariot Race",
            "Collection",
            "Crown",
            "Crypt",
            "Crystal Ball",
            "Cultist",
            "Cursed Village",
            "Dame Anna",
            "Den of Sin",
            "Desperation",
            "Dominate",
            "Druid",
            "Enchantress",
            "Fool",
            "Galleria",
            "Gear",
            "Great Leader",
            "Groundskeeper",
            "Growth",
            "Haggler",
            "Haven",
            "Highway",
            "Hoard",
            "Humble Castle",
            "Inventor",
            "Island",
            "Kind Emperor",
            "Lighthouse",
            "Monument",
            "Native Village",
            "Obelisk",
            "Patrician",
            "Poet",
            "Priest",
            "Procession",
            "Ritual",
            "Rustic Village",
            "Sacrifice",
            "Salt the Earth",
            "Settlers",
            "Skulk",
            "Specialist",
            "Swamp Hag",
            "Tiara",
            "Tomb",
            "Tracker",
            "Trappers' Lodge",
            "Travelling Fair",
            "Tunnel",
            "Watchtower",
            "Way of the Seal",
            "Wedding",
            "Werewolf",
        ];
        assert_eq!(left_out, want, "{refused:?}");
        let without_familiar = |obs: &Observation| {
            let has = obs.known(Zone::Supply, id::FAMILIAR) > 0;
            let e = SetupError::NotEncoded { card: id::FAMILIAR, why: "a test" };
            if has {
                Err(e)
            } else {
                encode::check_setup(obs)
            }
        };
        let (less, _) = check::full_pool(&without_familiar);
        assert!(!less.contains(&"Familiar") && less.len() + 1 == pool.len(), "{less:?}");
    }

    #[test]
    fn a_done_row_gives_the_trash_of_the_ended_game() {
        let n = 8;
        // Chapel trashes, whatever cards setup accepts.
        let kingdom = Box::new(FixedKingdom(Kingdom::from_names(&["Chapel"], &[]).expect("a kingdom")));
        let mut env = VecEnv::new(n, SEED, Rules::default(), kingdom, DEFAULT_TURN_LIMIT).expect("n > 0");
        let mut a = check::Arrays::new(n);
        env.reset(&mut a.buffers()).unwrap();
        let (mut rng, mut ended, mut trashed) = (Rng::new(SEED), 0, 0);
        while ended < 4 * n {
            let actions: Vec<u16> = (0..n)
                .map(|i| {
                    let legal: Vec<u16> = (0..Choice::SPACE as u16).filter(|&c| a.mask(i)[usize::from(c)]).collect();
                    legal[rng.below(legal.len() as u32) as usize]
                })
                .collect();
            let kinds: Vec<Vec<CardId>> = env.rows.iter().map(|r| r.kinds.as_slice().to_vec()).collect();
            env.step(&actions, &mut a.buffers()).unwrap();
            for e in env.ended() {
                let at = e.row * encode::KINDS..(e.row + 1) * encode::KINDS;
                let view = e.state.observe(Player::P0);
                for (k, &count) in a.ended_trash[at].iter().enumerate() {
                    let held = kinds[e.row].get(k).map_or(0, |&c| i16::from(view.known(Zone::Trash, c)));
                    assert_eq!(count, held, "row {}, slot {k}", e.row);
                    trashed += i64::from(count);
                }
                ended += 1;
            }
        }
        assert!(trashed > 0, "no ended game had a card in the trash");
    }

    /// Three piles are empty, Copper and Curse among them, so nothing is left to ask after
    /// Chapel trashes the last card in hand, and that step ends the game.
    #[test]
    fn a_done_row_has_the_card_trashed_by_the_step_that_ended_the_game() {
        use crate::selfcheck::kit::{card, id, Game, P0};
        let mut g = Game::new(&["Chapel"]);
        g.drain(id::COPPER, 46);
        g.drain(id::CURSE, 10);
        g.drain(id::DUCHY, 8);
        g.arrange(P0, &[id::CHAPEL, id::ESTATE], &[id::ESTATE; 5], &[], &[]);
        g.action_phase();
        g.play(id::CHAPEL);
        let kingdom = Box::new(FixedKingdom(Kingdom::from_names(&["Chapel"], &[]).expect("a kingdom")));
        let mut env = VecEnv::new(1, SEED, Rules::default(), kingdom, DEFAULT_TURN_LIMIT).expect("n > 0");
        let mut a = check::Arrays::new(1);
        env.reset(&mut a.buffers()).unwrap();
        env.rows[0].state = g.s;
        env.rows[0].offered = Offered::of(&g.s.legal());
        let slot = env.rows[0].kinds.as_slice().iter().position(|&c| c == id::ESTATE).expect("the Estate pile");
        let earlier = g.s.observe(Player::P0).known(Zone::Trash, id::ESTATE);
        env.step(&[card(id::ESTATE).index() as u16], &mut a.buffers()).unwrap();
        assert_eq!(env.ended().len(), 1, "the game is over");
        assert_eq!(a.ended_trash[slot], i16::from(earlier) + 1);
    }

    /// Rows of games cut at the turn limit carry the mark and the points as they stood.
    #[test]
    fn a_limited_done_row_of_the_batch_check_carries_the_points_at_the_cut() {
        let r = check::actor_rows(16, 100, SEED, Box::new(random_kingdoms()), Agent::Uniform, 10);
        println!("{r}");
        assert_eq!(r.mismatches, 0, "{r}");
        assert!(r.limited > 0 && r.limited <= r.done, "{r}");
    }

    #[test]
    fn every_row_is_the_deciding_player_s_observation_and_done_rows_carry_results() {
        let r = check::actor_rows(16, 500, SEED, Box::new(random_kingdoms()), Agent::Uniform, DEFAULT_TURN_LIMIT);
        println!("{r}");
        assert_eq!(r.mismatches, 0, "{r}");
        assert!(r.done >= 5, "the run ends games: {r}");
    }

    /// Kingdoms with Possession and Outpost, played by the greedy agent: rows of possessed turns
    /// (the possessor's), of Outpost turns, and of decisions another player than the turn's
    /// makes, each the deciding player's observation with exactly its legal choices marked.
    #[test]
    fn every_row_of_a_possessed_or_outpost_turn_is_the_deciding_player_s_observation() {
        let rule = WithCards { pool: &KINGDOM_CARDS, cards: &["Possession", "Outpost"] };
        let r = check::actor_rows(16, 600, SEED, Box::new(rule), Agent::Greedy, DEFAULT_TURN_LIMIT);
        println!("{r}");
        assert_eq!(r.mismatches, 0, "{r}");
        assert!(r.done >= 5 && r.possessed > 0 && r.outpost > 0 && r.actor_not_turn_player > r.possessed, "{r}");
    }

    /// The first kingdom of pool 36 that holds exactly the Traits named, drawn as every kingdom of
    /// that pool is.
    struct WithTraits(&'static [&'static str]);

    impl KingdomRule for WithTraits {
        fn generate(&self, rng: &mut Rng) -> Result<Kingdom, SetupError> {
            let pool = check::pool_kingdoms(pool(36).expect("the pool with the Traits"));
            loop {
                let k = pool.generate(rng)?;
                let names: Vec<&str> = k.traits.as_slice().iter().map(|&(t, _)| t.name()).collect();
                if names.len() == self.0.len() && self.0.iter().all(|t| names.contains(t)) {
                    return Ok(k);
                }
            }
        }
    }

    /// Kingdoms of pool 36 with each Trait, and with both, played to their end through the batch
    /// environment; every row names the Traits' piles as the game has them.
    #[test]
    fn a_kingdom_with_each_trait_is_played_to_the_end_through_the_environment() {
        for traits in [&["Cheap"][..], &["Reckless"], &["Cheap", "Reckless"]] {
            let n = 4;
            let mut env = VecEnv::new(n, SEED, Rules::default(), Box::new(WithTraits(traits)), DEFAULT_TURN_LIMIT)
                .expect("n > 0");
            let mut a = Arrays::new(n);
            env.reset(&mut a.buffers()).expect("a game with a Trait is set up");
            let (mut ended, mut rng) = (0, Rng::new(SEED));
            for _ in 0..20_000 {
                for i in 0..n {
                    let row = &a.obs[i * encode::LEN..(i + 1) * encode::LEN];
                    let state = env.state(i).expect("a game");
                    let view = state.observe(state.decision().expect("a decision").actor);
                    let mut want: Vec<(CardId, CardId)> = view.traits().collect();
                    want.sort_unstable_by_key(|&(_, pile)| pile);
                    assert_eq!(want.len(), traits.len(), "{traits:?}");
                    assert_eq!(encode::Decoded::new(row).traits(), want, "{traits:?}");
                }
                let actions: Vec<u16> = (0..n)
                    .map(|i| {
                        let legal: Vec<u16> = (0..Choice::SPACE as u16).filter(|&c| a.mask(i)[c as usize]).collect();
                        legal[rng.below(legal.len() as u32) as usize]
                    })
                    .collect();
                env.step(&actions, &mut a.buffers()).expect("legal answers");
                assert!(!a.ended_limit.iter().any(|&l| l), "{traits:?}: a game passed the turn limit");
                ended += a.done.iter().filter(|&&d| d).count();
                if ended >= 2 * n {
                    break;
                }
            }
            assert!(ended >= 2 * n, "{traits:?}: {ended} games ended");
        }
    }

    #[test]
    fn a_row_gives_back_every_reader_of_both_players_observations() {
        let r = check::lossless(2, SEED, &KINGDOM_CARDS, check::Limits::default());
        println!("{r}");
        assert!(!r.failed(), "{r}");
        assert!(r.own > 300 && r.other > 300 && r.over == 4, "{r}");
    }

    /// Over the kingdom cards and Pooka about half the kingdoms have Pooka, and with it Cursed
    /// Gold, a kind of the row with no pile: every row gives back every reader.
    #[test]
    fn a_row_gives_back_a_deck_with_an_heirloom() {
        let pool = [&KINGDOM_CARDS[..], &["Pooka"]].concat();
        let r = check::lossless(40, SEED, &pool, check::Limits::default());
        println!("{r}");
        assert!(!r.failed() && r.over == 80, "both players after each game: {r}");
    }

    /// Over the kingdom cards and the nine cards with a trigger of their own, whose pools hold cards
    /// the row has no field for: setup's check takes each of the nine, and every row gives back
    /// every reader.
    #[test]
    fn a_row_gives_back_the_games_of_the_cards_with_a_trigger_of_their_own() {
        let nine = crate::selfcheck::TRIGGERS;
        let k = Kingdom::from_names(&nine, &[]).expect("runs");
        let s = k.start(Rules::default(), &mut Rng::new(SEED)).expect("setup");
        assert_eq!(encode::check_setup(&s.observe(Player::P0)), Ok(()));
        let pool = [&KINGDOM_CARDS[..], &nine].concat();
        let r = check::lossless(60, SEED, &pool, check::Limits::default());
        println!("{r}");
        assert!(!r.failed() && r.over == 120, "both players after each game: {r}");
    }

    /// Over the pool with Way of the Mouse and Inheritance the kingdoms draw them, and the check
    /// reaches Debt, the set-aside card and a purchase: every row gives back every reader.
    #[test]
    fn a_row_gives_back_the_debt_the_way_and_the_event() {
        let r = check::lossless(
            60,
            SEED,
            crate::selfcheck::pool(35).expect("the pool with the Event"),
            check::Limits::default(),
        );
        println!("{r}");
        assert!(!r.failed(), "{r}");
        assert!(r.debt > 0 && r.mouse > 0 && r.inherited > 0, "{r}");
    }

    /// Games 2 and 3 of every four hold Possession and the greedy agent plays them: observations
    /// of possessed turns compare too, and the check counts those whose set-aside cards the row
    /// holds. Over the 30 cards with Ratcatcher, the first of those games to reach a
    /// possessed turn is among games 12 to 15 (none in 12 games, 88 rows in 16).
    #[test]
    fn a_row_gives_back_every_reader_it_carries_in_possessed_turns() {
        let r = check::lossless(16, SEED, &KINGDOM_CARDS, check::Limits::default());
        println!("{r}");
        assert!(!r.failed(), "{r}");
        assert!(r.possessed_turn > 0, "{r}");
    }

    /// At the end of a game between a buyer and a uniform player, the uniform player often owns no
    /// Province while every Province hides in the buyer's hand, deck and discard pile: a kind
    /// only `unknown` counts. `Kinds::of` must still list it.
    #[test]
    fn the_kinds_include_a_kind_the_viewer_can_only_count_as_unknown() {
        use crate::encode::{Kinds, ZONES};
        use crate::selfcheck::{choose, Agent};
        // The case is rare in the full pool, so the run is 80 games.
        let mut pick = Rng::new(SEED);
        let mut only_unknown = 0;
        for _ in 0..80 {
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
            let r = check::equivalence(8, 30, SEED, Rules { auto_single }, &KINGDOM_CARDS);
            println!("{r}");
            assert_eq!((r.games, r.equal), (30, 30), "{r}");
        }
    }

    #[test]
    fn one_seed_repeats_the_run_and_each_game_at_every_batch_size() {
        let r = check::reproducible(6, 40, &[1, 4, 9], 10, SEED, &KINGDOM_CARDS);
        println!("{r}");
        assert_eq!(r.calls_equal, r.calls, "{r}");
        assert!(r.calls > 40);
        assert_eq!((r.games, r.games_equal), (10, 10), "{r}");
    }

    #[test]
    fn a_row_holds_the_same_bytes_in_worlds_its_player_cannot_tell_apart() {
        let r = check::two_worlds(300, 30, SEED, &KINGDOM_CARDS);
        println!("{r}");
        assert!(!r.failed(), "{r}");
        assert!(r.states_differ * 2 > r.sampled + r.opening, "most pairs are different states: {r}");
    }

    /// The possessor's rows in a possessed turn, and the possessed player's rows after it, hold
    /// the same bytes in a world dealt from that player's observation.
    #[test]
    fn a_row_of_a_possessed_turn_or_after_one_holds_the_same_bytes_in_worlds_its_player_cannot_tell_apart() {
        let r = check::possessed_worlds(200, SEED, &KINGDOM_CARDS);
        println!("{r}");
        assert!(!r.failed(), "{r}");
        assert_eq!((r.possessor, r.possessed_later), (100, 100), "{r}");
        assert!(r.worlds.states_differ * 2 > r.possessor + r.possessed_later, "most pairs are different states: {r}");
        assert_eq!(check::possessed_worlds(10, SEED, &BASE_SET).possessor, 0, "no Possession in the base set");
    }

    #[test]
    fn an_illegal_action_names_its_row_and_game_and_moves_nothing() {
        let (mut e, mut a) = env(4, SEED);
        let before: Vec<State> = (0..4).map(|i| *e.state(i).expect("reset")).collect();
        let mut actions: Vec<u16> = (0..4).map(|i| first_legal(&a, i)).collect();
        let bad = a.mask(2).iter().position(|&m| !m).expect("an action not offered") as u16;
        actions[2] = bad;
        let game = a.game[2];
        let mut arrays_before = 0;
        a.hash(&mut arrays_before);
        assert_eq!(e.step(&actions, &mut a.buffers()), Err(BatchError::Illegal { row: 2, game, action: bad }));
        assert!((0..4).all(|i| *e.state(i).expect("reset") == before[i]), "no game moved");
        let mut arrays_after = 0;
        a.hash(&mut arrays_after);
        assert_eq!(arrays_before, arrays_after, "no array was written");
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
        let mut e =
            VecEnv::new(3, SEED, Rules::default(), Box::new(random_kingdoms()), DEFAULT_TURN_LIMIT).expect("n > 0");
        let mut a = Arrays::new(3);
        assert_eq!(e.step(&[0, 0, 0], &mut a.buffers()), Err(BatchError::NotReset));
        let mut short = Arrays::new(2);
        assert!(matches!(e.reset(&mut short.buffers()), Err(BatchError::Shape { what: "obs", .. })));
        e.reset(&mut a.buffers()).expect("set up");
        let before: Vec<State> = (0..3).map(|i| *e.state(i).expect("reset")).collect();
        assert_eq!(
            e.step(&[first_legal(&a, 0)], &mut a.buffers()),
            Err(BatchError::Shape { what: "actions", expected: 3, got: 1 })
        );
        let actions: Vec<u16> = (0..3).map(|i| first_legal(&a, i)).collect();
        let mut b = Arrays::new(3);
        b.score.pop();
        assert_eq!(e.step(&actions, &mut b.buffers()), Err(BatchError::Shape { what: "score", expected: 6, got: 5 }));
        assert!((0..3).all(|i| *e.state(i).expect("reset") == before[i]));
        assert!(matches!(
            VecEnv::new(0, SEED, Rules::default(), Box::new(random_kingdoms()), DEFAULT_TURN_LIMIT),
            Err(BatchError::Shape { .. })
        ));
    }

    /// One kingdom for every game.
    struct Fixed(crate::setup::Kingdom);

    impl crate::setup::KingdomRule for Fixed {
        fn generate(&self, _: &mut Rng) -> Result<crate::setup::Kingdom, crate::setup::SetupError> {
            Ok(self.0)
        }
    }

    /// `VecEnv::reset` refuses a game of more than the 832 cards a row can encode, with the
    /// capacity error naming the game, and accepts one of 832. No game of the engine's cards is
    /// that large (`setup::test_only`), and this kingdom's holds 286, so the test adds 546 cards,
    /// and then 547, to its piles.
    #[test]
    fn reset_refuses_a_game_of_more_cards_than_a_row_holds_with_the_capacity_error() {
        use crate::setup::{test_only::ExtraCards, Kingdom, SetupError};
        let piles = [
            "Possession",
            "Village",
            "Smithy",
            "Militia",
            "Moat",
            "Library",
            "Market",
            "Laboratory",
            "Festival",
            "Witch",
        ];
        let kingdom = Kingdom::from_names(&piles, &[]).expect("a kingdom");
        let mut a = Arrays::new(2);
        let mut e =
            VecEnv::new(2, SEED, Rules::default(), Box::new(Fixed(kingdom)), DEFAULT_TURN_LIMIT).expect("n > 0");
        {
            let _more = ExtraCards::add(546);
            assert_eq!(e.reset(&mut a.buffers()), Ok(()), "832 cards");
        }
        let _more = ExtraCards::add(547);
        let what = "cards in the game that a row of encoding version 8 can encode";
        assert_eq!(
            e.reset(&mut a.buffers()),
            Err(BatchError::Setup { game: 0, error: SetupError::Capacity { what, need: 833, max: 832 } }),
            "833 cards"
        );
    }

    #[test]
    fn a_setup_error_names_the_game() {
        let mut e = VecEnv::new(2, SEED, Rules::default(), Box::new(crate::setup::RatedKingdom), DEFAULT_TURN_LIMIT)
            .expect("n > 0");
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

    /// Stop where it is offered, else the first legal entry: plays nothing and buys nothing, so a
    /// game never ends by its own rules.
    fn never_buy(a: &Arrays, i: usize) -> u16 {
        if a.mask(i)[Choice::STOP as usize] {
            Choice::STOP
        } else {
            first_legal(a, i)
        }
    }

    fn turn(a: &Arrays, i: usize) -> u16 {
        encode::Decoded::new(a.obs(i)).turn_number()
    }

    #[test]
    fn a_game_past_the_turn_limit_ends_there_with_the_mark() {
        let limit = 20;
        let n = 3;
        let mut e = VecEnv::new(n, SEED, Rules::default(), Box::new(random_kingdoms()), limit).expect("n > 0");
        let mut a = Arrays::new(n);
        e.reset(&mut a.buffers()).expect("set up");
        let mut last_turn = vec![0u16; n];
        let mut limited = 0;
        for _ in 0..2000 {
            let actions: Vec<u16> = (0..n).map(|i| never_buy(&a, i)).collect();
            let shown: Vec<(u64, u16)> = (0..n).map(|i| (a.game[i], turn(&a, i))).collect();
            e.step(&actions, &mut a.buffers()).expect("legal");
            for i in 0..n {
                assert!(turn(&a, i) <= limit || a.done[i], "no row shows a turn past the limit");
                last_turn[i] = last_turn[i].max(shown[i].1);
                if !a.done[i] {
                    assert!(!a.ended_limit[i], "ended_limit only on done rows");
                    continue;
                }
                limited += 1;
                assert!(a.ended_limit[i], "a game of a policy that never buys ends only by the limit");
                assert_eq!(a.ended_game[i], shown[i].0);
                assert_eq!(last_turn[i], limit, "the game was shown at the limit's turn and not after it");
                assert_eq!(a.outcome[2 * i..2 * i + 2], [0, 0], "nobody bought: the points are level");
                let ended = e.ended().iter().find(|x| x.row == i).expect("an Ended");
                assert!(ended.limit && ended.state.status().over().is_none());
                let past = ended.state.observe(Player::P0).turn_number();
                assert!(past > limit && past <= limit + 2, "it ended at the first decision past the limit: {past}");
                assert_eq!(turn(&a, i), 1, "the row shows the next game's first decision");
                last_turn[i] = 0;
            }
        }
        println!("limited games {limited}");
        assert!(limited >= 3 * n, "{limited}");
    }

    /// Uniform play cut at turn 40 and at turn 41: the points are the engine's own score of the
    /// state at the cut, and they alone name the winner: level points are a tie after equal turns
    /// (limit 40) and after unequal ones (limit 41).
    #[test]
    fn a_cut_game_is_won_lost_or_tied_on_the_points_at_the_cut() {
        let names =
            ["Cellar", "Chapel", "Moat", "Village", "Workshop", "Gardens", "Smithy", "Festival", "Market", "Mine"];
        let kingdom = Kingdom::from_names(&names, &[]).expect("a kingdom without extra turns");
        for limit in [40, 41] {
            let n = 16;
            let mut e = VecEnv::new(n, SEED, Rules::default(), Box::new(FixedKingdom(kingdom)), limit).expect("n > 0");
            let mut a = Arrays::new(n);
            e.reset(&mut a.buffers()).expect("set up");
            let (mut rng, mut seen, mut level) = (Rng::new(SEED), [0; 3], 0);
            while seen.iter().sum::<i32>() < 200 {
                let actions: Vec<u16> = (0..n).map(|i| check::uniform(a.mask(i), &mut rng)).collect();
                e.step(&actions, &mut a.buffers()).expect("legal");
                for x in e.ended().iter().filter(|x| x.limit) {
                    let at = 2 * x.row..2 * x.row + 2;
                    let own = score(&x.state);
                    assert_eq!(a.score[at.clone()], own.vp);
                    assert_eq!(a.outcome[at.clone()], rulebook(&own, [0, 0]), "{own:?}");
                    seen[(a.outcome[at.start] + 1) as usize] += 1;
                    level += i32::from(own.vp[0] == own.vp[1]);
                }
            }
            println!("limit {limit}: P0 lost, tied, won {seen:?}, equal points {level}");
            assert!(seen[0] > 0 && seen[2] > 0 && level > 0, "{seen:?} {level}");
            assert_eq!(seen[1], level, "equal points tie");
        }
    }

    /// Level points are a tie and the higher points win, whoever has had fewer turns: cut at an even
    /// and an odd limit after a turn past the limit that returned no decision (its player, in debt,
    /// holds no card to play), and cut inside an Outpost turn.
    #[test]
    fn a_cut_game_is_decided_by_its_points_wherever_the_cut_falls() {
        use crate::selfcheck::kit::{id, Game};
        let outpost = CardId::by_name("Outpost").expect("a card");
        for (limit, extra_turn) in [(20, false), (21, false), (20, true)] {
            for ahead in [false, true] {
                let mut g = Game::new(&["Outpost", "Village"]);
                while g.s.turn.number < limit {
                    g.step(Choice::Stop);
                }
                let p = g.s.turn.player;
                let other = p.other();
                let mut hand = vec![id::COPPER, id::ESTATE, id::ESTATE, id::ESTATE];
                let mut theirs = vec![id::ESTATE, id::ESTATE, id::ESTATE];
                theirs.extend(ahead.then_some(id::DUCHY));
                if extra_turn {
                    hand.push(outpost);
                } else {
                    g.s.tokens[other.index()].debt = 1;
                }
                g.arrange(p, &hand, &[], &[], &[]);
                g.arrange(other, &theirs, &[], &[], &[]);
                if extra_turn {
                    g.action_phase();
                    g.play(outpost);
                }
                let kinds = Kinds::of(&g.s.observe(Player::P0));
                let mut e = VecEnv::new(1, SEED, Rules::default(), Box::new(random_kingdoms()), limit).expect("n > 0");
                let mut a = Arrays::new(1);
                e.reset(&mut a.buffers()).expect("set up");
                e.place(&[placed(0, &g.s, &kinds, 1)], &mut a.buffers()).expect("a position at the limit");
                while !a.done[0] {
                    e.step(&[Choice::Stop.index()], &mut a.buffers()).expect("Stop ends each part of the turn");
                }
                let end = e.ended()[0].state;
                let past =
                    if extra_turn { (limit + 1, TurnKind::Outpost, p) } else { (limit + 2, TurnKind::Normal, p) };
                assert_eq!((end.turn.number, end.turn.kind, end.turn.player), past);
                let mut want = [0; 2];
                if ahead {
                    (want[p.index()], want[other.index()]) = (-1, 1);
                }
                assert!(a.ended_limit[0]);
                assert_eq!(a.outcome[..], want, "limit {limit}, ahead {ahead}: points {:?}", &a.score[..]);
            }
        }
    }

    /// Over 3,000 games of a list of three kingdoms every game's kingdom is one of the three, and
    /// each comes up about a third of the time (1,000 expected, standard deviation 26).
    #[test]
    fn a_listed_kingdom_is_drawn_for_every_game_and_no_other() {
        let sets = [
            ["Cellar", "Chapel", "Moat", "Village", "Workshop", "Gardens", "Smithy", "Festival", "Market", "Mine"],
            [
                "Artisan",
                "Bandit",
                "Bureaucrat",
                "Chapel",
                "Festival",
                "Gardens",
                "Sentry",
                "Throne Room",
                "Witch",
                "Mine",
            ],
            [
                "Harbinger",
                "Laboratory",
                "Library",
                "Merchant",
                "Militia",
                "Moat",
                "Poacher",
                "Remodel",
                "Vassal",
                "Village",
            ],
        ];
        let supply = |s: &State| {
            let view = s.observe(Player::P0);
            let kingdom = accepted_kingdom_cards();
            kingdom.into_iter().filter(|&c| view.known(Zone::Supply, c) > 0).collect::<Vec<_>>()
        };
        let list: Vec<Kingdom> = sets.iter().map(|k| Kingdom::from_names(k, &[]).expect("a kingdom")).collect();
        let want: Vec<Vec<CardId>> =
            list.iter().map(|k| supply(&k.start(Rules::default(), &mut Rng::new(0)).expect("set up"))).collect();
        assert!(want.iter().all(|k| k.len() == 10));
        let n = 3000;
        let mut e = VecEnv::new(
            n,
            SEED,
            Rules::default(),
            Box::new(ListedKingdoms::new(list).expect("three kingdoms")),
            DEFAULT_TURN_LIMIT,
        )
        .expect("n > 0");
        e.reset(&mut Arrays::new(n).buffers()).expect("set up");
        let mut drawn = [0; 3];
        for i in 0..n {
            let kingdom = supply(e.state(i).expect("a game"));
            drawn[want.iter().position(|k| *k == kingdom).expect("a kingdom of the list")] += 1;
        }
        println!("{drawn:?}");
        assert!(drawn.iter().all(|d| (870..=1130).contains(d)), "{drawn:?}");
    }

    /// P0 decides with Village in hand and knows two cards on top of its own deck, the two on top of
    /// P1's deck, which both saw, and a Duchy P1 gained to its hand in public. P0 cannot place the
    /// other cards of P1, nor the order of the rest of its own deck.
    fn position() -> State {
        use crate::selfcheck::kit::{id, Game, P0, P1};
        let mut g = Game::new(&["Village", "Moat", "Militia", "Smithy"]);
        let rest = [id::COPPER, id::SILVER, id::ESTATE, id::MOAT, id::GOLD, id::COPPER];
        g.arrange(P0, &[id::VILLAGE, id::COPPER], &[id::GOLD, id::SMITHY], &rest, &[]);
        g.arrange(P1, &[id::MOAT, id::ESTATE, id::COPPER], &[id::GOLD, id::MILITIA], &rest, &[]);
        g.show_top(P1, 2);
        g.to_hand(P1, id::DUCHY);
        g.action_phase();
        g.s
    }

    fn placed<'a>(row: usize, state: &'a State, kinds: &'a Kinds, seed: u64) -> Placed<'a> {
        Placed { row, state, kinds, seed }
    }

    /// Every deal of a placed position gives the deciding player the row of the source, byte for
    /// byte, and keeps each card that player knows of where it is; the other cards of P1's hand
    /// differ from one seed to the next.
    #[test]
    fn a_placed_position_shows_its_source_s_row_and_deals_only_what_its_player_cannot_know() {
        use crate::selfcheck::kit::{id, Loc, P0, P1};
        let s = position();
        let view = s.observe(P0);
        let kinds = Kinds::of(&view);
        let (mut obs, mut mask) = (vec![0; encode::LEN], vec![false; Choice::SPACE]);
        actor_row(&s, &kinds, &mut obs, &mut mask).expect("fits").expect("a decision");
        let top = |s: &State, p: Player, by: Player| [0, 1].map(|i| s.observe(by).deck_position(p, i));
        let duchy = s.slot_of(id::DUCHY).expect("a base pile");
        assert_eq!(view.known(Zone::Hand(P1), id::DUCHY), 1);

        let (mut e, mut a) = env(4, SEED);
        let (mut hands, mut drawn) = (Vec::new(), Vec::new());
        for seed in 0..200 {
            e.place(&[placed(2, &s, &kinds, seed)], &mut a.buffers()).expect("a position at a decision");
            let dealt = e.state(2).expect("a game");
            assert_eq!((a.obs(2), a.mask(2), a.seat[2]), (&obs[..], &mask[..], 0), "seed {seed}");
            assert_eq!(dealt.observe(P0), view, "seed {seed}");
            assert_eq!(top(dealt, P0, P0), top(&s, P0, P0));
            assert_eq!(top(dealt, P1, P0), top(&s, P1, P0));
            assert_eq!(top(dealt, P1, P1), top(&s, P1, P1), "what P1 saw of its own deck is what P0 saw");
            assert!(dealt.count(Loc::Hand(P1), duchy) >= 1, "the Duchy P0 saw go to P1's hand is there");
            let hand: Vec<u8> = dealt.kinds.slots().map(|k| dealt.count(Loc::Hand(P1), k)).collect();
            assert_eq!(hand.iter().sum::<u8>(), 4);
            hands.push(hand);
            let (mut game, mut chance) = (*dealt, Rng::new(0));
            game.step(Choice::Card(id::VILLAGE), &mut chance).expect("Village is in hand");
            drawn.push(game.observe(P0));
            assert_eq!(game.observe(P0).known(Zone::Hand(P0), id::GOLD), 1, "Village draws the Gold known on top");
        }
        hands.sort_unstable();
        hands.dedup();
        println!("{} different hands of P1 in 200 deals", hands.len());
        assert!(hands.len() > 5);
        assert!(drawn.iter().all(|v| *v == drawn[0]), "the draw is the known top card, whatever the seed");
    }

    /// A placed game goes on as `determinize` with its seed would: the same draws in every later
    /// step. The rows beside it, and the results of the last step in its own row, keep every byte,
    /// and those games play on as in a run without it.
    #[test]
    fn a_placed_game_plays_on_from_its_deal_and_leaves_every_other_row_alone() {
        let s = position();
        let kinds = Kinds::of(&s.observe(Player::P0));
        let (n, limit) = (4, 12);
        let new = || {
            let mut e = VecEnv::new(n, SEED, Rules::default(), Box::new(random_kingdoms()), limit).expect("n > 0");
            let mut a = Arrays::new(n);
            e.reset(&mut a.buffers()).expect("set up");
            (e, a)
        };
        let ((mut e, mut a), (mut plain, mut b)) = (new(), new());
        let step = |e: &mut VecEnv, a: &mut Arrays| {
            let actions: Vec<u16> = (0..n).map(|i| never_buy(a, i)).collect();
            e.step(&actions, &mut a.buffers()).expect("legal");
        };
        while !a.done[1] {
            step(&mut e, &mut a);
            step(&mut plain, &mut b);
        }
        e.place(&[placed(1, &s, &kinds, 7), placed(3, &s, &kinds, 8)], &mut a.buffers()).expect("two rows");
        assert_eq!([1, 3].map(|i| a.game[i]), [FIRST_PLACED_GAME, FIRST_PLACED_GAME + 1]);
        assert_ne!(a.seat_a[1], a.seat_a[3], "seats alternate");
        assert_eq!((&a.done, &a.score, &a.outcome, &a.ended_game), (&b.done, &b.score, &b.outcome, &b.ended_game));
        assert_eq!((&a.ended_card, &a.ended_supply, &a.ended_trash), (&b.ended_card, &b.ended_supply, &b.ended_trash));

        let mut chance = Rng::new(7);
        let mut alone = s.observe(Player::P0).determinize(&mut chance);
        let mut compared = 0;
        loop {
            for i in [0, 2] {
                assert_eq!((a.obs(i), a.mask(i), a.game[i]), (b.obs(i), b.mask(i), b.game[i]), "row {i}");
                assert_eq!(e.state(i), plain.state(i), "row {i}");
            }
            assert_eq!(e.state(1), Some(&alone));
            compared += 1;
            let c = Choice::from_index(never_buy(&a, 1)).expect("a choice");
            step(&mut e, &mut a);
            step(&mut plain, &mut b);
            alone.step(c, &mut chance).expect("legal in the same state");
            if a.done[..3].contains(&true) {
                break;
            }
        }
        println!("{compared} steps compared");
        assert!(compared > 10);
        e.reset(&mut a.buffers()).expect("set up");
        let seat = game_seeds(SEED, FIRST_PLACED_GAME).seat_a.index() as u8;
        assert_ne!(a.seat_a[1], seat, "the game that was in row 1 seats agent A otherwise");
        e.place(&[placed(1, &s, &kinds, 7)], &mut a.buffers()).expect("a row");
        assert_eq!(a.game[1], FIRST_PLACED_GAME, "a reset numbers placed games anew");
        assert_eq!(a.seat_a[1], seat, "the seat of agent A in the game placed");
    }

    #[test]
    fn a_position_that_cannot_be_placed_is_refused_and_changes_nothing() {
        let s = position();
        let kinds = Kinds::of(&s.observe(Player::P0));
        let mut over = s;
        over.result = Some(score(&s));
        over.stack = Default::default();
        let (mut late, mut other_rules) = (s, s);
        late.turn.number = DEFAULT_TURN_LIMIT + 1;
        other_rules.rules.auto_single = false;

        let mut fresh =
            VecEnv::new(1, SEED, Rules::default(), Box::new(random_kingdoms()), DEFAULT_TURN_LIMIT).expect("n > 0");
        let none = fresh.place(&[placed(0, &s, &kinds, 1)], &mut Arrays::new(1).buffers());
        assert_eq!(none, Err(BatchError::NotReset));

        let (mut e, mut a) = env(3, SEED);
        let hash = |a: &Arrays| {
            let mut h = 0;
            a.hash(&mut h);
            h
        };
        let (before, states) = (hash(&a), [0, 1, 2].map(|i| *e.state(i).expect("a game")));
        let good = placed(0, &s, &kinds, 1);
        for (bad, text) in [
            (placed(3, &s, &kinds, 1), "row 3: no such row"),
            (placed(0, &s, &kinds, 2), "row 0: named twice"),
            (placed(1, &over, &kinds, 1), "row 1: the position is of a game that is over"),
            (placed(1, &late, &kinds, 1), "row 1: the position is past the turn limit of the environment"),
            (
                placed(1, &other_rules, &kinds, 1),
                "row 1: the position's game and the environment differ in auto_single",
            ),
        ] {
            let err = e.place(&[good, bad], &mut a.buffers()).expect_err(text);
            assert_eq!(err.to_string(), text);
            assert_eq!(hash(&a), before, "{text}");
            assert!((0..3).all(|i| e.state(i) == Some(&states[i])), "{text}");
        }
    }

    #[test]
    fn the_turn_limit_is_checked_at_construction() {
        let new = |limit| VecEnv::new(1, SEED, Rules::default(), Box::new(random_kingdoms()), limit).map(|_| ());
        assert_eq!(new(0), Err(BatchError::TurnLimit { got: 0 }));
        assert_eq!(new(MAX_TURN_LIMIT + 1), Err(BatchError::TurnLimit { got: MAX_TURN_LIMIT + 1 }));
        assert_eq!(new(1), Ok(()));
        assert_eq!(new(MAX_TURN_LIMIT), Ok(()));
        assert_eq!(MAX_TURN_LIMIT as usize + 2, i16::MAX as usize);
    }

    /// The largest limit: a game that never ends by its own rules is stopped before its turn
    /// number leaves the encoding, and every row on the way is written.
    #[test]
    fn a_game_at_the_largest_limit_ends_before_the_encoding_overflows() {
        let mut e = VecEnv::new(1, SEED, Rules::default(), Box::new(random_kingdoms()), MAX_TURN_LIMIT).expect("n > 0");
        let mut a = Arrays::new(1);
        e.reset(&mut a.buffers()).expect("set up");
        let mut calls = 0u32;
        while !a.done[0] {
            e.step(&[never_buy(&a, 0)], &mut a.buffers()).expect("no error on the way to the limit");
            calls += 1;
        }
        println!("calls to the largest limit: {calls}");
        assert!(a.ended_limit[0]);
        let past = e.ended()[0].state.observe(Player::P0).turn_number();
        assert!(past > MAX_TURN_LIMIT && past <= encode::MAX_TURN, "{past}");
    }

    struct FailsAfter {
        calls: std::sync::atomic::AtomicU32,
        after: u32,
    }

    impl KingdomRule for FailsAfter {
        fn generate(&self, rng: &mut Rng) -> Result<Kingdom, SetupError> {
            if self.calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= self.after {
                return Err(SetupError::RuleUnknown);
            }
            random_kingdoms().generate(rng)
        }
    }

    /// A step that fails once games have moved leaves no game behind: the next step refuses
    /// before reading any stale offer, and `reset` starts over.
    #[test]
    fn a_step_that_fails_after_games_moved_leaves_no_game_until_reset() {
        let n = 2;
        let rule = FailsAfter { calls: 0.into(), after: n as u32 };
        let mut e = VecEnv::new(n, SEED, Rules::default(), Box::new(rule), 4).expect("n > 0");
        assert!(e.state(0).is_none() && e.kinds(0).is_none(), "no game before reset");
        let mut a = Arrays::new(n);
        e.reset(&mut a.buffers()).expect("the first n games set up");
        let err = loop {
            let actions: Vec<u16> = (0..n).map(|i| never_buy(&a, i)).collect();
            if let Err(err) = e.step(&actions, &mut a.buffers()) {
                break err;
            }
        };
        assert!(matches!(err, BatchError::Setup { game: 2, .. }), "{err:?}");
        assert!(e.state(0).is_none() && e.state(1).is_none());
        assert_eq!(e.step(&[0, 0], &mut a.buffers()), Err(BatchError::NotReset));
        assert!(matches!(e.reset(&mut a.buffers()), Err(BatchError::Setup { .. })), "the rule still fails");
        let mut fine = VecEnv::new(n, SEED, Rules::default(), Box::new(random_kingdoms()), 4).expect("n > 0");
        fine.reset(&mut a.buffers()).expect("set up");
        fine.step(&[never_buy(&a, 0), never_buy(&a, 1)], &mut a.buffers()).expect("legal");
    }

    /// `MAX_TURN_LIMIT` assumes a step runs two turns at most (rule A1), and one with `auto_single`
    /// off. Uniform play over random kingdoms of every kingdom card setup accepts: no row's turn
    /// number rises by more than that between calls. A step that runs two turns needs a turn that
    /// returns no decision, which random play almost never gives, so this run may not reach two;
    /// the hand-built test above does, and the bound rests on rule A1
    /// (`docs/rules/turn-structure.md`).
    #[test]
    fn a_step_runs_at_most_two_turns_with_auto_single_on_and_off() {
        for (auto_single, most) in [(true, 2), (false, 1)] {
            let n = 16;
            let mut e = VecEnv::new(n, SEED, Rules { auto_single }, Box::new(random_kingdoms()), DEFAULT_TURN_LIMIT)
                .expect("n > 0");
            let mut a = Arrays::new(n);
            e.reset(&mut a.buffers()).expect("set up");
            let mut rng = Rng::new(SEED);
            let mut widest = 0;
            for _ in 0..600 {
                let before: Vec<u16> = (0..n).map(|i| turn(&a, i)).collect();
                let actions: Vec<u16> = (0..n).map(|i| check::uniform(a.mask(i), &mut rng)).collect();
                e.step(&actions, &mut a.buffers()).expect("legal");
                for i in (0..n).filter(|&i| !a.done[i]) {
                    widest = widest.max(turn(&a, i) - before[i]);
                }
            }
            println!("auto_single={auto_single} widest step={widest} turns");
            assert!((1..=most).contains(&widest), "auto_single={auto_single}: {widest}");
        }
    }

    /// The longest runs of turns one `State::step` can pass, built by hand with every choice but
    /// one forced (no Copper or Curse left to buy, nothing in the other player's cards). First:
    /// the step that plays Outpost in P0's turn 1 runs P0's Outpost turn, three Estates that
    /// return nothing, and stops at the first decision of P1's possessed turn (A1). Second: the
    /// step that plays Outpost again in that Outpost turn passes the Outpost turn it reserves,
    /// which lapses as P0's third turn in a row, runs P1's possessed turn, which returns nothing,
    /// and stops at the first decision of P1's own turn. Each starts two turns and no more, so a
    /// row's turn number rises by two at most between calls, extra and lapsed turns included.
    #[test]
    fn a_step_through_an_outpost_turn_a_lapsed_turn_and_a_possessed_turn_starts_two_turns() {
        use crate::selfcheck::kit::{id, Game, Loc, P0, P1};
        let forced = || {
            let mut g = Game::with(&["Possession", "Outpost", "Village"], Rules::default(), 17);
            g.drain(id::COPPER, 46);
            g.drain(id::CURSE, 10);
            g.arrange(P1, &[], &[], &[], &[]);
            g
        };
        let mut g = forced();
        let top = [id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE];
        g.arrange(P0, &[id::VILLAGE, id::POSSESSION, id::OUTPOST], &top, &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.play(id::POSSESSION);
        g.play(id::OUTPOST);
        assert_eq!(
            g.turn(),
            (P1, TurnKind::Possessed, 3),
            "turn 2, P0's Outpost turn of three Estates, returned nothing"
        );
        assert_eq!((g.actor(), g.legal()), (Some(P0), vec![Choice::Stop]), "A1: the possessor gets the first decision");
        assert_eq!(g.max.extra_turns, [1, 1]);

        let mut g = forced();
        let top = [id::ESTATE, id::OUTPOST, id::ESTATE, id::ESTATE];
        g.arrange(P0, &[id::VILLAGE, id::POSSESSION, id::OUTPOST], &top, &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.play(id::POSSESSION);
        g.play(id::OUTPOST);
        assert_eq!((g.turn(), g.size(Loc::Hand(P0))), ((P0, TurnKind::Outpost, 2), 3));
        let before = (g.max.extra_turns, g.max.extra_turns_not_taken);
        assert_eq!(before, ([1, 0], [0, 0]));
        g.play(id::OUTPOST);
        assert_eq!(g.turn(), (P1, TurnKind::Normal, 4), "turns 3 and 4 started, the lapsed turn between took none");
        assert_eq!((g.actor(), g.legal()), (Some(P1), vec![Choice::Stop]), "A1: turn 3 returned nothing");
        assert_eq!(
            (g.max.extra_turns, g.max.extra_turns_not_taken),
            ([1, 1], [1, 0]),
            "a possessed turn ran, an Outpost turn lapsed"
        );
        assert!(g.s.turn.number <= 2 + 2 && MAX_TURN_LIMIT + 2 == encode::MAX_TURN);
    }

    /// The row's policy for the largest limit with extra turns: plays an Action whenever it can,
    /// Possession and Outpost first; plays every Treasure; buys up to two Potions, four Possessions,
    /// four Outposts and eight Silvers in the whole game and nothing else, so no pile runs out, no
    /// Province is bought, and the game never ends by its rules; answers anything else with its
    /// first legal choice.
    struct ExtraTurnPolicy {
        bought: std::collections::HashMap<CardId, u8>,
    }

    impl ExtraTurnPolicy {
        fn answer(&mut self, row: &[i16]) -> u16 {
            use crate::decision::Asker;
            use crate::turn::Phase;
            let d = encode::Decoded::new(row);
            let legal = d.legal().expect("the row's player decides");
            let card = |name: &str| Choice::Card(CardId::by_name(name).expect("a card"));
            let asker = d.decision().expect("a decision").kind;
            let pick = match (asker.asker, asker.step) {
                (Asker::Turn(Phase::Action), 0) => ["Possession", "Outpost"]
                    .iter()
                    .map(|n| card(n))
                    .chain(legal.iter().copied().filter(|c| matches!(c, Choice::Card(_))))
                    .find(|c| legal.contains(c)),
                (Asker::Turn(Phase::Treasure), 0) => Some(Choice::Mode(0)).filter(|c| legal.contains(c)),
                (Asker::Turn(Phase::Buy), 0) => {
                    let caps = [("Possession", 4), ("Outpost", 4), ("Potion", 2), ("Silver", 8)];
                    let c = caps.iter().find(|&&(n, cap)| {
                        let id = CardId::by_name(n).expect("a card");
                        legal.contains(&card(n)) && self.bought.get(&id).copied().unwrap_or(0) < cap
                    });
                    c.map(|&(n, _)| {
                        *self.bought.entry(CardId::by_name(n).expect("a card")).or_default() += 1;
                        card(n)
                    })
                    .or(Some(Choice::Stop))
                }
                _ => None,
            };
            pick.unwrap_or(legal[0]).index()
        }
    }

    /// The largest limit with extra turns in the game: a game of Possession and Outpost that
    /// never ends by its rules runs to `MAX_TURN_LIMIT` with Outpost and possessed turns all the
    /// way, no step starts more than two turns, every row on the way is written, and the game ends
    /// at the limit before its turn number leaves the encoding.
    #[test]
    fn a_game_with_extra_turns_at_the_largest_limit_ends_before_the_encoding_overflows() {
        let names = [
            "Possession",
            "Outpost",
            "Village",
            "Smithy",
            "Moat",
            "Merchant",
            "Market",
            "Festival",
            "Laboratory",
            "Library",
        ];
        let kingdom = Kingdom::from_names(&names, &[]).expect("cards setup accepts");
        let mut e =
            VecEnv::new(1, SEED, Rules::default(), Box::new(FixedKingdom(kingdom)), MAX_TURN_LIMIT).expect("n > 0");
        let mut a = Arrays::new(1);
        e.reset(&mut a.buffers()).expect("set up");
        let mut policy = ExtraTurnPolicy { bought: Default::default() };
        let (mut calls, mut widest, mut kinds) = (0u32, 0u16, [0u64; 3]);
        while !a.done[0] {
            let before = e.state(0).expect("a game").turn.number;
            let action = policy.answer(a.obs(0));
            e.step(&[action], &mut a.buffers()).expect("no error on the way to the limit");
            calls += 1;
            let after =
                e.ended().first().map_or_else(|| e.state(0).expect("a game").turn.number, |x| x.state.turn.number);
            widest = widest.max(after - before);
            if !a.done[0] {
                kinds[e.state(0).expect("a game").turn.kind as usize] += 1;
            }
        }
        println!(
            "calls to the largest limit with extra turns: {calls} widest step {widest} rows by turn kind {kinds:?}"
        );
        assert!(a.ended_limit[0]);
        let past = e.ended()[0].state.turn.number;
        assert!(past > MAX_TURN_LIMIT && past <= encode::MAX_TURN, "{past}");
        assert!(widest <= 2, "{widest}");
        assert!(kinds[TurnKind::Outpost as usize] > 1000 && kinds[TurnKind::Possessed as usize] > 1000, "{kinds:?}");
    }

    /// A `reset` that cannot set up a game starts none: the games that ran before it stay, and the
    /// next step works.
    #[test]
    fn a_reset_that_fails_to_set_up_a_game_leaves_the_running_games_alone() {
        let n = 2;
        let rule = FailsAfter { calls: 0.into(), after: n as u32 };
        let mut e = VecEnv::new(n, SEED, Rules::default(), Box::new(rule), DEFAULT_TURN_LIMIT).expect("n > 0");
        let mut a = Arrays::new(n);
        e.reset(&mut a.buffers()).expect("the first n games set up");
        let (rows_before, states_before) =
            (a.obs.clone(), (0..n).map(|i| *e.state(i).expect("a game")).collect::<Vec<_>>());
        assert!(matches!(e.reset(&mut a.buffers()), Err(BatchError::Setup { game: 0, .. })));
        assert_eq!(a.obs, rows_before, "the arrays were not touched");
        assert!((0..n).all(|i| e.state(i) == Some(&states_before[i])), "the games stayed");
        e.step(&[first_legal(&a, 0), first_legal(&a, 1)], &mut a.buffers()).expect("the old games still step");
    }

    /// The rulebook's rule (Dominion2nd p.6, Dominion-Alchemy-Rules p.6), read from points and
    /// each player's normal turns: most points wins; on equal points the player with fewer turns
    /// wins, extra turns (Outpost, possessed) not counted; equal turns share.
    fn rulebook(r: &GameResult, normal: [u16; 2]) -> [i8; 2] {
        match (r.vp[0].cmp(&r.vp[1]), normal[0].cmp(&normal[1])) {
            (core::cmp::Ordering::Greater, _) => [1, -1],
            (core::cmp::Ordering::Less, _) => [-1, 1],
            (_, core::cmp::Ordering::Less) => [1, -1],
            (_, core::cmp::Ordering::Greater) => [-1, 1],
            _ => [0, 0],
        }
    }

    /// Over the default pool, and in kingdoms with Outpost and Possession played by
    /// the greedy agent, where the final turn number counts extra turns and the normal turns do
    /// not.
    #[test]
    fn the_outcome_is_the_rulebook_s_including_ties_broken_by_turns() {
        let mut seen = [0u32; 4];
        let mut pick = Rng::new(SEED);
        let mut g = 0;
        let with = WithCards { pool: &KINGDOM_CARDS, cards: &["Possession", "Outpost"] };
        while seen[1] == 0 || seen[2] == 0 || seen[3] == 0 {
            g += 1;
            assert!(g < 20_000, "no game with equal points in 20,000: {seen:?}");
            let mut chance = Rng::new(pick.next_u64());
            let greedy = g % 2 == 0;
            let k = if greedy {
                with.generate(&mut pick).expect("set up")
            } else {
                crate::selfcheck::random_kingdom(&mut pick)
            };
            let mut s = k.start(Rules::default(), &mut chance).expect("set up");
            let mut extra = false;
            while let Status::Decide(d) = s.status() {
                extra |= s.turn.kind != TurnKind::Normal;
                let legal = s.legal();
                let agent = if greedy { Agent::Greedy } else { Agent::Uniform };
                s.step(crate::selfcheck::choose(agent, d, &legal, &mut pick), &mut chance).expect("legal");
            }
            let r = s.status().over().expect("over");
            let normal = [0, 1].map(|p| s.tokens[p].normal_turns);
            assert_eq!(outcome(&r), rulebook(&r, normal), "game {g}: {r:?} normal turns {normal:?}");
            seen[0] += 1;
            seen[3] += u32::from(extra);
            if r.vp[0] == r.vp[1] {
                seen[if normal[0] != normal[1] { 1 } else { 2 }] += 1;
            }
        }
        println!(
            "outcomes checked: games={} equal points, fewer normal turns={} equal turns={} games with extra turns={}",
            seen[0], seen[1], seen[2], seen[3]
        );
    }
}
