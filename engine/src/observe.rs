//! What one player may know, and building a full state back from it.
//!
//! Knowledge is tracked in the zones as seen marks, by the one function that moves cards
//! (`Zones::mv`). An observation is its own type (F5): no engine function accepts it in place of
//! a `State`, and the only way back to a `State` is `determinize`.

use crate::chance::Chance;
use crate::decision::Choice;
use crate::ids::{CardId, Player};
use crate::state::State;
use crate::zones::Counts;

/// One player's view. `Copy`, fixed size, no heap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Observation {
    pub(crate) viewer: Player,
    /// The state with the other player's hidden cards removed: their hand, discard pile and
    /// unseen deck positions keep only sizes, seen marks, and the public top of the discard
    /// pile. Private so that it cannot be handed to `step`.
    masked: State,
    /// The other player's cards whose place among hand, discard pile and unseen deck positions
    /// the viewer cannot tell apart.
    pub(crate) unknown: Counts,
}

impl State {
    /// The observation of `viewer`. During a possessed turn the possessor also sees what the
    /// possessed player sees (Dominion-Alchemy-Rules p.5).
    pub fn observe(&self, viewer: Player) -> Observation {
        todo!()
    }
}

impl Observation {
    pub fn viewer(&self) -> Player {
        self.viewer
    }

    /// One complete state that agrees with this observation: the `unknown` cards dealt by
    /// `chance` into the other player's unseen hand slots, unseen discard slots and unseen deck
    /// positions, the rest left in their deck pool. The result holds no generator.
    pub fn determinize(&self, chance: &mut dyn Chance) -> State {
        todo!()
    }

    /// The legal choices of the pending decision, when the viewer is the one deciding. The
    /// frames are public (a frame never holds a hidden card), so this needs no hidden data.
    pub fn legal(&self) -> Option<crate::decision::Legal> {
        todo!()
    }

    /// Fixed-length features for a policy network. Counts per kind are laid out by `CardId`, so
    /// a feature means the same card in every game.
    pub fn encode(&self, out: &mut [f32]) {
        todo!()
    }

    pub fn kind_count(&self, card: CardId) -> u8 {
        todo!()
    }

    pub const FEATURES: usize = 0;

    pub(crate) fn last_choice(&self) -> Option<Choice> {
        None
    }
}
