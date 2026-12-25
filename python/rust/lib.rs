//! The native module `dominion._core`: the engine's `VecEnv` and a single-game handle over NumPy
//! arrays. The Python package (`src/dominion/`) wraps it; the design is in
//! `docs/design/batch-and-python.md`.
//!
//! Arrays cross without a copy, except the caller's `actions`: `VecEnv.step` borrows the output
//! arrays and the engine writes into them with the GIL released, but it copies the answers once
//! first, so what it checks is what it applies. `Game.observe` allocates its arrays in NumPy and
//! writes them in place.

use dominion_engine::encode::{self, Kinds};
use dominion_engine::{
    accepted_kingdom_cards, actor_row, cut_result, game_seeds, outcome, random_kingdoms, Asker, BatchError, Buffers,
    CardId, Choice, FixedKingdom, GameResult, Kingdom, KingdomRule, ListedKingdoms, Phase, Placed, Player, Rng, Rules,
    SetupError, State, VecEnv as Env, Zone, CARD_COUNT, DEFAULT_TURN_LIMIT, MAX_TURN_LIMIT,
};
use numpy::{PyArray1, PyArrayMethods, PyReadonlyArray1, PyReadwriteArray1, PyReadwriteArray2};
use pyo3::create_exception;
use pyo3::exceptions::{PyOverflowError, PyRuntimeError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict};

mod search;

create_exception!(_core, IllegalActionError, PyValueError, "An action the decision does not offer.");
create_exception!(_core, GameOverError, PyRuntimeError, "A call that needs a decision on a game that has ended.");

/// A Python integer, or `None` when it does not fit in an `i128`. `TypeError` for a `bool` (which
/// Python counts as an integer) and for anything else that is not an integer.
fn big_int(obj: &Bound<'_, PyAny>, what: &str) -> PyResult<Option<i128>> {
    if obj.is_instance_of::<PyBool>() {
        return Err(PyTypeError::new_err(format!("{what} must be an integer, not a bool")));
    }
    match obj.extract::<i128>() {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.is_instance_of::<PyOverflowError>(obj.py()) => Ok(None),
        Err(e) => Err(e),
    }
}

/// A Python integer, `ValueError` when it is too large for any argument here.
fn int(obj: &Bound<'_, PyAny>, what: &str) -> PyResult<i128> {
    big_int(obj, what)?.ok_or_else(|| PyValueError::new_err(format!("{what} is out of range")))
}

/// An integer argument in `lo..=hi`; `ValueError` outside, `TypeError` for a non-integer.
fn ranged<T: TryFrom<i128>>(obj: &Bound<'_, PyAny>, what: &str, lo: i128, hi: i128) -> PyResult<T> {
    let v = int(obj, what)?;
    match T::try_from(v) {
        Ok(t) if (lo..=hi).contains(&v) => Ok(t),
        _ => Err(PyValueError::new_err(format!("{what} {v} is outside {lo}..={hi}"))),
    }
}

fn seed_arg(obj: &Bound<'_, PyAny>) -> PyResult<u64> {
    ranged(obj, "seed", 0, u64::MAX as i128)
}

fn games_arg(obj: &Bound<'_, PyAny>) -> PyResult<usize> {
    ranged(obj, "n", 1, u32::MAX as i128)
}

fn row_arg(obj: &Bound<'_, PyAny>) -> PyResult<usize> {
    ranged(obj, "row", 0, u32::MAX as i128)
}

fn limit_arg(obj: &Bound<'_, PyAny>) -> PyResult<u16> {
    ranged(obj, "turn_limit", 1, MAX_TURN_LIMIT as i128)
}

fn viewer_arg(obj: &Bound<'_, PyAny>) -> PyResult<Player> {
    match ranged::<u8>(obj, "viewer", 0, 1)? {
        0 => Ok(Player::P0),
        _ => Ok(Player::P1),
    }
}

/// An action index; `IllegalActionError` for an integer outside the action space, however large.
fn action_arg(obj: &Bound<'_, PyAny>) -> PyResult<u16> {
    let outside =
        |v: &dyn std::fmt::Display| IllegalActionError::new_err(format!("action {v} is outside 0..{}", Choice::SPACE));
    match big_int(obj, "action")? {
        None => {
            let text = obj.str().map_or_else(|_| "(too many digits to print)".to_string(), |s| s.to_string());
            Err(outside(&text))
        }
        Some(v) => u16::try_from(v).ok().filter(|&a| (a as usize) < Choice::SPACE).ok_or_else(|| outside(&v)),
    }
}

fn game_arg(obj: &Bound<'_, PyAny>) -> PyResult<u64> {
    ranged(obj, "game", 0, u64::MAX as i128)
}

fn card_arg(obj: &Bound<'_, PyAny>) -> PyResult<u16> {
    ranged(obj, "card number", 0, CARD_COUNT as i128 - 1)
}

fn setup_message(e: &SetupError) -> String {
    match e {
        SetupError::UnknownName(name) => format!("no card named '{name}'"),
        SetupError::NotImplemented(c) => format!("{} has no implementation in the engine", c.name()),
        SetupError::NotRunYet(c) => format!("the engine does not run {} yet", c.name()),
        SetupError::LootsMissing { card, missing } => {
            let missing: Vec<_> = missing.iter().map(|c| c.name()).collect();
            format!("{} gains Loots, and the engine does not run {} yet", card.name(), missing.join(" and "))
        }
        SetupError::NotAKingdomPile(c) => format!("{} is not a kingdom pile", c.name()),
        SetupError::NotALandscape(c) => format!("{} is not a landscape", c.name()),
        SetupError::Duplicate(c) => format!("{} is named twice", c.name()),
        SetupError::TooManyKinds { need, max } => {
            format!("the kingdom needs {need} kinds of card and a game holds at most {max}: name fewer cards")
        }
        SetupError::Capacity { what, need, max } => {
            format!("the kingdom needs {need} of {what}, and at most {max} fit: name a kingdom that needs fewer")
        }
        SetupError::RuleUnknown => "the rule that chooses kingdoms is not known".to_string(),
        SetupError::Mouse { card: Some(c), why } => format!("{} cannot be Way of the Mouse's card: {why}", c.name()),
        SetupError::Mouse { card: None, why } => format!("Way of the Mouse: {why}"),
        SetupError::Added { by, pile: Some(c), why } => format!("{} for {}: {why}", c.name(), by.name()),
        SetupError::Added { by, pile: None, why } => format!("{}: {why}", by.name()),
        SetupError::Way { card, why } => format!("{}: {why}", card.name()),
        SetupError::Ally { card, why } => format!("{}: {why}", card.name()),
        SetupError::Trait { card, why } => format!("Trait: {}: {why}", card.name()),
        SetupError::NotEncoded { card, why } => {
            format!("the engine runs {}, but {why}: such a game has no encoded row yet", card.name())
        }
    }
}

fn setup_error(e: SetupError) -> PyErr {
    PyValueError::new_err(format!("kingdom: {}", setup_message(&e)))
}

/// The `traits` or the `added` argument (`what`), a dict from each card's name to its pile's, as pairs
/// in the dict's own order, so that the same call builds the same kingdom in every process.
fn pile_pairs(what: &str, pairs: Option<&Bound<'_, PyDict>>) -> PyResult<Vec<(String, String)>> {
    let whose = if what == "traits" { "Trait's" } else { "card's" };
    let pair = |(t, pile): (Bound<'_, PyAny>, Bound<'_, PyAny>)| match (t.extract(), pile.extract()) {
        (Ok(t), Ok(pile)) => Ok((t, pile)),
        _ => Err(PyTypeError::new_err(format!(
            "{what} maps each {whose} name to its pile's name, two strings, not {t}: {pile}"
        ))),
    };
    pairs.into_iter().flat_map(|d| d.iter()).map(pair).collect()
}

/// What a caller asks of a kingdom beside its ten cards.
#[derive(Default)]
struct Asked {
    /// Events, Ways, Traits.
    landscapes: Vec<String>,
    /// Way of the Mouse's card.
    mouse: Option<String>,
    /// Each Trait with its pile.
    traits: Vec<(String, String)>,
    /// Each card whose setup adds a pile, with that pile (Young Witch and the Bane).
    added: Vec<(String, String)>,
    colony: bool,
    shelters: bool,
}

/// Ten kingdom cards by name, with what is asked beside them.
fn kingdom(names: &[String], asked: &Asked) -> PyResult<Kingdom> {
    let Asked { landscapes, mouse, traits, added, colony, shelters } = asked;
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let lands: Vec<&str> = landscapes.iter().map(String::as_str).collect();
    let mut k = Kingdom::from_names(&refs, &lands).map_err(setup_error)?;
    for (by, pile) in added {
        k = k.with_added(by, pile).map_err(setup_error)?;
    }
    if let Some(card) = mouse {
        k = k.with_mouse(card).map_err(setup_error)?;
    }
    for (name, pile) in traits {
        k = k.with_trait(name, pile).map_err(setup_error)?;
    }
    if *colony {
        k = k.with_colony().map_err(setup_error)?;
    }
    if *shelters {
        k = k.with_shelters().map_err(setup_error)?;
    }
    if names.len() != 10 {
        return Err(PyValueError::new_err(format!("kingdom: names {} kingdom cards, not ten", names.len())));
    }
    Ok(k)
}

/// A game of `k` as the batch environment and the single-game handle set it up: the engine's
/// start, then the encoding's own check (`encode::check_setup`).
fn set_up(k: Kingdom, rules: Rules, chance: &mut Rng) -> PyResult<State> {
    let state = k.start(rules, chance).map_err(setup_error)?;
    encode::check_setup(&state.observe(Player::P0)).map_err(setup_error)?;
    Ok(state)
}

/// The kingdom a caller named, or `None` for random ones; landscapes, Traits and a Way's card
/// need a named kingdom.
fn named_kingdom(kingdom: Option<Vec<String>>, asked: Asked) -> PyResult<Option<Kingdom>> {
    let Asked { landscapes, mouse, traits, added, colony, shelters } = &asked;
    let nothing = landscapes.is_empty() && mouse.is_none() && traits.is_empty() && added.is_empty();
    match kingdom {
        Some(names) => Ok(Some(self::kingdom(&names, &asked)?)),
        None if nothing && !colony && !shelters => Ok(None),
        None => Err(PyValueError::new_err(
            "kingdom: landscapes, Traits, a Way's card, an added pile, Colony and Shelters need a named kingdom",
        )),
    }
}

/// The kingdoms of a list, each ten kingdom cards by name, checked as a named kingdom is. A refusal
/// says which entry it is about.
fn listed_kingdoms(lists: &[Vec<String>], rules: Rules, seed: u64) -> PyResult<ListedKingdoms> {
    let one = |names: &Vec<String>| {
        let k = kingdom(names, &Asked::default())?;
        set_up(k, rules, &mut Rng::new(seed))?;
        Ok(k)
    };
    let named = |(i, names)| {
        one(names)
            .map_err(|e: PyErr| Python::attach(|py| PyValueError::new_err(format!("kingdoms[{i}]: {}", e.value(py)))))
    };
    let list = lists.iter().enumerate().map(named).collect::<PyResult<_>>()?;
    ListedKingdoms::new(list).ok_or_else(|| PyValueError::new_err("kingdoms: the list is empty"))
}

/// What a set-up failure says. A failed `reset` starts no game and leaves the games that ran, so
/// it says nothing about which games run; a failed `step` fails after the other games moved, and
/// the environment holds no games until `reset`.
fn setup_text(game: u64, error: &SetupError, games_moved: bool) -> String {
    let reason = format!("game {game} could not be set up ({})", setup_message(error));
    if games_moved {
        format!("{reason}; no games are running: call reset first")
    } else {
        reason
    }
}

/// The exception for an error of `reset` or of a call that moved no game.
fn batch_error(e: BatchError) -> PyErr {
    match e {
        BatchError::Illegal { .. } => IllegalActionError::new_err(e.to_string()),
        BatchError::Setup { game, error } => PyValueError::new_err(setup_text(game, &error, false)),
        BatchError::Encode { .. } | BatchError::NotReset => PyRuntimeError::new_err(e.to_string()),
        BatchError::Shape { .. } | BatchError::TurnLimit { .. } | BatchError::Place { .. } => {
            PyValueError::new_err(e.to_string())
        }
    }
}

/// The exception for an error of `step`.
fn step_error(e: BatchError) -> PyErr {
    match e {
        BatchError::Setup { game, error } => PyValueError::new_err(setup_text(game, &error, true)),
        e => batch_error(e),
    }
}

/// The engine's batch environment. The Python class `dominion.VecEnv` allocates the arrays and
/// calls this.
#[pyclass(module = "dominion._core", name = "NativeVecEnv")]
struct NativeVecEnv {
    env: Env,
}

#[pymethods]
impl NativeVecEnv {
    #[new]
    #[pyo3(signature = (n, seed, kingdom=None, auto_single=true, turn_limit=DEFAULT_TURN_LIMIT, landscapes=Vec::new(), mouse=None, traits=None, kingdoms=None, added=None, colony=false, shelters=false))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        #[pyo3(from_py_with = games_arg)] n: usize,
        #[pyo3(from_py_with = seed_arg)] seed: u64,
        kingdom: Option<Vec<String>>,
        auto_single: bool,
        #[pyo3(from_py_with = limit_arg)] turn_limit: u16,
        landscapes: Vec<String>,
        mouse: Option<String>,
        traits: Option<Bound<'_, PyDict>>,
        kingdoms: Option<Vec<Vec<String>>>,
        added: Option<Bound<'_, PyDict>>,
        colony: bool,
        shelters: bool,
    ) -> PyResult<Self> {
        let rules = Rules { auto_single };
        let traits = pile_pairs("traits", traits.as_ref())?;
        let added = pile_pairs("added", added.as_ref())?;
        let named = named_kingdom(kingdom, Asked { landscapes, mouse, traits, added, colony, shelters })?;
        let rule: Box<dyn KingdomRule + Send + Sync> = match (named, kingdoms) {
            (Some(_), Some(_)) => {
                return Err(PyValueError::new_err("name one kingdom or a list of kingdoms, not both"))
            }
            (None, Some(lists)) => Box::new(listed_kingdoms(&lists, rules, seed)?),
            (Some(k), None) => {
                // A kingdom the engine or the encoding refuses fails here, with the engine's
                // message, and not at the first `reset`.
                set_up(k, rules, &mut Rng::new(seed))?;
                Box::new(FixedKingdom(k))
            }
            (None, None) => Box::new(random_kingdoms()),
        };
        let env = Env::new(n, seed, rules, rule, turn_limit).map_err(batch_error)?;
        Ok(NativeVecEnv { env })
    }

    #[getter]
    fn n(&self) -> usize {
        self.env.rows()
    }

    #[getter]
    fn turn_limit(&self) -> u16 {
        self.env.turn_limit()
    }

    #[allow(clippy::too_many_arguments)]
    fn reset(
        &mut self,
        py: Python<'_>,
        mut obs: PyReadwriteArray2<'_, i16>,
        mut mask: PyReadwriteArray2<'_, bool>,
        mut seat: PyReadwriteArray1<'_, u8>,
        mut seat_a: PyReadwriteArray1<'_, u8>,
        mut game: PyReadwriteArray1<'_, u64>,
        mut done: PyReadwriteArray1<'_, bool>,
        mut score: PyReadwriteArray2<'_, i16>,
        mut outcome: PyReadwriteArray2<'_, i8>,
        mut ended_game: PyReadwriteArray1<'_, u64>,
        mut ended_seat_a: PyReadwriteArray1<'_, u8>,
        mut ended_limit: PyReadwriteArray1<'_, bool>,
        mut ended_card: PyReadwriteArray2<'_, i16>,
        mut ended_supply: PyReadwriteArray2<'_, i16>,
        mut ended_trash: PyReadwriteArray2<'_, i16>,
    ) -> PyResult<()> {
        let mut out = Buffers {
            obs: obs.as_slice_mut()?,
            mask: mask.as_slice_mut()?,
            seat: seat.as_slice_mut()?,
            seat_a: seat_a.as_slice_mut()?,
            game: game.as_slice_mut()?,
            done: done.as_slice_mut()?,
            score: score.as_slice_mut()?,
            outcome: outcome.as_slice_mut()?,
            ended_game: ended_game.as_slice_mut()?,
            ended_seat_a: ended_seat_a.as_slice_mut()?,
            ended_limit: ended_limit.as_slice_mut()?,
            ended_card: ended_card.as_slice_mut()?,
            ended_supply: ended_supply.as_slice_mut()?,
            ended_trash: ended_trash.as_slice_mut()?,
        };
        let env = &mut self.env;
        py.detach(|| env.reset(&mut out)).map_err(batch_error)
    }

    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        py: Python<'_>,
        actions: PyReadonlyArray1<'_, u16>,
        mut obs: PyReadwriteArray2<'_, i16>,
        mut mask: PyReadwriteArray2<'_, bool>,
        mut seat: PyReadwriteArray1<'_, u8>,
        mut seat_a: PyReadwriteArray1<'_, u8>,
        mut game: PyReadwriteArray1<'_, u64>,
        mut done: PyReadwriteArray1<'_, bool>,
        mut score: PyReadwriteArray2<'_, i16>,
        mut outcome: PyReadwriteArray2<'_, i8>,
        mut ended_game: PyReadwriteArray1<'_, u64>,
        mut ended_seat_a: PyReadwriteArray1<'_, u8>,
        mut ended_limit: PyReadwriteArray1<'_, bool>,
        mut ended_card: PyReadwriteArray2<'_, i16>,
        mut ended_supply: PyReadwriteArray2<'_, i16>,
        mut ended_trash: PyReadwriteArray2<'_, i16>,
    ) -> PyResult<()> {
        // One copy of the caller's answers: the check and the apply below both read it, so a
        // thread that writes the caller's array during the call cannot make them differ.
        let actions = actions.as_slice()?.to_vec();
        let mut out = Buffers {
            obs: obs.as_slice_mut()?,
            mask: mask.as_slice_mut()?,
            seat: seat.as_slice_mut()?,
            seat_a: seat_a.as_slice_mut()?,
            game: game.as_slice_mut()?,
            done: done.as_slice_mut()?,
            score: score.as_slice_mut()?,
            outcome: outcome.as_slice_mut()?,
            ended_game: ended_game.as_slice_mut()?,
            ended_seat_a: ended_seat_a.as_slice_mut()?,
            ended_limit: ended_limit.as_slice_mut()?,
            ended_card: ended_card.as_slice_mut()?,
            ended_supply: ended_supply.as_slice_mut()?,
            ended_trash: ended_trash.as_slice_mut()?,
        };
        let env = &mut self.env;
        py.detach(|| env.step(&actions, &mut out)).map_err(step_error)
    }

    /// Puts a deal of each game's position into its row (`Env::place`). `GameOverError` for a game
    /// that has ended, at its turn limit too; nothing is changed then.
    #[allow(clippy::too_many_arguments)]
    fn place(
        &mut self,
        py: Python<'_>,
        rows: PyReadonlyArray1<'_, u64>,
        games: Vec<PyRef<'_, Game>>,
        seeds: PyReadonlyArray1<'_, u64>,
        mut obs: PyReadwriteArray2<'_, i16>,
        mut mask: PyReadwriteArray2<'_, bool>,
        mut seat: PyReadwriteArray1<'_, u8>,
        mut seat_a: PyReadwriteArray1<'_, u8>,
        mut game: PyReadwriteArray1<'_, u64>,
        mut done: PyReadwriteArray1<'_, bool>,
        mut score: PyReadwriteArray2<'_, i16>,
        mut outcome: PyReadwriteArray2<'_, i8>,
        mut ended_game: PyReadwriteArray1<'_, u64>,
        mut ended_seat_a: PyReadwriteArray1<'_, u8>,
        mut ended_limit: PyReadwriteArray1<'_, bool>,
        mut ended_card: PyReadwriteArray2<'_, i16>,
        mut ended_supply: PyReadwriteArray2<'_, i16>,
        mut ended_trash: PyReadwriteArray2<'_, i16>,
    ) -> PyResult<()> {
        let (rows, seeds) = (rows.as_slice()?, seeds.as_slice()?);
        if rows.len() != games.len() || rows.len() != seeds.len() {
            let (r, g, s) = (rows.len(), games.len(), seeds.len());
            return Err(PyValueError::new_err(format!("{r} rows, {g} games and {s} seeds: give one of each per row")));
        }
        let mut placed = Vec::with_capacity(rows.len());
        for ((&row, game), &seed) in rows.iter().zip(&games).zip(seeds) {
            game.deciding()?;
            placed.push(Placed { row: row as usize, state: &game.state, kinds: &game.kinds, seed });
        }
        let mut out = Buffers {
            obs: obs.as_slice_mut()?,
            mask: mask.as_slice_mut()?,
            seat: seat.as_slice_mut()?,
            seat_a: seat_a.as_slice_mut()?,
            game: game.as_slice_mut()?,
            done: done.as_slice_mut()?,
            score: score.as_slice_mut()?,
            outcome: outcome.as_slice_mut()?,
            ended_game: ended_game.as_slice_mut()?,
            ended_seat_a: ended_seat_a.as_slice_mut()?,
            ended_limit: ended_limit.as_slice_mut()?,
            ended_card: ended_card.as_slice_mut()?,
            ended_supply: ended_supply.as_slice_mut()?,
            ended_trash: ended_trash.as_slice_mut()?,
        };
        let env = &mut self.env;
        py.detach(|| env.place(&placed, &mut out)).map_err(batch_error)
    }

    /// A handle on a copy of the game in row `i`, holding its true state, hidden cards and all,
    /// with a chance source of its own from `seed`: the copy cannot see the batch game's future
    /// draws. For a developer and a referee; a search starts from `sample_game`.
    fn debug_true_game(
        &self,
        #[pyo3(from_py_with = row_arg)] i: usize,
        #[pyo3(from_py_with = seed_arg)] seed: u64,
    ) -> PyResult<Game> {
        let (state, kinds) = self.row(i)?;
        Ok(Game::of(*state, Rng::new(seed), *kinds, self.env.turn_limit()))
    }

    /// A handle on a game dealt at random from what the deciding player of row `i` knows: the
    /// same sampling as `Game.determinize`. Its chance source continues the stream from `seed`.
    fn sample_game(
        &self,
        #[pyo3(from_py_with = row_arg)] i: usize,
        #[pyo3(from_py_with = seed_arg)] seed: u64,
    ) -> PyResult<Game> {
        let (state, kinds) = self.row(i)?;
        let actor = state.decision().expect("a game in a row is at a decision").actor;
        let mut rng = Rng::new(seed);
        let sample = state.observe(actor).determinize(&mut rng);
        Ok(Game::of(sample, rng, *kinds, self.env.turn_limit()))
    }

    /// The true state of the game in row `i`, hidden cards included. Never a policy's input.
    fn debug_true_state(&self, #[pyo3(from_py_with = row_arg)] i: usize) -> PyResult<String> {
        Ok(format!("{:#?}", self.row(i)?.0))
    }

    /// Nanoseconds spent so far stepping the engine, starting games and writing rows.
    fn timing(&self) -> (u64, u64, u64, u64, u64, u64) {
        let t = self.env.timing();
        (t.steps, t.rows_written, t.games_started, t.engine_ns, t.start_ns, t.write_ns)
    }
}

impl NativeVecEnv {
    fn row(&self, i: usize) -> PyResult<(&State, &Kinds)> {
        if i >= self.env.rows() {
            return Err(PyValueError::new_err(format!("row {i} is outside 0..{}", self.env.rows())));
        }
        match (self.env.state(i), self.env.kinds(i)) {
            (Some(s), Some(k)) => Ok((s, k)),
            _ => Err(batch_error(BatchError::NotReset)),
        }
    }
}

/// One game, for search or for a referee: the state, its own chance source, its kinds, and its
/// turn limit.
#[pyclass(module = "dominion._core")]
struct Game {
    state: State,
    chance: Rng,
    kinds: Kinds,
    limit: u16,
    /// The turn number of the decision a step reached past the limit, where the game ended.
    stopped: Option<u16>,
}

impl Game {
    fn of(state: State, chance: Rng, kinds: Kinds, limit: u16) -> Game {
        Game { state, chance, kinds, limit, stopped: None }
    }

    fn deciding(&self) -> PyResult<()> {
        match (self.stopped, self.state.decision()) {
            (None, Some(_)) => Ok(()),
            (Some(turn), _) => Err(GameOverError::new_err(format!(
                "the game ended at the turn limit {} (turn {turn}): no decision",
                self.limit
            ))),
            (None, None) => Err(GameOverError::new_err("the game is over: no decision")),
        }
    }
}

#[pymethods]
impl Game {
    /// A new game of the ten kingdom cards named by `kingdom`, its chance outcomes from `seed`.
    /// It holds the true state: the referee's object.
    #[new]
    #[pyo3(signature = (kingdom, seed, auto_single=true, turn_limit=DEFAULT_TURN_LIMIT, landscapes=Vec::new(), mouse=None, traits=None, added=None, colony=false, shelters=false))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        kingdom: Vec<String>,
        #[pyo3(from_py_with = seed_arg)] seed: u64,
        auto_single: bool,
        #[pyo3(from_py_with = limit_arg)] turn_limit: u16,
        landscapes: Vec<String>,
        mouse: Option<String>,
        traits: Option<Bound<'_, PyDict>>,
        added: Option<Bound<'_, PyDict>>,
        colony: bool,
        shelters: bool,
    ) -> PyResult<Self> {
        let mut chance = Rng::new(seed);
        let traits = pile_pairs("traits", traits.as_ref())?;
        let added = pile_pairs("added", added.as_ref())?;
        let k = self::kingdom(&kingdom, &Asked { landscapes, mouse, traits, added, colony, shelters })?;
        let state = set_up(k, Rules { auto_single }, &mut chance)?;
        let kinds = Kinds::of(&state.observe(Player::P0));
        Ok(Game::of(state, chance, kinds, turn_limit))
    }

    /// A game taken up at the start of turn `turn`: each player owns the cards of `decks`, by name,
    /// just shuffled, `trash` lies in the trash and the rest is in the Supply.
    #[staticmethod]
    #[pyo3(signature = (kingdom, seed, turn, decks, trash=Vec::new(), turn_limit=DEFAULT_TURN_LIMIT))]
    fn later(
        kingdom: Vec<String>,
        #[pyo3(from_py_with = seed_arg)] seed: u64,
        turn: u16,
        decks: [Vec<(String, u8)>; 2],
        trash: Vec<(String, u8)>,
        #[pyo3(from_py_with = limit_arg)] turn_limit: u16,
    ) -> PyResult<Self> {
        let mut chance = Rng::new(seed);
        let k = self::kingdom(&kingdom, &Asked::default())?;
        let cards = |named: &[(String, u8)]| {
            let card = |name: &str| {
                CardId::by_name(name).ok_or_else(|| PyValueError::new_err(format!("no card named {name:?}")))
            };
            named.iter().map(|(name, n)| Ok((card(name)?, *n))).collect::<PyResult<Vec<_>>>()
        };
        let (a, b, t) = (cards(&decks[0])?, cards(&decks[1])?, cards(&trash)?);
        let state = k
            .start_later(Rules::default(), turn, [&a, &b], &t, &mut chance)
            .map_err(setup_error)?
            .ok_or_else(|| PyValueError::new_err("the game does not have these cards, or no turn 0"))?;
        let kinds = Kinds::of(&state.observe(Player::P0));
        Ok(Game::of(state, chance, kinds, turn_limit))
    }

    /// `(actor, subject, asker_kind, asker, step)` of the decision in progress, public to both
    /// players; `None` when the game is over or ended at the turn limit.
    #[getter]
    fn decision(&self) -> Option<(u8, u8, i16, i16, u8)> {
        if self.stopped.is_some() {
            return None;
        }
        let d = self.state.decision()?;
        let (kind, asker) = match d.kind.asker {
            Asker::Turn(p) => (0, encode::PHASES.iter().position(|&q| q == p).expect("every phase is numbered") as i16),
            Asker::Card(c) => (1, c.index() as i16),
        };
        Some((d.actor.index() as u8, d.subject.index() as u8, kind, asker, d.kind.step))
    }

    #[getter]
    fn over(&self) -> bool {
        self.stopped.is_some() || self.state.decision().is_none()
    }

    #[getter]
    fn turn_limit(&self) -> u16 {
        self.limit
    }

    /// `((score by seat), (outcome by seat), turns, ended_limit)` once the game has ended, else
    /// `None`. A game ended at the turn limit gives the points as they stood there and who led on
    /// them (`cut_result`), its turn number past the limit, and `True`.
    #[getter]
    #[allow(clippy::type_complexity)]
    fn result(&self) -> Option<((i16, i16), (i8, i8), u16, bool)> {
        let cut = self.stopped.is_some();
        let r: GameResult = if cut { cut_result(&self.state) } else { self.state.status().over()? };
        let o = outcome(&r);
        Some(((r.vp[0], r.vp[1]), (o[0], o[1]), r.turns, cut))
    }

    /// `viewer`'s observation as `(obs, mask)`: the arrays a batch row holds. The mask is empty
    /// unless `viewer` is the deciding player. `GameOverError` after the turn limit ended the
    /// game.
    fn observe<'py>(
        &self,
        py: Python<'py>,
        #[pyo3(from_py_with = viewer_arg)] viewer: Player,
    ) -> PyResult<(Bound<'py, PyArray1<i16>>, Bound<'py, PyArray1<bool>>)> {
        if self.stopped.is_some() {
            self.deciding()?;
        }
        let obs = PyArray1::<i16>::zeros(py, encode::LEN, false);
        let mask = PyArray1::<bool>::zeros(py, Choice::SPACE, false);
        {
            let mut o = obs.readwrite();
            let row = o.as_slice_mut()?;
            let view = self.state.observe(viewer);
            encode::encode(&view, &self.kinds, row).map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
            let mut m = mask.readwrite();
            let m = m.as_slice_mut()?;
            for c in view.legal().as_ref().map_or(&[][..], |l| l.as_slice()) {
                m[c.index() as usize] = true;
            }
        }
        Ok((obs, mask))
    }

    /// The deciding player's legal choices: what that player's own observation lists.
    fn legal_mask<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray1<bool>>> {
        self.deciding()?;
        let mask = PyArray1::<bool>::zeros(py, Choice::SPACE, false);
        let mut row = vec![0i16; encode::LEN];
        {
            let mut m = mask.readwrite();
            actor_row(&self.state, &self.kinds, &mut row, m.as_slice_mut()?)
                .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
        }
        Ok(mask)
    }

    /// Answers the decision with `action` (a `Choice` index) and runs to the next decision. The
    /// game ends there when its turn number passed the turn limit.
    fn step(&mut self, #[pyo3(from_py_with = action_arg)] action: u16) -> PyResult<()> {
        self.deciding()?;
        let c = Choice::from_index(action).expect("action_arg keeps the index inside the action space");
        self.state
            .step(c, &mut self.chance)
            .map_err(|_| IllegalActionError::new_err(format!("action {action} is not legal here")))?;
        if let Some(d) = self.state.decision() {
            let turn = self.state.observe(d.actor).turn_number();
            if turn > self.limit {
                self.stopped = Some(turn);
            }
        }
        Ok(())
    }

    /// A copy of this game with a chance source of its own from `seed`.
    #[pyo3(name = "clone")]
    fn copy(&self, #[pyo3(from_py_with = seed_arg)] seed: u64) -> Game {
        Game { state: self.state, chance: Rng::new(seed), kinds: self.kinds, limit: self.limit, stopped: self.stopped }
    }

    /// A new handle on a state dealt at random from `viewer`'s observation: its hidden cards are
    /// a sample, not the real ones. Its chance source continues the stream from `seed`. When
    /// `viewer` is not the deciding player, the sample's own `legal_mask` is the one to step by.
    fn determinize(
        &self,
        #[pyo3(from_py_with = viewer_arg)] viewer: Player,
        #[pyo3(from_py_with = seed_arg)] seed: u64,
    ) -> Game {
        let mut rng = Rng::new(seed);
        let state = self.state.observe(viewer).determinize(&mut rng);
        Game { state, chance: rng, kinds: self.kinds, limit: self.limit, stopped: self.stopped }
    }

    /// The true state, hidden cards included. Never a policy's input.
    fn debug_true_state(&self) -> String {
        format!("{:#?}", self.state)
    }
}

/// Every field of an encoded row: `(name, offset, length, shape, reader, meaning)`.
#[pyfunction]
fn fields() -> Vec<(&'static str, usize, usize, &'static str, &'static str, &'static str)> {
    encode::FIELDS.iter().map(|f| (f.name, f.offset, f.len, f.shape, f.reader, f.meaning)).collect()
}

/// The zones of the `size` and `known` blocks, in order.
#[pyfunction]
fn zones() -> Vec<String> {
    encode::ZONES
        .iter()
        .map(|z| match z {
            Zone::Hand(p) => format!("hand{}", p.index()),
            Zone::Deck(p) => format!("deck{}", p.index()),
            Zone::Discard(p) => format!("discard{}", p.index()),
            Zone::InPlay(p) => format!("in_play{}", p.index()),
            Zone::Tavern(p) => format!("tavern{}", p.index()),
            Zone::IslandMat(p) => format!("island_mat{}", p.index()),
            Zone::VillageMat(p) => format!("village_mat{}", p.index()),
            Zone::Stranded(p) => format!("stranded{}", p.index()),
            Zone::Waiting(p) => format!("waiting{}", p.index()),
            Zone::Aside(p) => format!("aside{}", p.index()),
            Zone::Supply => "supply".to_string(),
            Zone::Trash => "trash".to_string(),
            Zone::PossessedTrash(p) => format!("possessed_trash{}", p.index()),
        })
        .collect()
}

/// The phases by phase number.
#[pyfunction]
fn phases() -> Vec<&'static str> {
    encode::PHASES
        .iter()
        .map(|p| match p {
            Phase::Start => "start",
            Phase::Action => "action",
            Phase::Treasure => "treasure",
            Phase::Buy => "buy",
            Phase::Night => "night",
            Phase::Cleanup => "cleanup",
        })
        .collect()
}

#[pyfunction]
fn card_number(name: &str) -> PyResult<u16> {
    CardId::by_name(name).map(CardId::index).ok_or_else(|| PyValueError::new_err(format!("no card named {name:?}")))
}

#[pyfunction]
fn card_name(#[pyo3(from_py_with = card_arg)] number: u16) -> &'static str {
    match Choice::from_index(Choice::FIRST_CARD + number) {
        Some(Choice::Card(c)) => c.name(),
        _ => unreachable!("every number below CARD_COUNT is a card choice"),
    }
}

/// The kingdom cards setup accepts: the pool random kingdoms draw ten from.
#[pyfunction]
fn kingdom_cards() -> Vec<&'static str> {
    accepted_kingdom_cards().into_iter().map(CardId::name).collect()
}

/// `(kingdom seed, chance seed, seat of agent A)` of game `game` of a run with `seed`.
#[pyfunction]
#[pyo3(name = "game_seeds")]
fn seeds_of(#[pyo3(from_py_with = seed_arg)] seed: u64, #[pyo3(from_py_with = game_arg)] game: u64) -> (u64, u64, u8) {
    let s = game_seeds(seed, game);
    (s.kingdom, s.chance, s.seat_a.index() as u8)
}

#[pymodule]
#[pyo3(name = "_core")]
mod core_module {
    #[pymodule_export]
    use super::search::NativeSearch;
    #[pymodule_export]
    use super::{
        card_name, card_number, fields, kingdom_cards, phases, seeds_of, zones, Game, GameOverError,
        IllegalActionError, NativeVecEnv,
    };

    #[pymodule_export]
    const ENCODING_VERSION: i16 = dominion_engine::encode::VERSION;
    #[pymodule_export]
    const OBS_LEN: usize = dominion_engine::encode::LEN;
    #[pymodule_export]
    const ACTIONS: usize = dominion_engine::Choice::SPACE;
    #[pymodule_export]
    const STOP: u16 = dominion_engine::Choice::STOP;
    #[pymodule_export]
    const FIRST_CARD: u16 = dominion_engine::Choice::FIRST_CARD;
    #[pymodule_export]
    const KINDS: usize = dominion_engine::encode::KINDS;
    #[pymodule_export]
    const DECK: usize = dominion_engine::encode::DECK;
    #[pymodule_export]
    const LEGAL_MAX: usize = dominion_engine::Legal::MAX;
    #[pymodule_export]
    const DEFAULT_TURN_LIMIT: u16 = dominion_engine::DEFAULT_TURN_LIMIT;
    #[pymodule_export]
    const MAX_TURN_LIMIT: u16 = dominion_engine::MAX_TURN_LIMIT;
    #[pymodule_export]
    const FIRST_PLACED_GAME: u64 = dominion_engine::FIRST_PLACED_GAME;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_up_error_names_the_games_that_run_only_after_a_step_moved_them() {
        let error = SetupError::RuleUnknown;
        let reset = setup_text(2, &error, false);
        assert_eq!(reset, "game 2 could not be set up (the rule that chooses kingdoms is not known)");
        assert_eq!(
            setup_text(2, &error, true),
            "game 2 could not be set up (the rule that chooses kingdoms is not known); no games are running: call reset first"
        );
        assert!(!reset.contains("no games are running"), "after a failed reset the old games stay");
    }
}
