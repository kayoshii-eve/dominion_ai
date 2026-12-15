use engine::{Action, Outcome};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use std::time::Instant;

#[pyclass(module = "dominion_proto")]
struct Game {
    g: engine::Game,
}

impl Game {
    fn legal_codes(&self) -> Vec<u16> {
        self.g.legal().iter().map(|a| a.code()).collect()
    }
}

#[pymethods]
impl Game {
    #[new]
    fn new(seed: u64) -> Self {
        Game { g: engine::Game::new(seed, false) }
    }

    #[getter]
    fn player(&self) -> Option<u8> {
        self.g.decision().map(|d| d.player)
    }

    #[getter]
    fn kind(&self) -> Option<u8> {
        self.g.decision().map(|d| d.kind as u8)
    }

    fn legal_actions(&self) -> Vec<u16> {
        self.legal_codes()
    }

    fn step(&mut self, action: u16) -> PyResult<Vec<u16>> {
        let a = Action::from_code(action)
            .filter(|a| self.g.legal().contains(a))
            .ok_or_else(|| PyValueError::new_err(format!("illegal action {action}")))?;
        self.g.step(a);
        Ok(self.legal_codes())
    }

    fn clone(&self) -> Game {
        Game { g: self.g.clone() }
    }

    fn is_over(&self) -> bool {
        self.g.decision().is_none()
    }

    fn result(&self) -> (&'static str, Option<usize>, i32, i32) {
        let outcome = match self.g.outcome {
            Outcome::Running => "running",
            Outcome::Finished => "finished",
            Outcome::Capped => "capped",
        };
        (outcome, self.g.winner(), self.g.vp(0), self.g.vp(1))
    }
}

#[pyfunction]
fn game_seed(seed: u64, i: u64) -> u64 {
    engine::game_seed(seed, i)
}

#[pyfunction]
fn native_replay(seeds: Vec<u64>, lengths: Vec<usize>, actions: Vec<u16>) -> (f64, i64) {
    let actions: Vec<Action> = actions.iter().map(|&c| Action::from_code(c).unwrap()).collect();
    let mut checksum = 0i64;
    let mut at = 0;
    let t0 = Instant::now();
    for (&seed, &n) in seeds.iter().zip(&lengths) {
        let mut g = engine::Game::new(seed, false);
        for &a in &actions[at..at + n] {
            g.step(a);
        }
        at += n;
        checksum += g.vp(0) as i64 * 1000 + g.vp(1) as i64;
    }
    (t0.elapsed().as_secs_f64(), checksum)
}

#[pymodule]
mod dominion_proto {
    #[pymodule_export]
    use super::{Game, game_seed, native_replay};
}
