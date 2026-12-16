//! Kingdoms and the first state. The boundary where card names from outside become `CardId`s
//! and every check that needs the whole kingdom runs once.

use crate::cards::Impl;
use crate::chance::{Chance, Rng};
use crate::frame::Frame;
use crate::ids::{id, info, CardId, Class, Player, Types};
use crate::state::{
    FateDecks, Inline, KindTable, Landscapes, Pending, Rules, State, MAX_KINDS, PENDING_CAP, STACK_CAP,
};
use crate::turn::{EngineFrame, ExtraTurns, Turn};
use crate::zones::{Counts, Move, Zones, DECK_CAP, IN_PLAY_CAP};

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
    /// Has a card file, but the engine does not yet run what the card needs. The run loop runs
    /// the basic cards and five kingdom cards (`RUNS`); later units widen it.
    NotRunYet(CardId),
    NotAKingdomPile(CardId),
    NotALandscape(CardId),
    /// The same pile or landscape named twice.
    Duplicate(CardId),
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
    /// The rule that chooses kingdoms is not known (docs/rules/open-questions.md Q-0001).
    RuleUnknown,
}

/// A kind the engine runs, with the frames one run of its `PLAY` hook writes (0 for a card
/// without one). Setup's stack bound reads `plan`; the test
/// `each_hook_writes_the_frames_setup_counts` runs each hook and compares.
struct Runs {
    card: CardId,
    plan: usize,
}

/// The kinds the run loop runs: the seven basic cards and five kingdom cards whose effects are
/// counters and draws. A kingdom that needs any other card is refused at setup with
/// `NotRunYet`, so the unfinished bodies that wait for the base-set and probe units cannot be
/// reached. Those units add their cards here.
const RUNS: [Runs; 12] = [
    Runs { card: id::COPPER, plan: 1 },
    Runs { card: id::SILVER, plan: 1 },
    Runs { card: id::GOLD, plan: 1 },
    Runs { card: id::ESTATE, plan: 0 },
    Runs { card: id::DUCHY, plan: 0 },
    Runs { card: id::PROVINCE, plan: 0 },
    Runs { card: id::CURSE, plan: 0 },
    Runs { card: id::VILLAGE, plan: 2 },
    Runs { card: id::SMITHY, plan: 1 },
    Runs { card: id::FESTIVAL, plan: 3 },
    Runs { card: id::LABORATORY, plan: 2 },
    Runs { card: id::MARKET, plan: 4 },
];

fn runs(c: CardId) -> Option<&'static Runs> {
    RUNS.iter().find(|r| r.card == c)
}

/// The base piles of a two-player game, always in the Supply, and their sizes: every Copper,
/// Silver and Gold of the set (60, 40, 30) less the Coppers the players start with; 8 of each
/// Victory card; 10 Curses (Dominion2nd p.2, p.3).
const BASE: [(CardId, u8); 7] = [
    (id::COPPER, 60 - STARTING_COPPER * Player::COUNT as u8),
    (id::SILVER, 40),
    (id::GOLD, 30),
    (id::ESTATE, 8),
    (id::DUCHY, 8),
    (id::PROVINCE, 8),
    (id::CURSE, 10),
];

/// Each player's starting deck: 7 Coppers and 3 Estates (Dominion2nd p.3). The Estates do not
/// come out of the Estate pile, which keeps its 8.
const STARTING_COPPER: u8 = 7;
const STARTING_ESTATE: u8 = 3;
/// Each player draws a first hand of 5 (Dominion2nd p.4).
const FIRST_HAND: u8 = 5;

/// A kingdom pile holds 10 cards, a Victory one 8 with two players (Dominion2nd p.3).
fn kingdom_pile_size(c: CardId) -> u8 {
    if info(c).types.has(Types::VICTORY) {
        8
    } else {
        10
    }
}

/// The deepest stack of frames a game reaches while `r` is played, derived from the frames the
/// run loop pushes (`turn.rs`) for kinds whose hooks only write steps (no kind in `RUNS` plays
/// a card or registers a later effect):
/// - below the play: the Action or Night decision and the play's `Resolved` (2), or for a
///   Treasure the Treasure decision, `PlayAll` and `Resolved` (3);
/// - the play pushes its `Played` window and `Playing` (2), and an `AttackPlayed` window first
///   for an Attack;
/// - `Playing` gives way to the hook's `plan` frames; the first runs while the others wait, and
///   a running step puts at most 2 frames in its place: a draw that must shuffle pushes the
///   shuffle window and itself again, a move pushes its window and a `Deliver` when an `after`
///   waits.
///
/// Outside a play the deepest point is Clean-up: `EndTurn`, the end-of-turn window, the draw,
/// and the shuffle window (4).
fn stack_bound_of(r: &Runs) -> usize {
    const STEP_OPENS: usize = 2;
    const CLEANUP: usize = 4;
    let types = info(r.card).types;
    let under = if types.has(Types::TREASURE) { 3 } else { 2 };
    let opens = 2 + types.has(Types::ATTACK) as usize;
    let running = if r.plan == 0 { 0 } else { r.plan - 1 + STEP_OPENS };
    (under + opens.max(running)).max(CLEANUP)
}

impl Kingdom {
    const EMPTY: Kingdom = Kingdom {
        piles: Inline::filled(CardId(0)),
        landscapes: Inline::filled(CardId(0)),
        colony: false,
        shelters: false,
        mouse: None,
        traits: Inline::filled((CardId(0), CardId(0))),
    };

    /// Parses names (the `id` field of `data/cards`). Validates here; the engine trusts it after.
    pub fn from_names(piles: &[&str], landscapes: &[&str]) -> Result<Kingdom, SetupError> {
        let parse = |n: &str| CardId::by_name(n).ok_or_else(|| SetupError::UnknownName(n.to_string()));
        let mut k = Kingdom::EMPTY;
        for &name in piles {
            let c = parse(name)?;
            if info(c).class != Class::Kingdom {
                return Err(SetupError::NotAKingdomPile(c));
            }
            push_once(&mut k.piles, c, "kingdom piles", piles.len())?;
        }
        for &name in landscapes {
            let c = parse(name)?;
            if info(c).class != Class::Landscape {
                return Err(SetupError::NotALandscape(c));
            }
            push_once(&mut k.landscapes, c, "landscapes", landscapes.len())?;
        }
        k.check()?;
        Ok(k)
    }

    /// Every card has a card file and is one the engine runs.
    fn check(&self) -> Result<(), SetupError> {
        let named = self.piles.as_slice().iter().chain(self.landscapes.as_slice());
        let extras = [(self.colony, id::COLONY), (self.shelters, id::NECROPOLIS)];
        let more = self.mouse.into_iter().chain(self.traits.as_slice().iter().flat_map(|&(t, pile)| [t, pile]));
        for c in named.copied().chain(extras.into_iter().filter(|e| e.0).map(|e| e.1)).chain(more) {
            if Impl::of(c).is_none() {
                return Err(SetupError::NotImplemented(c));
            }
            if runs(c).is_none() {
                return Err(SetupError::NotRunYet(c));
            }
        }
        Ok(())
    }

    /// The kinds of this game in slot order: the base cards, then the kingdom piles as given.
    fn kinds(&self) -> Vec<CardId> {
        BASE.iter().map(|&(c, _)| c).chain(self.piles.as_slice().iter().copied()).collect()
    }

    /// The first state. Nothing is shuffled: a starting deck is an unknown multiset, and the
    /// first hands are drawn from it through `chance`, so a log replays setup too.
    ///
    /// The rulebook chooses the starting player at random (Dominion2nd p.4). Here `P0` always
    /// takes the first turn; which agent sits at `P0` is the caller's random choice.
    pub fn start(&self, rules: Rules, chance: &mut dyn Chance) -> Result<State, SetupError> {
        self.check()?;
        let ids = self.kinds();
        if ids.len() > MAX_KINDS {
            return Err(SetupError::TooManyKinds { need: ids.len(), max: MAX_KINDS });
        }
        let kinds = KindTable::new(&ids).ok_or(SetupError::NotImplemented(ids[0]))?;
        for (what, need, max) in [
            ("stack of frames", self.stack_bound(), STACK_CAP),
            ("pending effects", self.pending_bound(), PENDING_CAP),
            ("pinned in-play records", self.pinned_bound(), IN_PLAY_CAP),
        ] {
            if need > max {
                return Err(SetupError::Capacity { what, need, max });
            }
        }
        let mut supply = Counts::default();
        let mut deck = Counts::default();
        for s in kinds.slots() {
            let c = kinds.id_of(s);
            let size = BASE.iter().find(|b| b.0 == c).map_or_else(|| kingdom_pile_size(c), |b| b.1);
            supply = supply.with(s, size);
            if c == id::COPPER {
                deck = deck.with(s, STARTING_COPPER);
            } else if c == id::ESTATE {
                deck = deck.with(s, STARTING_ESTATE);
            }
        }
        let cards = supply.total() as usize + Player::COUNT * deck.total() as usize;
        let mut zones = Zones::new(supply, [deck; Player::COUNT]).ok_or(SetupError::Capacity {
            what: "cards in the game",
            need: cards,
            max: DECK_CAP,
        })?;
        for s in kinds.slots() {
            zones.add_pile(s, true);
        }
        for p in [Player::P0, Player::P1] {
            for _ in 0..FIRST_HAND {
                zones.apply(&kinds, p, p, Move::Draw, chance);
            }
        }
        let mut s = State {
            kinds,
            zones,
            turn: Turn::default(),
            extra: ExtraTurns::default(),
            pending: Pending::default(),
            stack: Inline::default(),
            landscapes: Landscapes::NONE,
            fate: FateDecks::default(),
            tokens: Default::default(),
            rules,
            result: None,
        };
        s.stack.push(Frame::Engine(EngineFrame::StartTurn));
        s.run(chance);
        Ok(s)
    }

    /// The deepest frame stack a game of this kingdom can reach: the deepest of its kinds'
    /// (`stack_bound_of`). Every kind setup accepts writes only steps; a kind
    /// that plays cards (`Impl::plays_cards`) adds a level per card it can play in a row, which
    /// the base-set unit derives with Throne Room.
    pub(crate) fn stack_bound(&self) -> usize {
        self.kinds().iter().filter_map(|&c| runs(c)).map(stack_bound_of).max().unwrap_or(0)
    }

    /// Distinct pending entries are (player, timing, lifetime, later variant), since a later
    /// frame is zero-sized. No kind setup accepts registers a later effect or a hold-only
    /// entry, so the bound is 0; the base-set unit (Merchant) and the probe unit (Durations,
    /// Outpost) add their variants per player.
    pub(crate) fn pending_bound(&self) -> usize {
        0
    }

    /// In-play records that cannot settle at once: busy, a host, a keeper, or acting as another
    /// card. Every kind setup accepts plays no other card and registers nothing, so only the play
    /// in progress is pinned, while it resolves: 1.
    pub(crate) fn pinned_bound(&self) -> usize {
        1
    }
}

fn push_once<const N: usize>(
    list: &mut Inline<CardId, N>,
    c: CardId,
    what: &'static str,
    need: usize,
) -> Result<(), SetupError> {
    if list.as_slice().contains(&c) {
        return Err(SetupError::Duplicate(c));
    }
    if list.is_full() {
        return Err(SetupError::Capacity { what, need, max: N });
    }
    list.push(c);
    Ok(())
}

/// How kingdoms are chosen. The rated format's rule is unknown (docs/rules/open-questions.md
/// Q-0001); `RatedKingdom` is its named place.
pub trait KingdomRule {
    fn generate(&self, rng: &mut Rng) -> Result<Kingdom, SetupError>;
}

/// dominion.games rated games. Unknown: landscape count and draw, Colony/Platinum and Shelters,
/// Young Witch's bane, exclusions and weights. Answers `RuleUnknown` until Q-0001 is answered.
pub struct RatedKingdom;

impl KingdomRule for RatedKingdom {
    fn generate(&self, _rng: &mut Rng) -> Result<Kingdom, SetupError> {
        Err(SetupError::RuleUnknown)
    }
}

/// Uniform over a fixed card pool, for training before Q-0001 is answered: ten distinct cards,
/// or the whole pool when it holds fewer.
pub struct UniformKingdom {
    pub pool: Vec<CardId>,
}

impl KingdomRule for UniformKingdom {
    fn generate(&self, rng: &mut Rng) -> Result<Kingdom, SetupError> {
        let mut pool = self.pool.clone();
        let n = pool.len().min(10);
        for i in 0..n {
            let j = i + rng.below((pool.len() - i) as u32) as usize;
            pool.swap(i, j);
        }
        let names: Vec<&str> = pool[..n].iter().map(|c| c.name()).collect();
        Kingdom::from_names(&names, &[])
    }
}
