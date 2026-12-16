//! Kingdoms and the first state. The boundary where card names from outside become `CardId`s
//! and every check that needs the whole kingdom runs once.

use crate::chance::{Chance, Rng};
use crate::ids::CardId;
use crate::state::{Inline, Rules, State};

/// What a game is played with. Built from names by `Kingdom::from_names`, or by a `KingdomRule`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kingdom {
    pub(crate) piles: Inline<CardId, 11>,
    pub(crate) landscapes: Inline<CardId, 6>,
    pub(crate) colony: bool,
    pub(crate) shelters: bool,
    /// Way of the Mouse: the card set aside for it.
    pub(crate) mouse: Option<CardId>,
    /// Traits and the pile each is attached to.
    pub(crate) traits: Inline<(CardId, CardId), 2>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupError {
    UnknownName(String),
    /// In `data/cards` but no module under `cards/`.
    NotImplemented(CardId),
    NotAKingdomPile(CardId),
    /// More card kinds than `MAX_KINDS` (kingdom, basic, non-supply, Heirlooms, the Mouse's
    /// card). Landscapes, Boons, Hexes and States do not count.
    TooManyKinds {
        need: usize,
        max: usize,
    },
    /// A capacity whose bound setup computes from the kingdom would be exceeded (F4): the
    /// frame stack, the landscapes.
    Capacity {
        what: &'static str,
        need: usize,
        max: usize,
    },
}

impl Kingdom {
    /// Parses names (the `id` field of `data/cards`). Validates here; the engine trusts it after.
    pub fn from_names(piles: &[&str], landscapes: &[&str]) -> Result<Kingdom, SetupError> {
        todo!()
    }

    /// The first state. Random setup (starting decks are unordered, so nothing is shuffled;
    /// Druid's Boons and the first Hexes come from `chance`) goes through `chance`, so a log
    /// replays setup too.
    ///
    /// Pseudocode:
    ///   kinds = basics + piles + their non-supply companions (Will-o'-Wisp for Druid's
    ///     Swamp's Gift, Cursed Gold for Pooka, Potion for Possession) + mouse card
    ///   each kind -> Impl::of(id) or Err(NotImplemented)
    ///   check stack_bound() <= STACK_CAP, else Err(Capacity)
    ///   each player: deck pool = 7 Copper + 3 Estate, with each Heirloom replacing a Copper
    ///     (Dominion-Nocturne-Rules p.2)
    ///   draw 5 each; push StartTurn; run to the first decision
    pub fn start(&self, rules: Rules, chance: &mut dyn Chance) -> Result<State, SetupError> {
        todo!()
    }

    /// The deepest the frame stack can get in this kingdom: a fixed base for the turn frames
    /// and windows, plus two frames per nested play, and nested plays are bounded by the cards
    /// that can play another card (`Behavior::PLAYS_CARDS`), each a separate physical card.
    /// With Way of the Mouse whose card plays cards, every Action card counts.
    pub(crate) fn stack_bound(&self) -> usize {
        todo!("BASE + 2 * physical cards whose kind plays cards")
    }
}

/// How kingdoms are chosen. The rated format's rule is unknown (docs/rules/open-questions.md
/// Q-0001); `RatedKingdom` is its named place.
pub trait KingdomRule {
    fn generate(&self, rng: &mut Rng) -> Kingdom;
}

/// dominion.games rated games. Unknown: landscape count and draw, Colony/Platinum and Shelters,
/// Young Witch's bane, exclusions and weights.
pub struct RatedKingdom;

impl KingdomRule for RatedKingdom {
    fn generate(&self, rng: &mut Rng) -> Kingdom {
        todo!("docs/rules/open-questions.md Q-0001")
    }
}

/// Uniform over a fixed card pool, for training before Q-0001 is answered.
pub struct UniformKingdom {
    pub pool: Vec<CardId>,
}

impl KingdomRule for UniformKingdom {
    fn generate(&self, rng: &mut Rng) -> Kingdom {
        todo!()
    }
}
