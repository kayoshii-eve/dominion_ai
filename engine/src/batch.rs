//! Many games stepped per call, for the Python training loop.
//!
//! One Python call steps every game once and writes the results into caller-owned arrays. The
//! PyO3 crate (not in this sketch) borrows NumPy arrays as the slices below and releases the
//! GIL for the duration of `step`. Measured per-step crossing cost in the prototype was 184 to
//! 191 ns; here it is paid once per batch, not once per decision.

use crate::chance::Rng;
use crate::setup::KingdomRule;
use crate::state::{Rules, State};

pub struct VecEnv {
    games: Vec<Env>,
    rule: Box<dyn KingdomRule + Send>,
    /// Draws seeds for new games, so the whole run replays from one seed.
    seeds: Rng,
}

/// One game and its own chance source. The `Rng` sits next to the state, not inside it, so
/// `State` stays free of any future while `VecEnv` still replays from its seed.
struct Env {
    state: State,
    chance: Rng,
}

/// Output arrays, one row per game. Lengths: `obs` n * Observation::FEATURES, `mask`
/// n * Choice::SPACE, the rest n (`reward` n * 2).
pub struct Buffers<'a> {
    pub obs: &'a mut [f32],
    pub mask: &'a mut [u8],
    /// The player deciding in each game, whose view `obs` is.
    pub actor: &'a mut [u8],
    /// `DecisionKind` packed as u32: asker index << 8 | step.
    pub kind: &'a mut [u32],
    /// Final score difference, set on the step that ends a game, else 0.
    pub reward: &'a mut [f32],
    /// 1 on the step that ended a game. That game has already been replaced by a new one, whose
    /// first decision is what `obs` and `mask` now show.
    pub done: &'a mut [u8],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchError {
    /// Game `game` was given a choice its mask did not allow.
    Illegal {
        game: usize,
        choice: u16,
    },
    Shape(&'static str),
}

impl VecEnv {
    pub fn new(n: usize, seed: u64, rules: Rules, rule: Box<dyn KingdomRule + Send>) -> VecEnv {
        todo!()
    }

    /// Starts every game and writes the first decisions.
    pub fn reset(&mut self, out: &mut Buffers<'_>) -> Result<(), BatchError> {
        todo!()
    }

    /// Applies `actions[i]` (a `Choice::index`) to game `i`, runs each to its next real decision,
    /// replaces finished games, and writes every row of `out`.
    pub fn step(&mut self, actions: &[u16], out: &mut Buffers<'_>) -> Result<(), BatchError> {
        todo!()
    }

    /// The state of game `i`, for debugging and for search seeded from a training position.
    pub fn state(&self, i: usize) -> &State {
        &self.games[i].state
    }
}
