//! The native module `dominion._core`: the engine's `VecEnv` and a single-game handle over NumPy
//! arrays. The Python package (`src/dominion/`) wraps it; the design is in
//! `docs/design/batch-and-python.md`.
//!
//! Arrays cross without a copy: `VecEnv.step` borrows the caller's arrays and the engine writes
//! into them with the GIL released; `Game.observe` allocates its arrays in NumPy and writes them
//! in place.

use dominion_engine::encode::{self, Kinds};
use dominion_engine::{
    accepted_kingdom_cards, actor_row, game_seeds, outcome, random_kingdoms, Asker, BatchError, Buffers, CardId,
    Choice, FixedKingdom, Kingdom, KingdomRule, Phase, Player, Rng, Rules, State, VecEnv as Env, Zone,
};
use numpy::{PyArray1, PyArrayMethods, PyReadonlyArray1, PyReadwriteArray1, PyReadwriteArray2};
use pyo3::create_exception;
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;

create_exception!(_core, IllegalActionError, PyValueError, "An action the decision does not offer.");
create_exception!(_core, GameOverError, PyRuntimeError, "A step on a game that has ended.");

fn player(viewer: u8) -> PyResult<Player> {
    match viewer {
        0 => Ok(Player::P0),
        1 => Ok(Player::P1),
        _ => Err(PyValueError::new_err(format!("player {viewer} is not 0 or 1"))),
    }
}

fn kingdom(names: &[String]) -> PyResult<Kingdom> {
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    Kingdom::from_names(&names, &[]).map_err(|e| PyValueError::new_err(format!("kingdom {names:?}: {e:?}")))
}

fn batch_error(e: BatchError) -> PyErr {
    match e {
        BatchError::Illegal { row, game, action } => {
            IllegalActionError::new_err(format!("row {row} (game {game}): action {action} is not legal there"))
        }
        BatchError::Shape { what, expected, got } => {
            PyValueError::new_err(format!("{what}: {got} entries where {expected} are needed"))
        }
        BatchError::Setup { game, error } => {
            PyValueError::new_err(format!("game {game} could not be set up ({error:?}); reset before stepping"))
        }
        BatchError::NotReset => PyRuntimeError::new_err("step before reset"),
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
    #[pyo3(signature = (n, seed, kingdom=None, auto_single=true))]
    fn new(n: usize, seed: u64, kingdom: Option<Vec<String>>, auto_single: bool) -> PyResult<Self> {
        let rule: Box<dyn KingdomRule + Send + Sync> = match kingdom {
            Some(names) => Box::new(FixedKingdom(self::kingdom(&names)?)),
            None => Box::new(random_kingdoms()),
        };
        let env = Env::new(n, seed, Rules { auto_single }, rule).map_err(batch_error)?;
        Ok(NativeVecEnv { env })
    }

    #[getter]
    fn n(&self) -> usize {
        self.env.rows()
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
    ) -> PyResult<()> {
        let actions = actions.as_slice()?;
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
        };
        let env = &mut self.env;
        py.detach(|| env.step(actions, &mut out)).map_err(batch_error)
    }

    /// A handle on a copy of the game in row `i`, holding its true state, with a chance source of
    /// its own from `seed`: the copy cannot see the batch game's future draws.
    fn game(&self, i: usize, seed: u64) -> PyResult<Game> {
        self.row(i)?;
        Ok(Game { state: *self.env.state(i), chance: Rng::new(seed), kinds: *self.env.kinds(i) })
    }

    /// The true state of the game in row `i`, hidden cards included. Never a policy's input.
    fn debug_true_state(&self, i: usize) -> PyResult<String> {
        self.row(i)?;
        Ok(format!("{:#?}", self.env.state(i)))
    }

    /// Nanoseconds spent so far stepping the engine, starting games and writing rows.
    fn timing(&self) -> (u64, u64, u64, u64, u64, u64) {
        let t = self.env.timing();
        (t.steps, t.rows_written, t.games_started, t.engine_ns, t.start_ns, t.write_ns)
    }
}

impl NativeVecEnv {
    fn row(&self, i: usize) -> PyResult<()> {
        if i < self.env.rows() {
            Ok(())
        } else {
            Err(PyValueError::new_err(format!("row {i} of {}", self.env.rows())))
        }
    }
}

/// One game, for search: the state, its own chance source, and its kinds.
#[pyclass(module = "dominion._core")]
struct Game {
    state: State,
    chance: Rng,
    kinds: Kinds,
}

#[pymethods]
impl Game {
    /// A new game of the kingdom named by `kingdom`, its chance outcomes from `seed`.
    #[new]
    #[pyo3(signature = (kingdom, seed, auto_single=true))]
    fn new(kingdom: Vec<String>, seed: u64, auto_single: bool) -> PyResult<Self> {
        let mut chance = Rng::new(seed);
        let state = self::kingdom(&kingdom)?
            .start(Rules { auto_single }, &mut chance)
            .map_err(|e| PyValueError::new_err(format!("{e:?}")))?;
        let kinds = Kinds::of(&state.observe(Player::P0));
        Ok(Game { state, chance, kinds })
    }

    /// `(actor, subject, asker_kind, asker, step)` of the decision in progress, public to both
    /// players; `None` when the game is over.
    #[getter]
    fn decision(&self) -> Option<(u8, u8, i16, i16, u8)> {
        let d = self.state.decision()?;
        let (kind, asker) = match d.kind.asker {
            Asker::Turn(p) => (0, encode::PHASES.iter().position(|&q| q == p).expect("every phase is numbered") as i16),
            Asker::Card(c) => (1, c.index() as i16),
        };
        Some((d.actor.index() as u8, d.subject.index() as u8, kind, asker, d.kind.step))
    }

    #[getter]
    fn over(&self) -> bool {
        self.state.decision().is_none()
    }

    /// `((score by seat), (outcome by seat), turns)` once the game is over, else `None`.
    #[getter]
    #[allow(clippy::type_complexity)]
    fn result(&self) -> Option<((i16, i16), (i8, i8), u16)> {
        let r = self.state.status().over()?;
        let o = outcome(&r);
        Some(((r.vp[0], r.vp[1]), (o[0], o[1]), r.turns))
    }

    /// `viewer`'s observation as `(obs, mask)`: the arrays a batch row holds. The mask is empty
    /// unless `viewer` is the deciding player.
    fn observe<'py>(
        &self,
        py: Python<'py>,
        viewer: u8,
    ) -> PyResult<(Bound<'py, PyArray1<i16>>, Bound<'py, PyArray1<bool>>)> {
        let obs = PyArray1::<i16>::zeros(py, encode::LEN, false);
        let mask = PyArray1::<bool>::zeros(py, Choice::SPACE, false);
        {
            let mut o = obs.readwrite();
            let row = o.as_slice_mut()?;
            encode::encode(&self.state.observe(player(viewer)?), &self.kinds, row);
            let mut m = mask.readwrite();
            let m = m.as_slice_mut()?;
            for &i in encode::legal_indices(row) {
                m[i as usize] = true;
            }
        }
        Ok((obs, mask))
    }

    /// The deciding player's legal choices: what that player's own observation lists.
    fn legal_mask<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyArray1<bool>>> {
        let mask = PyArray1::<bool>::zeros(py, Choice::SPACE, false);
        let mut row = vec![0i16; encode::LEN];
        {
            let mut m = mask.readwrite();
            actor_row(&self.state, &self.kinds, &mut row, m.as_slice_mut()?)
                .ok_or_else(|| GameOverError::new_err("the game is over: no decision"))?;
        }
        Ok(mask)
    }

    /// Answers the decision with `action` (a `Choice` index) and runs to the next decision.
    fn step(&mut self, action: u16) -> PyResult<()> {
        if self.state.decision().is_none() {
            return Err(GameOverError::new_err("the game is over"));
        }
        let c = Choice::from_index(action)
            .ok_or_else(|| IllegalActionError::new_err(format!("action {action} is outside 0..{}", Choice::SPACE)))?;
        self.state
            .step(c, &mut self.chance)
            .map_err(|e| IllegalActionError::new_err(format!("action {action} is not legal here ({e:?})")))
    }

    /// A copy of this game with a chance source of its own from `seed`.
    #[pyo3(name = "clone")]
    fn copy(&self, seed: u64) -> Game {
        Game { state: self.state, chance: Rng::new(seed), kinds: self.kinds }
    }

    /// A new handle on a state dealt at random from `viewer`'s observation: its hidden cards are
    /// a sample, not the real ones. Its chance source continues the stream from `seed`.
    fn determinize(&self, viewer: u8, seed: u64) -> PyResult<Game> {
        let mut rng = Rng::new(seed);
        let state = self.state.observe(player(viewer)?).determinize(&mut rng);
        Ok(Game { state, chance: rng, kinds: self.kinds })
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
            Zone::Aside(p) => format!("aside{}", p.index()),
            Zone::Supply => "supply".to_string(),
            Zone::Trash => "trash".to_string(),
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
fn card_name(number: u16) -> PyResult<&'static str> {
    match Choice::from_index(Choice::FIRST_CARD.saturating_add(number)) {
        Some(Choice::Card(c)) => Ok(c.name()),
        _ => Err(PyValueError::new_err(format!("no card number {number}"))),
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
fn seeds_of(seed: u64, game: u64) -> (u64, u64, u8) {
    let s = game_seeds(seed, game);
    (s.kingdom, s.chance, s.seat_a.index() as u8)
}

#[pymodule]
#[pyo3(name = "_core")]
mod core_module {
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
}
