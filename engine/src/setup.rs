//! Kingdoms and the first state. The boundary where card names from outside become `CardId`s
//! and every check that needs the whole kingdom runs once.

use crate::chance::{Chance, Rng};
use crate::ids::CardId;
use crate::state::{Inline, Rules, State};

/// What a game is played with. Built from names by `Kingdom::from_names`, or by a `KingdomRule`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kingdom {
    /// Ten kingdom piles and a bane. `from_names` refuses more.
    pub(crate) piles: Inline<CardId, 11>,
    pub(crate) landscapes: Inline<CardId, 6>,
    pub(crate) colony: bool,
    pub(crate) shelters: bool,
    /// Way of the Mouse: the card set aside for it.
    pub(crate) mouse: Option<CardId>,
    /// Traits and the pile each is attached to. `from_names` refuses more than two.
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
    /// frame stack, pending effects, pinned in-play records, cards per deck, landscapes,
    /// Traits, kingdom piles.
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
    ///   kinds = basics + piles + each kind's `Behavior::COMPANIONS` (B9) + Potion when any
    ///     kind costs a Potion + the Mouse's card
    ///   each kind -> Impl::of(id) or Err(NotImplemented)
    ///   capacity checks, each Err(Capacity) past its limit (capacity table):
    ///     kinds <= MAX_KINDS; landscapes <= 6; traits <= 2; piles <= 11
    ///     cards in the game <= DECK_CAP
    ///     stack_bound() <= STACK_CAP
    ///     pending_bound() <= PENDING_CAP
    ///     pinned_bound() <= IN_PLAY_CAP
    ///   each player: deck pool = 7 Copper + 3 Estate, each Heirloom companion replacing a
    ///     Copper (Dominion-Nocturne-Rules p.2)
    ///   draw 5 each; push StartTurn; run to the first decision
    pub fn start(&self, rules: Rules, chance: &mut dyn Chance) -> Result<State, SetupError> {
        todo!()
    }

    /// The deepest the frame stack can get in this kingdom: a fixed base for the turn frames
    /// and windows, plus a per-level cost for each nested play, and nested plays are bounded by
    /// the physical cards that can play another card (`Impl::plays_cards`, derived by `build.rs`
    /// from the card files, B7). Kinds that can take on a card-playing kind count too: Estates
    /// when Inheritance can pick one, every Action card when the Mouse's card plays cards,
    /// Overlord and Band of Misfits when the Supply holds one they can follow. The per-level
    /// cost comes from the kernel's frames (`Resolved`, `Playing`, windows, the unrun steps of
    /// the outer plan); the selfcheck compares the deepest stack seen with this bound.
    pub(crate) fn stack_bound(&self) -> usize {
        todo!("BASE + PER_LEVEL * physical cards that can play cards")
    }

    /// Distinct pending effects: for each kind, its `later` frame variants (each at most one
    /// byte, its owner), times the two players (B4).
    pub(crate) fn pending_bound(&self) -> usize {
        todo!("2 * sum over kinds of the later variants in their frames! list")
    }

    /// In-play records that can be pinned at once (busy, a host, a keeper, or acting as
    /// another card): the physical cards of kinds that are Durations, play cards, or replay a
    /// card, plus the plays in progress the stack allows (B4).
    pub(crate) fn pinned_bound(&self) -> usize {
        todo!("pile sizes of those kinds + stack_bound / 2")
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
