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
    ///     stack_bound, pending_bound, pinned_bound: the kernel unit's work (below)
    ///   each player: deck pool = 7 Copper + 3 Estate, each Heirloom companion replacing a
    ///     Copper (Dominion-Nocturne-Rules p.2)
    ///   draw 5 each; push StartTurn; run to the first decision
    pub fn start(&self, rules: Rules, chance: &mut dyn Chance) -> Result<State, SetupError> {
        todo!()
    }

    /// Not settled. The kernel unit derives it from the real per-level frames (`Playing`,
    /// `Resolved`, windows, the unrun steps of the outer plan), measures stack depth in random
    /// M1 games, and must refuse no legal M1 kingdom. Review B round 2 showed that the formula
    /// "per-level cost times every card that can play cards" refuses legal M1 kingdoms (the
    /// five card-playing kinds have 50 cards). The inputs it may use: `Impl::plays_cards` (the
    /// declared marker), kinds that can take on a card-playing kind (Estates under
    /// Inheritance, the Mouse's card, the Supply piles Overlord and Band of Misfits can follow).
    /// Until then the run-time check in `Steps::flush` is the guard.
    pub(crate) fn stack_bound(&self) -> usize {
        todo!("kernel unit: derived from the real frames and measured")
    }

    /// Not settled (kernel unit). Distinct pending entries are (player, timing, lifetime, later
    /// variant), since a later frame is zero-sized. The sum runs over the `later` variants of
    /// every kind, Boon, landscape and State in the game, plus one host-only entry per player.
    pub(crate) fn pending_bound(&self) -> usize {
        todo!("kernel unit: sum over kinds, Boons, landscapes and States, measured in random M1 games")
    }

    /// Not settled (kernel unit). In-play records that can be pinned at once (busy, a host, a
    /// keeper, or acting as another card). Review B round 2 showed that counting every card of
    /// the Durations and card-playing kinds refuses legal M1 kingdoms; Vassal never keeps, and
    /// at most one Outpost per player per turn holds. To be derived and measured.
    pub(crate) fn pinned_bound(&self) -> usize {
        todo!("kernel unit: derived and measured")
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
