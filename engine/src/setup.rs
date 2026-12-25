//! Kingdoms and the first state. The boundary where card names from outside become `CardId`s
//! and every check that needs the whole kingdom runs once.

use crate::answers::Answers;
use crate::card::{Companion, Live, TraitRule};
use crate::cards::Impl;
use crate::chance::{Chance, FateDeck, Rng};
use crate::frame::Frame;
use crate::ids::{id, info, Boon, CardId, Class, Cost, Hex, Player, StateCard, Types, BOONS, HEXES};
use crate::state::{
    FateDecks, Inline, KindTable, Landscapes, Pending, Rules, State, Tokens, EACH_TIME_CAP, GROUPS_CAP, MAX_KINDS,
    PENDING_CAP, SHARES_CAP, STACK_CAP,
};
use crate::turn::{hears, EngineFrame, ExtraTurns, Turn, When, STAYING_CAP};
use crate::zones::{Counts, Move, Zones, DECK_CAP, IN_PLAY_CAP, WAITING_CAP};

/// Kingdom piles in one game: ten and a bane. `from_names` refuses more.
const PILES: usize = 11;
/// Kinds in the kingdom piles: more than the three piles of several kinds and eight others hold (20).
const KINGDOM_KINDS: usize = 32;

/// Events, Landmarks, Ways and Traits in one game.
pub(crate) const LANDSCAPES: usize = 6;

/// What a game is played with. Built from names by `Kingdom::from_names`, or by a `KingdomRule`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kingdom {
    /// Written by `add_pile` and, in tests, `set_pile`, which keep `kinds` with it.
    piles: Inline<CardId, PILES>,
    /// The kinds of the piles, pile by pile and from the top down: setup asks for them many times.
    kinds: Inline<CardId, KINGDOM_KINDS>,
    pub(crate) landscapes: Inline<CardId, LANDSCAPES>,
    pub(crate) colony: bool,
    pub(crate) shelters: bool,
    /// Way of the Mouse: the card set aside for it.
    pub(crate) mouse: Option<CardId>,
    /// Traits and the pile each is attached to (`with_trait`), at most two.
    pub(crate) traits: Inline<(CardId, CardId), 2>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupError {
    UnknownName(String),
    /// In `data/cards` but no module under `cards/`.
    NotImplemented(CardId),
    /// Has a card file, but the engine does not yet run what the card needs. The run loop runs
    /// the cards that have a row in `RUNS`; a unit that runs another card adds its row.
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
    /// Way of the Mouse's card is wrong for it (`why`), or missing (`card` is `None`) in a
    /// kingdom with the Way, or named in a kingdom without it (Dominion-Menagerie-Rules p.14,
    /// the supplied page on the February 2025 errata).
    Mouse {
        card: Option<CardId>,
        why: &'static str,
    },
    /// A Way the engine does not run in this kingdom (`why`): a second Way, or Way of the Rat
    /// with Inheritance.
    Way {
        card: CardId,
        why: &'static str,
    },
    /// A kingdom with a Liaison and no Ally (`card` is the Liaison), an Ally with no Liaison, or a
    /// second Ally: a game has exactly one Ally when a Liaison is in it, the card of Way of the
    /// Mouse too, and none otherwise (Allies-2023 p.2).
    Ally {
        card: CardId,
        why: &'static str,
    },
    /// The same for an Omen and its Prophecy: exactly one when an Omen is in the game, and none
    /// otherwise (RisingSun-2024 p.2, p.3).
    Prophecy {
        card: CardId,
        why: &'static str,
    },
    /// A Trait, or the pile named for it, is wrong for it (`why`): a Trait goes on an Action or
    /// Treasure kingdom pile, one Trait a pile (DomPlunder p.3, p.4).
    Trait {
        card: CardId,
        why: &'static str,
    },
    /// The engine runs a game with this card, and the encoding of an observation cannot say what
    /// the card does to it (`encode::check_setup`).
    NotEncoded {
        card: CardId,
        why: &'static str,
    },
}

/// A kind the engine runs, with what setup's bounds read of it.
#[derive(Clone, Copy)]
struct Runs {
    card: CardId,
    /// Frames one run of its `PLAY` hook writes (0 without one). The test
    /// `each_hook_writes_the_frames_setup_counts` runs each hook and compares.
    plan: usize,
    /// The most frames a continuation of one play keeps above the play's `Resolved` frame at
    /// once: an answer, a `then`, an `after`, a victim's part, with the window or `Deliver` that
    /// a step of it pushes: both, when an `after` waits for a trash or a gain. 0 when the kind has
    /// none or `plan` covers it. Derived by hand from the card file, as the row comment shows; the
    /// self-check measures the stack against the bound.
    cont: usize,
    /// Frames its trigger or later effect writes when the window of a play fires it.
    fires: usize,
    /// The most cards one step of it trashes (0 when it trashes none, `HAND` for the whole hand).
    /// Each trashed card has a window of its own, open at once when something listens
    /// (`Kingdom::trash_bound`). Every
    /// kind here trashes in a continuation (`cont`) or at the start of a turn (`starts`); one
    /// whose `PLAY` hook writes the trash needs the term in `stack_bound_of`'s `running` too.
    trashes: usize,
    /// Frames its later effect or its trigger writes when the start-of-turn window fires it, a
    /// step's shuffle window and the step again counted (Caravan's draw), or a move's window
    /// (Ratcatcher's trash).
    starts: usize,
    /// In-play records one copy can keep pinned (`Kingdom::pinned_bound`): 1 for a Duration that
    /// hosts its later effect and for a card that plays cards, which pin only themselves; 0 for
    /// the rest.
    pins: usize,
    /// Its hook registers an entry without a frame: one that only keeps it in play (Outpost), or
    /// under which no Attack affects its player (Lighthouse).
    holds: bool,
    /// Its hook plays a Supply card where it lies (Band of Misfits): in a chain of plays that
    /// play is a level of its own, below whatever the Supply card plays.
    in_place: bool,
    /// Frames its continuation keeps below a play it started, over the play's `Resolved`
    /// (First Mate's next pick).
    under: usize,
    /// Frames its trigger keeps over the trash window or the gain window that fired it, with the
    /// windows of the moves it makes.
    on_trash: usize,
    on_gain: usize,
    /// Its gain trigger can gain, itself or through what it trashes, a card with a gain trigger.
    chains: bool,
}

/// Sun tokens on the Prophecy at the start of a game of two players (RisingSun-2024 p.3).
const SUNS: u8 = 5;

/// `Runs::trashes` of a card that trashes the hand, which can hold every card of the game.
const HAND: usize = usize::MAX;

/// Whether `c` has a trigger that acts when `c` itself is moved at `when`.
pub(crate) fn has_own_trigger(c: CardId, when: When) -> bool {
    let imp = Impl::of(c);
    let mut all = (0..).map_while(|i| imp.and_then(|imp| imp.trigger(i)));
    all.any(|t| t.when == when && t.live == Live::Moved)
}

const fn row(card: CardId, plan: usize, cont: usize, fires: usize) -> Runs {
    Runs {
        card,
        plan,
        cont,
        fires,
        trashes: 0,
        starts: 0,
        pins: 0,
        holds: false,
        in_place: false,
        under: 0,
        on_trash: 0,
        on_gain: 0,
        chains: false,
    }
}

impl Runs {
    const fn starts(self, starts: usize) -> Runs {
        Runs { starts, ..self }
    }

    const fn trashes(self, trashes: usize) -> Runs {
        Runs { trashes, ..self }
    }

    const fn on_trash(self, on_trash: usize) -> Runs {
        Runs { on_trash, ..self }
    }

    const fn on_gain(self, on_gain: usize) -> Runs {
        Runs { on_gain, ..self }
    }

    const fn chains(self) -> Runs {
        Runs { chains: true, ..self }
    }

    const fn pins(self, pins: usize) -> Runs {
        Runs { pins, ..self }
    }

    const fn holds(self) -> Runs {
        Runs { holds: true, ..self }
    }

    const fn in_place(self) -> Runs {
        Runs { in_place: true, ..self }
    }

    const fn under(self, under: usize) -> Runs {
        Runs { under, ..self }
    }
}

/// The kinds the run loop runs: each has a row here. A kingdom that needs any other card is
/// refused at setup with `NotRunYet`; a unit that runs another card adds its row here.
const RUNS: [Runs; 397] = [
    // The draw, the attack, the ask; the answer's play is the nested play's own level. Victim: the
    // gain's window over the ask (2). Trashed: the draw, or the shuffle window over the draw again.
    row(id::CULTIST, 3, 2, 0).pins(1).on_trash(2),
    // The Knights. The victim's part, over the discard: the reveal with its shuffle window and itself
    // again over the ask; or, answered, the trash's window over the discard and the trash of the one
    // played: 4. Its own part first; for Sir Michael the pick over the three.
    row(id::DAME_ANNA, 2, 4, 0).trashes(2),
    row(id::DAME_JOSEPHINE, 1, 4, 0).trashes(1),
    row(id::DAME_MOLLY, 2, 4, 0).trashes(1),
    row(id::DAME_NATALIE, 2, 4, 0).trashes(1),
    row(id::DAME_SYLVIA, 2, 4, 0).trashes(1),
    row(id::SIR_BAILEY, 3, 4, 0).trashes(1),
    row(id::SIR_DESTRY, 2, 4, 0).trashes(1),
    row(id::SIR_MARTIN, 2, 4, 0).trashes(1),
    row(id::SIR_MICHAEL, 1, 5, 0).trashes(1),
    row(id::SIR_VANDER, 1, 4, 0).trashes(1).on_trash(1),
    row(id::ABANDONED_MINE, 1, 0, 0),
    row(id::RUINED_LIBRARY, 1, 0, 0),
    row(id::RUINED_MARKET, 1, 0, 0),
    row(id::RUINED_VILLAGE, 1, 0, 0),
    // The look, the ask, the end of the look; then the discard, or the two put back.
    row(id::SURVIVORS, 3, 1, 0),
    row(id::COPPER, 1, 0, 0),
    row(id::SILVER, 1, 0, 0),
    row(id::GOLD, 1, 0, 0),
    // In a game with Inheritance, during the turns of a player who bought it: the play of the
    // card under the player's Estate token (1), a level of its own (`Kingdom::heir_levels`).
    row(id::ESTATE, 1, 0, 0),
    row(id::DUCHY, 0, 0, 0),
    row(id::PROVINCE, 0, 0, 0),
    row(id::CURSE, 0, 0, 0),
    row(id::POTION, 1, 0, 0),
    // Answer: the gain, then its window under the put-back ask; then the topdeck.
    row(id::ARTISAN, 2, 2, 0),
    // Victim: reveal (with a shuffle window and itself again) over the ask and the discard: 4.
    row(id::BANDIT, 2, 4, 0).trashes(1),
    // Victim: the ask or the hand reveal, then the topdeck: 1.
    row(id::BUREAUCRAT, 2, 1, 0),
    // The ask; its answer is the play in place, a level of its own. Pins itself while its play
    // is in progress; nothing it plays keeps it (`Plan::play`).
    row(id::BAND_OF_MISFITS, 1, 1, 0).pins(1).in_place(),
    // The draw and the Action; the later effect is a registration, not a step. At its owner's
    // next turn it draws one card: the draw, or the shuffle window over the draw again (2).
    row(id::CARAVAN, 2, 0, 0).starts(2).pins(1),
    // Pick: the bulk discard over the draw, which may shuffle: 2.
    row(id::CELLAR, 2, 2, 0),
    // Four cards at most, in one step.
    row(id::CHAPEL, 1, 1, 0).trashes(4),
    row(id::COUNCIL_ROOM, 3, 0, 0),
    row(id::FESTIVAL, 3, 0, 0),
    row(id::GARDENS, 0, 0, 0),
    // The draw, the Action, the look through the discard pile, the ask.
    row(id::HARBINGER, 4, 1, 0),
    row(id::LABORATORY, 2, 0, 0),
    // `Next`: the draw (a shuffle window and itself again) over `Drew`: 3.
    row(id::LIBRARY, 1, 3, 0),
    row(id::MARKET, 4, 0, 0),
    // The later effect adds a coin: 1 frame.
    row(id::MERCHANT, 2, 0, 1),
    row(id::MILITIA, 2, 1, 0),
    // Answer: the trash, then its window under the gain ask; then the gain and its window.
    row(id::MINE, 1, 2, 0).trashes(1),
    // The reaction writes a reveal and the unaffected mark: 2 frames.
    row(id::MOAT, 1, 0, 2),
    row(id::MONEYLENDER, 1, 2, 0).trashes(1),
    // The flag, then the three-card Clean-up and the extra turn when it works; it holds itself
    // in play until its owner's next turn starts.
    row(id::OUTPOST, 3, 0, 0).pins(1).holds(),
    row(id::LIGHTHOUSE, 2, 0, 0).starts(2).pins(1).holds(),
    // Above the play it replaces: the draw and the Action.
    row(id::ENCHANTRESS, 1, 2, 0).starts(2).pins(1),
    // The Curse of a purchase, over the gain window: the window again, and the gain.
    row(id::SWAMP_HAG, 1, 1, 0).on_gain(2).starts(2).pins(1),
    // As Band of Misfits: the ask, whose answer is the play in place, a level of its own.
    row(id::OVERLORD, 1, 1, 0).pins(1).in_place(),
    row(id::POACHER, 4, 1, 0),
    // The extra turn of the other player.
    row(id::POSSESSION, 1, 0, 0),
    // The draw, the Action, the move to the Tavern mat. Called at the start of a turn, it asks
    // for a card to trash; the answer's trash, then the trash window in its place (1).
    row(id::RATCATCHER, 3, 0, 0).starts(1).trashes(1),
    row(id::REMODEL, 1, 2, 0).trashes(1),
    // The Action, the move to the Tavern mat. Called, it writes the replay (1), whose play is a
    // level of its own (`card_players`). The Carriage is pinned while the card it replayed is
    // busy or a host (`Zones::pinned`): itself. `Step::Replay` keeps it before the replay is
    // planned, while that card is still busy.
    row(id::ROYAL_CARRIAGE, 2, 0, 1).pins(1),
    // A card that looks at the deck has the frame that ends the look below the rest of its own.
    // Answer: the trash's window, or its two windows, over the discard; or the ask for the order.
    row(id::SENTRY, 5, 3, 0).trashes(2),
    row(id::SMITHY, 1, 0, 0),
    // Answer: the play, which is the nested play's own level (`Kingdom::stack_bound`).
    row(id::THRONE_ROOM, 1, 1, 0).pins(1),
    // `Flipped`: the ask, then the play, the nested play's own level.
    row(id::VASSAL, 3, 1, 0).pins(1),
    row(id::VILLAGE, 2, 0, 0),
    row(id::WITCH, 2, 1, 0),
    row(id::WORKSHOP, 1, 1, 0),
    // A landscape: its `WAY` hook writes the play of the set-aside card (1). It has no kind;
    // the set-aside card's own row counts for its play.
    row(id::WAY_OF_THE_MOUSE, 1, 0, 0),
    // The other Ways, run in place of a card's instructions; their rows count as a kind's does.
    // Mole: the Action, the pick, the draw; the pick's discard runs over the draw.
    row(id::WAY_OF_THE_MOLE, 3, 2, 0),
    row(id::WAY_OF_THE_OWL, 1, 0, 0),
    row(id::WAY_OF_THE_OX, 1, 0, 0),
    // Otter, Pig, Monkey, Mule: the steps alone. Horse: the draw, the Action, the move.
    row(id::WAY_OF_THE_OTTER, 1, 0, 0),
    row(id::WAY_OF_THE_PIG, 2, 0, 0),
    row(id::WAY_OF_THE_MONKEY, 2, 0, 0),
    row(id::WAY_OF_THE_MULE, 2, 0, 0),
    row(id::WAY_OF_THE_HORSE, 3, 0, 0),
    // The ask; its answer is the trash, then its window.
    row(id::WAY_OF_THE_GOAT, 1, 2, 0).trashes(1),
    // The offer; its answer is the move, then the gain's ask; that answer the gain and its window.
    row(id::WAY_OF_THE_BUTTERFLY, 1, 2, 0),
    // The ask; its answer is the discard, then the gain and its window.
    row(id::WAY_OF_THE_RAT, 1, 2, 0),
    row(id::WAY_OF_THE_SHEEP, 1, 0, 0),
    // A registration, not a step. The end-of-turn window fires the draw: within Clean-up's 4.
    row(id::WAY_OF_THE_SQUIRREL, 0, 0, 0),
    // An Event: no `PLAY` hook. Bought, it writes `Event` over the Buy decision, which writes
    // the `Inherit` step and the ask: 3 frames, below Clean-up's 4.
    row(id::INHERITANCE, 0, 0, 0),
    // Traits: no hook. What Reckless adds to a play of its pile's card is `Kingdom::again_levels`.
    row(id::CHEAP, 0, 0, 0),
    row(id::RECKLESS, 0, 0, 0),
    // Answer: the trash, then its window under the draw; then the draw, or the shuffle window
    // over the draw again: 2.
    row(id::POOKA, 1, 2, 0).trashes(1),
    // Pooka's Heirloom: the coins, then the gain and its window.
    row(id::CURSED_GOLD, 2, 0, 0),
    // A Landmark: its trigger writes the token (1) in each trash window (`Kingdom::trash_bound`).
    row(id::TOMB, 0, 0, 0).on_trash(1),
    // Landmarks that only score: no hook.
    row(id::BANDIT_FORT, 0, 0, 0),
    row(id::FOUNTAIN, 0, 0, 0),
    row(id::KEEP, 0, 0, 0),
    row(id::MUSEUM, 0, 0, 0),
    row(id::OBELISK, 0, 0, 0),
    row(id::ORCHARD, 0, 0, 0),
    row(id::PALACE, 0, 0, 0),
    row(id::TOWER, 0, 0, 0),
    row(id::TRIUMPHAL_ARCH, 0, 0, 0),
    row(id::WALL, 0, 0, 0),
    row(id::WOLF_DEN, 0, 0, 0),
    // The Buy, then the ask; its answer is the receipt (1), which the Boon's frames replace.
    row(id::DRUID, 2, 1, 0),
    // The draw, the Action, the reveal, and `Shown` below its outcome; then the move to the hand.
    row(id::WILL_O_WISP, 5, 2, 0),
    // The Boons. `plan`: the frames its `RECEIVE` hook writes, which run over the `Resolved` of
    // the play that received it, as a play's own frames do.
    // Answer: the discard, then its window under the gain ask; then the gain and its window.
    row(id::THE_EARTHS_GIFT, 1, 2, 0),
    row(id::THE_FIELDS_GIFT, 2, 0, 0),
    row(id::THE_FLAMES_GIFT, 1, 1, 0).trashes(1),
    row(id::THE_FORESTS_GIFT, 2, 0, 0),
    // The look, the ask.
    row(id::THE_MOONS_GIFT, 2, 1, 0),
    row(id::THE_MOUNTAINS_GIFT, 1, 0, 0),
    // A registration, not a step. At the end of the turn the window fires the draw: within
    // Clean-up's 4.
    row(id::THE_RIVERS_GIFT, 0, 0, 0),
    row(id::THE_SEAS_GIFT, 1, 0, 0),
    // Pick: the bulk discard over the gain.
    row(id::THE_SKYS_GIFT, 1, 2, 0),
    // The look, which may shuffle, over the pick. Pick: the bulk discard over `Arrange`.
    row(id::THE_SUNS_GIFT, 3, 3, 0),
    row(id::THE_SWAMPS_GIFT, 1, 0, 0),
    row(id::THE_WINDS_GIFT, 2, 1, 0),
    // At Night the Hex step (1), whose frames are the receipt over the discard of the Hex; the
    // Hex's own row counts from there (`stack_bound_of`).
    row(id::WEREWOLF, 1, 0, 0),
    // Nocturne. `cont` of a card that receives a Boon counts what lies below the Boon's own
    // frames (the Boon's discard, or the card's later steps) with the deepest Boon's 3; its
    // `trashes` is The Flame's Gift's.
    // Bard: the coins and the receipt.
    row(id::BARD, 2, 4, 0).trashes(1),
    // The draw, the Buy and the count; the trash and the ask, or the answer's gain and window.
    row(id::TRAGIC_HERO, 3, 2, 0).trashes(1),
    // The coins and the ask; the answer's play keeps the Action below it.
    row(id::CONCLAVE, 2, 2, 0).under(1).pins(1),
    // A registration. Next turn: the ask; its answer's gain and window.
    row(id::COBBLER, 0, 0, 0).starts(2).pins(1),
    // Victim: the ask or the hand reveal, or the discard and its window. Next turn: the coins.
    row(id::RAIDER, 1, 1, 0).starts(1).pins(1),
    // The Buy and the Hex step. Gained: the Gold and its window.
    row(id::SKULK, 2, 0, 0).on_gain(2),
    // The Actions and the draw. Gained: the receipt, which becomes the discard of the Hex under
    // the deepest Hex's 3 frames and the window of the trash they make.
    row(id::CURSED_VILLAGE, 2, 0, 0).on_gain(5).trashes(1),
    // A Treasure: the coins and the receipt, or the attack's Curse and its window.
    row(id::IDOL, 2, 4, 0).trashes(1),
    // The Action and the pick; its cards' windows over the draw.
    row(id::SHEPHERD, 2, 2, 0),
    // The draw, the Action, the Boon turned and the ask. The trash, its window and `Trashed`; or
    // two receipts and the spending, a Boon's 3 frames over the last two.
    row(id::PIXIE, 4, 5, 0).trashes(1),
    // Two State steps, three Boons turned and the ask. A Boon's 3 frames over its spending and
    // the next ask.
    row(id::FOOL, 6, 5, 0).trashes(1),
    // The coin and the ask; the answer's trash.
    row(id::GOAT, 2, 1, 0).trashes(1),
    // The coin and the gain, then its window.
    row(id::LUCKY_COIN, 2, 0, 0),
    row(id::PASTURE, 1, 0, 0),
    // The State: at the start of a turn the discard and the receipt, a Boon's 3 frames over the
    // discard of the Boon, and the windows of its moves.
    row(id::LOST_IN_THE_WOODS, 0, 0, 0).starts(6).trashes(1),
    // The Hexes. `plan`: the frames its `RECEIVE` hook writes, over the discard of the Hex.
    // `Coppers`: two moves, or one over the reveal of the pile.
    row(id::BAD_OMENS, 2, 2, 0),
    row(id::DELUSION, 1, 0, 0),
    row(id::ENVY, 1, 0, 0),
    // The reveal, which may shuffle, over the discard and the shuffle.
    row(id::FAMINE, 3, 0, 0),
    // The ask, or the reveal of the hand.
    row(id::FEAR, 1, 1, 0),
    row(id::GREED, 1, 0, 0),
    row(id::HAUNTING, 1, 1, 0),
    // The trash's window over `Deliver` over `Trashed`, whose answer is the ask or the gain and its
    // window.
    row(id::LOCUSTS, 2, 3, 0).trashes(1),
    row(id::MISERY, 1, 0, 0),
    row(id::PLAGUE, 1, 0, 0),
    row(id::POVERTY, 1, 1, 0),
    // The reveal over `Revealed`, which writes them again: the shuffle window, the reveal and
    // itself (3); or the trash, or its window, over the discard of the group.
    row(id::WAR, 2, 3, 0).trashes(1),
    // The States. Fired at the start of the Buy phase, a State writes its return and its rule for
    // the turn over the window and the Treasure decision: 4 frames, within Clean-up's 4.
    row(id::ENVIOUS_DELUDED, 0, 0, 0),
    row(id::MISERABLE_TWICE_MISERABLE, 0, 0, 0),
    // Seaside. A Duration's `starts` is its next-turn half.
    row(id::BAZAAR, 3, 0, 0),
    row(id::FISHING_VILLAGE, 2, 0, 0).starts(2).pins(1),
    row(id::MERCHANT_SHIP, 1, 0, 0).starts(1).pins(1),
    // Next turn: the buy under the draw, or under the shuffle window and the draw again.
    row(id::WHARF, 2, 0, 0).starts(3).pins(1),
    // The draw, the Action, the pick: its discard runs alone.
    row(id::WAREHOUSE, 3, 1, 0),
    // The Buy, the ask; the answer's trash over the coins.
    row(id::SALVAGER, 2, 2, 0).trashes(1),
    // Victim: the discard or the hand reveal: 1.
    row(id::CUTPURSE, 2, 1, 0),
    // Victim: the Curse's gain and its window. Next turn: the pick under the draw, or under
    // the shuffle window and the draw again.
    row(id::SEA_WITCH, 2, 1, 0).starts(3).pins(1),
    // A Treasure: the Buy and the coin, now and next turn.
    row(id::ASTROLABE, 2, 0, 0).starts(2).pins(1),
    // The pick; its discard runs alone. Next turn: the Action and the Buy under the draw, or
    // under the shuffle window and the draw again.
    row(id::TACTICIAN, 1, 1, 0).starts(4).pins(1),
    // Answer: the trash, then its window over the discard ask.
    row(id::LOOKOUT, 4, 3, 0).trashes(1),
    // The draw, the Action, the reveal, the check; the check's move to hand.
    row(id::SEA_CHART, 5, 2, 0),
    // Next turn: the pick, whose discard runs alone.
    row(id::TIDE_POOLS, 2, 0, 0).starts(1).pins(1),
    // Dark Ages. The two asks; the first's trash, then its window under the second.
    row(id::ALTAR, 2, 2, 0).trashes(1),
    row(id::ARMORY, 1, 1, 0),
    // The first ask; its answer's step under the second ask: 2. The second's trash of the hand.
    row(id::COUNT, 1, 2, 0).trashes(HAND),
    // The Action, the Buy, the ask, the count; the answer's trash over the count.
    row(id::FORAGER, 4, 2, 0).trashes(1),
    // The draw, the Action, the reveal, `Shown`, the look's end; over that the answer writes the
    // card's place and up to three more steps.
    row(id::IRONMONGER, 5, 5, 0),
    row(id::JUNK_DEALER, 4, 1, 0).trashes(1),
    // The coins, the reveal, the count; the count's place to pay Debt and its loss.
    row(id::POOR_HOUSE, 3, 2, 0),
    // The Action, the reveal, `Shown`; `Shown`: the reveal (a shuffle window and itself again)
    // over itself: 3.
    row(id::SAGE, 3, 3, 0),
    // The coins, the ask, the search; the search's look under its ask: 2.
    row(id::SCAVENGER, 3, 2, 0),
    // The Buy, the pick; its discard over the draw (which may shuffle) and the second pick: 3.
    row(id::STOREROOM, 2, 3, 0),
    // The card, the Action, the reveal, `Shown`, the look's end; the move to hand over that.
    row(id::VAGRANT, 5, 2, 0),
    // The draw, the Actions, the reveal, `Shown`, the look's end; over that the discard and the
    // ask, or a card's place and the next ask: 3.
    row(id::WANDERING_MINSTREL, 5, 3, 0),
    // Alchemy. The draw, the Action; victim: the Curse's gain and its window.
    row(id::FAMILIAR, 3, 1, 0),
    // The Actions, the ask; the answer's gain and its window.
    row(id::UNIVERSITY, 2, 1, 0),
    // The Action, the ask; the answer's trash, then its window under the draw.
    row(id::APPRENTICE, 2, 2, 0).trashes(1),
    // The ask; the answer's trash over the three gains.
    row(id::TRANSMUTE, 1, 4, 0).trashes(1),
    // A Treasure: the look through the discard pile, the coins.
    row(id::PHILOSOPHERS_STONE, 2, 0, 0),
    row(id::VINEYARD, 0, 0, 0),
    // Menagerie. The draw, the Action, the move to the pile.
    row(id::HORSE, 3, 0, 0),
    // The coin, then the gain and its window.
    row(id::SUPPLIES, 2, 0, 0),
    // Answer: the gain, then its window under `Gained`; `Gained` writes a gain for each of two
    // types and the draw and the Action for the third: 5.
    row(id::GROOM, 1, 5, 0),
    // Answer: the trash, then its window under `Trashed`. The last pick, or `Trashed` for a card
    // of six coins, writes the six benefits; the draw runs while the other five wait: 7.
    row(id::SCRAP, 1, 7, 0).trashes(1),
    // The draw, the Actions, the ask. Its answer is the discard of the hand, then the draw, which
    // may shuffle: 2.
    row(id::HUNTING_LODGE, 3, 2, 0),
    // The coins, the two gains and their windows, the Actions.
    row(id::PADDOCK, 4, 0, 0),
    // The ask. Its answer: the draw over the Buy. Next turn: the Buy under the draw, or under
    // the shuffle window and the draw again.
    row(id::BARGE, 1, 3, 0).starts(3).pins(1),
    // The move to the mat, the pick: its move runs alone.
    row(id::ISLAND, 2, 1, 0),
    // The Actions, the choice: its move runs alone, or under the shuffle window and again.
    row(id::NATIVE_VILLAGE, 2, 2, 0),
    // The trash over the check; the copy's trash over its check; four gains, the first one's
    // window over three.
    row(id::TREASURE_MAP, 2, 4, 0).trashes(1),
    // The draw, the Action, the pick: its move runs alone. Next turn: the pick, whose move does.
    row(id::HAVEN, 3, 1, 0).starts(1).pins(1),
    // Set-aside groups. Archive's `PLAY`: the Action, three cards from the deck, the `then`; its
    // answer and the strand. Gear: the draw and the pick; its moves. Crypt: the pick; its move.
    row(id::ARCHIVE, 5, 2, 0).starts(1).pins(1),
    row(id::GEAR, 2, 2, 0).starts(1).pins(1),
    row(id::CRYPT, 1, 1, 0).starts(1).pins(1),
    // Plunder. The ask; its answer's gain and window.
    row(id::SILVER_MINE, 1, 2, 0),
    row(id::TOOLS, 1, 2, 0),
    // The draw, the ask.
    row(id::PILGRIM, 2, 1, 0),
    // The ask; the answer's trash over the draw: 2, or the shuffle window over the draw again.
    row(id::MAROON, 1, 2, 0).trashes(1),
    // The Actions, the draw.
    row(id::SWAMP_SHACKS, 2, 0, 0),
    row(id::PENDANT, 1, 0, 0),
    row(id::CRUCIBLE, 1, 2, 0).trashes(1),
    // The draw, the ask; the answer's discard over the Buy and the coin: 3.
    row(id::FIGURINE, 2, 3, 0),
    // The ask; the answer's play under the next ask, which stays below the play.
    row(id::FIRST_MATE, 1, 2, 0).pins(1).under(1),
    // The ask; its answer is the play, the nested play's own level.
    row(id::KINGS_CACHE, 1, 1, 0).pins(1),
    // The coin, the Buy. Next turn: the ask under the draw, or under the shuffle window and the
    // draw again; its answer's trash.
    row(id::ROPE, 2, 1, 0).starts(3).trashes(1).pins(1),
    // Next turn: the draw, or the shuffle window over the draw again.
    row(id::LONGSHIP, 1, 0, 0).starts(2).pins(1),
    // The ask; its answer's trash over the gain ask. Next turn: the same.
    row(id::ENLARGE, 1, 2, 0).starts(2).trashes(1).pins(1),
    // Adventures. The coins and the two gains.
    row(id::TREASURE_TROVE, 3, 0, 0),
    // Pick: the bulk discard over the gain ask.
    row(id::ARTIFICER, 4, 2, 0),
    // The draw, the Action, the reveal, `Shown`, the end of the look; then the move to the hand
    // over the gain.
    row(id::MAGPIE, 5, 2, 0),
    // An Event: bought, it writes the pick, whose answer is the trash and the two gains: 3
    // frames, below Clean-up's 4.
    row(id::TRADE, 0, 0, 0).trashes(2),
    // The Action, the draw, the pick: its discard runs alone. Next turn: the pick under the
    // draw, or under the shuffle window and the draw again.
    row(id::DUNGEON, 3, 1, 0).starts(3).pins(1),
    // The ask; its answer is one step, or the trash ask. Next turn: the ask.
    row(id::AMULET, 1, 1, 0).starts(1).pins(1).trashes(1),
    // The draw, the Action, the move to the Tavern mat. Called, the pick under the draw, or
    // under the shuffle window and the draw again.
    row(id::GUIDE, 3, 0, 0).starts(2),
    // The Action, the move. Called, the ask; its answer's trash, then the trash window under
    // the gain ask.
    row(id::TRANSMOGRIFY, 2, 0, 0).starts(2).trashes(1),
    // The move to the Tavern mat.
    row(id::DISTANT_LANDS, 1, 0, 0),
    // The ask; its answer is one step.
    row(id::MISER, 1, 1, 0),
    // Hinterlands. Crossroads: reveal, draw, Actions.
    row(id::CROSSROADS, 3, 0, 0),
    // Draw, discard.
    row(id::OASIS, 4, 1, 0),
    // Victim: draw and its shuffle window, then the cut.
    row(id::MARGRAVE, 3, 3, 0),
    // Discard, draw with its shuffle window, Action.
    row(id::STABLES, 1, 4, 0),
    // Trash and the choice, then draw with its shuffle window and Action.
    row(id::SPICE_MERCHANT, 1, 3, 0).trashes(1),
    // Discard and the gain's pick.
    row(id::WHEELWRIGHT, 3, 2, 0),
    // Discard and the second pick, then discard and the attack loop.
    row(id::WITCHS_HUT, 2, 2, 0),
    // Gain, look and the frame that ends it, the fate, the put-back, the fill and the trash's pick.
    row(id::JACK_OF_ALL_TRADES, 7, 3, 0).trashes(1),
    // Trash and the first pick, then its gain and the second.
    row(id::DEVELOP, 1, 2, 0).trashes(1),
    // Draw, Action, look and the frame that ends it, pick; then the cards put in order.
    row(id::CARTOGRAPHER, 5, 3, 0),
    // Draw, Action, the reduction.
    row(id::HIGHWAY, 3, 0, 0),
    row(id::BRIDGE, 3, 0, 0),
    // Answer: the trash, then Deliver and the trash window: 3.
    row(id::MINING_VILLAGE, 3, 3, 0).trashes(1),
    row(id::NOMADS, 2, 0, 0).on_gain(1).on_trash(1),
    // Trigger: the ask, then the gain.
    row(id::BORDER_VILLAGE, 2, 0, 0).on_gain(1).chains(),
    // Trigger: the trash window under the second ask.
    row(id::FARMLAND, 0, 0, 0).trashes(1).on_gain(2).chains(),
    // Play: the pick under the draw's shuffle window. Trigger: the look, the ask, and the ask again.
    row(id::INN, 3, 0, 0).on_gain(2),
    // Trigger: the pick, then the trash windows.
    row(id::SOUK, 4, 0, 0).trashes(2).on_gain(2).chains(),
    // The coins. Over the window of the card bought: its marks, then the window of the card gained
    // for it and its marks.
    row(id::HAGGLER, 1, 0, 0).on_gain(3),
    // Shown: `RevealMoved` and `Gain` over the window of the discard (`Kingdom::moved_bound`).
    row(id::TUNNEL, 0, 0, 2),
    // Intrigue. A Treasure: the coins.
    row(id::HAREM, 1, 0, 0),
    row(id::DUKE, 0, 0, 0),
    // The draw, the Action, the ask. Pick: the bulk discard over the coins.
    row(id::MILL, 3, 2, 0),
    // The draw, which may shuffle, over the ask; the topdeck.
    row(id::COURTYARD, 2, 1, 0),
    // The Actions, the reveal, the check; the check's draw.
    row(id::SHANTY_TOWN, 3, 1, 0),
    // The Buy, the ask; the discard and the coins, or the gain and its window.
    row(id::BARON, 2, 2, 0),
    // The pick; its trash over the gain.
    row(id::TRADING_POST, 1, 2, 0).trashes(2),
    // The draw, the Action, the ask; the answer's trash over the gain ask.
    row(id::UPGRADE, 3, 2, 0).trashes(1),
    // The ask; the gain over its continuation; an Action, a coin and a draw.
    row(id::IRONWORKS, 1, 3, 0),
    // The ask; the trash over the gain ask; the gain's window over `Deliver` over its continuation;
    // the move to the deck over the attack.
    row(id::REPLACE, 1, 3, 0).trashes(1),
    // The coins, the attack; victim: the trash's window over `Deliver` over its continuation.
    row(id::SWINDLER, 2, 3, 0).trashes(1),
    // The draw, the Action, the ask; the reveal over its continuation.
    row(id::WISHING_WELL, 3, 2, 0),
    // The ask; its answer is one step, the pick's trash another.
    row(id::STEWARD, 1, 1, 0).trashes(2),
    row(id::NOBLES, 1, 1, 0),
    // The Action, the ask; the answer's or the pick's discard, draw and attack.
    row(id::MINION, 2, 3, 0),
    // The draw, the attack; victim: the ask, then the pick or the gain.
    row(id::TORTURER, 2, 1, 0),
    // The ask; the second ask; the two chosen.
    row(id::PAWN, 1, 2, 0),
    // The ask; the reveal over the choice; the four chosen.
    row(id::COURTIER, 1, 4, 0),
    // Dark Ages and Adventures cards with a trigger of their own.
    // The draw, the Action, the gain, `Gained`; then the ask, whose answer's trash runs alone.
    // Trashed: the draw, or the shuffle window over the draw again.
    row(id::RATS, 4, 1, 0).trashes(1).on_trash(2),
    // The coin, the choice. Trashed: the ask, whose answer is the gain.
    row(id::SQUIRE, 2, 1, 0).on_trash(1),
    // Trashed: the choice; three gains, the first one's window over two.
    row(id::HUNTING_GROUNDS, 1, 0, 0).on_trash(3),
    // The look, the choice; its discard over the draw, or the shuffle window over the draw again.
    // Trashed: the ask, whose answer is the gain.
    row(id::CATACOMBS, 3, 3, 0).on_trash(1),
    // In a trash window: its discard, or that discard's window, over the gain.
    row(id::MARKET_SQUARE, 3, 0, 0).on_trash(2),
    // In an Attack's window: its discard, or that discard's window, over the two gains.
    row(id::BEGGAR, 3, 0, 3),
    // Gained: the other player's draw, or the shuffle window over it again.
    row(id::LOST_CITY, 2, 0, 0).on_gain(2),
    // Gained: the second gain, then its window.
    row(id::PORT, 2, 0, 0).on_gain(1),
    // A Treasure: the coin, the move to the mat. Called: the Actions.
    row(id::COIN_OF_THE_REALM, 2, 0, 1),
    // Empires. Actions, the reveal, the draw.
    row(id::CITY_QUARTER, 3, 0, 0),
    // The draw, the reveal, the check; the check's discard over the check again: 2.
    row(id::ROYAL_BLACKSMITH, 3, 2, 0),
    // The draw, the Action, the look, the ask; then the card to hand.
    row(id::SETTLERS, 4, 1, 0),
    row(id::BUSTLING_VILLAGE, 4, 1, 0),
    // The draw, the Action, the reveal, the check; the check's move to hand.
    row(id::PATRICIAN, 5, 2, 0),
    // Gained: the tokens.
    row(id::EMPORIUM, 3, 0, 0).on_gain(1),
    row(id::HUMBLE_CASTLE, 1, 0, 0),
    // Gained or trashed: the token, the gain.
    row(id::CRUMBLING_CASTLE, 0, 0, 0).on_gain(2).on_trash(2),
    // The choice; the trash of the answer, its window and `Deliver` over the gain it waits for.
    row(id::SMALL_CASTLE, 1, 3, 0).trashes(1),
    // Gained: the Gold's window over the other player's part, then a card put back and the next ask.
    row(id::HAUNTED_CASTLE, 0, 0, 0).on_gain(2),
    // The pick; its discard, then the coins.
    row(id::OPULENT_CASTLE, 1, 2, 0),
    // Gained: the choice; three gains, the first one's window over two.
    row(id::SPRAWLING_CASTLE, 0, 0, 0).on_gain(3),
    // Gained: the reveal, the tokens.
    row(id::GRAND_CASTLE, 0, 0, 0).on_gain(2),
    row(id::KINGS_CASTLE, 0, 0, 0),
    // Events: no `PLAY` hook. Bought, `Event` gives way to the `BUY` hook's steps over the Buy
    // decision, at most 3 (Windfall), below a Treasure play's 5.
    row(id::DELVE, 0, 0, 0),
    row(id::WINDFALL, 0, 0, 0),
    row(id::DOMINATE, 0, 0, 0),
    row(id::RITUAL, 0, 0, 0).trashes(1),
    row(id::WEDDING, 0, 0, 0),
    row(id::SALT_THE_EARTH, 0, 0, 0).trashes(1),
    // The ask; the answer's trash and its window under the gain ask.
    row(id::ADVANCE, 0, 0, 0).trashes(1),
    // Two gains over the ask.
    row(id::BANQUET, 0, 0, 0),
    // The coins, the ask; the answer's reveal and the Attack; per victim the discard over the
    // draw, with its shuffle window and the draw again: 3.
    row(id::LEGIONARY, 2, 3, 0),
    // The Action, the end of the look, the reveal, `Drawn`: 4. Then the put-back, the draw, the
    // second reveal and `Shown` over both ends of looks: 6.
    row(id::CHARIOT_RACE, 4, 6, 0),
    // Answer: the trash, then its window over the draw, the Actions and the tokens of a card with
    // two types; three types would be one more: 5.
    row(id::SACRIFICE, 1, 5, 0).trashes(1),
    // Plays again and from other places. The ask; its answer is the play, the nested play's own
    // level.
    row(id::CROWN, 1, 1, 0).pins(1),
    // The ask. Its answer's play stays over `Deliver` and `PlayedTwice`; then the trash's window
    // over the gain ask.
    row(id::PROCESSION, 1, 2, 0).pins(1).under(2).trashes(1),
    // The coin, the look, the ask, the look's end; over that the trash, or the play with the look's
    // end below it.
    row(id::CRYSTAL_BALL, 4, 2, 0).pins(1).under(1).trashes(1),
    // The ask. Its answer's play stays over `Deliver` and `Played`; then the ask, whose answer is
    // the second play, a level of its own, or a gain and its window.
    row(id::SPECIALIST, 1, 2, 0).pins(1).under(2),
    // Prosperity.
    row(id::WORKERS_VILLAGE, 3, 0, 0),
    row(id::MONUMENT, 2, 0, 0),
    // A Treasure: the coins.
    row(id::BANK, 1, 0, 0),
    // The coins and the Buy. Over a gain window: its marks and the token.
    row(id::COLLECTION, 2, 0, 0).on_gain(2),
    // The coins. Over the window of the card bought: as Haggler, with a Gold.
    row(id::HOARD, 1, 0, 0).on_gain(3),
    // Played: the draw. Over the window of a gain: `Reveal` and the question, then `TakeMoved`, and
    // the window of a trash (`Kingdom::moved_bound`).
    row(id::WATCHTOWER, 1, 0, 0).on_gain(2),
    row(id::DEN_OF_SIN, 0, 0, 0).starts(2).pins(1),
    // The ask; the answer's trash, then its window under the gain ask.
    row(id::EXPAND, 1, 2, 0).trashes(1),
    // The coin, the token, the two asks. An answer's trash over the tokens: 2.
    row(id::BISHOP, 4, 2, 0).trashes(1),
    // The draw, then the attack. Victim: the reveal (with a shuffle window and itself again)
    // over two discards and `PutBack`: 5.
    row(id::RABBLE, 2, 5, 0),
    row(id::CITY, 5, 0, 0),
    // The reveal, the draw.
    row(id::MAGNATE, 2, 0, 0),
    // The draw, the pick, the ask. A draw after the other player's pick: 2, with the ask gone.
    row(id::VAULT, 3, 2, 0),
    // A Treasure: the coin, the ask; the answer's discard over the gain ask.
    row(id::ANVIL, 2, 2, 0),
    // Pick: the bulk trash over the gain ask. A hand of any size.
    row(id::FORGE, 1, 2, 0).trashes(HAND),
    // As Throne Room.
    row(id::KINGS_COURT, 1, 1, 0).pins(1),
    // Cornucopia and Guilds.
    row(id::FAIRGROUNDS, 0, 0, 0),
    // The draw, the coin, the ask; the answer is the play, the nested play's own level.
    row(id::SHOP, 3, 1, 0).pins(1),
    // The Action, the reveal, the draw.
    row(id::MENAGERIE, 3, 0, 0),
    // The draw, the Action, the two asks; the first answer's discard, then its window and the
    // Action over the second ask.
    row(id::HAMLET, 4, 3, 0),
    // The draw, the Action, the reveal, the reveal of the top and `Shown`; then the move to the
    // group and the next reveal with `Shown`, or the shuffle window over the reveal again.
    row(id::HUNTING_PARTY, 6, 5, 0),
    // A Treasure: the ask; the answer's gain's window over `Deliver` over `Gained`, then the trash.
    row(id::HORN_OF_PLENTY, 1, 3, 0).trashes(1),
    // The reveal, `Shown`, the look's end; then `put_back` and four moves over the group's discard.
    row(id::CARNIVAL, 3, 7, 0),
    // The two asks; an answer's trash and its window over the gain ask and the second ask.
    row(id::REMAKE, 2, 3, 0).trashes(1),
    // The Action, the reveal, `Shown`, the look's end; the pick's discard and two moves over it.
    row(id::ADVISOR, 4, 4, 0),
    // The coins, the attack; the discard, its window and `Flipped`, or the shuffle window.
    row(id::JESTER, 2, 3, 0),
    // The Gold, the attack; victim: the gain's window over `Deliver` over `Cursed`.
    row(id::SOOTHSAYER, 2, 3, 0),
    // Allies. The ask; its draw and Actions, or its Buy and coins.
    row(id::TOWN, 1, 2, 0),
    // The Action, the ask; the draw, which may shuffle, over the pick.
    row(id::INNKEEPER, 2, 3, 0),
    // The Buy, the draw, the pick: its discard runs alone.
    row(id::MARQUIS, 3, 0, 0),
    // The Action, the reveal and the frame that ends it, the check; the check's three moves.
    row(id::HUNTER, 4, 3, 0),
    // The look and the frame that ends it, the pick. Pick: the bulk trash over `Arrange`.
    row(id::SENTINEL, 3, 3, 0).trashes(2),
    // The ask; the answer's trash over the choice; the draw, which may shuffle, and the Action.
    row(id::MODIFY, 1, 3, 0).trashes(1),
    // The Action and the gain's ask, or the trash's ask; its answer's trash over the gain's.
    row(id::CARPENTER, 2, 2, 0).trashes(1),
    // The coin, the discard, the look, the ask; its answer is the play, a level of its own.
    row(id::COURIER, 4, 1, 0).pins(1),
    // The coins, the attack; victim: the trash, which may shuffle, over its continuation.
    row(id::BARBARIAN, 2, 3, 0).trashes(1),
    // Renaissance and Rising Sun. The draw, the Actions, the ask; the answer's trash over the
    // Curse's gain.
    row(id::HIDEOUT, 3, 2, 0).trashes(1),
    // The pick, the draw; the pick's discard runs alone.
    row(id::SCHOLAR, 2, 1, 0),
    // The draw, the Action, the end of the look, the reveal, `Take`: 5. Then `Take` again over the
    // end of the look, below the move of a card to the hand: 3.
    row(id::SEER, 5, 3, 0),
    // The draw, the attack; victim: the ask below the Curse's gain and its window.
    row(id::OLD_WITCH, 2, 2, 0).trashes(1),
    // One effect.
    row(id::ARISTOCRAT, 1, 0, 0),
    // The Action, the draw.
    row(id::ARTIST, 2, 0, 0),
    // A Treasure: the Buy, the coins.
    row(id::RICE, 2, 0, 0),
    // The Action, the ask; the answer's trash, then its window over the two draws.
    row(id::RICE_BROKER, 2, 3, 0).trashes(1),
    // Events: no `PLAY` hook. Bought, the hook writes over the Buy decision. Amass: the ask,
    // whose gain's window is within a purchase's.
    row(id::AMASS, 0, 0, 0),
    // Three asks: two wait while the first one's gain has its window.
    row(id::GATHER, 0, 2, 0),
    // The draw and the pick. Its trash of many cards is `Kingdom::sea_trade_bound`.
    row(id::SEA_TRADE, 0, 0, 0),
    // Cards around Debt. A draw, a counter and the Debt.
    row(id::ROOT_CELLAR, 3, 0, 0),
    row(id::IMPERIAL_ENVOY, 3, 0, 0),
    // The draw, the Action and the pick; its gain gives a Buy.
    row(id::FORUM, 3, 1, 0).on_gain(1),
    // The Debt and the ask; the answer's gain.
    row(id::CRAFTSMAN, 2, 1, 0),
    // The draw, the Action, the Buy and the ask; the answer's gain over its Debt.
    row(id::GOLD_MINE, 4, 2, 0),
    // Two asks; the trash keeps `Trashed`, `Deliver` and the window.
    row(id::ENGINEER, 2, 3, 0).trashes(1),
    // Renaissance and Adventures. The ask and the cut under it; the answer's gain over the cut.
    row(id::INVENTOR, 2, 2, 0),
    // An Event: the larger next hand.
    row(id::EXPEDITION, 1, 0, 0),
    // Two Actions, the look and the ask; the answer's take.
    row(id::MOUNTAIN_VILLAGE, 3, 1, 0),
    // A gain brings one more, which brings none.
    row(id::EXPERIMENT, 3, 0, 0).on_gain(1),
    row(id::QUEST, 1, 2, 0),
    // The take's three frames over the frame that keeps the look, which the trash's continuation
    // wrote; more than the trash, its continuation and its window.
    row(id::RAZE, 2, 4, 0).trashes(1),
    row(id::SCOUTING_PARTY, 4, 3, 0),
    // Menagerie Events: `plan` counts the frames of the `BUY` hook (`bought_bound_of`).
    // A gain.
    row(id::RIDE, 1, 0, 0),
    // Five gains.
    row(id::STAMPEDE, 5, 0, 0),
    // The ask and the other player's Horse; the answer's gain over it.
    row(id::BARGAIN, 2, 3, 0),
    // Six gains.
    row(id::ALLIANCE, 6, 0, 0),
    // The Buy and the ask; the answer is the play, the nested play's own level.
    row(id::TOIL, 2, 1, 0),
    // The Horse and the ask; the answer's gain and its window.
    row(id::DEMAND, 2, 2, 0),
    // The Buy, the discard and `Gambled`; then the ask, and the answer's play.
    row(id::GAMBLE, 3, 1, 0),
    // The ask; the answer's gain's window over `Deliver` over `Gained`.
    row(id::DESPERATION, 1, 3, 0),
    // The look and the ask; the answer is the play.
    row(id::MARCH, 2, 1, 0),
    // The ask; the answer's trash and its window over the gain ask.
    row(id::ENHANCE, 1, 3, 0).trashes(1),
    // The ask; an answer's gain and its window over the next ask.
    row(id::POPULATE, 1, 3, 0),
    // Tokens and payment. The draw, the Action, the Coffers.
    row(id::BAKER, 3, 0, 0),
    // The victim's part and its token.
    row(id::RELIC, 2, 1, 0),
    // Gained: the ask, or its trash and that trash's window.
    row(id::DUCAT, 2, 0, 0).trashes(1).on_gain(2),
    // Its own trigger takes the Flag: the step alone. The Flag is a number the Clean-up draw reads.
    row(id::FLAG_BEARER, 1, 0, 0).on_gain(1).on_trash(1),
    row(id::FLAG, 0, 0, 0),
    // Artifacts and Projects have no play. At the start of a turn: the Action, the Buy, the coin.
    row(id::KEY, 0, 0, 0).starts(1),
    row(id::BARRACKS, 0, 0, 0).starts(1),
    row(id::FAIR, 0, 0, 0).starts(1),
    // The ask, or the window of the card it trashes, in which other triggers fire again
    // (`Kingdom::sewers_bound`).
    row(id::SEWERS, 0, 0, 0).trashes(1).on_trash(1),
    row(id::UNDERLING, 3, 0, 0),
    // Allies have no play, and a game with one has a Liaison: Underling, whose play reaches 6 frames.
    // The discard, the draw and `More`, or the draw's shuffle window and the draw again over `More`:
    // over `START` those are 6 too, so the value sets no bound.
    row(id::CAVE_DWELLERS, 0, 0, 0).starts(3),
    // The payment and the Curse. The window of its gain lies where the two did, over the play's
    // `NextPlay` and the window: 3 frames under `gain_bound`, and Underling's play has 4.
    row(id::CIRCLE_OF_WITCHES, 0, 0, 2),
    // The payment and the move, over a gain's window; the move opens none.
    row(id::TRAPPERS_LODGE, 0, 0, 0).on_gain(2),
    // In Clean-up, over its window and `CleanupDiscard`: the pick, or the payment and the marks.
    row(id::COASTAL_HAVEN, 0, 0, 0),
    // The Sun, the card, the Actions, the ask; the pick's bulk discard over the draw, which may shuffle.
    row(id::RUSTIC_VILLAGE, 4, 2, 0),
    // Vagrant's frames, and the Sun.
    row(id::POET, 6, 2, 0),
    // Prophecies have no play, and a game with one has an Omen, whose first step runs `LAST_SUN` over
    // the rest of its plan. Kind Emperor's ask, then the gain and its window: no more there than that
    // step's two, and at the start of a turn less than under the Omen's play.
    row(id::KIND_EMPEROR, 0, 0, 0).starts(1),
    // The Action, over the window of a play.
    row(id::GREAT_LEADER, 0, 0, 1),
    // The ask, then the gain and its window, over the window of a Treasure gained.
    row(id::GROWTH, 0, 0, 0).on_gain(1),
    // The Villagers, then the trash: it runs last, so its window is within a running step's two.
    row(id::ACTING_TROUPE, 2, 0, 0).trashes(1),
    // An Event: the gain over the second ask.
    row(id::BALL, 0, 0, 0),
    // The Action, the Buy, the Coffers.
    row(id::CANDLESTICK_MAKER, 3, 0, 0),
    // The draw, the Actions, the ask; the discard and the Coffers.
    row(id::PLAZA, 3, 2, 0),
    // The Coffers and the ask; the answer's trash and its window over the number asked.
    row(id::BUTCHER, 2, 2, 0).trashes(1),
    // The draw; its gain gives the Villagers.
    row(id::LACKEYS, 1, 0, 0).on_gain(1),
    // The coins and the Buy; its gain gives the Coffers.
    row(id::SPICES, 2, 0, 0).on_gain(1),
    // The draw and the Buy; a Coffers and a Villager at a gain and at a trash.
    row(id::SILK_MERCHANT, 2, 0, 0).on_gain(2).on_trash(2),
    // The draw and the ask; the answer's trash and the Villagers.
    row(id::RECRUITER, 2, 2, 0).trashes(1),
    // The ask; the answer's gain keeps `Gained`, `Deliver` and the window.
    row(id::SCULPTOR, 1, 3, 0),
    // The Coffers and the attack; the victim's ask.
    row(id::VILLAIN, 2, 1, 0),
    // The coins, the ask and `Listen`; the answer's trash. Later, two coins at each trash.
    row(id::PRIEST, 3, 1, 0).trashes(1).on_trash(1),
    // The cards that use the card just gained. Over a gain window: the ask, whose answer is the
    // move.
    row(id::GHOST_TOWN, 0, 0, 0).starts(3).pins(1),
    // The look, its closing frame and the pick; the discard over `Arrange`, then the ask.
    row(id::NIGHT_WATCHMAN, 3, 3, 0),
    row(id::POUCH, 2, 0, 0),
    // The coin and the receipt; the Boon's frames as Bard's.
    row(id::TRACKER, 2, 4, 0).trashes(1).on_gain(2),
    row(id::WAY_OF_THE_SEAL, 1, 0, 0).on_gain(2),
    // An Event: the Buys.
    row(id::TRAVELLING_FAIR, 1, 0, 0).on_gain(2),
    // The Buy and the ask; the answer is the play.
    row(id::TIARA, 2, 1, 0).pins(1).on_gain(2),
    // Debt and the rest of the turn. A draw, a counter and the Debt.
    row(id::LITTER, 3, 0, 0),
    // The ask; the answer's gain over its Debt.
    row(id::CREDIT, 1, 2, 0),
    // The asks, one coin each; then the payment and the pick, whose trash is a set from the hand.
    row(id::ASCETICISM, 1, 2, 0).trashes(HAND),
    // The place to pay Debt and `Resolve`; the trash and the gain ask; its window over the Debt.
    row(id::CHANGE, 2, 2, 0).trashes(1),
    // The draw, the Action, `Look`; then the reveal, the move and the Curse's gain.
    row(id::SNAKE_WITCH, 3, 3, 0),
    // The ask; the answer is the play, the nested play's own level.
    row(id::PRACTICE, 1, 1, 0),
    // The draw, the Actions, the ask; the pick's discard over the coins and the second ask.
    row(id::CAPITAL_CITY, 3, 3, 0),
    // The coins; over a gain window: its marks and the Buy.
    row(id::GALLERIA, 1, 0, 0).on_gain(2),
    // The draw, the Action; over a gain window: its marks and the token.
    row(id::GROUNDSKEEPER, 2, 0, 0).on_gain(2),
];

fn runs(c: CardId) -> Option<&'static Runs> {
    find(&RUNS, c)
}

fn find(table: &[Runs], c: CardId) -> Option<&Runs> {
    table.iter().find(|r| r.card == c)
}

/// The base piles of a two-player game, always in the Supply, and their sizes: every Copper,
/// Silver and Gold of the set (60, 40, 30), from which the Coppers the players start with come
/// out (`Kingdom::build`); 8 of each Victory card; 10 Curses (Dominion2nd p.2, p.3).
const BASE: [(CardId, u8); 7] = [
    (id::COPPER, 60),
    (id::SILVER, 40),
    (id::GOLD, 30),
    (id::ESTATE, 8),
    (id::DUCHY, 8),
    (id::PROVINCE, 8),
    (id::CURSE, 10),
];

/// The Potion pile joins the Supply when a kingdom card has a Potion in its cost, with all 16
/// Potions whatever the number of players (Dominion-Alchemy-Rules p.2).
const POTIONS: (CardId, u8) = (id::POTION, 16);

/// Each player's starting deck: 7 Coppers, one of them replaced by each Heirloom of the kingdom
/// (Dominion-Nocturne-Rules p.2), and 3 Estates (Dominion2nd p.3). The Estates do not come out
/// of the Estate pile, which keeps its 8.
const STARTING_COPPER: u8 = 7;
const STARTING_ESTATE: u8 = 3;
/// Estates in a two-player game: the pile's and each player's starting ones. With Inheritance
/// every one of them is an Action card during the turns of a player who bought it.
const ESTATES: usize = 8 + STARTING_ESTATE as usize * Player::COUNT;
/// Each player draws a first hand of 5 (Dominion2nd p.4).
const FIRST_HAND: u8 = 5;

/// Will-o'-Wisps in the pile beside the Supply (Dominion-Nocturne-Rules p.2).
const WISPS: u8 = 12;
/// Horses in the pile beside the Supply (Dominion-Menagerie-Rules p.4).
const HORSES: u8 = 30;
/// Boons set aside face up for Druid (Dominion-Nocturne-Rules p.6).
const DRUID_BOONS: usize = 3;

/// A Supply pile of several kinds.
struct ColumnPile {
    /// Each kind from the top down. The first names the pile: in a `Kingdom`, for a Trait, for
    /// Obelisk.
    kinds: &'static [CardId],
    /// The copies of each kind in a two-player game, or for a shuffled pile those it is dealt from.
    copies: u8,
    /// A shuffled pile: the cards of it in a two-player game, of which only the top one is known.
    /// `None` for a pile in the order of `kinds`, which every player knows.
    shuffled: Option<u8>,
    /// The types of the pile's heading card, where they are not those of the card on top at setup.
    types: Option<Types>,
}

/// The piles of several kinds. A unit that runs another one adds its row here, a row in `RUNS` for
/// each of its cards, and the first card's name to its pool; the kingdom, the bounds and the zones
/// read the pile from here.
const COLUMN_PILES: [ColumnPile; 5] = [
    ColumnPile { kinds: &[id::SETTLERS, id::BUSTLING_VILLAGE], copies: 5, shuffled: None, types: None },
    ColumnPile { kinds: &[id::PATRICIAN, id::EMPORIUM], copies: 5, shuffled: None, types: None },
    // Ten cards for each opponent, out of ten of each kind (Dominion-Rules-DarkAges p.3).
    ColumnPile { kinds: &RUINS, copies: 10, shuffled: Some(10), types: None },
    // The ten different ones (Dominion-Rules-DarkAges p.3); the heading card is an Action, an Attack
    // and a Knight.
    ColumnPile {
        kinds: &[
            id::DAME_ANNA,
            id::DAME_JOSEPHINE,
            id::DAME_MOLLY,
            id::DAME_NATALIE,
            id::DAME_SYLVIA,
            id::SIR_BAILEY,
            id::SIR_DESTRY,
            id::SIR_MARTIN,
            id::SIR_MICHAEL,
            id::SIR_VANDER,
        ],
        copies: 1,
        shuffled: Some(10),
        types: None,
    },
    // One of each with two players; the heading card is a Victory and a Castle and no Treasure
    // (Dominion-Empires-Rules p.5).
    ColumnPile {
        kinds: &[
            id::HUMBLE_CASTLE,
            id::CRUMBLING_CASTLE,
            id::SMALL_CASTLE,
            id::HAUNTED_CASTLE,
            id::OPULENT_CASTLE,
            id::SPRAWLING_CASTLE,
            id::GRAND_CASTLE,
            id::KINGS_CASTLE,
        ],
        copies: 1,
        shuffled: None,
        types: Some(Types::VICTORY.with(Types::CASTLE)),
    },
];

/// The Ruins, whose pile is in the Supply when a Looter is (Dominion-Rules-DarkAges p.3).
const RUINS: [CardId; 5] =
    [id::ABANDONED_MINE, id::RUINED_LIBRARY, id::RUINED_MARKET, id::RUINED_VILLAGE, id::SURVIVORS];

fn column_pile(c: CardId) -> Option<&'static ColumnPile> {
    COLUMN_PILES.iter().find(|p| p.kinds.contains(&c))
}

/// The card that names the kingdom pile of `c`: `c` itself, or the first of a pile of several kinds.
fn heading(c: CardId) -> CardId {
    column_pile(c).map_or(c, |p| p.kinds[0])
}

/// The types of the pile that `heading` names, for what asks for a kind of pile.
pub(crate) fn pile_types(heading: CardId) -> Types {
    column_pile(heading).and_then(|p| p.types).unwrap_or(info(heading).types)
}

/// The copies of `c` in its kingdom pile. A kingdom pile holds 10 cards, a Victory one 8 with two
/// players (Dominion2nd p.3), Rats 20 (Dominion-Rules-DarkAges p.9), Port 12
/// (Dominion-Adventures-Rules p.14), and one of several kinds what `COLUMN_PILES` says. Of a
/// shuffled pile each kind counts for its share, so that the kinds together count for the pile: no
/// bound asks for the copies of one Ruins alone.
fn kingdom_pile_size(c: CardId) -> u8 {
    if let Some(p) = column_pile(c) {
        p.shuffled.map_or(p.copies, |cards| cards / p.kinds.len() as u8)
    } else if c == id::RATS {
        20
    } else if c == id::PORT {
        12
    } else if info(c).types.has(Types::VICTORY) {
        8
    } else {
        10
    }
}

/// The copies of `c` in its Supply pile, a base card's included.
fn pile_size(c: CardId) -> u8 {
    BASE.iter().chain([&POTIONS]).find(|b| b.0 == c).map_or_else(|| kingdom_pile_size(c), |b| b.1)
}

/// The kinds of the kingdom pile that `pile` names, from the top down.
fn kinds_in_pile(pile: &CardId) -> &[CardId] {
    // Setup walks the kinds many times a game, and a pile is named by its first kind.
    COLUMN_PILES.iter().find(|p| p.kinds[0] == *pile).map_or(core::slice::from_ref(pile), |p| p.kinds)
}

/// The cards of a pile beside the Supply.
fn beside_size(c: CardId) -> u8 {
    match c {
        id::WILL_O_WISP => WISPS,
        id::HORSE => HORSES,
        _ => unreachable!("no card of `RUNS` brings a {} pile", c.name()),
    }
}

/// The deepest stack of frames a game reaches while `r` is played, not counting the plays it
/// starts, derived from the frames the run loop pushes (`turn.rs`):
/// - below the play: the Action or Night decision and the play's `Resolved` (2), or for a
///   Treasure the Treasure decision, `PlayAll` and `Resolved` (3); for a Hex, received under a
///   play, `DiscardHex` as well (3);
/// - the play pushes its `Played` window and `Playing` (2), and an `AttackPlayed` window first
///   for an Attack. A window that fires a source gives way to itself again and the source's
///   frames, `fires` more at most (the deepest of the kingdom's kinds);
/// - `Playing` gives way to the hook's `plan` frames; the first runs while the others wait, and
///   a running step puts at most 2 frames in its place: a draw that must shuffle pushes the
///   shuffle window and itself again, a move pushes its window and a `Deliver` when an `after`
///   waits. A bulk move pushes no window in a kingdom where nothing listens at its timing
///   (`turn::listens`), which holds for every base-set kind;
/// - a continuation keeps at most `cont` frames above `Resolved`;
/// - `trash`: when something listens to trashes (Tomb), the frames `Kingdom::trash_bound` adds
///   where a card is trashed: over a continuation, or over a `starts` effect (Ratcatcher);
/// - `gain`: the frames a gained card's own trigger keeps over its gain window
///   (`Kingdom::gain_bound`), wherever a play or a `starts` effect gains; `trash` holds its own;
/// - `again`: the play follows the instructions twice (Reckless), and the second time waits as
///   one more `Playing` below the frames of the first.
///
/// Outside a play the deepest points are Clean-up: `EndTurn`, the end-of-turn window, the draw,
/// and the shuffle window (4); a purchase: the Buy decision under the gain window and `gain`; and the
/// start-of-turn window when it fires a later effect: the
/// Action decision and `SetPhase` below it, the window again, and the effect's `starts` frames
/// (the deepest of the kingdom's kinds). `gain` is not added to these: Kind Emperor's
/// is less than under the play of an Omen, which every game with it has. The row of another landscape that
/// gains a card at the start of a turn needs that term here first.
fn stack_bound_of(r: &Runs, fires: usize, starts: usize, trash: usize, gain: usize, again: bool) -> usize {
    const STEP_OPENS: usize = 2;
    const CLEANUP: usize = 4;
    const BUY: usize = 2;
    let types = info(r.card).types;
    let under = if types.has(Types::TREASURE) { 3 } else { 2 } + types.has(Types::HEX) as usize;
    let opens = 2 + types.has(Types::ATTACK) as usize + fires;
    let running = if r.plan == 0 { 0 } else { r.plan - 1 + STEP_OPENS };
    let again = again as usize;
    let play = opens.max(running + gain + again).max(r.cont + trash.max(gain) + again);
    (under + play).max(CLEANUP).max(BUY + gain).max(START + starts)
}

/// The deepest stack while the Event of `r` is bought, not counting the plays it starts: the Buy
/// decision waits below the frames of the `BUY` hook (`plan`, the first running, which opens at
/// most 2 more and the gain's own trigger), or below a continuation's (`cont`).
fn bought_bound_of(r: &Runs, trash: usize, gain: usize) -> usize {
    1 + (r.plan + 1 + gain).max(r.cont + trash.max(gain))
}

/// The frames under a later effect the start-of-turn window fires: the Action decision and
/// `SetPhase` below the window, and the window again (`turn::start_turn`, `Window::resume`).
const START: usize = 3;

/// Whether the card registers a listener that acts each time (`Plan::each_time`).
fn acts_each_time(c: CardId) -> bool {
    Impl::of(c).is_some_and(|i| i.each_frames() > 0)
}

/// The cards and the Event that can play an Action Duration card again. Every other card of
/// `Impl::plays_cards` plays each card it plays once, or a Treasure (King's Cache), or takes no Duration
/// (Procession).
const REPEATS: [CardId; 6] =
    [id::THRONE_ROOM, id::KINGS_COURT, id::ROYAL_CARRIAGE, id::CROWN, id::SPECIALIST, id::PRACTICE];

/// The Hexes that trash a card: War and Locusts.
const TRASHING_HEXES: usize = 2;

/// The Hexes whose receiver gains or trashes a card: Greed, Plague, Locusts and War. The others lead to a
/// gain only by a Tunnel they discard.
const LEADING_HEXES: usize = 4;

/// The Hexes that can discard a Tunnel: War and Poverty. Famine and Fear discard no Victory card.
const DISCARDING_HEXES: usize = 2;

/// What starts a chain of Growth inside another (`Kingdom::growth_bound`).
#[derive(Clone, Copy)]
struct ChainStart {
    /// The frames that stay below the window of its first card, those of what trashed a card apart.
    beside: usize,
    /// The cards that can follow the first.
    links: usize,
    /// The first is a Gold.
    gold: bool,
    /// The levels its card counts for in a chain of plays and does not take, at most `beside` and the
    /// first window.
    free: usize,
}

/// The cards one can gain through a trigger on a trash.
type Gains = Option<fn(CardId) -> bool>;

/// Every card with frames over a trash window (`Runs::on_trash`), and what its trigger can gain
/// there. `Kingdom::sewers_bound` counts a card as a level of a loop when it can gain a card that
/// trashes as it is gained. The test `every_card_that_hears_a_trash_says_what_it_gains` fails on a
/// card left out, and on one that gains what its entry does not allow.
const TRASH_GAINS: [(CardId, Gains); 14] = [
    (id::PRIEST, None),
    (id::SILK_MERCHANT, None),
    (id::SIR_VANDER, Some(|c| c == id::GOLD)),
    // A cheaper card: any one.
    (id::CATACOMBS, Some(|_| true)),
    (id::SQUIRE, Some(|c| info(c).types.has(Types::ATTACK))),
    (id::HUNTING_GROUNDS, Some(|c| c == id::DUCHY || c == id::ESTATE)),
    (id::MARKET_SQUARE, Some(|c| c == id::GOLD)),
    (id::CRUMBLING_CASTLE, Some(|c| c == id::SILVER)),
    (id::RATS, None),
    (id::CULTIST, None),
    (id::TOMB, None),
    (id::FLAG_BEARER, None),
    (id::SEWERS, None),
    (id::NOMADS, None),
];

/// The cards that draw for the player whose card is trashed, and how many: each card drawn can be a Market
/// Square that has answered already (`Kingdom::squares`). The test
/// `every_card_that_hears_a_trash_says_what_it_gains` counts what each trigger on a trash draws.
const TRASH_DRAWS: [(CardId, usize); 2] = [(id::RATS, 1), (id::CULTIST, 3)];

/// Whether a card gained brings a cheaper one with Growth: a Treasure, or a Border Village by itself.
fn brings_a_cheaper(c: CardId) -> bool {
    info(c).types.has(Types::TREASURE) || c == id::BORDER_VILLAGE
}

/// The least levels an Action copy counts for in a chain of plays where every Action copy can use a
/// Way whose card plays a card: its own play and the set-aside card's.
const ACTION_LEVELS: usize = 2;

/// Copies of kinds whose hooks play a card (`Impl::plays_cards`). Each copy can be one level of a
/// chain of plays resolving inside one another (Throne Room playing Throne Room, Vassal turning
/// up a Throne Room), and no card is twice in one chain: Throne Room plays from hand and Vassal
/// from the discard pile, and a card being resolved is in play. A copy that plays a Supply card
/// where it lies is two levels, its own and that play's: the same Supply card can be played in
/// place again further down the chain (Band of Misfits plays a Supply Throne Room, which plays
/// another Band of Misfits from hand).
fn card_players(kinds: &[CardId], table: &[Runs], plays: impl Fn(CardId) -> bool) -> usize {
    let levels = |c: CardId| 1 + find(table, c).is_some_and(|r| r.in_place) as usize;
    kinds.iter().filter(|&&c| plays(c)).map(|&c| levels(c) * kingdom_pile_size(c) as usize).sum()
}

/// An Action that a card can play where it lies (Band of Misfits, Overlord, the Estate token):
/// neither a Command nor a Duration.
fn lies_and_plays(c: CardId) -> bool {
    let t = info(c).types;
    t.has(Types::ACTION) && !t.has(Types::COMMAND) && !t.has(Types::DURATION)
}

impl Kingdom {
    pub(in crate::kernel) const EMPTY: Kingdom = Kingdom {
        piles: Inline::filled(CardId(0)),
        kinds: Inline::filled(CardId(0)),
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
            // A pile of several kinds goes by its first card alone.
            if info(c).class != Class::Kingdom || heading(c) != c {
                return Err(SetupError::NotAKingdomPile(c));
            }
            k.add_pile(c, piles.len())?;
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

    /// Adds a landscape (`name`, the `id` field of `data/cards`) to the kingdom.
    pub fn with_landscape(self, name: &str) -> Result<Kingdom, SetupError> {
        let c = CardId::by_name(name).ok_or_else(|| SetupError::UnknownName(name.to_string()))?;
        if info(c).class != Class::Landscape {
            return Err(SetupError::NotALandscape(c));
        }
        let mut k = self;
        let need = k.landscapes.len() + 1;
        push_once(&mut k.landscapes, c, "landscapes", need)?;
        k.check()?;
        Ok(k)
    }

    /// Names Way of the Mouse's card: one Kingdom Action card out of this kingdom (`name`, the
    /// `id` field of `data/cards`). A method and not a third list of `from_names`, so that every
    /// caller without the Way keeps its call, and the card is checked with the whole kingdom
    /// (`check`), whatever order the caller builds it in.
    pub fn with_mouse(mut self, name: &str) -> Result<Kingdom, SetupError> {
        let c = CardId::by_name(name).ok_or_else(|| SetupError::UnknownName(name.to_string()))?;
        self.mouse = Some(c);
        self.check()?;
        Ok(self)
    }

    /// Puts the Trait `name` on the kingdom pile `pile` (both the `id` field of `data/cards`),
    /// and adds it to the landscapes when they lack it. A method for the reason `with_mouse` is.
    pub fn with_trait(mut self, name: &str, pile: &str) -> Result<Kingdom, SetupError> {
        let parse = |n: &str| CardId::by_name(n).ok_or_else(|| SetupError::UnknownName(n.to_string()));
        let (t, pile) = (parse(name)?, parse(pile)?);
        if !self.landscapes.as_slice().contains(&t) {
            self = self.with_landscape(name)?;
        }
        if self.traits.as_slice().iter().any(|&(on, _)| on == t) {
            return Err(SetupError::Duplicate(t));
        }
        if self.traits.is_full() {
            let max = self.traits.len();
            return Err(SetupError::Capacity { what: "Traits", need: max + 1, max });
        }
        self.traits.push((t, pile));
        self.check()?;
        Ok(self)
    }

    /// Whether a Trait can go on the pile of `c`: a pile of this kingdom, of Actions or Treasures
    /// (DomPlunder p.3, p.4).
    pub(crate) fn takes_trait(&self, c: CardId) -> bool {
        let t = pile_types(c);
        self.piles.as_slice().contains(&c) && (t.has(Types::ACTION) || t.has(Types::TREASURE))
    }

    /// The kingdom piles, each by the card that names it.
    pub(crate) fn piles(&self) -> &[CardId] {
        self.piles.as_slice()
    }

    /// Adds the pile that `c` names, one of `named`.
    pub(crate) fn add_pile(&mut self, c: CardId, named: usize) -> Result<(), SetupError> {
        push_once(&mut self.piles, c, "kingdom piles", named)?;
        kinds_in_pile(&c).iter().for_each(|&k| self.kinds.push(k));
        Ok(())
    }

    /// Test setup: the pile that `c` names takes the place of pile `i`, past the checks.
    #[cfg(test)]
    fn set_pile(&mut self, i: usize, c: CardId) {
        self.piles.as_mut_slice()[i] = c;
        self.kinds = Inline::filled(CardId(0));
        self.piles.as_slice().iter().flat_map(kinds_in_pile).for_each(|&k| self.kinds.push(k));
    }

    /// The kinds of the kingdom piles, pile by pile and from the top down.
    fn kingdom_kinds(&self) -> impl Iterator<Item = CardId> + '_ {
        self.kinds.as_slice().iter().copied()
    }

    /// Whether a kingdom pile holds copies of `c`.
    pub(crate) fn has(&self, c: CardId) -> bool {
        self.kinds.as_slice().contains(&c)
    }

    /// The kinds of the piles with a Trait whose rule passes `f`.
    fn kinds_with(&self, f: fn(TraitRule) -> bool) -> impl Iterator<Item = CardId> + '_ {
        let has = move |t: CardId| Impl::of(t).and_then(Impl::trait_rule).is_some_and(f);
        let on = self.traits.as_slice().iter().filter(move |&&(t, _)| has(t));
        on.flat_map(|(_, pile)| kinds_in_pile(pile)).copied()
    }

    /// The kinds whose plays follow their instructions twice: those of the pile with Reckless.
    fn follows_twice(&self) -> impl Iterator<Item = CardId> + '_ {
        self.kinds_with(|r| r.follow > 1)
    }

    /// Why `c` cannot be Way of the Mouse's card in this kingdom: it must be a Kingdom Action,
    /// out of the kingdom, costing 2 or 3 coins and nothing else, not a Duration (the February
    /// 2025 errata) and not a Command, and one the engine runs (Dominion-Menagerie-Rules p.14).
    pub(crate) fn mouse_refusal(&self, c: CardId) -> Option<&'static str> {
        let i = info(c);
        let coins = i.cost.filter(|cost| !cost.potion && cost.debt == 0).map(|cost| cost.coins);
        if i.class != Class::Kingdom || !i.types.has(Types::ACTION) {
            Some("not a Kingdom Action card")
        } else if self.has(c) {
            Some("in the kingdom")
        } else if !matches!(coins, Some(2 | 3)) {
            Some("does not cost 2 or 3 coins")
        } else if i.types.has(Types::DURATION) {
            Some("a Duration card")
        } else if i.types.has(Types::COMMAND) {
            Some("a Command card")
        } else {
            None
        }
    }

    /// The capacities whose bounds setup computes from the kingdom (F4): the frame stack,
    /// pending effects, pinned in-play records.
    pub(crate) fn capacity(&self) -> Result<(), SetupError> {
        for (what, need, max) in [
            ("stack of frames", self.stack_bound(), STACK_CAP),
            ("pending effects", self.pending_bound(), PENDING_CAP),
            ("set-aside groups", self.groups_bound(), GROUPS_CAP),
            ("shares of pending effects", self.shares_bound(), SHARES_CAP),
            ("effects that act each time", self.each_time_bound(), EACH_TIME_CAP),
            ("cards whose trigger stays", self.staying_bound(), STAYING_CAP),
            ("pinned in-play records", self.pinned_bound(), IN_PLAY_CAP),
            ("cards that wait set aside", self.waiting_bound(), WAITING_CAP),
        ] {
            if need > max {
                return Err(SetupError::Capacity { what, need, max });
            }
        }
        Ok(())
    }

    /// The most plays of the kingdom pile of `c` whose effects can wait at once, both players'
    /// together, without the replays of Royal Carriage, which are counted once for all cards
    /// (`replays`): each card in play was played once from where it lay, or as often as the one card
    /// that played it repeats it (three times by a King's Court), and Reckless follows the
    /// instructions twice in each. No card plays a Duration where it lies, and of these cards only
    /// the Actions are played more than once: Crypt is no Treasure either.
    fn waiting_plays(&self, c: CardId) -> usize {
        let has = |c: CardId| self.has(c);
        if !has(c) {
            return 0;
        }
        let each = if !info(c).types.has(Types::ACTION) {
            1
        } else if has(id::KINGS_COURT) {
            3
        } else if [id::THRONE_ROOM, id::CROWN, id::SPECIALIST].into_iter().any(has)
            || self.landscapes.as_slice().contains(&id::PRACTICE)
        {
            2
        } else {
            1
        };
        kingdom_pile_size(c) as usize * each * self.times_followed(c)
    }

    fn times_followed(&self, c: CardId) -> usize {
        if self.follows_twice().any(|k| k == c) {
            2
        } else {
            1
        }
    }

    /// The most cards or entries the replays of Royal Carriage add: one replay a copy, of the
    /// card that adds the most of `per_play`.
    fn replays(&self, per_play: &[(CardId, usize)]) -> usize {
        if !self.has(id::ROYAL_CARRIAGE) {
            return 0;
        }
        let in_game = per_play.iter().filter(|&&(c, _)| self.has(c));
        let most = in_game.map(|&(c, n)| n * self.times_followed(c)).max().unwrap_or(0);
        most * kingdom_pile_size(id::ROYAL_CARRIAGE) as usize
    }

    /// Most cards that wait set aside at once, both players' together. Haven holds one card a
    /// play and Gear two. An Archive holds two once it has taken the first of its three, and one
    /// play at a time holds the third. Crypt can hold every Treasure of the game that is no
    /// Duration. No more wait than the game has cards. `WAITING_CAP` is the most a search over the
    /// kingdoms found (`a_search_finds_no_kingdom_past_the_waiting_cap`), not a proof; setup
    /// refuses a kingdom that would need more.
    pub(crate) fn waiting_bound(&self) -> usize {
        const PER_PLAY: [(CardId, usize); 3] = [(id::HAVEN, 1), (id::GEAR, 2), (id::ARCHIVE, 2)];
        let has = |c: CardId| self.has(c);
        let played: usize = PER_PLAY.iter().map(|&(c, n)| self.waiting_plays(c) * n).sum();
        let third = has(id::ARCHIVE) as usize;
        let crypt = if has(id::CRYPT) { self.treasures() } else { 0 };
        (played + self.replays(&PER_PLAY) + third + crypt).min(self.cards())
    }

    /// At least as many as the cards of the game that move, the Copper pile's 60 counting those
    /// dealt. Way of the Mouse's card, set aside for the whole game, is not counted.
    fn cards(&self) -> usize {
        let beside = self.companions().map(|c| match c {
            Companion::Pile(c) => beside_size(c) as usize,
            Companion::Heirloom(_) => Player::COUNT,
            Companion::Artifact(_) => 0,
        });
        let piles = self.pile_kinds().into_iter().map(|c| pile_size(c) as usize);
        piles.sum::<usize>() + beside.sum::<usize>() + Player::COUNT * STARTING_ESTATE as usize
    }

    /// At least as many as the Treasures of the game that are no Duration.
    fn treasures(&self) -> usize {
        let treasure = |c: &CardId| info(*c).types.has(Types::TREASURE) && !info(*c).types.has(Types::DURATION);
        self.kinds().into_iter().filter(treasure).map(|c| pile_size(c) as usize).sum()
    }

    /// `Pending::len` at most.
    pub(crate) fn waiting_effects_bound(&self) -> usize {
        self.pending_bound() + self.groups_bound()
    }

    /// The most plays whose set-aside groups can wait at once, both players' together. The most
    /// of any kingdom is `GROUPS_CAP`: King's Court, Royal Carriage, Gear, Archive and Crypt, with
    /// Reckless on Gear or Archive.
    pub(crate) fn groups_bound(&self) -> usize {
        const EACH: [(CardId, usize); 3] = [(id::ARCHIVE, 1), (id::GEAR, 1), (id::CRYPT, 1)];
        EACH.iter().map(|&(c, _)| self.waiting_plays(c)).sum::<usize>() + self.replays(&EACH[..2])
    }

    /// The most `Share`s of the pending effects at once, both players' together: for each Duration in
    /// play and each entry it registers, one of the plays no card repeated, one of those the card that
    /// played it repeated, and one for each Royal Carriage called on it. The plays of one Haven share
    /// nothing, as each set another card aside.
    pub(crate) fn shares_bound(&self) -> usize {
        let entries = |c: CardId| {
            let holds = find(&RUNS, c).is_some_and(|r| r.holds);
            let lasts = info(c).types.has(Types::DURATION);
            Impl::of(c).filter(|_| lasts).map_or(0, |i| i.later_frames() + usize::from(holds))
        };
        let any = |cards: &[CardId]| cards.iter().any(|&c| self.has(c));
        let of = |c: CardId| {
            let twice = info(c).types.has(Types::ACTION) && any(&REPEATS[..])
                || info(c).types.has(Types::TREASURE) && any(&[id::CROWN, id::SPECIALIST, id::KINGS_CACHE, id::TIARA]);
            match c {
                id::HAVEN => self.waiting_plays(c),
                _ => entries(c) * kingdom_pile_size(c) as usize * (1 + usize::from(twice)),
            }
        };
        let replayed = |c: CardId| if c == id::HAVEN { self.times_followed(c) } else { entries(c) };
        let actions = self.kingdom_kinds().filter(|&c| info(c).types.has(Types::ACTION));
        let carriages = if self.has(id::ROYAL_CARRIAGE) { kingdom_pile_size(id::ROYAL_CARRIAGE) as usize } else { 0 };
        self.kingdom_kinds().map(of).sum::<usize>() + carriages * actions.map(replayed).max().unwrap_or(0)
    }

    /// Whether the kingdom has Inheritance.
    pub(crate) fn has_inheritance(&self) -> bool {
        self.landscapes.as_slice().contains(&id::INHERITANCE)
    }

    /// Whether a card Inheritance could set aside in this kingdom plays cards: a kingdom pile's
    /// non-Command, non-Duration Action (`docs/rules/cards/adventures.md`, Inheritance), of at
    /// most 4 coins with the Trait on its pile (Cheap).
    fn heir_plays(&self, plays: &impl Fn(CardId) -> bool) -> bool {
        self.kingdom_kinds().any(|c| self.may_inherit(c) && plays(c))
    }

    fn may_inherit(&self, c: CardId) -> bool {
        let on_c = self.traits.as_slice().iter().filter(|(_, pile)| kinds_in_pile(pile).contains(&c));
        let cheaper = on_c.filter_map(|&(t, _)| Impl::of(t).and_then(Impl::trait_rule)).map(|t| t.cheaper).sum::<u8>();
        // Highway, Bridge and Inventor take a coin off each time they are played, so they put no limit on the
        // reach.
        let highway = [id::HIGHWAY, id::BRIDGE, id::INVENTOR].iter().any(|&c| self.has(c));
        lies_and_plays(c)
            && info(c).cost.is_some_and(|cost| !cost.potion && cost.debt == 0 && (highway || cost.coins <= 4 + cheaper))
    }

    /// The levels of a chain of plays that can be a play of `c`, a card that plays cards: each
    /// copy of the card; each copy of a card that plays Supply cards where they lie, when this
    /// card can be one of those; each Estate, when this card can lie under the token.
    fn levels_of(&self, c: CardId, table: &[Runs]) -> usize {
        let in_place = |c: CardId| find(table, c).is_some_and(|r| r.in_place);
        let hosts = self.kingdom_kinds().filter(|&h| lies_and_plays(c) && in_place(h));
        let estates = if self.has_inheritance() && self.may_inherit(c) { ESTATES } else { 0 };
        kingdom_pile_size(c) as usize + hosts.map(|h| kingdom_pile_size(h) as usize).sum::<usize>() + estates
    }

    /// The frames a card that plays cards adds to a chain of plays when its plays follow the
    /// instructions twice (Reckless): while the first time runs, the second waits as a `Playing`
    /// frame under the play it started. One for each level of the chain that can be such a play.
    /// A play that uses the Way keeps no such frame, and one that plays no card is a chain's
    /// innermost play, whose frame `stack_bound_of` counts.
    fn again_levels(&self, table: &[Runs], plays: &impl Fn(CardId) -> bool) -> usize {
        self.follows_twice().filter(|&c| plays(c)).map(|c| self.levels_of(c, table)).sum()
    }

    /// The frames that cards keep below the plays they start (`Runs::under`), one set for each
    /// level of a chain that can be a play of theirs. With a landscape that hears each play, a
    /// replay keeps its window below it, over the window that offered Royal Carriage
    /// (`Step::Replay`): one frame more for each copy, which is called once a turn.
    fn under_levels(&self, table: &[Runs]) -> usize {
        let rows = || self.kingdom_kinds().filter_map(|c| find(table, c));
        let kept: usize = rows().filter(|r| r.under > 0).map(|r| r.under * self.levels_of(r.card, table)).sum();
        let heard = self.landscape_hears(When::ActionResolved);
        let replays = if heard && self.has(id::ROYAL_CARRIAGE) { kingdom_pile_size(id::ROYAL_CARRIAGE) } else { 0 };
        kept + usize::from(replays)
    }

    /// The levels Inheritance adds to a chain of plays. An Estate's play plays the card under
    /// its player's token, which has no record: the Estate is one level, the set-aside card's
    /// play another, and with the Way the Estate's play can play the Way's card in its place.
    /// When neither that card nor the Way's plays a card, an Estate can only be a chain's
    /// innermost play: two levels. When one does, every Estate of the game can be reached
    /// through another: three levels each.
    fn heir_levels(&self, plays: &impl Fn(CardId) -> bool) -> usize {
        if !self.has_inheritance() {
            0
        } else if self.heir_plays(plays) || self.mouse.is_some_and(plays) {
            3 * ESTATES
        } else {
            2
        }
    }

    /// Whether the kingdom has Way of the Mouse.
    pub(crate) fn has_mouse_way(&self) -> bool {
        self.landscapes.as_slice().contains(&id::WAY_OF_THE_MOUSE)
    }

    /// What the kingdom's cards and landscapes bring beside their own piles, Way of the Mouse's
    /// card included: its setup is done too (Dominion-Menagerie-Rules p.14).
    /// Each once, however many cards bring it (the Horse pile).
    fn companions(&self) -> impl Iterator<Item = Companion> {
        let cards = self.kingdom_kinds().chain(self.mouse);
        let cards = cards.chain(self.landscapes.as_slice().iter().copied());
        let mut all: Vec<Companion> = Vec::new();
        for c in cards.filter_map(Impl::of).flat_map(|imp| imp.companions().iter().copied()) {
            if !all.contains(&c) {
                all.push(c);
            }
        }
        all.into_iter()
    }

    /// Whether a card of the kingdom, or Way of the Mouse's card, has type `t`
    /// (Dominion-Menagerie-Rules p.14).
    fn has_type(&self, t: Types) -> bool {
        self.kingdom_kinds().chain(self.mouse).any(|c| info(c).types.has(t))
    }

    /// The first Liaison of the kingdom, a kind in a pile of several and Way of the Mouse's card
    /// too: with one the game has an Ally and Favors (Allies-2023 p.2).
    pub(crate) fn liaison(&self) -> Option<CardId> {
        self.first_of_type(Types::LIAISON)
    }

    /// The first Omen, found as `liaison` is: with one the game has a Prophecy (RisingSun-2024 p.2).
    pub(crate) fn omen(&self) -> Option<CardId> {
        self.first_of_type(Types::OMEN)
    }

    fn first_of_type(&self, t: Types) -> Option<CardId> {
        self.kingdom_kinds().chain(self.mouse).find(|&c| info(c).types.has(t))
    }

    fn landscapes_of(&self, t: Types) -> impl Iterator<Item = CardId> + '_ {
        self.landscapes.as_slice().iter().copied().filter(move |&c| info(c).types.has(t))
    }

    /// Whether a landscape has a window of its own at `when` (`turn::landscape_hears`).
    fn landscape_hears(&self, when: When) -> bool {
        self.landscapes.as_slice().iter().any(|&c| hears(c, when))
    }

    /// The Favors each player starts with: one, or five in all with Importer (Allies-2023 p.2, p.5).
    fn first_favors(&self) -> u16 {
        match self.liaison() {
            None => 0,
            Some(_) if self.has(id::IMPORTER) => 5,
            Some(_) => 1,
        }
    }

    /// Whether the game has the Boons: a Fate card (Dominion-Nocturne-Rules p.3).
    fn has_boons(&self) -> bool {
        self.has_type(Types::FATE)
    }

    /// Whether the game has the Hexes and the States they give: a Doom card
    /// (Dominion-Nocturne-Rules p.3).
    fn has_hexes(&self) -> bool {
        self.has_type(Types::DOOM)
    }

    /// The cards of the game that are no kind: with a Fate card the twelve Boons, with a Doom card
    /// the twelve Hexes and the two States they give, and the Artifacts the kingdom's cards give.
    fn not_kinds(&self) -> Vec<CardId> {
        let mut cards = Vec::new();
        if self.has_boons() {
            cards.extend(BOONS);
        }
        if self.has_hexes() {
            cards.extend(HEXES);
            cards.extend([StateCard::Deluded, StateCard::Miserable].map(StateCard::card));
        }
        cards.extend(self.companions().filter(|c| c.kind().is_none()).map(Companion::card));
        if self.piles.as_slice().iter().chain(&self.mouse).any(|&c| c == id::FOOL) {
            cards.push(StateCard::LostInTheWoods.card());
        }
        cards
    }

    /// What the bounds read: the kinds of the game, and the Boons, Hexes and States, any of which
    /// a play can reach. The three Boons Druid gets are not known before the game starts.
    fn bounded(&self) -> Vec<CardId> {
        let mut cards = self.kinds();
        cards.extend(self.not_kinds());
        cards
    }

    /// What can register an effect for later: those, and the landscapes (Way of the Squirrel, Way of
    /// the Seal, Travelling Fair).
    fn registering(&self) -> Vec<CardId> {
        let mut cards = self.bounded();
        cards.extend_from_slice(self.landscapes.as_slice());
        cards
    }

    /// The rows of `table` for everything in the game, landscapes too. A bound that asks what can
    /// act, or how many frames it keeps, reads these; only a count of copies reads `kinds`, as a
    /// landscape has none.
    fn rows<'t>(&self, table: &'t [Runs]) -> impl Iterator<Item = &'t Runs> {
        self.registering().into_iter().filter_map(move |c| find(table, c))
    }

    /// The most frames kept over a gain window (`Runs::on_gain`): by the deepest own trigger of a
    /// gained card, and by the listeners that act on each gain (`Plan::each_time`), one inside
    /// another: a card one of them gains opens a window in which the others act, and none acts on
    /// what itself brought (Haggler and Hoard hear only a card bought). Each window an own trigger
    /// opens keeps marks for the listeners below it (`EngineFrame::Marks`).
    ///
    /// With Sewers, an own trigger that trashes (Ducat's) has all of `sewers_bound` over it.
    ///
    /// Growth brings a cheaper card for a Treasure, a cheaper one for that if it is a Treasure too: the
    /// longest such chain (`links_from`), each card with its window and marks, and the last question
    /// over them (`Runs::on_gain`). What starts a chain again inside another is `growth_bound`'s.
    /// Architects' Guild, when it comes, brings a cheaper card for any card gained, as long as Favors last,
    /// so it needs a bound of its own: `links_from` follows Treasures alone.
    fn gain_bound(&self, table: &[Runs]) -> usize {
        self.gain_bound_with(table, self.sewers_bound(table))
    }

    /// `gain_bound`, with `sewers` frames over an own trigger that trashes.
    fn gain_bound_with(&self, table: &[Runs], sewers: usize) -> usize {
        self.gain_bound_over(table, sewers, true)
    }

    /// The gain triggers as they can start again above a moved card or a Hex: Sewers' loop apart,
    /// and one Souk, the copies Cheap stacks being counted once already.
    fn gain_bound_again(&self, table: &[Runs]) -> usize {
        self.gain_bound_over(table, 0, false)
    }

    fn gain_bound_over(&self, table: &[Runs], sewers: usize, each_souk: bool) -> usize {
        let kinds = self.kinds();
        let rows = || self.rows(table).filter(|r| r.on_gain > 0);
        let each: usize = rows().filter(|r| acts_each_time(r.card)).map(|r| r.on_gain).sum();
        let marks = if each > 0 { 2 } else { 1 };
        let frames = |r: &Runs| marks * r.on_gain;
        // The own triggers that can open a window inside their own are one inside another, each
        // once (Farmland is not gained by its trigger, and a Border Village gains only cheaper
        // cards), and what one trashes has its trigger over the trash window.
        let singles = || rows().filter(|r| !acts_each_time(r.card) && r.card != id::GROWTH);
        // Sewers' loop takes another card at each of its levels (`sewers_bound`), so along one stack
        // its frames are there once, however many own triggers trash.
        let over = |r: &Runs| if r.trashes > 0 { sewers } else { 0 };
        let chain_sewers = singles().filter(|r| r.chains).map(over).max().unwrap_or(0);
        let leaf = singles()
            .filter(|r| !r.chains)
            .map(|r| frames(r) + if chain_sewers > 0 { 0 } else { over(r) })
            .max()
            .unwrap_or(0);
        let trashed = self.rows(table).map(|r| r.on_trash).max().unwrap_or(0);
        let chained: usize = singles()
            .filter(|r| r.chains)
            .map(|r| {
                // With Cheap a Souk costs less than a Catacombs, so each Souk a trashed Catacombs
                // gains opens its window inside the last one. With Growth `growth_bound` counts them,
                // each as a trash that starts a chain.
                let again = each_souk
                    && !self.has_growth()
                    && r.card == id::SOUK
                    && kinds.contains(&id::CATACOMBS)
                    && self.traits.as_slice().contains(&(id::CHEAP, id::SOUK));
                let levels = if again { kingdom_pile_size(id::SOUK) as usize } else { 1 };
                let over_trash = if r.trashes > 0 { r.trashes - 1 + trashed } else { 0 };
                levels * (frames(r) + marks * over_trash)
            })
            .sum();
        let growth = Some(id::GROWTH).filter(|_| self.has_growth()).and_then(|c| find(table, c));
        let growth = growth.map_or(0, |r| marks * self.links_from(|_, _| true) + r.on_gain);
        each + chained + chain_sewers + leaf + growth
    }

    /// How often a Market Square can answer along one stack: a copy once, and once more for each card that a
    /// trashed Rats or Cultist draws (`TRASH_DRAWS`), where one can be trashed inside another (`redrawn`).
    /// Each time brings a Gold from the Supply, where none goes back meanwhile. The second number is how
    /// many of them, the least there can be, are the first a card gives: its own answer or its first draw.
    fn squares(&self, redrawn: bool) -> (usize, usize) {
        if !self.kinds().contains(&id::MARKET_SQUARE) {
            return (0, 0);
        }
        let kinds = self.kinds();
        let draws = TRASH_DRAWS.iter().filter(|d| redrawn && kinds.contains(&d.0));
        let (mut first, mut more) = (kingdom_pile_size(id::MARKET_SQUARE) as usize, 0);
        for &(c, n) in draws {
            first += kingdom_pile_size(c) as usize;
            more += (n - 1) * kingdom_pile_size(c) as usize;
        }
        let golds = pile_size(id::GOLD) as usize;
        let all = (first + more).min(golds);
        (all, all.saturating_sub(more))
    }

    fn has_growth(&self) -> bool {
        self.landscapes.as_slice().contains(&id::GROWTH)
    }

    /// The most cards that follow a card gained which `starts` takes, each for the one before it: a
    /// Treasure brings a cheaper card by Growth, a Border Village by itself. `starts` is given the cost of
    /// the card too, and the costs are those with the Trait and any number of Highways: these make no
    /// card dearer than another, but at 0 coins a card can cost less than one with Debt or a Potion that
    /// it was not comparable to.
    fn links_from(&self, starts: impl Fn(CardId, &dyn Fn(CardId) -> Cost) -> bool) -> usize {
        let printed = |c: CardId| {
            let cost = info(c).cost.unwrap_or_default();
            let cheap = usize::from(self.traits.as_slice().contains(&(id::CHEAP, heading(c))));
            Cost { coins: cost.coins.saturating_sub(cheap as u8), ..cost }
        };
        let kinds = self.pile_kinds();
        let mixed = kinds.iter().map(|&c| printed(c)).any(|c| c.potion || c.debt > 0);
        let highways = if mixed { kinds.iter().map(|&c| printed(c).coins).max().unwrap_or(0) } else { 0 };
        let longest = |n: u8| {
            let cost = |c: CardId| Cost { coins: printed(c).coins.saturating_sub(n), ..printed(c) };
            let mut by_cost: Vec<CardId> = kinds.clone();
            by_cost.sort_by_key(|&c| cost(c).coins as u16 + cost(c).debt as u16 + u16::from(cost(c).potion));
            let mut links: Vec<(CardId, usize)> = Vec::with_capacity(by_cost.len());
            for c in by_cost {
                let cheaper = links.iter().filter(|&&(k, _)| brings_a_cheaper(c) && cost(k).lt(cost(c)));
                links.push((c, cheaper.map(|&(_, n)| n + 1).max().unwrap_or(0)));
            }
            links.iter().filter(|&&(c, _)| starts(c, &cost)).map(|&(_, n)| n).max().unwrap_or(0)
        };
        (0..=highways).map(longest).max().unwrap_or(0)
    }

    /// The frames of the chains of Growth (`gain_bound`) that start inside another, 0 without Growth.
    ///
    /// Along one stack each card gained is cheaper than the one before, but where something starts anew:
    /// - a card gained that brings a card as dear or dearer: a Skulk its Gold, a Castle, a Port or an
    ///   Experiment the second one of its kind, a Farmland for what it trashes. Each copy is gained once;
    ///   a Farmland that neither a chain nor Locusts brings is there once, bought, and `gain_bound` has
    ///   its frames and the chain after it.
    /// - a card trashed that gains (`TRASH_GAINS`), by a Watchtower, by Sewers, by a Hex or by what a
    ///   Ducat, a Souk or a Farmland trashes as it is gained. Each copy is trashed once. A Market Square
    ///   acts once more for each card a trashed Rats or Cultist draws (`squares`).
    /// - the Hex of a Cursed Village gained: Greed's Copper, Plague's Curse, the card Locusts brings, what
    ///   War and Locusts trash, and the Gold of a Tunnel that War or Poverty discards. A Hex is in neither
    ///   pile while it resolves, so each is there once, and of the other Hexes only the last of the
    ///   stack is there. Of the Tunnels discarded at once one acts at a time, over the windows of the rest.
    ///
    /// Each start has what its trigger keeps, the trash windows it lies over, and the longest chain from
    /// the card it gains. The last step of a trigger moves its card and is gone before the window of that
    /// card opens, so of its frames (`Runs::on_gain`, `Runs::on_trash`) one is not kept. Only windows
    /// have marks, and each window is counted by itself.
    ///
    /// The Supply bounds the windows of cards gained once more, for no card goes back there while such a
    /// window is open: each is of another copy, a chain has a kind once, and all its cards but the last
    /// bring a cheaper one. No more chains start with a Gold than the pile has Golds.
    ///
    /// Where every Action copy counts in a chain of plays (`ACTION_LEVELS`), a copy that starts something
    /// here was gained, trashed or discarded from the hand: it is not in play, and its levels are free.
    fn growth_bound(&self, table: &[Runs]) -> usize {
        if !self.has_growth() {
            return 0;
        }
        let kinds = self.kinds();
        let has = |c: CardId| kinds.contains(&c);
        let sewers = self.landscapes.as_slice().contains(&id::SEWERS);
        let row_of = |c: CardId| find(table, c).filter(|_| has(c));
        let copies = |c: CardId| if has(c) { kingdom_pile_size(c) as usize } else { 0 };
        let each = self.rows(table).any(|r| acts_each_time(r.card) && r.on_gain > 0);
        let marks = if each { 2 } else { 1 };
        let kept = |c: CardId| row_of(c).map_or(0, |r| r.on_gain.max(1) - 1);
        let all = self.links_from(|_, _| true);
        let gold = self.links_from(|c, _| c == id::GOLD);
        let in_chain = if self.mouse_plays() { ACTION_LEVELS } else { 0 };
        let start = |c: CardId, beside: usize, links: usize| {
            let free = if info(c).types.has(Types::ACTION) { in_chain } else { 0 };
            ChainStart { beside, links, gold: false, free: free.min(beside + marks) }
        };
        let with_gold = |c: CardId, beside: usize| ChainStart { gold: true, ..start(c, beside, gold) };
        let times = |s: ChainStart, n: usize| std::iter::repeat_n(s, n);

        let (villages, tunnels) = (copies(id::CURSED_VILLAGE), copies(id::TUNNEL));
        let nested = villages.min(LEADING_HEXES + usize::from(tunnels > 0) + 1);
        let hexes = nested * kept(id::CURSED_VILLAGE).saturating_sub(in_chain);
        let twice = |c: CardId| copies(c).div_ceil(2) * marks;

        let mut starts: Vec<ChainStart> = Vec::new();
        starts.extend(times(with_gold(id::SKULK, 0), copies(id::SKULK)));
        for c in [id::CRUMBLING_CASTLE, id::HAUNTED_CASTLE, id::SPRAWLING_CASTLE] {
            let castle = ChainStart { gold: c == id::HAUNTED_CASTLE, ..start(c, kept(c), gold) };
            starts.extend(times(castle, copies(c).min(1)));
        }
        let dearer = |k: CardId, cost: &dyn Fn(CardId) -> Cost| brings_a_cheaper(k) && cost(id::FARMLAND).lt(cost(k));
        let farms = if self.links_from(dearer) > 0 { usize::MAX } else { usize::from(villages > 0) };
        starts.extend(times(start(id::FARMLAND, kept(id::FARMLAND), all), copies(id::FARMLAND).min(farms)));
        if villages > 0 {
            starts.extend([start(id::GREED, 0, 0), start(id::PLAGUE, 0, 0), start(id::LOCUSTS, 0, all)]);
        }
        if villages > 0 && tunnels > 0 {
            // The windows of the Tunnels discarded together, and `RevealMoved` over that of the one that acts.
            starts.extend(times(with_gold(id::TUNNEL, tunnels + 1), DISCARDING_HEXES));
        }

        // What trashes a card in a chain: Watchtower any number of times, the others once a copy (the
        // frames of a Hex are in `hexes`), and Ducat a Copper alone. Sewers answers a trash with one more.
        let (_, window) = self.trash_fires(table);
        let windows = window * (1 + usize::from(sewers));
        let tower = has(id::WATCHTOWER);
        let any_card = tower || sewers || has(id::SOUK) || has(id::FARMLAND) || villages > 0;
        let mut trashed: Vec<ChainStart> = Vec::new();
        for &(c, gains) in TRASH_GAINS.iter().filter(|t| has(t.0) && (any_card || t.0 == id::MARKET_SQUARE)) {
            let Some(gains) = gains else { continue };
            let links = self.links_from(|k, cost| gains(k) && (c != id::CATACOMBS || cost(k).lt(cost(c))));
            // A copy trashed or discarded frees its levels once, however many it draws.
            let (all, first) = if c == id::MARKET_SQUARE { self.squares(any_card) } else { (copies(c), copies(c)) };
            let trigger = row_of(c).map_or(0, |r| r.on_trash.max(1) - 1);
            let gold = [id::MARKET_SQUARE, id::SIR_VANDER].contains(&c);
            let gains = ChainStart { gold, ..start(c, windows + trigger, links) };
            trashed.extend(times(gains, first).chain(times(ChainStart { free: 0, ..gains }, all - first)));
        }
        let under = |c: CardId| row_of(c).map_or(0, |r| kept(c) + (r.trashes.max(1) - 1) * window);
        let mut by: Vec<usize> = vec![0; villages.min(TRASHING_HEXES)];
        for c in [id::DUCAT, id::SOUK, id::FARMLAND] {
            by.resize(by.len() + copies(c), under(c));
        }
        if tower {
            by.resize(by.len() + trashed.len(), under(id::WATCHTOWER));
        }
        by.sort_unstable_by_key(|&n| std::cmp::Reverse(n));
        let trashers: usize = by.iter().take(trashed.len()).sum();

        // The starts that make the most of `value`. With a Watchtower each can be there but for the Golds;
        // without one the trashes are few, and the Golds are not looked at.
        let most = |value: &dyn Fn(&ChainStart) -> usize| {
            let by_value = |v: &mut Vec<ChainStart>| v.sort_by_key(|s| std::cmp::Reverse(value(s)));
            let mut there = trashed.clone();
            by_value(&mut there);
            there.truncate(by.len());
            there.extend(&starts);
            by_value(&mut there);
            let mut golds = if tower { pile_size(id::GOLD) as usize } else { usize::MAX };
            there.retain(|s| {
                let fits = !s.gold || golds > 0;
                golds -= usize::from(s.gold && fits);
                fits
            });
            there
        };
        let by_chains = |s: &ChainStart| s.beside + marks * (1 + s.links) - s.free;
        let first_alone = |s: &ChainStart| s.beside + marks - s.free;
        let there = most(&first_alone);
        let long = |v: &[ChainStart]| v.iter().filter(|s| s.links > 0).count();
        let long = if tower { long(&there) } else { long(&starts) + long(&trashed).min(by.len()) };
        let link = |k: CardId| brings_a_cheaper(k) && self.links_from(|c, _| c == k) > 0;
        let links: usize =
            self.pile_kinds().into_iter().filter(|&k| link(k)).map(|k| (pile_size(k) as usize).min(long)).sum();
        let by_supply = there.iter().map(first_alone).sum::<usize>() + marks * links;
        let chains = most(&by_chains).iter().map(by_chains).sum::<usize>().min(by_supply);
        // The last trash starts nothing, and over it is one trigger whole.
        let own = self.rows(table).map(|r| r.on_trash).max().unwrap_or(0);
        let last = by.first().map_or(0, |most| most + windows + own + 1);
        hexes + twice(id::PORT) + twice(id::EXPERIMENT) + trashers + chains + last
    }

    /// The frames that firing triggers adds where `r` trashes: the windows of the cards trashed at
    /// once after the first, which `cont` and `starts` count, and the frames of the deepest
    /// trigger over the first window again. A card one of them gains fires its own trigger over
    /// that (`gain_bound`). 0 when nothing listens to trashes.
    fn trash_bound(&self, table: &[Runs], r: &Runs) -> usize {
        self.trash_bound_over(table, r, self.trash_windows(self.mouse_plays()))
    }

    /// `trash_bound`, with at most `windows` windows for one trash.
    fn trash_bound_over(&self, table: &[Runs], r: &Runs, windows: usize) -> usize {
        let (fires, window) = self.trash_fires(table);
        if fires == 0 || r.trashes == 0 {
            return 0;
        }
        let again = self.sewers_bound(table);
        (r.trashes.min(windows) - 1) * window + fires + self.gain_bound(table).max(again)
    }

    /// The frames of the deepest trigger over one trash window with those of the listeners that act
    /// each time, and the frames of the window itself, which keeps the listeners' marks below it.
    fn trash_fires(&self, table: &[Runs]) -> (usize, usize) {
        let (each, own): (Vec<&Runs>, Vec<&Runs>) =
            self.rows(table).filter(|r| r.on_trash > 0).partition(|r| acts_each_time(r.card));
        let fires = own.iter().map(|r| r.on_trash).max().unwrap_or(0) + each.iter().map(|r| r.on_trash).sum::<usize>();
        (fires, if each.is_empty() { 1 } else { 2 })
    }

    /// The frames over a trash window once Sewers acts in it, 0 without Sewers. The card it trashes
    /// has a window of its own, in which every trigger but Sewers acts again. It ends there, unless
    /// that card gains one that trashes in its turn, on which Sewers acts: a Catacombs gains a
    /// Ducat, whose owner trashes a Copper and, by Sewers, the next Catacombs. Below that stay the
    /// window, the own triggers of the two cards, and the marks of a listener on gains.
    ///
    /// Sewers trashes from the hand, and a card there is in no chain of plays. So where each Action
    /// copy counts as levels of a chain (`stack_bound_in`: `ACTION_LEVELS`), a Catacombs counts
    /// here for what it adds to them.
    fn sewers_bound(&self, table: &[Runs]) -> usize {
        if !self.landscapes.as_slice().contains(&id::SEWERS) {
            return 0;
        }
        let kinds = self.kinds();
        let rows = || kinds.iter().filter_map(|&c| find(table, c));
        let deepest = |of: &dyn Fn(&&Runs) -> bool, frames: fn(&Runs) -> usize| {
            rows().filter(of).fold((0, 0), |(n, most), r| {
                let copies = kingdom_pile_size(r.card) as usize;
                // A Cursed Village trashes only through its Hex. War and Locusts alone trash, and a
                // Hex is in neither pile while it resolves, so two such gains at most are one inside
                // the other.
                let levels = if r.card == id::CURSED_VILLAGE { copies.min(TRASHING_HEXES) } else { copies };
                (n + levels, most.max(frames(r)))
            })
        };
        let (gained, trashes) = deepest(&|r| r.on_gain > 0 && r.trashes > 0, |r| r.on_gain);
        // A card is a level of the loop only if it can gain one of those.
        let trashes_on_gain = |c| find(table, c).is_some_and(|r| r.on_gain > 0 && r.trashes > 0);
        let loops = |r: &&Runs| {
            let can = |gains: fn(CardId) -> bool| kinds.iter().any(|&c| gains(c) && trashes_on_gain(c));
            TRASH_GAINS.iter().any(|&(c, gains)| c == r.card && gains.is_some_and(can))
        };
        let (gainers, gains) = deepest(&loops, |r| r.on_trash);
        let marks = usize::from(self.rows(table).any(|r| acts_each_time(r.card) && r.on_gain > 0));
        let in_chain = if self.mouse_plays() { ACTION_LEVELS } else { 0 };
        let (fires, window) = self.trash_fires(table);
        // Without both halves there is no level, and `level` alone may be less than `in_chain`.
        let level = (2 * window - 1 + gains + marks + trashes).saturating_sub(in_chain);
        // With Growth `growth_bound` counts the levels of the loop.
        let loops = if self.has_growth() { 0 } else { gainers.min(gained) };
        level * loops + window + fires + self.gain_bound_with(table, 0)
    }

    /// Whether the set-aside card of Way of the Mouse plays a card (Vassal), so that every Action
    /// copy can be in a chain of plays.
    fn mouse_plays(&self) -> bool {
        self.mouse.and_then(Impl::of).is_some_and(Impl::plays_cards)
    }

    /// The most frames the windows of one trash take, whatever it holds: one for each copy of a
    /// card whose own trigger acts on it, one for each other kind (`EngineFrame::WindowEach`), and
    /// the window that is open.
    ///
    /// `beside_chain`: the bound counts every Action copy in a chain of plays too (`ACTION_LEVELS`
    /// each). A copy is in the chain or in the trashed hand, never both, and its levels are no
    /// fewer than the frames of one window, so an Action pile takes one window as any kind does.
    fn trash_windows(&self, beside_chain: bool) -> usize {
        let own = |c: CardId| has_own_trigger(c, When::Trash);
        let in_chain = |c| beside_chain && info(c).types.has(Types::ACTION) && self.piles.as_slice().contains(&c);
        let frames = |&c: &CardId| if own(c) && !in_chain(c) { kingdom_pile_size(c) as usize } else { 1 };
        self.kinds().iter().map(frames).sum::<usize>() + 1
    }

    /// The frames the windows of a moved card add, one inside another. Watchtower trashes the card in
    /// its gain window, so a trash window opens over that, and what gains when a card is trashed
    /// opens the next gain window. A level is the two windows with their marks, Watchtower's frames
    /// and the trigger's.
    ///
    /// How many levels: a kind that gains when trashed gains a cheaper card (Catacombs), an Attack
    /// (Squire) or a plain Victory card (Hunting Grounds), so each kind is there once. The gain
    /// triggers between them, with what they trash from the hand, are `gain_bound`'s. A Market Square
    /// is there once a copy: it brings a Gold, so all above it are Golds gained and trashed, and what
    /// hears those draws and discards nothing (`nothing_that_hears_a_gold_draws_or_discards`): the
    /// copies spent stay in the discard pile, for no Inn is gained above them. For the same reason the windows of the Tunnels
    /// discarded at once, one a copy, are there once, below the Golds of the one that acts.
    ///
    /// Sewers answers the Watchtower's trash, and what it trashes can gain the next card, so a level
    /// can go through Sewers: its ask and a second trash window more. What it trashes from hand is
    /// any copy, so then each copy of a card that gains when trashed is a level, and one more for the
    /// last trash, which gains nothing. It can trash a Rats or a Cultist too, whose draws can bring
    /// back spent Market Squares: each card drawn is then a level (`squares`).
    ///
    /// A Hex starts a Watchtower's kinds again, by a card it trashes from the deck, and of its cards only
    /// Locusts and War trash. A Hex is in neither pile while it resolves, so `TRASHING_HEXES` at
    /// most are one inside another. Between two of them there is room for one kind that gains the
    /// next Cursed Village when trashed (Catacombs: Squire's Attack and Hunting Grounds' Victory
    /// cards are none) and for the gain triggers that lead to it (Border Village, Souk), and the
    /// same before the first.
    ///
    /// With Growth a Gold brings other cards, so none of these counts holds: `growth_bound` counts the
    /// levels instead, those over a Hex too. The Tunnels a play discards have their windows here, and over
    /// them is the first chain, which `gain_bound` has: a play does not gain and discard at once.
    ///
    /// The gain triggers between two Hexes, or above the Tunnels, are `gain_bound_again`'s: the
    /// copies of a Souk that `gain_bound` stacks, and Sewers' loop, are there once already.
    fn moved_bound(&self, table: &[Runs]) -> usize {
        let kinds = self.kinds();
        let rows = || kinds.iter().filter_map(|&c| find(table, c));
        let gain = self.gain_bound_again(table);
        let mut add = 0;
        if kinds.contains(&id::WATCHTOWER) && !self.has_growth() {
            let sewers = self.landscapes.as_slice().contains(&id::SEWERS);
            let gains = |c: CardId| TRASH_GAINS.iter().any(|&(of, gains)| of == c && gains.is_some());
            let gaining = || rows().filter(|r| r.on_trash > 0 && (!sewers || gains(r.card)));
            let copies = |r: &Runs| {
                if r.card == id::MARKET_SQUARE {
                    self.squares(sewers).0
                } else if sewers {
                    kingdom_pile_size(r.card) as usize
                } else {
                    1
                }
            };
            let levels = gaining().map(copies).sum::<usize>() + usize::from(sewers);
            let deepest = self.rows(table).map(|r| r.on_trash).max().unwrap_or(0);
            let tower = find(table, id::WATCHTOWER).map_or(0, |r| r.on_gain);
            let through = find(table, id::SEWERS).filter(|_| sewers).map_or(0, |r| 2 + r.on_trash);
            add += levels * (4 + tower + deepest + through);
        }
        let trashed = self.rows(table).map(|r| r.on_trash).max().unwrap_or(0);
        if kinds.contains(&id::WATCHTOWER) && kinds.contains(&id::CURSED_VILLAGE) && trashed > 0 && !self.has_growth() {
            add += (TRASHING_HEXES + 1) * (4 + gain + trashed);
        }
        let waiting = kinds.iter().filter(|&&c| has_own_trigger(c, When::Discard));
        let shown: usize = waiting.map(|&c| kingdom_pile_size(c) as usize).sum();
        if shown > 0 {
            let fired = self.rows(table).map(|r| r.fires).max().unwrap_or(0);
            add += shown + fired + 2 + if self.has_growth() { 0 } else { gain };
        }
        add
    }

    /// The Ways of the kingdom: landscapes, so no kind of the game holds one.
    fn ways(&self) -> impl Iterator<Item = CardId> + '_ {
        self.landscapes.as_slice().iter().copied().filter(|&c| info(c).types.has(Types::WAY))
    }

    /// Every card has a card file and is one the engine runs; Way of the Mouse has its card.
    fn check(&self) -> Result<(), SetupError> {
        let named = self.kingdom_kinds().chain(self.landscapes.as_slice().iter().copied());
        let extras = [(self.colony, id::COLONY), (self.shelters, id::NECROPOLIS)];
        let more = self.mouse.into_iter().chain(self.traits.as_slice().iter().flat_map(|&(t, pile)| [t, pile]));
        let more = more.chain(self.companions().map(Companion::card));
        let more = more.chain(self.not_kinds()).chain(self.ruins().iter().copied());
        for c in named.chain(extras.into_iter().filter(|e| e.0).map(|e| e.1)).chain(more) {
            if Impl::of(c).is_none() {
                return Err(SetupError::NotImplemented(c));
            }
            if runs(c).is_none() {
                return Err(SetupError::NotRunYet(c));
            }
        }
        for (i, &(t, pile)) in self.traits.as_slice().iter().enumerate() {
            let refuse = |card, why| Err(SetupError::Trait { card, why });
            if Impl::of(t).and_then(Impl::trait_rule).is_none() {
                return refuse(t, "not a Trait");
            }
            if !self.piles.as_slice().contains(&pile) {
                return refuse(pile, "not a pile of this kingdom");
            }
            if !self.takes_trait(pile) {
                return refuse(pile, "not an Action or Treasure pile");
            }
            if self.traits.as_slice()[..i].iter().any(|&(_, other)| other == pile) {
                return refuse(pile, "has a Trait already");
            }
        }
        let mut ways = self.ways();
        if let (Some(_), Some(card)) = (ways.next(), ways.next()) {
            return Err(SetupError::Way { card, why: "a second Way: at most one a game" });
        }
        if let Some(card) = self.landscapes_of(Types::ALLY).nth(1) {
            return Err(SetupError::Ally { card, why: "a second Ally: exactly one with a Liaison" });
        }
        if let Some(card) = self.landscapes_of(Types::PROPHECY).nth(1) {
            return Err(SetupError::Prophecy { card, why: "a second Prophecy: exactly one with an Omen" });
        }
        // The play of the card under the Estate token asks no Way (`turn::offers_way`), so the
        // copy of that card could not be gained.
        if self.has_inheritance() && self.ways().any(|w| w == id::WAY_OF_THE_RAT) {
            let why = "not with Inheritance: the card under the token is offered no Way";
            return Err(SetupError::Way { card: id::WAY_OF_THE_RAT, why });
        }
        // Sent back to its pile, a Duration card loses what its earlier plays set up, and a card
        // that played one again loses what it added (Menagerie rulebook 2025 p.2). The engine does
        // this (`state::Share`); the self-check's records do not yet follow a Duration that goes back
        // itself, and accepting the pair changes the kingdoms of older pools. A Treasure Duration
        // takes no Way, and a Crown or a Specialist that goes back beside one is followed.
        let has = |c: &CardId| self.has(*c) || self.landscapes.as_slice().contains(c);
        let lasting = self.kingdom_kinds().any(|c| {
            let t = info(c).types;
            t.has(Types::ACTION) && t.has(Types::DURATION)
        });
        let sends_back = |w: &CardId| [id::WAY_OF_THE_HORSE, id::WAY_OF_THE_BUTTERFLY].contains(w);
        if lasting && REPEATS.iter().any(has) {
            if let Some(card) = self.ways().find(sends_back) {
                let why = "not with an Action Duration card and a card that plays one again: the self-check does not follow it yet";
                return Err(SetupError::Way { card, why });
            }
        }
        match (self.has_mouse_way(), self.mouse) {
            (false, Some(c)) => Err(SetupError::Mouse { card: Some(c), why: "named without the Way" }),
            (true, Some(c)) => {
                self.mouse_refusal(c).map_or(Ok(()), |why| Err(SetupError::Mouse { card: Some(c), why }))
            }
            (_, None) => Ok(()),
        }
    }

    /// The kinds of this game in slot order: the base cards, the Potion pile when a kingdom pile
    /// costs a Potion, the kingdom piles as given, one of several kinds from the top down, the Ruins
    /// when a kingdom pile is a Looter's, then the kinds that are no pile of the Supply:
    /// Way of the Mouse's card, the Heirlooms and Will-o'-Wisp. A kingdom without one of these
    /// has the slots it had before that kind ran.
    fn kinds(&self) -> Vec<CardId> {
        let mut kinds = self.pile_kinds();
        kinds.extend(self.mouse);
        kinds.extend(self.companions().filter_map(Companion::kind));
        kinds
    }

    /// The kinds that Supply piles hold.
    fn pile_kinds(&self) -> Vec<CardId> {
        let potion = self.kingdom_kinds().any(|c| info(c).cost.is_some_and(|cost| cost.potion));
        let base = BASE.iter().chain(potion.then_some(&POTIONS)).map(|&(c, _)| c);
        base.chain(self.kingdom_kinds()).chain(self.ruins().iter().copied()).collect()
    }

    /// The kinds of the Ruins pile, in a game with a Looter; none in another.
    fn ruins(&self) -> &'static [CardId] {
        if self.has_type(Types::LOOTER) {
            &RUINS
        } else {
            &[]
        }
    }

    /// The first state. Nothing is shuffled: a starting deck is an unknown multiset, and the
    /// first hands are drawn from it through `chance`, so a log replays setup too.
    ///
    /// The rulebook chooses the starting player at random (Dominion2nd p.4). Here `P0` always
    /// takes the first turn; which agent sits at `P0` is the caller's random choice.
    ///
    /// A kingdom with Way of the Mouse and no card for it is refused here and not by
    /// `from_names`, so that `with_mouse` can follow it; so is a Trait with no pile, and a Liaison
    /// without an Ally, an Omen without a Prophecy or either landscape without its card: what is
    /// missing can still be added.
    pub fn start(&self, rules: Rules, chance: &mut dyn Chance) -> Result<State, SetupError> {
        self.check()?;
        if self.has_mouse_way() && self.mouse.is_none() {
            return Err(SetupError::Mouse { card: None, why: "the Way has no card named" });
        }
        match (self.liaison(), self.landscapes_of(Types::ALLY).next()) {
            (Some(card), None) => return Err(SetupError::Ally { card, why: "a Liaison, and no Ally is named" }),
            (None, Some(card)) => return Err(SetupError::Ally { card, why: "no Liaison is in the game" }),
            _ => {}
        }
        match (self.omen(), self.landscapes_of(Types::PROPHECY).next()) {
            (Some(card), None) => return Err(SetupError::Prophecy { card, why: "an Omen, and no Prophecy is named" }),
            (None, Some(card)) => return Err(SetupError::Prophecy { card, why: "no Omen is in the game" }),
            _ => {}
        }
        let on_a_pile = |l: CardId| self.traits.as_slice().iter().any(|&(t, _)| t == l);
        let is_trait = |l: CardId| Impl::of(l).and_then(Impl::trait_rule).is_some();
        if let Some(&card) = self.landscapes.as_slice().iter().find(|&&l| is_trait(l) && !on_a_pile(l)) {
            return Err(SetupError::Trait { card, why: "no pile is named for it" });
        }
        self.build(rules, chance)
    }

    /// A game taken up at the start of turn `turn` (both players' turns counted, from 1): each
    /// player owns `decks`, just shuffled, `trash` lies in the trash and the rest is in the Supply.
    /// `None` for cards the game does not have, or on turn 0.
    pub fn start_later(
        &self,
        rules: Rules,
        turn: u16,
        decks: [&[(CardId, u8)]; Player::COUNT],
        trash: &[(CardId, u8)],
        chance: &mut dyn Chance,
    ) -> Result<Option<State>, SetupError> {
        let mut s = self.start(rules, chance)?;
        let kinds = s.kinds;
        let counts = |cards: &[(CardId, u8)]| {
            cards.iter().try_fold(Counts::default(), |all, &(c, n)| {
                let k = kinds.slots().find(|&k| kinds.id_of(k) == c)?;
                Some(all.with(k, all.get(k).checked_add(n)?))
            })
        };
        let dealt = || s.zones.dealt_out([counts(decks[0])?, counts(decks[1])?], counts(trash)?);
        let Some((mut zones, before)) = dealt().zip(turn.checked_sub(1)) else {
            return Ok(None);
        };
        for p in [Player::P0, Player::P1] {
            for _ in 0..FIRST_HAND {
                zones.apply(&kinds, p, p, Move::Draw, chance);
            }
        }
        s.zones = zones;
        s.turn = Turn { number: before, returned: true, ..Turn::default() };
        s.tokens[0].normal_turns = before.div_ceil(2);
        s.tokens[1].normal_turns = before / 2;
        s.stack = Inline::default();
        s.stack.push(Frame::Engine(EngineFrame::StartTurn));
        s.run(chance);
        Ok(Some(s))
    }

    /// `start` without the check that the engine runs every card: for tests that need a card
    /// the loop does not run in a zone (Werewolf in hand).
    pub(in crate::kernel) fn build(&self, rules: Rules, chance: &mut dyn Chance) -> Result<State, SetupError> {
        let ids = self.kinds();
        if ids.len() > MAX_KINDS {
            return Err(SetupError::TooManyKinds { need: ids.len(), max: MAX_KINDS });
        }
        let kinds = KindTable::new(&ids).ok_or(SetupError::NotImplemented(ids[0]))?;
        self.capacity()?;
        let slot = |c: CardId| kinds.slots().find(|&k| kinds.id_of(k) == c);
        let slot_of = |c: CardId| slot(c).expect("`kinds` lists every card of the kingdom");
        let mut supply = Counts::default();
        let mut deck = Counts::default().with(slot_of(id::ESTATE), STARTING_ESTATE);
        let mut coppers = STARTING_COPPER;
        for c in self.companions() {
            match c {
                Companion::Heirloom(c) => {
                    deck = deck.with(slot_of(c), 1);
                    coppers -= 1;
                }
                Companion::Pile(c) => supply = supply.with(slot_of(c), beside_size(c)),
                Companion::Artifact(_) => {}
            }
        }
        deck = deck.with(slot_of(id::COPPER), coppers);
        let mouse = self.mouse.and_then(slot);
        let piles = self.pile_kinds();
        #[cfg(test)]
        let mut extra = test_only::EXTRA_CARDS.get();
        for &c in &piles {
            let s = slot_of(c);
            let size = column_pile(c).map_or_else(|| pile_size(c), |p| p.copies);
            #[cfg(test)]
            let size = {
                // Room for the copies in the starting decks: a kind counts to 255.
                let more = if column_pile(c).is_some() { 0 } else { extra.min(240 - u16::from(size)) };
                extra -= more;
                size + more as u8
            };
            // The Coppers the Heirlooms replace stay in the pile (Dominion-Nocturne-Rules p.2).
            let dealt = if c == id::COPPER { coppers * Player::COUNT as u8 } else { 0 };
            supply = supply.with(s, size - dealt);
        }
        let cards = supply.total() as usize + Player::COUNT * deck.total() as usize;
        let mut zones = Zones::new(supply, [deck; Player::COUNT]).ok_or(SetupError::Capacity {
            what: "cards in the game",
            need: cards,
            max: DECK_CAP,
        })?;
        for &c in &piles {
            match column_pile(c) {
                None => zones.add_pile(slot_of(c), true),
                Some(p) if heading(c) == c => {
                    let of: Vec<_> = p.kinds.iter().map(|&k| slot_of(k)).collect();
                    match p.shuffled {
                        None => zones.add_column(&of.iter().map(|&k| (k, p.copies)).collect::<Vec<_>>()),
                        Some(cards) => zones.add_shuffled(&kinds, &of, cards, chance),
                    }
                }
                Some(_) => {}
            }
        }
        for c in self.companions() {
            if let Companion::Pile(c) = c {
                zones.add_pile(slot_of(c), false);
            }
        }
        let fate = self.fate(chance);
        let obelisk = self.obelisk_pile(chance);
        // Way of the Mouse's card, set aside for the game, before the first hands: no pile, no
        // owner, seen by both players (Dominion-Menagerie-Rules p.14).
        if let Some(m) = mouse {
            zones.set_aside_for_game(m);
        }
        let mut landscapes = Landscapes::NONE;
        for (i, &l) in self.landscapes.as_slice().iter().enumerate() {
            landscapes.ids.push(l);
            let prophecy = info(l).types.has(Types::PROPHECY);
            if prophecy {
                landscapes.sun = SUNS;
            }
            let heard = !prophecy && Impl::of(l).is_some_and(|imp| imp.trigger(0).is_some());
            landscapes.triggers |= u8::from(heard) << i;
        }
        landscapes.mouse = mouse;
        landscapes.obelisk = obelisk.and_then(slot);
        for &(t, pile) in self.traits.as_slice() {
            let index = self.landscapes.as_slice().iter().position(|&l| l == t);
            let (pile, index) = slot(pile).zip(index).expect("`check` found the pile and `with_trait` added the Trait");
            landscapes.traits.push((pile, index as u8));
            if Impl::of(t).and_then(Impl::trait_rule).is_some_and(|r| r.return_from_play) {
                zones.returns_from_play(pile);
            }
        }
        for p in [Player::P0, Player::P1] {
            for _ in 0..FIRST_HAND {
                zones.apply(&kinds, p, p, Move::Draw, chance);
            }
        }
        // With Baker in the game each player starts with one Coffers, once whatever the number of
        // Bakers (CornucopiaGuilds-2024 p.4).
        let coffers = u16::from(self.has(id::BAKER));
        let mut s = State {
            kinds,
            zones,
            turn: Turn::default(),
            extra: ExtraTurns::default(),
            pending: Pending::default(),
            stack: Inline::default(),
            answers: Answers::default(),
            landscapes,
            fate,
            tokens: [Tokens { coffers, favors: self.first_favors(), ..Tokens::default() }; 2],
            rules,
            result: None,
        };
        s.stack.push(Frame::Engine(EngineFrame::StartTurn));
        s.run(chance);
        Ok(s)
    }

    /// Obelisk's pile: one of the Action Supply piles, the kingdom's and the Ruins, drawn at random
    /// (Dominion-Empires-Rules p.13). `None` without Obelisk, and in a kingdom with no
    /// Action pile.
    fn obelisk_pile(&self, chance: &mut dyn Chance) -> Option<CardId> {
        if !self.landscapes.as_slice().contains(&id::OBELISK) {
            return None;
        }
        let piles: Vec<CardId> = self.piles.as_slice().iter().chain(self.ruins().first()).copied().collect();
        let action = |(_, &c): &(usize, &CardId)| pile_types(c).has(Types::ACTION);
        let eligible = piles.iter().enumerate().filter(action).fold(0u16, |set, (i, _)| set | 1 << i);
        (eligible != 0).then(|| piles[usize::from(chance.fate(FateDeck::ObeliskPiles, eligible))])
    }

    /// The Boon deck and the Hex deck: all twelve when the game has them. Out of the Boon deck for
    /// the whole game are the three of Druid, dealt face up. Those are kept in card-number order,
    /// the order `ChooseBoon` offers them in: which was dealt first means nothing.
    fn fate(&self, chance: &mut dyn Chance) -> FateDecks {
        let mut boons = if self.has_boons() { Boon::ALL } else { 0 };
        let druid = (self.has(id::DRUID) || self.mouse == Some(id::DRUID)).then(|| {
            let mut three = [(); DRUID_BOONS].map(|()| Boon::take(&mut boons, chance));
            three.sort_by_key(|b| b.bit());
            three
        });
        let hexes = if self.has_hexes() { Hex::ALL } else { 0 };
        FateDecks { boons, druid, hexes, ..FateDecks::default() }
    }

    /// The deepest frame stack a game of this kingdom can reach: the deepest of its kinds'
    /// (`stack_bound_of`), plus one level per card in a chain of plays. A card that plays
    /// another keeps only its `Resolved` frame below the play it starts (Throne Room's answer
    /// and Vassal's `Flipped` write nothing after the play), so each level costs one frame.
    pub(crate) fn stack_bound(&self) -> usize {
        self.stack_bound_in(&RUNS, |c| Impl::of(c).is_some_and(Impl::plays_cards))
    }

    /// `plays`: whether a kind's hooks play a card (`Impl::plays_cards`).
    ///
    /// With Way of the Mouse, a play that uses the Way does not follow its own instructions, so
    /// it nests no play of its own: only the play of the set-aside card, one level (its
    /// `Resolved`), which uses no Way again (Q-0019). The Way's decision stands where the
    /// play's `Playing` frame would, so it adds no frame. When the set-aside card plays no card,
    /// the Way adds one level, at the innermost play of a chain. When it does (Vassal), every
    /// Action copy of the kingdom can be a level reached through it, and each level a play of
    /// the set-aside card below it: two levels a copy, three for a copy that also plays a Supply
    /// card where it lies, whose play can use the Way too. The set-aside card's own row counts
    /// for the deepest kind (`kinds` holds it).
    fn stack_bound_in(&self, table: &[Runs], plays: impl Fn(CardId) -> bool) -> usize {
        let mut cards = self.bounded();
        cards.extend(self.ways());
        let rows = || cards.iter().filter_map(|&c| find(table, c));
        let landscapes = || self.landscapes.as_slice().iter().filter_map(|&c| find(table, c));
        let fires = rows().chain(landscapes()).map(|r| r.fires).max().unwrap_or(0);
        let trash = |r: &Runs| self.trash_bound(table, r);
        let gain = self.gain_bound(table);
        let starts =
            rows().chain(landscapes()).filter(|r| r.starts > 0).map(|r| r.starts + trash(r)).max().unwrap_or(0);
        // A Boon is received under the play of a Fate card, a Hex under that of a Doom card, which
        // may be the one followed twice.
        let twice = |r: &Runs| {
            let from = [(Types::BOON, Types::FATE), (Types::HEX, Types::DOOM)];
            let gives = |c: CardId| from.iter().any(|&(f, by)| info(r.card).types.has(f) && info(c).types.has(by));
            self.follows_twice().any(|c| c == r.card || gives(c))
        };
        let deepest = rows().map(|r| stack_bound_of(r, fires, starts, trash(r), gain, twice(r)));
        let bought = landscapes().filter(|r| r.plan > 0).map(|r| bought_bound_of(r, trash(r), gain));
        let deepest = deepest.chain(bought).max().unwrap_or(0);
        // The kingdom piles: no basic card plays a card, and an Estate's play under Inheritance
        // counts in `heir_levels`.
        let piles = &self.kingdom_kinds().collect::<Vec<_>>()[..];
        let levels = match self.mouse {
            None => card_players(piles, table, &plays),
            Some(m) if plays(m) => {
                let action = |c: CardId| info(c).types.has(Types::ACTION);
                let copies = piles.iter().chain(self.ruins()).filter(|&&c| action(c));
                let copies: usize = copies.map(|&c| kingdom_pile_size(c) as usize).sum();
                // A Treasure that plays an Action (Crystal Ball) is a level of the chain too.
                card_players(piles, table, |c| action(c) || plays(c)) + copies
            }
            Some(_) => card_players(piles, table, &plays) + 1,
        };
        let chain = deepest + levels + self.heir_levels(&plays) + self.again_levels(table, &plays);
        let chain = chain + self.under_levels(table) + self.moved_bound(table);
        chain.max(self.sea_trade_bound(table)) + self.growth_bound(table)
    }

    /// Sea Trade trashes as many cards as there are Actions in play, each with its own window
    /// when something listens: every Action card of the kingdom, those of a pile beside the Supply
    /// (Will-o'-Wisp) included, and every Estate under Inheritance, under the Buy decision. No play
    /// is in progress below it.
    fn sea_trade_bound(&self, table: &[Runs]) -> usize {
        if !self.landscapes.as_slice().contains(&id::SEA_TRADE) {
            return 0;
        }
        let is_action = |c: CardId| info(c).types.has(Types::ACTION);
        let piles = self.kingdom_kinds().chain(self.ruins().iter().copied()).filter(|&c| is_action(c));
        let beside = self.companions().filter_map(|c| match c {
            Companion::Pile(c) if is_action(c) => Some(beside_size(c)),
            _ => None,
        });
        let actions = piles.map(kingdom_pile_size).chain(beside).map(usize::from).sum::<usize>();
        let trashes = actions + if self.has_inheritance() { ESTATES } else { 0 };
        // No chain is counted here, so every copy has its window.
        let sea_trade = row(id::SEA_TRADE, 0, 0, 0).trashes(trashes);
        1 + self.trash_bound_over(table, &sea_trade, self.trash_windows(false))
    }

    /// Distinct pending entries are (player, timing, lifetime, later variant), since a later
    /// frame is zero-sized and identical ones merge: each player can hold one entry per
    /// `later` struct of each kind and Boon (`Impl::later_frames`: Merchant 1, Caravan 1, The
    /// River's Gift 1), whoever's events it hears and in whoever's window it stands. The entries
    /// without a frame are one value per player for each of their two kinds (`Runs::holds`), so a
    /// kind that registers one (Outpost, Lighthouse) adds at most one per player. A play that follows its
    /// instructions twice (Reckless) registers the same entries again, which merge.
    ///
    /// The effects of set-aside groups are apart (`groups_bound`).
    pub(crate) fn pending_bound(&self) -> usize {
        self.pending_bound_in(&RUNS)
    }

    fn pending_bound_in(&self, table: &[Runs]) -> usize {
        let kinds = self.registering();
        let later: usize = kinds.iter().filter_map(|&c| Impl::of(c)).map(Impl::later_frames).sum();
        let holds = kinds.iter().filter_map(|&c| find(table, c)).filter(|r| r.holds).count();
        (later + holds) * Player::COUNT
    }

    /// Distinct `EachTime` entries that stand in one player's windows (`state::Marks` has a byte for
    /// each): as `pending_bound`, of the `each` structs only. A struct is registered with one policy, and
    /// each player's entry of it stands in the windows of one player, two players' in those of two
    /// (`Listener::acts_for`): in the windows of who registered it (`Acts::Owner`), or in those of the
    /// other (`Acts::Subject` of `Hears::Others`). So one player's windows hold one of the two.
    pub(crate) fn each_time_bound(&self) -> usize {
        self.registering().iter().filter_map(|&c| Impl::of(c)).map(Impl::each_frames).sum()
    }

    /// Kinds with a trigger that stays where it is when it is chosen (`Window::used` has a bit for
    /// each): Moat and Watchtower.
    pub(crate) fn staying_bound(&self) -> usize {
        self.kinds().iter().filter_map(|&c| Impl::of(c)).filter(|i| i.stays()).count()
    }

    /// In-play records that cannot settle at once (`Zones::pinned`): busy, acting as another
    /// card, a host of a pending effect, or the card that played a host or a busy card. Each is
    /// one card in play, so each copy of a kind pins at most `pins` records (the `RUNS` column),
    /// and one card of a kind with no `pins` one more (1):
    /// - a Duration that registers a later effect or a hold hosts its entry until the entry is
    ///   used up: itself (Caravan, Outpost);
    /// - a card that plays cards is busy while its play is, and stays pinned with a host it
    ///   played (Throne Room) or while the card it played is busy: itself. The card it played is
    ///   a copy of its own kind, or the 1 below. A Throne Room that played a Village is no longer
    ///   pinned once both are done (`Zones::pinned`), so the tree of the rule before, two records
    ///   a Throne Room, is gone;
    /// - Vassal and Band of Misfits keep nothing and are busy while their plays resolve: itself;
    /// - the busy records form one chain of nested plays. A card of a kind with no `pins` plays
    ///   no card, and no kind runs one while such a card is busy (Moat reveals; Ratcatcher is
    ///   called at the start of a turn), so the chain holds at most one: its innermost play, the
    ///   1. A kind that plays a card during the play of a card of another kind (a Reaction played
    ///   from the hand in a window, a card played when gained) adds that card to its own `pins`;
    /// - a called Royal Carriage is kept by the card it replayed, and pinned while that card is
    ///   busy or a host: itself, as a copy is called at most once a turn.
    pub(crate) fn pinned_bound(&self) -> usize {
        self.pinned_bound_in(&RUNS)
    }

    ///
    /// With Way of the Mouse the set-aside card has no record, and its play's host is the
    /// record of the card played by the Way, busy already. When the set-aside card plays a card
    /// (Vassal), the card it plays is busy below it and can use the Way in turn, so every
    /// Action copy can be busy in one chain: each pins at least itself.
    ///
    /// With Inheritance an Estate is busy while the card under its player's token plays. When
    /// that card or the Way's plays a card, every Estate of the game can be busy in one chain;
    /// otherwise an Estate is a chain's innermost record, the 1.
    ///
    /// A play that follows its instructions twice (Reckless) pins the record it pins once: what
    /// the first time played is done when the second starts. A copy returned to its pile has no
    /// record, so no more copies than the pile's are in play. Of a pile of several kinds that takes
    /// its cards back from play, each card in play keeps its record for its place in the order.
    fn pinned_bound_in(&self, table: &[Runs]) -> usize {
        let plays = |c: CardId| Impl::of(c).is_some_and(Impl::plays_cards);
        let chain = self.mouse.is_some_and(plays);
        let estates = if self.has_inheritance() && (chain || self.heir_plays(&plays)) { ESTATES } else { 0 };
        let placed = |c: CardId| column_pile(c).is_some() && self.kinds_with(|r| r.return_from_play).any(|k| k == c);
        let pins =
            |c: CardId, r: &Runs| r.pins.max(((chain && info(c).types.has(Types::ACTION)) || placed(c)) as usize);
        let pins: usize = self
            .pile_kinds()
            .iter()
            .filter_map(|&c| find(table, c).map(|r| pins(c, r) * kingdom_pile_size(c) as usize))
            .sum();
        1 + pins + estates
    }
}

/// A seam for tests of the places that refuse a game too big for the encoding: no game of the
/// engine's cards is that big, so the tests add cards to the first piles of the games set up on
/// their own thread, and put the number back when the guard drops.
#[cfg(test)]
pub(crate) mod test_only {
    use std::cell::Cell;

    thread_local! {
        pub(crate) static EXTRA_CARDS: Cell<u16> = const { Cell::new(0) };
    }

    pub(crate) struct ExtraCards;

    impl ExtraCards {
        pub(crate) fn add(n: u16) -> ExtraCards {
            EXTRA_CARDS.set(n);
            ExtraCards
        }
    }

    impl Drop for ExtraCards {
        fn drop(&mut self) {
            EXTRA_CARDS.set(0);
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::{Me, This};
    use crate::decision::Asker;
    use crate::frame::Steps;
    use crate::ids::Slot;
    use crate::state::Uses;
    use crate::turn::{Phase, When};
    use crate::zones::Loc;

    const P0: Player = Player::P0;
    const P1: Player = Player::P1;

    /// The names of the piles that hold `cards`, each once.
    fn piles_of(cards: &[&str]) -> Vec<&'static str> {
        let mut piles: Vec<&str> = Vec::new();
        for pile in cards.iter().map(|n| heading(CardId::by_name(n).expect("a card")).name()) {
            if !piles.contains(&pile) {
                piles.push(pile);
            }
        }
        piles
    }

    /// A game with the piles that hold `cards`.
    fn start(cards: &[&str], seed: u64) -> State {
        let k = Kingdom::from_names(&piles_of(cards), &[]).expect("cards the loop runs");
        let ally = k.liaison().map(|_| k.clone().with_landscape("Circle of Witches").expect("an Ally"));
        let k = ally.unwrap_or(k);
        let prophecy = k.omen().map(|_| k.clone().with_landscape("Great Leader").expect("a Prophecy"));
        prophecy.unwrap_or(k).start(Rules::default(), &mut crate::selfcheck::Capped::test(seed)).expect("setup")
    }

    fn slot(s: &State, c: CardId) -> Slot {
        s.slot_of(c).expect("in the game")
    }

    /// Dominion2nd p.3: each player starts with 7 Coppers and 3 Estates; p.4: each draws a
    /// first hand of 5. `P0` takes the first turn, and its first decision is the Treasure one,
    /// since a starting hand holds no Action and the Action decision has one choice.
    #[test]
    fn starting_decks_and_first_hands() {
        for seed in 0..20 {
            let s = start(&["Village"], seed);
            for p in [P0, P1] {
                let owned = s.zones.owned(p);
                assert_eq!(owned.get(slot(&s, id::COPPER)), 7);
                assert_eq!(owned.get(slot(&s, id::ESTATE)), 3);
                assert_eq!(owned.total(), 10);
                let sizes = [Loc::Hand(p), Loc::Deck(p), Loc::Discard(p), Loc::InPlay(p)].map(|at| s.size(at));
                assert_eq!(sizes, [5, 5, 0, 0], "hand, deck, discard pile, in play of {p:?}");
            }
            let d = s.decision().expect("the game is on");
            assert_eq!((d.actor, d.subject, d.kind.asker), (P0, P0, Asker::Turn(Phase::Treasure)));
            assert_eq!((s.turn.number, s.turn.actions, s.turn.buys, s.turn.coins), (1, 1, 1, 0));
        }
    }

    /// Dominion2nd p.2 and p.3 with two players: Copper 60 less the 14 the players start with,
    /// Silver 40, Gold 30, Estate, Duchy and Province 8 each, Curse 10, a kingdom pile 10 and a
    /// Victory kingdom pile 8.
    #[test]
    fn two_player_pile_sizes() {
        let s = start(&["Village", "Smithy", "Festival", "Laboratory", "Market"], 3);
        let expect = [
            (id::COPPER, 46),
            (id::SILVER, 40),
            (id::GOLD, 30),
            (id::ESTATE, 8),
            (id::DUCHY, 8),
            (id::PROVINCE, 8),
            (id::CURSE, 10),
            (id::VILLAGE, 10),
            (id::SMITHY, 10),
            (id::FESTIVAL, 10),
            (id::LABORATORY, 10),
            (id::MARKET, 10),
        ];
        for (c, n) in expect {
            assert_eq!(s.count(Loc::Supply, slot(&s, c)), n, "{}", c.name());
        }
        assert_eq!(s.zones.census().total(), 150 + 50 + 20);
        assert_eq!(s.empty_supply_piles(), 0);
        assert_eq!(kingdom_pile_size(id::GARDENS), 8, "a Victory kingdom pile");
        assert_eq!(kingdom_pile_size(id::VILLAGE), 10);
    }

    /// A new card that plays cards is sorted before Way of the Horse and Way of the Butterfly can
    /// trust `REPEATS`.
    #[test]
    fn every_card_that_plays_cards_is_known_to_repeat_or_not() {
        let once = [
            id::BAND_OF_MISFITS,
            id::OVERLORD,
            id::FIRST_MATE,
            id::KINGS_CACHE,
            id::SHOP,
            id::VASSAL,
            id::TOIL,
            id::GAMBLE,
            id::MARCH,
            id::COURIER,
            id::CONCLAVE,
            id::CRYSTAL_BALL,
            id::PROCESSION,
            id::CULTIST,
            id::ESTATE,
            id::WAY_OF_THE_MOUSE,
            id::TIARA,
        ];
        for c in (0..crate::CARD_COUNT as u16).map(CardId) {
            if Impl::of(c).is_some_and(Impl::plays_cards) {
                assert!(super::REPEATS.contains(&c) != once.contains(&c), "{}", c.name());
            }
        }
    }

    /// Only an Action takes a Way, so a Treasure Duration does not go back; what a Crown or a Specialist
    /// that does had repeated of it is lost, as the scenes show (`selfcheck/again_scenes.rs`).
    #[test]
    fn only_an_action_duration_refuses_the_ways_that_send_back() {
        for way in ["Way of the Horse", "Way of the Butterfly"] {
            for other in ["Rope", "Astrolabe", "Crypt"] {
                for by in ["Throne Room", "Crown", "Specialist"] {
                    let k = Kingdom::from_names(&[by, other], &[way]);
                    assert!(k.is_ok(), "{by} {other} {way}");
                }
            }
            for action in ["Caravan", "Gear", "Archive"] {
                let k = Kingdom::from_names(&["Throne Room", action], &[way]);
                assert!(matches!(k, Err(SetupError::Way { .. })), "{action} {way}");
            }
        }
    }

    /// What setup still refuses is played right: the second play of a Caravan sends it to its pile, so
    /// the first play's card is lost (Menagerie rulebook 2025 p.2) and the next hand is five,
    /// whichever card plays it again. A Smithy that takes its record leaves play as ever.
    /// Procession takes no Duration and is not refused.
    #[test]
    fn a_duration_sent_back_in_its_second_play_loses_its_effect() {
        use crate::selfcheck::kit::*;
        for by in [id::THRONE_ROOM, id::CROWN, id::SPECIALIST, id::KINGS_COURT] {
            let refused = Kingdom::from_names(&[by.name(), "Caravan"], &["Way of the Horse"]);
            assert!(matches!(refused, Err(SetupError::Way { .. })), "{}", by.name());
            let mut g = Game::traits(&[by.name(), "Caravan", "Smithy"], &["Way of the Ox"], &[]);
            let way = g.s.landscapes.ids.as_mut_slice().iter_mut().find(|w| **w == id::WAY_OF_THE_OX);
            *way.expect("the kingdom's Way") = id::WAY_OF_THE_HORSE;
            g.arrange(P0, &[by, id::CARAVAN, id::SMITHY], &[id::COPPER; 16], &[], &[]);
            g.action_phase();
            g.play(by);
            for c in [Choice::Stop, card(id::CARAVAN), Choice::Stop] {
                g.step(c);
            }
            if by == id::SPECIALIST {
                g.step(Choice::Mode(0));
            }
            if by == id::KINGS_COURT {
                g.step(Choice::Stop); // The second play, repeated by a card that stays in play.
            }
            g.step(card(id::WAY_OF_THE_HORSE));
            assert_eq!(g.count(Loc::InPlay(P0), id::CARAVAN), 0, "{}", by.name());
            g.play(id::SMITHY);
            g.step(Choice::Stop);
            g.next_turn();
            assert_eq!(g.turn().0, P1);
            assert_eq!(g.size(Loc::InPlay(P0)), 0, "{}", by.name());
            g.next_turn();
            g.until(P0, Phase::Treasure);
            assert_eq!(g.size(Loc::Hand(P0)), 5, "{}", by.name());
        }
        assert!(Kingdom::from_names(&["Procession", "Caravan"], &["Way of the Horse"]).is_ok());
    }

    /// Every card with a card file is accepted when the loop runs it and refused by name when it
    /// does not, so no game reaches a body that waits for later work: a kingdom card as a pile, a
    /// landscape as a landscape. The other card files (Boons, Hexes, States, Potion, Heirlooms,
    /// piles beside the Supply) cannot be named in a kingdom at all, and come with a kingdom card.
    #[test]
    fn setup_refuses_every_card_the_loop_does_not_run_by_name() {
        let (mut accepted, mut refused) = (Vec::new(), 0);
        for i in 0..crate::ids::CARD_COUNT as u16 {
            let c = CardId(i);
            if Impl::of(c).is_none() {
                continue;
            }
            let got = match info(c).class {
                Class::Kingdom => Kingdom::from_names(&[c.name()], &[]).map(|_| ()),
                Class::Landscape => Kingdom::from_names(&[], &[c.name()]).map(|_| ()),
                _ => {
                    assert_eq!(Kingdom::from_names(&[c.name()], &[]), Err(SetupError::NotAKingdomPile(c)));
                    continue;
                }
            };
            if heading(c) != c {
                assert_eq!(got, Err(SetupError::NotAKingdomPile(c)), "{} goes by its pile's first card", c.name());
                assert!(runs(c).is_some() && runs(heading(c)).is_some(), "{} runs with its pile", c.name());
                continue;
            }
            if runs(c).is_some() {
                assert_eq!(got, Ok(()), "{}", c.name());
                accepted.push(c.name());
                continue;
            }
            assert_eq!(got, Err(SetupError::NotRunYet(c)), "{}", c.name());
            refused += 1;
            let mut k = Kingdom::EMPTY;
            k.add_pile(c, 1).expect("room");
            assert!(k.start(Rules::default(), &mut Rng::new(0)).is_err(), "start checks too: {}", c.name());
        }
        println!("accepted at setup: {} kingdom cards; refused: {refused} cards", accepted.len());
        accepted.sort();
        let mut pool = crate::selfcheck::EVERY_CARD;
        pool.sort();
        assert_eq!(accepted, pool, "setup accepts exactly the self-check's pool 0");
        assert_eq!(accepted.len(), 330, "the cards of `selfcheck::EVERY_CARD`");
    }

    #[test]
    fn names_are_parsed_and_checked() {
        assert_eq!(Kingdom::from_names(&["Vilage"], &[]), Err(SetupError::UnknownName("Vilage".to_string())));
        assert_eq!(Kingdom::from_names(&["Village", "Village"], &[]), Err(SetupError::Duplicate(id::VILLAGE)));
        assert_eq!(Kingdom::from_names(&["Copper"], &[]), Err(SetupError::NotAKingdomPile(id::COPPER)));
        assert_eq!(Kingdom::from_names(&[], &["Village"]), Err(SetupError::NotALandscape(id::VILLAGE)));
        assert!(Kingdom::from_names(&[], &[]).is_ok(), "the base piles alone");
        assert_eq!(RatedKingdom.generate(&mut Rng::new(1)), Err(SetupError::RuleUnknown));
        let pool = UniformKingdom { pool: [id::VILLAGE, id::SMITHY, id::MARKET].to_vec() };
        let k = pool.generate(&mut Rng::new(2)).expect("three cards the loop runs");
        let mut piles = k.piles.as_slice().to_vec();
        let mut want = vec![id::VILLAGE, id::SMITHY, id::MARKET];
        piles.sort();
        want.sort();
        assert_eq!(piles, want);
    }

    /// A row whose card registers an `each_time` listener for gains or trashes has `on_gain` or
    /// `on_trash`: `stack_bound_of` reads them. The card is played with a Copper beside it and
    /// each question takes its first answer; one that registers elsewhere extends this test.
    #[test]
    fn each_listening_row_has_the_column_of_its_window() {
        use crate::selfcheck::kit::{card, Game};
        for r in RUNS.iter().filter(|r| Impl::of(r.card).is_some_and(|i| i.each_frames() > 0)) {
            let name = r.card.name();
            let types = info(r.card).types;
            let mut g = if types.has(Types::WAY) || types.has(Types::EVENT) {
                Game::traits(&["Village"], &[name], &[])
            } else {
                Game::new(&[name])
            };
            if types.has(Types::EVENT) {
                g.buy_phase(P0, &[id::GOLD, id::GOLD]);
            } else {
                let played = if types.has(Types::WAY) { id::VILLAGE } else { r.card };
                g.arrange(P0, &[played, id::COPPER], &[id::COPPER; 5], &[], &[]);
                g.action_phase();
                if !info(played).types.has(Types::ACTION) {
                    g.until(P0, Phase::Treasure);
                }
                if played != r.card {
                    g.step(card(played));
                }
            }
            g.step(card(r.card));
            while g.asks().is_some_and(|(_, by, step)| !matches!(by, Asker::Turn(_)) || step != 0) {
                g.step(g.legal()[0]);
            }
            let listeners: Vec<_> =
                g.s.pending.entries().iter().filter(|e| e.policy.uses == Uses::EachTime).map(|e| e.when).collect();
            assert!(!listeners.is_empty(), "{name}: its play registered no listener");
            assert!(!listeners.contains(&When::Gain) || r.on_gain > 0, "{name}: no on_gain");
            assert!(!listeners.contains(&When::Trash) || r.on_trash > 0, "{name}: no on_trash");
        }
    }

    /// The `plan` column of `RUNS`, which the stack bound reads, is the number of frames each
    /// kind's `PLAY` hook writes, or a Boon's or Hex's `RECEIVE` hook, and the `holds` column whether it
    /// registers an entry that only keeps the card in play: each hook runs on a card put into play, and its frames and
    /// entries are counted. Potion runs in a kingdom with Possession, which brings its pile.
    #[test]
    fn each_hook_writes_the_frames_setup_counts() {
        for r in &RUNS {
            if info(r.card).types.has(Types::WAY) {
                // A landscape: its `WAY` hook, run in place of a Smithy's instructions.
                let k = Kingdom::from_names(&["Smithy"], &[r.card.name()]).and_then(|k| match r.card {
                    id::WAY_OF_THE_MOUSE => k.with_mouse("Village"),
                    _ => Ok(k),
                });
                let mut s = k
                    .expect("a kingdom")
                    .start(Rules::default(), &mut crate::selfcheck::Capped::test(5))
                    .expect("setup");
                let smithy = slot(&s, id::SMITHY);
                let mut rng = Rng::new(9);
                s.zones.apply(&s.kinds, P0, P0, Move::Gain(smithy, crate::turn::GainTo::Hand), &mut rng);
                let host = s.zones.enter_play(&s.kinds, P0, smithy, Loc::Hand(P0), s.pending.hosts(), &mut rng);
                let host = host.expect("room");
                let mut steps = Steps::new();
                assert!(Impl::of(r.card).expect("a card file").way(
                    &s,
                    &mut steps,
                    Me::new(P0, host, This::InPlay, smithy)
                ));
                assert_eq!(steps.planned(), r.plan, "{}", r.card.name());
                continue;
            }
            let events = [
                id::DELVE,
                id::WINDFALL,
                id::DOMINATE,
                id::RITUAL,
                id::WEDDING,
                id::SALT_THE_EARTH,
                id::ADVANCE,
                id::BANQUET,
                id::AMASS,
                id::GATHER,
                id::SEA_TRADE,
                id::BALL,
            ];
            if info(r.card).types.has(Types::EVENT) && r.plan > 0 {
                // An Event whose row counts its `BUY` hook, bought beside a Smithy.
                let k = Kingdom::from_names(&["Smithy"], &[r.card.name()]).expect("a kingdom");
                let s = k.start(Rules::default(), &mut crate::selfcheck::Capped::test(5)).expect("setup");
                let mut steps = Steps::new();
                assert!(Impl::of(r.card).expect("a card file").buy(&s, &mut steps, P0));
                assert_eq!(steps.planned(), r.plan, "{}", r.card.name());
                continue;
            }
            let states = [StateCard::Deluded, StateCard::Miserable, StateCard::LostInTheWoods].map(StateCard::card);
            let others = [id::INHERITANCE, id::TRADE, id::CHEAP, id::RECKLESS];
            let landmark = info(r.card).types.has(Types::LANDMARK);
            let owned = [Types::PROJECT, Types::ARTIFACT, Types::ALLY, Types::PROPHECY];
            let owned = owned.into_iter().any(|t| info(r.card).types.has(t));
            if landmark || owned || others.iter().chain(&states).chain(&events).any(|&c| c == r.card) {
                // An Event: no `PLAY` hook (the row's comment counts its `BUY` hook's frames). A
                // Trait: no hook at all. A Landmark, a Project, an Ally, a Prophecy, a State or an Artifact: triggers, a score
                // or a fact the engine reads.
                continue;
            }
            let pile = match info(r.card).class {
                Class::Kingdom => vec![r.card.name()],
                _ if RUINS.contains(&r.card) => vec!["Cultist"],
                _ if r.card == id::POTION => vec!["Possession"],
                _ if r.card == id::ESTATE => vec!["Village"],
                _ if r.card == id::CURSED_GOLD => vec!["Pooka"],
                _ if r.card == id::POUCH => vec!["Tracker"],
                _ if r.card == id::GOAT => vec!["Pixie"],
                _ if r.card == id::LUCKY_COIN => vec!["Fool"],
                _ if r.card == id::PASTURE => vec!["Shepherd"],
                _ if r.card == id::WILL_O_WISP || BOONS.contains(&r.card) => vec!["Druid"],
                _ if HEXES.contains(&r.card) => vec!["Werewolf"],
                _ if r.card == id::HORSE => vec![bringer(id::HORSE)],
                _ => vec![],
            };
            let mut s = start(&pile, 5);
            if BOONS.contains(&r.card) || HEXES.contains(&r.card) {
                // A Boon or a Hex: its `RECEIVE` hook, for a player with five cards in hand. It
                // takes no slot.
                let mut steps = Steps::new();
                assert!(Impl::of(r.card).expect("a card file").receive(&s, &mut steps, P0));
                assert_eq!((steps.planned(), steps.holds()), (r.plan, 0), "{}", r.card.name());
                continue;
            }
            let k = slot(&s, r.card);
            let mut rng = Rng::new(9);
            if s.count(Loc::Supply, k) == 0 {
                s.zones.set_supply(k, 1);
            }
            s.zones.bring_up(k);
            s.zones.apply(&s.kinds, P0, P0, Move::Gain(k, crate::turn::GainTo::Hand), &mut rng);
            let host = s.zones.enter_play(&s.kinds, P0, k, Loc::Hand(P0), s.pending.hosts(), &mut rng).expect("room");
            if r.card == id::FOOL {
                // The most it writes: the State comes back from the other player first.
                s.tokens[1].states = StateCard::LostInTheWoods.bit();
            }
            let mut steps = Steps::new();
            if r.card == id::ESTATE {
                // Its play plays a card only under Inheritance: here a Village under P0's token.
                s.tokens[0].inherited = crate::state::Heir::Bought(Some(slot(&s, id::VILLAGE)));
            }
            let me = Me::new(P0, host, This::InPlay, k);
            if r.card == id::MOUNTAIN_VILLAGE {
                // Its longer hook looks through the discard pile.
                let other = slot(&s, id::COPPER);
                s.zones.apply(&s.kinds, P0, P0, Move::Gain(other, crate::turn::GainTo::Discard), &mut rng);
            }
            s.behavior(k).play(&s, &mut steps, me);
            assert_eq!(steps.planned(), r.plan, "{}", r.card.name());
            assert_eq!(steps.holds() > 0, r.holds, "{}", r.card.name());
        }
    }

    /// A kingdom card that brings `pile` beside the Supply.
    fn bringer(pile: CardId) -> &'static str {
        let brings = |c: CardId| Impl::of(c).is_some_and(|i| i.companions().contains(&Companion::Pile(pile)));
        RUNS.iter().map(|r| r.card).find(|&c| info(c).class == Class::Kingdom && brings(c)).expect("a bringer").name()
    }

    /// Each value of each `RUNS` row either sets a bound in some kingdom or is slack in every
    /// kingdom. A copy of the table with that one value lowered by one is compared with the
    /// table on the kingdom of the row's card alone (the base piles alone for a basic card,
    /// Possession's kingdom for Potion, Pooka's for Cursed Gold, Druid's for a Boon and
    /// Will-o'-Wisp, Werewolf's for a Hex), with Tomb when the card trashes and with Chapel when it
    /// acts on a trash. The stack bound is the deepest row's term plus the card players: a kingdom with
    /// more kinds adds competing terms and can raise the kingdom-wide `fires` and `starts`, which
    /// raises every row's window term, so a value slack in its own card's kingdom is slack in
    /// every kingdom. The pending and pinned bounds are sums, so their
    /// columns set them wherever their card is. The test prints each value and pins the slack
    /// ones: most are below the five frames of a Treasure's play from "play all", which every
    /// kingdom has (Copper), or below the window term of their own play.
    #[test]
    fn each_runs_value_sets_a_bound_or_is_slack() {
        let mut slack = Vec::new();
        let mut lines = Vec::new();
        for (i, r) in RUNS.iter().enumerate() {
            let piles = match info(r.card).class {
                Class::Kingdom if r.on_trash > 0 => vec![r.card.name(), "Chapel"],
                Class::Kingdom => vec![r.card.name()],
                _ if RUINS.contains(&r.card) => vec!["Cultist"],
                _ if r.card == id::POTION => vec!["Possession"],
                _ if r.card == id::CURSED_GOLD => vec!["Pooka"],
                _ if r.card == id::POUCH => vec!["Tracker"],
                _ if r.card == id::GOAT => vec!["Pixie"],
                _ if r.card == id::LUCKY_COIN => vec!["Fool"],
                _ if r.card == id::PASTURE => vec!["Shepherd"],
                _ if r.card == id::WILL_O_WISP || BOONS.contains(&r.card) => vec!["Druid"],
                _ if HEXES.contains(&r.card) => vec!["Werewolf"],
                _ if r.card == id::HORSE => vec![bringer(id::HORSE)],
                _ if [id::TOMB, id::SEWERS].contains(&r.card) => vec!["Chapel"],
                _ if r.card == id::FLAG => vec!["Flag Bearer"],
                _ if info(r.card).types.has(Types::ALLY) => vec!["Underling"],
                _ if info(r.card).types.has(Types::PROPHECY) => vec!["Rustic Village"],
                _ => vec![],
            };
            // Tomb's windows count only over a card that trashes.
            let tomb: &[&str] = if r.trashes > 0 || r.card == id::TOMB { &["Tomb"] } else { &[] };
            // An Event whose row counts its purchase is bought in its kingdom, and so is a Project;
            // an Ally is in its own with a Liaison, and a Prophecy with an Omen.
            let types = info(r.card).types;
            let on_its_own = [Types::PROJECT, Types::ALLY, Types::PROPHECY].into_iter().any(|t| types.has(t));
            let event = (types.has(Types::EVENT) && r.plan > 0 || on_its_own).then(|| r.card.name());
            let on: Vec<&str> = tomb.iter().copied().chain(event).collect();
            let k = Kingdom::from_names(&piles_of(&piles), &on).expect("runs");
            let columns: [(&str, usize, fn(&mut Runs)); 10] = [
                ("on_trash", r.on_trash, |r| r.on_trash -= 1),
                ("on_gain", r.on_gain, |r| r.on_gain -= 1),
                ("trashes", r.trashes, |r| r.trashes -= 1),
                ("plan", r.plan, |r| r.plan -= 1),
                ("cont", r.cont, |r| r.cont -= 1),
                ("fires", r.fires, |r| r.fires -= 1),
                ("starts", r.starts, |r| r.starts -= 1),
                ("pins", r.pins, |r| r.pins -= 1),
                ("holds", r.holds as usize, |r| r.holds = false),
                ("in_place", r.in_place as usize, |r| r.in_place = false),
            ];
            for (name, value, lower) in columns.into_iter().filter(|c| c.1 > 0) {
                let mut table = RUNS;
                lower(&mut table[i]);
                let plays = |c| Impl::of(c).is_some_and(Impl::plays_cards);
                let bounds = |t: &[Runs]| (k.stack_bound_in(t, plays), k.pending_bound_in(t), k.pinned_bound_in(t));
                let (was, now) = (bounds(&RUNS), bounds(&table));
                let what = if was == now {
                    slack.push(format!("{} {name}", r.card.name()));
                    "slack".to_string()
                } else {
                    format!("sets {:?} to {:?} in {{{}}}", now, was, piles.join(", "))
                };
                lines.push(format!("{} {name} {value}: {what}", r.card.name()));
            }
        }
        println!("{}", lines.join("\n"));
        let expected = [
            "Cultist plan",
            "Cultist cont",
            "Dame Anna trashes",
            "Dame Anna plan",
            "Dame Anna cont",
            "Dame Josephine trashes",
            "Dame Josephine plan",
            "Dame Josephine cont",
            "Dame Molly trashes",
            "Dame Molly plan",
            "Dame Molly cont",
            "Dame Natalie trashes",
            "Dame Natalie plan",
            "Dame Natalie cont",
            "Dame Sylvia trashes",
            "Dame Sylvia plan",
            "Dame Sylvia cont",
            "Sir Bailey trashes",
            "Sir Bailey plan",
            "Sir Bailey cont",
            "Sir Destry trashes",
            "Sir Destry plan",
            "Sir Destry cont",
            "Sir Martin trashes",
            "Sir Martin plan",
            "Sir Martin cont",
            "Sir Michael trashes",
            "Sir Michael plan",
            "Sir Michael cont",
            "Sir Vander on_trash",
            "Sir Vander trashes",
            "Sir Vander plan",
            "Sir Vander cont",
            "Abandoned Mine plan",
            "Ruined Library plan",
            "Ruined Market plan",
            "Ruined Village plan",
            "Survivors plan",
            "Survivors cont",
            "Copper plan",
            "Silver plan",
            "Gold plan",
            "Estate plan",
            "Potion plan",
            "Artisan plan",
            "Artisan cont",
            "Bandit plan",
            "Bureaucrat plan",
            "Bureaucrat cont",
            "Band of Misfits plan",
            "Band of Misfits cont",
            "Caravan plan",
            "Caravan starts",
            "Cellar plan",
            "Cellar cont",
            "Chapel plan",
            "Harbinger cont",
            "Laboratory plan",
            "Library plan",
            "Library cont",
            "Merchant plan",
            "Militia plan",
            "Militia cont",
            // One card trashed: Tomb's window over the deepest continuation stays within five.
            "Mine trashes",
            "Mine plan",
            "Mine cont",
            "Moat plan",
            "Moneylender trashes",
            "Moneylender plan",
            "Moneylender cont",
            "Lighthouse plan",
            "Lighthouse starts",
            "Enchantress plan",
            "Enchantress cont",
            "Enchantress starts",
            "Swamp Hag plan",
            "Swamp Hag cont",
            "Swamp Hag starts",
            "Overlord plan",
            "Overlord cont",
            "Poacher cont",
            "Possession plan",
            "Ratcatcher trashes",
            "Ratcatcher starts",
            "Remodel trashes",
            "Remodel plan",
            "Remodel cont",
            "Royal Carriage plan",
            "Sentry trashes",
            "Sentry cont",
            "Smithy plan",
            "Throne Room plan",
            "Throne Room cont",
            "Vassal cont",
            "Village plan",
            "Witch plan",
            "Witch cont",
            "Workshop plan",
            "Workshop cont",
            // A landscape has no kind: its play's frames are the set-aside card's row.
            "Way of the Mouse plan",
            "Way of the Mole plan",
            "Way of the Mole cont",
            "Way of the Owl plan",
            "Way of the Ox plan",
            "Way of the Otter plan",
            "Way of the Pig plan",
            "Way of the Monkey plan",
            "Way of the Mule plan",
            "Way of the Horse plan",
            "Way of the Goat trashes",
            "Way of the Goat plan",
            "Way of the Goat cont",
            "Way of the Butterfly plan",
            "Way of the Butterfly cont",
            "Way of the Rat plan",
            "Way of the Rat cont",
            "Way of the Sheep plan",
            "Pooka trashes",
            "Pooka plan",
            "Pooka cont",
            // Will-o'-Wisp's four frames are the deepest of Druid's kingdom, by two.
            "Druid plan",
            "Druid cont",
            "Will-o'-Wisp cont",
            "The Earth's Gift plan",
            "The Earth's Gift cont",
            "The Field's Gift plan",
            "The Flame's Gift trashes",
            "The Flame's Gift plan",
            "The Flame's Gift cont",
            "The Forest's Gift plan",
            "The Moon's Gift plan",
            "The Moon's Gift cont",
            "The Mountain's Gift plan",
            "The Sea's Gift plan",
            "The Sky's Gift plan",
            "The Sky's Gift cont",
            "The Sun's Gift plan",
            "The Sun's Gift cont",
            "The Swamp's Gift plan",
            "The Wind's Gift plan",
            "The Wind's Gift cont",
            "Werewolf plan",
            "Bard trashes",
            "Bard plan",
            "Bard cont",
            "Tragic Hero trashes",
            "Tragic Hero cont",
            "Conclave plan",
            "Conclave cont",
            "Cobbler starts",
            "Raider plan",
            "Raider cont",
            "Raider starts",
            "Skulk plan",
            "Cursed Village trashes",
            "Cursed Village plan",
            "Idol trashes",
            "Idol plan",
            "Idol cont",
            "Shepherd plan",
            "Shepherd cont",
            "Pixie trashes",
            "Pixie plan",
            "Pixie cont",
            "Fool trashes",
            "Fool plan",
            "Fool cont",
            "Goat trashes",
            "Goat plan",
            "Goat cont",
            "Lucky Coin plan",
            "Pasture plan",
            "Lost in the Woods trashes",
            "Lost in the Woods starts",
            "Bad Omens plan",
            "Bad Omens cont",
            "Delusion plan",
            "Envy plan",
            "Fear plan",
            "Fear cont",
            "Greed plan",
            "Haunting plan",
            "Haunting cont",
            "Locusts trashes",
            "Locusts plan",
            "Locusts cont",
            "Misery plan",
            "Plague plan",
            "Poverty plan",
            "Poverty cont",
            "War trashes",
            "War plan",
            "War cont",
            "Fishing Village plan",
            "Fishing Village starts",
            "Merchant Ship plan",
            "Merchant Ship starts",
            "Wharf plan",
            "Warehouse cont",
            "Salvager trashes",
            "Salvager plan",
            "Salvager cont",
            "Cutpurse plan",
            "Cutpurse cont",
            "Sea Witch plan",
            "Sea Witch cont",
            "Astrolabe starts",
            "Tactician plan",
            "Tactician cont",
            "Lookout trashes",
            "Lookout cont",
            "Sea Chart cont",
            "Tide Pools plan",
            "Tide Pools starts",
            "Altar trashes",
            "Altar plan",
            "Altar cont",
            "Armory plan",
            "Armory cont",
            "Count trashes",
            "Count plan",
            "Forager trashes",
            "Forager cont",
            "Ironmonger cont",
            "Junk Dealer trashes",
            "Junk Dealer cont",
            "Poor House cont",
            "Sage cont",
            "Scavenger cont",
            "Storeroom plan",
            "Storeroom cont",
            "Vagrant cont",
            "Wandering Minstrel cont",
            "Familiar cont",
            "University plan",
            "University cont",
            "Apprentice trashes",
            "Apprentice plan",
            "Apprentice cont",
            "Transmute plan",
            "Horse plan",
            "Supplies plan",
            "Groom plan",
            "Scrap plan",
            "Hunting Lodge cont",
            "Barge plan",
            "Barge cont",
            "Island plan",
            "Island cont",
            "Native Village plan",
            "Native Village cont",
            "Treasure Map plan",
            "Haven cont",
            "Haven starts",
            "Archive cont",
            "Archive starts",
            "Gear plan",
            "Gear cont",
            "Gear starts",
            "Crypt plan",
            "Crypt cont",
            "Crypt starts",
            "Silver Mine plan",
            "Silver Mine cont",
            "Tools plan",
            "Tools cont",
            "Pilgrim plan",
            "Pilgrim cont",
            "Maroon trashes",
            "Maroon plan",
            "Maroon cont",
            "Swamp Shacks plan",
            "Pendant plan",
            "Crucible plan",
            "Figurine plan",
            "Figurine cont",
            "First Mate plan",
            "First Mate cont",
            "King's Cache plan",
            "King's Cache cont",
            "Rope plan",
            "Rope cont",
            "Longship plan",
            "Longship starts",
            "Enlarge plan",
            "Enlarge cont",
            "Artificer cont",
            "Magpie cont",
            "Trade trashes",
            "Dungeon plan",
            "Dungeon cont",
            "Dungeon starts",
            "Amulet trashes",
            "Amulet plan",
            "Amulet cont",
            "Amulet starts",
            "Guide starts",
            "Transmogrify plan",
            "Distant Lands plan",
            "Miser plan",
            "Miser cont",
            "Oasis cont",
            "Margrave cont",
            "Stables plan",
            "Spice Merchant plan",
            "Wheelwright cont",
            "Witch's Hut plan",
            "Witch's Hut cont",
            "Jack of All Trades trashes",
            "Jack of All Trades cont",
            "Develop trashes",
            "Develop plan",
            "Develop cont",
            "Cartographer cont",
            "Mining Village trashes",
            "Mining Village plan",
            "Mining Village cont",
            "Nomads plan",
            "Border Village plan",
            "Haggler plan",
            "Harem plan",
            "Mill cont",
            "Courtyard plan",
            "Courtyard cont",
            "Shanty Town cont",
            "Baron plan",
            "Baron cont",
            "Trading Post plan",
            "Upgrade trashes",
            "Upgrade cont",
            "Ironworks plan",
            "Ironworks cont",
            "Replace plan",
            "Swindler plan",
            "Wishing Well cont",
            "Steward trashes",
            "Steward plan",
            "Steward cont",
            "Nobles plan",
            "Nobles cont",
            "Minion plan",
            "Minion cont",
            "Torturer plan",
            "Torturer cont",
            "Pawn plan",
            "Pawn cont",
            "Courtier plan",
            "Rats trashes",
            "Rats plan",
            "Rats cont",
            "Squire plan",
            "Squire cont",
            "Hunting Grounds plan",
            "Catacombs plan",
            "Catacombs cont",
            "Market Square plan",
            "Beggar plan",
            "Lost City plan",
            "Port plan",
            "Coin of the Realm plan",
            "Coin of the Realm fires",
            "Royal Blacksmith cont",
            // Beside a card of the same pile that needs as many frames or more, and the base cards.
            "Settlers plan",
            "Settlers cont",
            "Bustling Village plan",
            "Bustling Village cont",
            "Patrician cont",
            "Emporium plan",
            "Humble Castle plan",
            "Crumbling Castle on_gain",
            "Small Castle plan",
            "Haunted Castle on_gain",
            "Opulent Castle plan",
            "Opulent Castle cont",
            "Grand Castle on_gain",
            "Ritual trashes",
            "Salt the Earth trashes",
            "Advance trashes",
            "Legionary plan",
            "Legionary cont",
            "Chariot Race plan",
            "Sacrifice plan",
            "Crown plan",
            "Crown cont",
            "Procession trashes",
            "Procession plan",
            "Procession cont",
            "Crystal Ball trashes",
            "Crystal Ball cont",
            "Specialist plan",
            "Specialist cont",
            "Monument plan",
            "Bank plan",
            "Hoard plan",
            "Watchtower plan",
            "Den of Sin starts",
            "Expand trashes",
            "Expand plan",
            "Expand cont",
            "Bishop trashes",
            "Bishop cont",
            "Rabble plan",
            "Magnate plan",
            "Vault cont",
            "Anvil cont",
            "Forge trashes",
            "Forge plan",
            "King's Court plan",
            "King's Court cont",
            "Shop cont",
            "Hamlet cont",
            "Hunting Party cont",
            "Horn of Plenty plan",
            "Carnival plan",
            "Remake plan",
            "Advisor cont",
            "Jester plan",
            "Jester cont",
            "Soothsayer plan",
            "Soothsayer cont",
            "Town plan",
            "Town cont",
            "Innkeeper plan",
            "Innkeeper cont",
            "Hunter cont",
            "Sentinel plan",
            "Modify plan",
            "Carpenter trashes",
            "Carpenter plan",
            "Carpenter cont",
            "Courier cont",
            "Barbarian plan",
            "Hideout trashes",
            "Hideout cont",
            "Scholar plan",
            "Scholar cont",
            "Seer cont",
            "Old Witch trashes",
            "Old Witch plan",
            "Old Witch cont",
            "Aristocrat plan",
            "Artist plan",
            "Rice Broker plan",
            "Gather cont",
            "Forum cont",
            "Craftsman plan",
            "Craftsman cont",
            "Gold Mine cont",
            "Engineer plan",
            "Inventor plan",
            "Inventor cont",
            "Expedition plan",
            "Mountain Village cont",
            "Quest plan",
            "Quest cont",
            "Raze plan",
            "Scouting Party cont",
            // Events beside the base cards, at most the five frames of Copper's play from "play all".
            "Ride plan",
            "Bargain plan",
            "Bargain cont",
            "Toil plan",
            "Toil cont",
            "Demand plan",
            "Demand cont",
            "Gamble plan",
            "Gamble cont",
            "Desperation plan",
            "Desperation cont",
            "March plan",
            "March cont",
            "Enhance trashes",
            "Enhance plan",
            "Enhance cont",
            "Populate plan",
            "Populate cont",
            "Relic plan",
            "Relic cont",
            "Ducat trashes",
            "Flag Bearer plan",
            "Key starts",
            "Barracks starts",
            "Fair starts",
            "Sewers on_trash",
            "Sewers trashes",
            "Cave Dwellers starts",
            "Rustic Village cont",
            "Poet cont",
            "Kind Emperor starts",
            "Great Leader fires",
            "Acting Troupe trashes",
            "Acting Troupe plan",
            "Plaza cont",
            "Butcher trashes",
            "Butcher plan",
            "Butcher cont",
            "Lackeys plan",
            "Silk Merchant plan",
            "Recruiter trashes",
            "Recruiter plan",
            "Recruiter cont",
            "Sculptor plan",
            "Sculptor cont",
            "Villain plan",
            "Villain cont",
            "Priest trashes",
            "Priest plan",
            "Priest cont",
            "Night Watchman cont",
            "Pouch plan",
            "Tracker trashes",
            "Tracker plan",
            "Tracker cont",
            "Way of the Seal on_gain",
            "Way of the Seal plan",
            "Travelling Fair plan",
            "Tiara cont",
            "Credit plan",
            "Credit cont",
            "Asceticism trashes",
            "Change trashes",
            "Change plan",
            "Change cont",
            "Snake Witch cont",
            "Practice plan",
            "Practice cont",
            "Capital City cont",
            "Galleria plan",
            "Groundskeeper plan",
        ];
        assert_eq!(slack, expected, "the slack values");
    }

    /// The derived stack bound: the deepest kind decides. A kingdom of the base piles alone
    /// reaches 5 (a Treasure played by "play all"), one with Market 7.
    #[test]
    fn the_stack_bound_follows_the_deepest_kind() {
        let bound = |piles: &[&str]| Kingdom::from_names(piles, &[]).expect("runs").stack_bound();
        assert_eq!(bound(&[]), 5);
        assert_eq!(bound(&["Smithy"]), 5);
        assert_eq!(bound(&["Village"]), 5);
        assert_eq!(bound(&["Festival"]), 6);
        assert_eq!(bound(&["Market", "Village"]), 7);
        assert_eq!(bound(&["Poacher"]), 7, "four frames: the draw's shuffle under three more");
        assert_eq!(bound(&["Remodel", "Chapel", "Cellar"]), 5, "their continuations stay within the Treasure's 5");
        assert_eq!(bound(&["Militia"]), 5, "an Attack opens three frames; nothing reacts");
        assert_eq!(bound(&["Moat", "Militia"]), 7, "Moat answers: the window again, a reveal and the mark");
        assert_eq!(bound(&["Merchant"]), 6, "a Silver's window fires Merchant's coin");
        assert_eq!(bound(&["Bandit"]), 6, "the victim's reveal shuffles under the ask and the discard");
        assert_eq!(bound(&["Library", "Sentry"]), 8, "Sentry's five frames over a shuffle");
        assert_eq!(bound(&["Throne Room"]), 5 + 10, "ten copies, a level each");
        assert_eq!(bound(&["Caravan"]), 5, "its next-turn draw over a shuffle reaches a Treasure's five");
        assert_eq!(bound(&["Outpost"]), 6, "three steps, the first running");
        assert_eq!(bound(&["Ratcatcher"]), 6, "three steps, the draw shuffling under two more");
        assert_eq!(bound(&["Band of Misfits"]), 5 + 20, "ten copies, two levels each: its own and its play in place");
        let all = ["Throne Room", "Vassal", "Moat", "Militia", "Market"];
        assert_eq!(bound(&all), 7 + 20, "twenty card players over the deepest play");
    }

    /// The start-of-turn term of the stack bound is reached: Caravan's next-turn draw from an
    /// empty deck pushes the shuffle window over the draw, five frames, which is `START` and
    /// Caravan's `starts`, and the deepest the game goes from P1's Clean-up through P0's start.
    #[test]
    fn caravan_s_draw_at_the_start_of_a_turn_reaches_the_start_term() {
        use crate::selfcheck::kit::{Game, P0 as ME, P1 as THEM};
        let mut g = Game::new(&["Caravan"]);
        g.arrange(ME, &[id::CARAVAN, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::CARAVAN);
        g.next_turn();
        g.arrange(ME, &[id::COPPER; 5], &[], &[], &[id::GOLD]);
        g.arrange(THEM, &[id::COPPER; 5], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.max = crate::frame::Measure::default();
        g.next_turn();
        assert_eq!((g.turn().0, g.count(Loc::Hand(ME), id::GOLD)), (ME, 1), "the draw shuffled the Gold up");
        let caravan = runs(id::CARAVAN).expect("a row");
        assert_eq!(g.max.stack, START + caravan.starts);
        assert_eq!(g.max.stack, 5);
    }

    /// The start-of-turn term reached by a call: Ratcatcher's question, then its trash and the
    /// trash window in its place, above the window again, the Action decision and `SetPhase`:
    /// four frames, `START` and Ratcatcher's `starts`; with Tomb its window again under the
    /// token's step, one more.
    #[test]
    fn ratcatcher_s_call_reaches_the_start_term() {
        use crate::selfcheck::kit::{card, Game, P0 as ME};
        for (landscapes, more) in [(&[][..], 0), (&["Tomb"], 1)] {
            let mut g = Game::traits(&["Ratcatcher"], landscapes, &[]);
            g.to_mat(ME, id::RATCATCHER);
            g.arrange(ME, &[id::COPPER; 5], &[id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[], &[]);
            g.next_turn();
            g.next_turn();
            g.max = crate::frame::Measure::default();
            g.step(card(id::RATCATCHER));
            g.step(card(id::ESTATE));
            let ratcatcher = runs(id::RATCATCHER).expect("a row");
            assert_eq!(g.max.stack, START + ratcatcher.starts + more);
            assert_eq!(g.max.stack, 4 + more);
        }
    }

    /// The pinned bound is one record for the play in progress and each copy's `pins`: a
    /// Throne Room, a Vassal, a Caravan, an Outpost, a Band of Misfits, a Royal Carriage 1. With
    /// every such pile in the kingdom it stays under `IN_PLAY_CAP`.
    #[test]
    fn each_copy_pins_the_records_of_its_row() {
        let pinned = |piles: &[&str]| Kingdom::from_names(piles, &[]).expect("runs").pinned_bound();
        assert_eq!((pinned(&["Throne Room"]), pinned(&["Vassal"]), pinned(&["Caravan"])), (11, 11, 11));
        assert_eq!(pinned(&["Throne Room", "Vassal"]), 21);
        assert_eq!(pinned(&["Band of Misfits"]), 11);
        let all = ["Throne Room", "Vassal", "Caravan", "Outpost", "Band of Misfits"];
        assert_eq!(pinned(&all), 51);
        assert!(pinned(&all) <= IN_PLAY_CAP);
        assert_eq!(pinned(&["Royal Carriage"]), 11);
        let with_rc = ["Throne Room", "Vassal", "Caravan", "Outpost", "Band of Misfits", "Royal Carriage"];
        assert_eq!(pinned(&with_rc), 61);
        assert!(pinned(&with_rc) <= IN_PLAY_CAP);
        assert!(Kingdom::from_names(&with_rc, &[]).expect("names").start(Rules::default(), &mut Rng::new(0)).is_ok());
    }

    /// The full game's worst kingdom under the conservative rule of `tools/cards/capacity.py`
    /// (every copy of a playable card pins a record and plays a card): one card of each of its
    /// eleven largest piles, ten and a bane. `BEYOND` is what the rows below cannot show, as
    /// records and chain levels: a twelfth pile a card or landscape can add, copies past
    /// `kingdom_pile_size` (split piles) and non-Supply cards (Travellers, Rewards,
    /// Horses, Spirits, Loot, Ruins and the rest). `capacity.py --check`, in CI, fails when
    /// data/cards no longer gives these. They give a ceiling: `STACK_CAP` holds it, `IN_PLAY_CAP`
    /// is below it by decision, and `no_legal_kingdom_of_the_accepted_cards_passes_a_capacity`
    /// is the alarm.
    const WORST: [&str; 11] = [
        "Joust",
        "Peasant",
        "Page",
        "Vampire",
        "Urchin",
        "Rats",
        "Hermit",
        "Student",
        "Tracker",
        "Town Crier",
        "Shepherd",
    ];
    const BEYOND: (usize, usize) = (350, 350);

    /// A kingdom of `piles`, unchecked: its cards need not run.
    fn kingdom_of(piles: &[CardId]) -> Kingdom {
        let mut k = Kingdom::EMPTY;
        piles.iter().for_each(|&c| k.add_pile(c, piles.len()).expect("room"));
        k
    }

    /// Conservative rows ahead of `RUNS`: each of `cards` plays cards and pins one record a copy,
    /// and a Command card plays a Supply card where it lies, as Band of Misfits does.
    fn conservative(cards: &[CardId]) -> Vec<Runs> {
        let rows = cards.iter().map(|&c| {
            let r = row(c, 1, 0, 0).pins(1);
            if info(c).types.has(Types::COMMAND) {
                r.in_place()
            } else {
                r
            }
        });
        rows.chain(RUNS.iter().copied()).collect()
    }

    /// The ceiling under the conservative rule, run through the bound functions, is what
    /// `capacity.py` reports (471 records, 478 frames). `STACK_CAP` holds the frames.
    /// `IN_PLAY_CAP` is below the records by decision: a game of the real rows needs far fewer
    /// (`no_legal_kingdom_of_the_accepted_cards_passes_a_capacity`).
    #[test]
    fn the_ceiling_of_the_conservative_rule_is_what_capacity_py_reports() {
        let cards: Vec<CardId> = WORST.iter().map(|n| CardId::by_name(n).expect("a card of data/cards")).collect();
        let (k, table) = (kingdom_of(&cards), conservative(&cards));
        let records = k.pinned_bound_in(&table) + BEYOND.0;
        let frames = k.stack_bound_in(&table, |c| cards.contains(&c)) + BEYOND.1;
        println!("ceiling: {records} records, {frames} frames (caps {IN_PLAY_CAP}, {STACK_CAP})");
        assert_eq!((records, frames), (471, 478), "capacity.py's full-game need");
        assert!(frames <= STACK_CAP, "{frames} frames pass STACK_CAP {STACK_CAP}");
    }

    /// The alarm for `IN_PLAY_CAP` and `STACK_CAP`: no kingdom setup accepts, with the rows of
    /// `RUNS`, can need more records or frames than the caps hold. It reads the rows, so the day
    /// a card unit adds one that puts a legal kingdom over a cap, this fails in CI. The remedy is
    /// two constants, at a measured cost (design document, the capacity of in-play records).
    ///
    /// The records' bound is the worst case, not a sample, because of its shape:
    /// - `pinned_bound` is 1 plus a sum, over the distinct kinds of the kingdom, of the kind's
    ///   `pins` times its copies. A sum over distinct piles is largest on the `PILES` largest
    ///   terms, so the worst kingdom takes the largest terms of the kingdom cards with a row.
    ///   The test checks the sum against `pinned_bound` on that kingdom, and each term against
    ///   a kingdom of that pile alone. The bane is one of the `PILES`. The base cards and the
    ///   Potion have rows of 0 today; this count leaves them out, so a base card that gains pins
    ///   is a later unit's to count. A card with a row that is no pile (outside the Supply) is
    ///   added in full, whatever the kingdom.
    /// - `stack_bound` is the depth of the deepest kind, which grows with the greatest `fires`
    ///   and `starts` of the kinds present, plus a sum over the card players like the one above.
    ///   With the greatest `fires` and `starts` of the whole table, Tomb's windows over every kind
    ///   that trashes (with the deepest own triggers of a trashed and of a gained card), and the
    ///   largest terms of the players. Its trash and gain terms are those of kingdoms it picks, so
    ///   it is not above every kingdom: the kingdoms at the end of the test need more. The test also
    ///   builds the kingdom of every card player, the greatest `fires`, the greatest `starts` and the deepest kind, asks setup for its
    ///   bound and prints it, so the slack is a need some kingdom reaches or a bound just above
    ///   one.
    /// - the landscapes that lengthen a chain are added at their greatest, all at once: with
    ///   Vassal under the Way each Action copy is one level more (`stack_bound_in`), Inheritance
    ///   adds three an Estate (`heir_levels`), Reckless one for each play of its card
    ///   (`again_levels`).
    #[test]
    fn no_legal_kingdom_of_the_accepted_cards_passes_a_capacity() {
        let size =
            |c: CardId| BASE.iter().chain([&POTIONS]).find(|b| b.0 == c).map_or(kingdom_pile_size(c), |b| b.1) as usize;
        let plays = |c: CardId| Impl::of(c).is_some_and(Impl::plays_cards);
        let is_pile = |c: CardId| info(c).class == Class::Kingdom;
        let names = |cards: &[CardId]| cards.iter().map(|c| c.name()).collect::<Vec<_>>();
        let accepted = |cards: &[CardId]| {
            Kingdom::from_names(&piles_of(&names(cards)), &["Tomb", "Sewers"]).expect("the rows of RUNS run")
        };
        // The deepest own triggers, and every card that acts on each gain: their frames add up.
        let deepest_own = |f: fn(&Runs) -> usize| {
            RUNS.iter().filter(|r| is_pile(r.card) && !acts_each_time(r.card)).max_by_key(|r| f(r)).expect("rows").card
        };
        let mut listeners = vec![deepest_own(|r| r.on_trash), deepest_own(|r| r.on_gain)];
        listeners.extend(RUNS.iter().map(|r| r.card).filter(|&c| is_pile(c) && acts_each_time(c)));
        // The widest trash of a hand: the listeners and the piles whose copies have own triggers,
        // then any others; outside the piles, the Way's card, Cursed Gold and Will-o'-Wisp.
        let mut widest: Vec<CardId> = RUNS.iter().filter(|r| is_pile(r.card)).map(|r| r.card).collect();
        widest.sort_by_key(|&c| (!listeners.contains(&c), std::cmp::Reverse(accepted(&[c]).trash_windows(false))));
        let by_width = widest;
        let widest = accepted(&by_width[..PILES]);
        let outside_piles = 10 + 2;
        let trash = |r: &Runs| {
            let in_piles = widest.trash_bound(&RUNS, r);
            in_piles + if r.trashes == HAND { outside_piles } else { 0 }
        };
        // A landscape that listens adds its frames to those of the piles.
        let beside = RUNS.iter().filter(|r| !is_pile(r.card) && acts_each_time(r.card)).map(|r| r.on_gain);
        let gain = accepted(&listeners).gain_bound(&RUNS) + beside.sum::<usize>();

        let mut piles: Vec<(usize, CardId)> =
            RUNS.iter().filter(|r| is_pile(r.card)).map(|r| (r.pins * size(r.card), r.card)).collect();
        piles.sort_by_key(|&(term, c)| (std::cmp::Reverse(term), c));
        for &(term, c) in &piles {
            assert_eq!(accepted(&[c]).pinned_bound(), 1 + term, "{} adds its pins times its copies", c.name());
        }
        let worst: Vec<CardId> = piles.iter().take(PILES).map(|&(_, c)| c).collect();
        let sum: usize = piles.iter().take(PILES).map(|&(term, _)| term).sum();
        assert_eq!(accepted(&worst).pinned_bound(), 1 + sum, "the bound is a sum over the piles");
        let outside: usize = RUNS
            .iter()
            .filter(|r| !is_pile(r.card) && !BASE.iter().any(|b| b.0 == r.card))
            .map(|r| r.pins * size(r.card))
            .sum();
        let records = 1 + sum + outside;
        println!(
            "worst for records: {} and {outside} outside the Supply: {records} of {IN_PLAY_CAP}, slack {}",
            names(&worst).join(", "),
            IN_PLAY_CAP as isize - records as isize
        );
        assert!(
            records <= IN_PLAY_CAP,
            "{records} records pass IN_PLAY_CAP {IN_PLAY_CAP}: {}",
            names(&worst).join(", ")
        );

        let fires = RUNS.iter().map(|r| r.fires).max().unwrap_or(0);
        let starts = |r: &Runs| if r.starts > 0 { r.starts + trash(r) } else { 0 };
        let most = RUNS.iter().map(starts).max().unwrap_or(0);
        let deep = |r: &Runs| stack_bound_of(r, fires, most, trash(r), gain, false);
        let deepest = RUNS.iter().max_by_key(|r| deep(r)).expect("rows");
        let levels = |c: CardId| 1 + runs(c).is_some_and(|r| r.in_place) as usize;
        let mut players: Vec<(usize, CardId)> = RUNS
            .iter()
            .filter(|r| is_pile(r.card) && plays(r.card))
            .map(|r| (levels(r.card) * kingdom_pile_size(r.card) as usize, r.card))
            .collect();
        players.sort_by_key(|&(levels, c)| (std::cmp::Reverse(levels), c));
        let top: Vec<CardId> = players.iter().take(PILES).map(|&(_, c)| c).collect();
        let under = accepted(&top).under_levels(&RUNS);
        let bound = deep(deepest) + players.iter().take(PILES).map(|&(l, _)| l).sum::<usize>() + under;
        let driver =
            |f: &dyn Fn(&Runs) -> usize| RUNS.iter().filter(|r| is_pile(r.card)).max_by_key(|r| f(r)).map(|r| r.card);
        let mut reaching = top.clone();
        for c in
            [driver(&|r| r.fires), driver(&starts), is_pile(deepest.card).then_some(deepest.card)].into_iter().flatten()
        {
            if !reaching.contains(&c) && reaching.len() < PILES {
                reaching.push(c);
            }
        }
        let reached = accepted(&reaching).stack_bound();
        println!(
            "worst for frames: {} deepest kind {}, fires {fires}, starts {most}: bound {bound} of {STACK_CAP}, slack {}; the kingdom {} needs {reached}",
            names(&top).join(", "),
            deepest.card.name(),
            STACK_CAP as isize - bound as isize,
            names(&reaching).join(", ")
        );
        assert!(reached <= bound, "the bound holds the kingdom built from it");
        assert!(bound <= STACK_CAP, "{bound} frames pass STACK_CAP {STACK_CAP}");

        let mut actions: Vec<usize> = RUNS
            .iter()
            .filter(|r| is_pile(r.card) && info(r.card).types.has(Types::ACTION))
            .map(|r| (levels(r.card) + 1) * kingdom_pile_size(r.card) as usize)
            .collect();
        actions.sort_by_key(|&n| std::cmp::Reverse(n));
        let in_place: usize =
            RUNS.iter().filter(|r| r.in_place).map(|r| kingdom_pile_size(r.card) as usize).sum::<usize>();
        let twice = players.iter().map(|&(_, c)| kingdom_pile_size(c) as usize).max().unwrap_or(0) + in_place + ESTATES;
        let chain = |piles: usize| actions.iter().take(piles).sum::<usize>() + 3 * ESTATES + twice;
        // What a card keeps below each play of its own (`Runs::under`), one level more under the Way.
        let kept: usize =
            RUNS.iter().map(|r| r.under * (levels(r.card) + 1) * kingdom_pile_size(r.card) as usize).sum();
        // With Ducat, which is no Action pile, Sewers acts over and over (`Kingdom::sewers_bound`);
        // without it, once.
        // A pile of several kinds takes one of the piles for few frames of one card, so the ceiling
        // is taken both with those piles and without them.
        let shared = |c: CardId| RUNS.iter().any(|r| r.card != c && heading(r.card) == heading(c));
        let with = |ducat: bool, columns: bool| {
            // Ten piles: of a pile of several kinds the widest kind stands for them all.
            let mut piles: Vec<&str> = Vec::new();
            for &c in by_width.iter().filter(|&&c| (ducat || c != id::DUCAT) && (columns || !shared(c))) {
                let pile = heading(c).name();
                if piles.len() < PILES && !piles.contains(&pile) {
                    piles.push(pile);
                }
            }
            let k = Kingdom::from_names(&piles, &["Tomb", "Sewers", "Way of the Mouse"]).expect("runs");
            let k = k.with_mouse("Vassal").expect("a card the Way takes");
            let trash = |r: &Runs| k.trash_bound(&RUNS, r) + if r.trashes == HAND { outside_piles } else { 0 };
            let starts = |r: &Runs| if r.starts > 0 { r.starts + trash(r) } else { 0 };
            let most = RUNS.iter().map(starts).max().unwrap_or(0);
            let gain = k.gain_bound(&RUNS);
            let deepest = RUNS.iter().map(|r| stack_bound_of(r, fires, most, trash(r), gain, true)).max().unwrap_or(0);
            deepest + chain(PILES - usize::from(ducat)) + kept
        };
        let four = [(false, false), (false, true), (true, false), (true, true)].map(|(d, c)| with(d, c));
        println!("ceilings without Ducat and with it, each without and with the piles of several kinds: {four:?}");
        let with = four.into_iter().max().expect("four");
        println!("worst for frames with Vassal under the Way, Inheritance and Reckless: {with} of {STACK_CAP}");
        assert!(with <= STACK_CAP, "{with} frames pass STACK_CAP {STACK_CAP}");

        // The kingdom with the largest bound that a local search over the piles found
        // (docs/design/kernel-extensions.md gives the number).
        let found = [
            "Haggler",
            "Rats",
            "Count",
            "Catacombs",
            "Band of Misfits",
            "Overlord",
            "First Mate",
            "Highway",
            "Ducat",
            "Port",
            "Hunting Grounds",
        ];
        let k = Kingdom::from_names(&found, &["Tomb", "Sewers", "Way of the Mouse", "Inheritance"]).expect("runs");
        let k = k.with_mouse("Vassal").expect("a card the Way takes");
        let reckless = found.iter().filter_map(|p| k.with_trait("Reckless", p).ok().map(|k| (k.stack_bound(), *p)));
        let (need, pile) = reckless.max().expect("an Action pile");
        println!("the largest kingdom found, Reckless on {pile}: {need} of {STACK_CAP}");
        assert!(need <= with, "the ceiling holds it");

        // Kingdoms the ceiling above leaves below itself, so it is no upper bound: it takes its
        // trash and gain terms from kingdoms it picks. Each is the largest a search over the piles
        // found, with `Tomb`, `Sewers`, the Way of the Mouse, `Inheritance` and `Reckless`
        // (docs/design/kernel-extensions.md): Cursed Village beside Catacombs, then Souk beside
        // Bridge, then the same with Cheap Souks.
        let base = ["Tomb", "Sewers", "Way of the Mouse", "Inheritance"];
        let of = |found: [&str; 11], reckless: &str, cheap: bool| {
            let k = Kingdom::from_names(&found, &base).expect("runs");
            let k = k.with_mouse("Vassal").expect("a card the Way takes");
            let k = k.with_trait("Reckless", reckless).expect("an Action pile");
            let k = if cheap { k.with_trait("Cheap", "Souk").expect("a pile that takes the Trait") } else { k };
            k.stack_bound()
        };
        let cursed = [
            "Conclave",
            "Cursed Village",
            "Haggler",
            "Catacombs",
            "Band of Misfits",
            "Overlord",
            "First Mate",
            "Rats",
            "Count",
            "Highway",
            "Port",
        ];
        let souk = [
            "Souk",
            "Cursed Village",
            "Conclave",
            "Catacombs",
            "Band of Misfits",
            "Overlord",
            "First Mate",
            "Haggler",
            "Rats",
            "Count",
            "Bridge",
        ];
        let cheap = [
            "Souk",
            "Cursed Village",
            "Haggler",
            "Catacombs",
            "Hunting Grounds",
            "Overlord",
            "First Mate",
            "Conclave",
            "Band of Misfits",
            "Rats",
            "Count",
        ];
        let needs = [of(cursed, "First Mate", false), of(souk, "Conclave", false), of(cheap, "Conclave", true)];
        println!("kingdoms found with Sewers: Cursed Village, Souk, Cheap Souk need {needs:?} of {STACK_CAP}");
        assert!(needs.iter().all(|&n| n <= STACK_CAP), "setup refuses a legal kingdom: {needs:?} of {STACK_CAP}");
    }

    /// The listeners that act on each gain: their frames over a gain window add up, an own trigger's
    /// double for the marks of the windows it opens, and each has an entry a player. Over a trash
    /// each window of the move has its marks.
    #[test]
    fn the_bounds_of_the_listeners_that_act_each_time() {
        let k = |piles: &[&str]| Kingdom::from_names(piles, &[]).expect("runs");
        let gain = |piles: &[&str]| k(piles).gain_bound(&RUNS);
        let port = gain(&["Port"]);
        assert_eq!([&["Haggler"][..], &["Collection"], &["Haggler", "Hoard", "Collection"]].map(gain), [3, 2, 8]);
        assert_eq!(gain(&["Haggler", "Port"]), 3 + 2 * port);
        let all = k(&["Haggler", "Hoard", "Collection"]);
        assert_eq!((all.each_time_bound(), all.pending_bound()), (3, 6));
        assert_eq!(k(&["Merchant", "Caravan"]).each_time_bound(), 0);
        // A landscape registers as a card does.
        let both = Kingdom::from_names(&["Haggler"], &["Way of the Seal", "Travelling Fair"]).expect("runs");
        assert_eq!((both.each_time_bound(), both.pending_bound(), both.gain_bound(&RUNS)), (3, 6, 3 + 2 + 2));
        let mut table = RUNS;
        table.iter_mut().filter(|r| r.card == id::COLLECTION).for_each(|r| r.on_trash = 2);
        let trash = |k: &Kingdom, t: &[Runs]| k.trash_bound(t, find(t, id::CHAPEL).expect("a row"));
        let chapel = k(&["Chapel", "Collection", "Village"]);
        assert_eq!(trash(&chapel, &RUNS), 0);
        assert_eq!(trash(&chapel, &table), 3 * 2 + 2 + 2, "four windows, the first in the row of Chapel");
        // Setup refuses none of 20,000 kingdoms of pools 58, 63, 64, 72 and 79, nor of all the cards it accepts.
        let pools = [
            (58, &crate::selfcheck::LISTENER_POOL[..]),
            (63, &crate::selfcheck::VILLAGE_POOL),
            (64, &crate::selfcheck::MOVED_POOL),
            (72, &crate::selfcheck::FAVOR_POOL),
            (75, &crate::selfcheck::MOVED_B_POOL),
            (79, &crate::selfcheck::OMEN_POOL),
            (0, &crate::selfcheck::EVERY_CARD),
        ];
        for (n, pool) in pools {
            let (mut rng, mut worst, mut heard) = (Rng::new(n), (0, 0, 0), 0);
            for _ in 0..20_000 {
                let k = crate::selfcheck::random_kingdom_of(&mut rng, pool);
                assert_eq!(k.capacity(), Ok(()), "{k:?}");
                let (stack, pending, each) = (k.stack_bound(), k.pending_bound(), k.each_time_bound());
                worst = (worst.0.max(stack), worst.1.max(pending), worst.2.max(each));
                heard += u32::from(each > 0);
            }
            assert!(heard > 100, "pool {n}: {heard}");
            println!("20,000 kingdoms of pool {n}, {heard} with a listener: none refused; worst (stack, pending, each time) {worst:?}");
        }
    }

    /// Each kind whose trigger stays has a bit of its own in a window's used set, whatever other
    /// kinds are between them. All such cards together fit in it, so no kingdom is refused for it.
    #[test]
    fn each_kind_whose_trigger_stays_has_a_place_of_its_own() {
        const PILES: [&str; 5] = ["Watchtower", "Village", "Moat", "Beggar", "Smithy"];
        assert_eq!(Kingdom::from_names(&PILES, &[]).expect("runs").staying_bound(), 2);
        let s = start(&PILES, 1);
        let staying = s.kinds.slots().filter(|&c| [id::MOAT, id::WATCHTOWER].contains(&s.id(c)));
        assert_eq!(staying.map(|c| s.kinds.staying_place(c)).collect::<Vec<_>>(), [0, 1]);
        let all = (0..crate::ids::CARD_COUNT as u16).filter_map(|i| Impl::of(CardId(i))).filter(|i| i.stays()).count();
        assert!((2..=STAYING_CAP).contains(&all), "{all}");
    }

    /// Way of the Mouse's bounds. Vassal set aside makes every Action copy a level of a chain
    /// (two frames, three for Band of Misfits and Overlord) and pins each; the eleven piles
    /// below are the worst for frames. Any other card set aside adds one level.
    #[test]
    fn the_worst_kingdom_with_the_way_fits() {
        let piles = [
            "Band of Misfits",
            "Overlord",
            "Throne Room",
            "Royal Carriage",
            "Bandit",
            "Sentry",
            "Harbinger",
            "Library",
            "Artisan",
            "Mine",
            "Remodel",
        ];
        let without = Kingdom::from_names(&piles, &[]).expect("runs");
        let with =
            |m: &str| Kingdom::from_names(&piles, &["Way of the Mouse"]).and_then(|k| k.with_mouse(m)).expect("runs");
        let b = |k: &Kingdom| (k.stack_bound(), k.pending_bound(), k.pinned_bound());
        let (vassal, village) = (with("Vassal"), with("Village"));
        println!("way bounds: without {:?}, Village {:?}, Vassal {:?}", b(&without), b(&village), b(&vassal));
        assert_eq!(village.stack_bound(), without.stack_bound() + 1);
        assert_eq!(village.pinned_bound(), without.pinned_bound());
        assert_eq!(vassal.pinned_bound(), 1 + 11 * 10);
        assert!(vassal.stack_bound() <= STACK_CAP && vassal.pinned_bound() <= IN_PLAY_CAP);
        assert!(vassal.pending_bound() <= PENDING_CAP);
    }

    /// Inheritance's bounds on the same piles. With Throne Room in the kingdom the card under a
    /// token can play cards, so each of the 14 Estates can be three levels of a chain (the Estate,
    /// the set-aside card's play, the Way's card's play) and pinned; with no such card, two
    /// levels at the innermost play. Setup refuses none of the kingdoms of pool 35 with the Event,
    /// those with Vassal under the Way included.
    #[test]
    fn inheritance_bounds_and_the_kingdoms_setup_refuses() {
        let piles = [
            "Band of Misfits",
            "Overlord",
            "Throne Room",
            "Royal Carriage",
            "Bandit",
            "Sentry",
            "Harbinger",
            "Library",
            "Artisan",
            "Mine",
            "Remodel",
        ];
        let k = |piles: &[&str], ways: &[&str], m: Option<&str>| {
            let k = Kingdom::from_names(piles, ways).expect("runs");
            m.map_or(Ok(k), |m| k.with_mouse(m)).expect("runs")
        };
        let b = |k: &Kingdom| (k.stack_bound(), k.pending_bound(), k.pinned_bound());
        let without = k(&piles, &[], None);
        let event = k(&piles, &["Inheritance"], None);
        let village = k(&piles, &["Way of the Mouse", "Inheritance"], Some("Village"));
        let vassal = k(&piles, &["Way of the Mouse", "Inheritance"], Some("Vassal"));
        println!(
            "inheritance bounds: without {:?}, the Event {:?}, Way with Village {:?}, Way with Vassal {:?}",
            b(&without),
            b(&event),
            b(&village),
            b(&vassal)
        );
        assert_eq!(event.stack_bound(), without.stack_bound() + 3 * ESTATES);
        assert_eq!(event.pinned_bound(), without.pinned_bound() + ESTATES);
        assert_eq!(event.capacity(), Ok(()));
        assert_eq!(village.capacity(), Ok(()));
        assert_eq!(vassal.capacity(), Ok(()));
        assert!(vassal.start(Rules::default(), &mut Rng::new(1)).is_ok());
        let quiet = k(&["Village", "Smithy", "Market"], &["Inheritance"], None);
        assert_eq!(quiet.stack_bound(), k(&["Village", "Smithy", "Market"], &[], None).stack_bound() + 2);
        // Kingdoms of the self-check's pool 35, each with the Event added.
        let mut rng = Rng::new(35);
        let (mut drawn, mut worst) = (0, 0);
        for _ in 0..20_000 {
            let mut d = crate::selfcheck::random_kingdom_of(&mut rng, &crate::selfcheck::WAY_POOL);
            if d.has_inheritance() {
                continue;
            }
            d = d.with_landscape("Inheritance").expect("runs");
            drawn += 1;
            assert_eq!(d.capacity(), Ok(()), "{d:?}");
            worst = worst.max(d.stack_bound());
        }
        println!("pool 35 kingdoms with the Event: {drawn}, none refused; worst stack bound {worst}");
    }

    /// Pool 56's kingdoms with every Event of the pool they have room for.
    #[test]
    fn no_kingdom_of_pool_56_is_refused_for_an_event() {
        let mut rng = Rng::new(56);
        let (mut refused, mut full, mut worst) = (0, 0, 0);
        for _ in 0..20_000 {
            let mut d = crate::selfcheck::random_kingdom_of(&mut rng, &crate::selfcheck::RENAISSANCE_RISING_POOL);
            for event in ["Amass", "Gather", "Sea Trade"] {
                let id = CardId::by_name(event).expect("an Event");
                if !d.landscapes.as_slice().contains(&id) {
                    match d.clone().with_landscape(event) {
                        Ok(with) => d = with,
                        Err(_) => full += 1,
                    }
                }
            }
            refused += u32::from(d.capacity().is_err());
            worst = worst.max(d.stack_bound());
        }
        println!("pool 56: {refused} of 20000 refused, {full} Events with no room; worst stack bound {worst}");
        assert_eq!(refused, 0);
    }

    /// Reckless's bounds: one more frame for each level of a chain that can be a play of its
    /// card, and nothing pending or pinned. On a card that plays none, one more under its own
    /// frames, which sets the bound only when that card is the deepest kind. Cheap changes a bound
    /// only by letting a card of 5 coins lie under the Estate token.
    #[test]
    fn trait_bounds_and_the_kingdoms_setup_refuses() {
        let piles = ["Band of Misfits", "Overlord", "Throne Room", "Vassal", "Royal Carriage", "Smithy", "Bandit"];
        let k = |on: &[(&str, &str)], ways: &[&str]| {
            let k = Kingdom::from_names(&piles, ways).expect("runs");
            on.iter().fold(k, |k, (t, pile)| k.with_trait(t, pile).expect("takes it"))
        };
        let b = |k: &Kingdom| (k.stack_bound(), k.pending_bound(), k.pinned_bound());
        let (stack, pending, pinned) = b(&k(&[], &[]));
        let (event, ..) = b(&k(&[], &["Inheritance"]));
        for (pile, more) in [
            // Its own ten copies, and the ten of each card that plays it where it lies.
            ("Throne Room", 30),
            // One more: Vassal is this kingdom's deepest kind, whose own frames get one too.
            ("Vassal", 31),
            // A Command: nothing plays it where it lies.
            ("Band of Misfits", 10),
            ("Overlord", 10),
            // Its instructions play nothing, only its call does: a bound above the need.
            ("Royal Carriage", 30),
            ("Smithy", 0),
        ] {
            let on = [("Reckless", pile)];
            assert_eq!(b(&k(&on, &[])), (stack + more, pending, pinned), "{pile}");
            let heirs = if ["Throne Room", "Vassal"].contains(&pile) { ESTATES } else { 0 };
            assert_eq!(b(&k(&on, &["Inheritance"])).0, event + more + heirs, "{pile} with the Event");
            assert_eq!(b(&k(&[("Cheap", pile)], &[])), (stack, pending, pinned), "Cheap on {pile}");
        }

        let mut rng = Rng::new(36);
        let mut worst = 0;
        for _ in 0..20_000 {
            let base = crate::selfcheck::random_kingdom_of(&mut rng, &crate::selfcheck::EVENT_POOL);
            let mut takers: Vec<CardId> =
                base.piles.as_slice().iter().copied().filter(|&c| base.takes_trait(c)).collect();
            let mut draw = || takers.swap_remove(rng.below(takers.len() as u32) as usize).name();
            let (cheap, reckless) = (("Cheap", draw()), ("Reckless", draw()));
            for on in [&[cheap][..], &[reckless], &[cheap, reckless]] {
                let k = on.iter().fold(base, |k, (t, pile)| k.with_trait(t, pile).expect("takes it"));
                assert_eq!(k.capacity(), Ok(()), "{k:?}");
                worst = worst.max(k.stack_bound());
            }
        }
        println!("20,000 kingdoms of pool 35 with Cheap, Reckless, both: none refused; worst stack bound {worst}");
    }

    /// Tomb's bound: a window under each card's step, for the cards one instruction trashes, less
    /// the one the continuation already counts, and nothing pending or pinned. It sets the bound
    /// of a kingdom whose deepest row trashes several (Chapel), and is slack under a chain of
    /// card players. Setup refuses none of pool 36's kingdoms with Tomb or Pooka added.
    #[test]
    fn tomb_and_pooka_bounds_and_the_kingdoms_setup_refuses() {
        let b = |piles: &[&str], landscapes: &[&str]| {
            let k = Kingdom::from_names(piles, landscapes).expect("runs");
            (k.stack_bound(), k.pending_bound(), k.pinned_bound())
        };
        for (piles, plain, tomb) in
            [(&["Village"][..], 5, 5), (&["Mine"], 5, 5), (&["Chapel"], 5, 7), (&["Throne Room", "Smithy"], 15, 15)]
        {
            let ((stack, pending, pinned), with) = (b(piles, &[]), b(piles, &["Tomb"]));
            assert_eq!((stack, with), (plain, (tomb, pending, pinned)), "{piles:?}");
        }

        let mut rng = Rng::new(37);
        let mut worst = 0;
        for _ in 0..20_000 {
            let base = crate::selfcheck::random_kingdom_of(&mut rng, &crate::selfcheck::TRAIT_POOL);
            assert_eq!(base.capacity(), Ok(()));
            let free = (0..base.piles.len())
                .find(|&i| base.traits.as_slice().iter().all(|&(p, _)| p != base.piles.as_slice()[i]));
            let free = free.expect("two Traits, ten piles");
            for (tomb, pooka) in [(true, false), (false, true), (true, true)] {
                let mut k = base;
                if pooka {
                    k.set_pile(free, id::POOKA);
                }
                if tomb {
                    k.landscapes.push(id::TOMB);
                }
                assert_eq!(k.capacity(), Ok(()), "{k:?}");
                worst = worst.max(k.stack_bound());
            }
        }
        println!("20,000 kingdoms of pool 36 with Tomb, Pooka, both: none refused; worst stack bound {worst}");
    }

    /// The draw leaves no Way out, so a bound that takes a pool 49 kingdom past a capacity fails
    /// here.
    #[test]
    fn every_kingdom_the_self_check_draws_from_the_plunder_pool_is_accepted() {
        let mut rng = Rng::new(49);
        for _ in 0..20_000 {
            let k = crate::selfcheck::random_kingdom_of(&mut rng, &crate::selfcheck::PLUNDER_POOL);
            assert_eq!(k.capacity(), Ok(()), "{k:?}");
        }
    }

    /// Druid's bounds: Will-o'-Wisp's five frames are three more than a Village's, and each player can
    /// hold the pending entry of The River's Gift, whose receipts share it. Setup refuses none of
    /// pool 37's kingdoms with Druid added.
    #[test]
    fn druid_bounds_and_the_kingdoms_setup_refuses() {
        let b = |piles: &[&str]| {
            let k = Kingdom::from_names(piles, &[]).expect("runs");
            (k.stack_bound(), k.pending_bound(), k.pinned_bound())
        };
        let (plain, druid) = (b(&["Village"]), b(&["Village", "Druid"]));
        println!("Village {plain:?}, with Druid {druid:?}");
        assert_eq!((druid.0 - plain.0, druid.1 - plain.1, druid.2 - plain.2), (3, 2, 0));

        let mut rng = Rng::new(38);
        let mut worst = 0;
        for _ in 0..20_000 {
            let mut k = crate::selfcheck::random_kingdom_of(&mut rng, &crate::selfcheck::TOMB_POOL);
            assert_eq!(k.capacity(), Ok(()));
            let free =
                (0..k.piles.len()).find(|&i| k.traits.as_slice().iter().all(|&(p, _)| p != k.piles.as_slice()[i]));
            k.set_pile(free.expect("two Traits, ten piles"), id::DRUID);
            assert_eq!(k.capacity(), Ok(()), "{k:?}");
            worst = worst.max(k.stack_bound());
        }
        println!("20,000 kingdoms of pool 37 with Druid: none refused; worst stack bound {worst}");
    }

    /// Werewolf's bounds. A Hex's frames are under one more than a card's own, the step that puts it
    /// on the discard pile, and no State adds a pending entry or a pinned record. Setup refuses no
    /// kingdom that Werewolf joins, among those of pool 38 that it accepts.
    #[test]
    fn werewolf_bounds_and_the_kingdoms_setup_refuses() {
        let b = |piles: &[&str]| {
            let k = Kingdom::from_names(piles, &[]).expect("runs");
            (k.stack_bound(), k.pending_bound(), k.pinned_bound())
        };
        let (plain, wolf) = (b(&["Village"]), b(&["Village", "Werewolf"]));
        println!("Village {plain:?}, with Werewolf {wolf:?}");
        assert_eq!((wolf.0 - plain.0, wolf.1 - plain.1, wolf.2 - plain.2), (2, 0, 0));

        let names = |l: &[CardId]| l.iter().map(|c| c.name()).collect::<Vec<_>>();
        let mut rng = Rng::new(39);
        let (mut refused, mut worst) = (0u32, 0);
        let mut why = std::collections::BTreeMap::new();
        for _ in 0..20_000 {
            let mut k = crate::selfcheck::random_kingdom_of(&mut rng, &crate::selfcheck::DRUID_POOL);
            assert_eq!(k.capacity(), Ok(()));
            let free = (0..k.piles.len()).rfind(|&i| {
                let pile = k.piles.as_slice()[i];
                pile != id::DRUID && k.traits.as_slice().iter().all(|&(p, _)| p != pile)
            });
            k.set_pile(free.expect("two Traits, ten piles"), id::WEREWOLF);
            match k.capacity() {
                Ok(()) => worst = worst.max(k.stack_bound()),
                Err(e) => {
                    refused += 1;
                    let key = (names(k.landscapes.as_slice()).join("+"), k.mouse.map(CardId::name), format!("{e:?}"));
                    *why.entry(key).or_insert(0) += 1;
                }
            }
        }
        println!("20,000 kingdoms of pool 38 with Werewolf: refused {refused}; worst accepted stack bound {worst}");
        println!("refused by: {why:?}");
        assert_eq!(refused, 0, "{why:?}");
    }

    /// Setup accepts every kingdom the self-check draws from pool 50.
    #[test]
    fn no_drawn_kingdom_of_pool_50_passes_a_capacity() {
        let mut rng = Rng::new(50);
        let mut worst = 0;
        for _ in 0..20_000 {
            let k = crate::selfcheck::random_kingdom_of(&mut rng, &crate::selfcheck::NOCTURNE_POOL);
            assert_eq!(k.capacity(), Ok(()));
            worst = worst.max(k.stack_bound());
        }
        println!("20,000 kingdoms of pool 50: none refused; worst stack bound {worst}");
    }

    /// Setup accepts every kingdom the self-check draws from pool 45.
    #[test]
    fn no_drawn_kingdom_of_pool_45_passes_a_capacity() {
        let mut rng = Rng::new(45);
        let mut worst = 0;
        for _ in 0..20_000 {
            let k = crate::selfcheck::random_kingdom_of(&mut rng, &crate::selfcheck::EMPIRES_POOL);
            assert_eq!(k.capacity(), Ok(()));
            worst = worst.max(k.stack_bound());
        }
        println!("20,000 kingdoms of pool 45: none refused; worst stack bound {worst}");
    }

    /// Setup accepts every kingdom the self-check draws from pool 59.
    #[test]
    fn no_drawn_kingdom_of_pool_59_passes_a_capacity() {
        let mut rng = Rng::new(59);
        let mut worst = (0, 0, 0);
        for _ in 0..20_000 {
            let k = crate::selfcheck::random_kingdom_of(&mut rng, &crate::selfcheck::TOKEN_POOL);
            assert_eq!(k.capacity(), Ok(()));
            worst = (worst.0.max(k.stack_bound()), worst.1.max(k.pending_bound()), worst.2.max(k.pinned_bound()));
        }
        println!("20,000 kingdoms of pool 59: none refused; worst stack, pending and pinned bounds {worst:?}");
    }

    /// The Menagerie cards' bounds beside a Village, and the kingdoms of pool 47 setup refuses
    /// out of 20,000, by the reason. A Barge waits for its next turn; a Scrap trashes.
    #[test]
    fn menagerie_bounds_and_the_kingdoms_setup_refuses() {
        let b = |piles: &[&str]| {
            let k = Kingdom::from_names(piles, &[]).expect("runs");
            (k.stack_bound(), k.pending_bound(), k.pinned_bound())
        };
        let plain = b(&["Village"]);
        println!("Village {plain:?}");
        for card in ["Supplies", "Groom", "Scrap", "Hunting Lodge", "Paddock", "Barge"] {
            println!("with {card} {:?}", b(&["Village", card]));
        }
        assert_eq!(b(&["Village", "Barge"]).1 - plain.1, 2, "a put-off Barge of each player");

        let mut rng = Rng::new(47);
        let (mut refused, mut worst) = (0u32, (0, 0, 0));
        let mut why = std::collections::BTreeMap::new();
        for _ in 0..20_000 {
            let k = crate::selfcheck::random_kingdom_of(&mut rng, &crate::selfcheck::MENAGERIE_POOL);
            match k.capacity() {
                Ok(()) => {
                    worst =
                        (worst.0.max(k.stack_bound()), worst.1.max(k.pending_bound()), worst.2.max(k.pinned_bound()))
                }
                Err(e) => {
                    refused += 1;
                    *why.entry(format!("{e:?}")).or_insert(0) += 1;
                }
            }
        }
        println!("20,000 kingdoms of pool 47: refused {refused}; worst accepted bounds {worst:?}");
        println!("refused by: {why:?}");
        assert!(refused * 20 < 20_000, "{refused}");
    }

    /// The bounds with each Way of pool 62, and how many kingdoms of pool 58 setup refuses with
    /// it: only the two that send the card back are ever refused.
    #[test]
    fn plain_way_bounds_and_the_kingdoms_setup_refuses() {
        use crate::selfcheck::{LISTENER_POOL, WAYS_B};
        for way in WAYS_B {
            let k = Kingdom::from_names(&["Village"], &[way]).expect("runs");
            println!("Village with {way}: {:?}", (k.stack_bound(), k.pending_bound(), k.pinned_bound()));
        }
        let mut rng = Rng::new(62);
        let (mut drawn, mut refused, mut worst) = (0u32, [0u32; 7], (0, 0, 0));
        for _ in 0..20_000 {
            let k = crate::selfcheck::random_kingdom_of(&mut rng, &LISTENER_POOL);
            if k.ways().next().is_some() {
                continue;
            }
            drawn += 1;
            for (i, way) in WAYS_B.into_iter().enumerate() {
                match k.clone().with_landscape(way).and_then(|k| k.capacity().map(|()| k)) {
                    Ok(k) => {
                        worst = (
                            worst.0.max(k.stack_bound()),
                            worst.1.max(k.pending_bound()),
                            worst.2.max(k.pinned_bound()),
                        )
                    }
                    Err(e) => {
                        assert!(["Way of the Butterfly", "Way of the Horse"].contains(&way), "{way}: {e:?}");
                        refused[i] += 1;
                    }
                }
            }
        }
        println!("{drawn} kingdoms of pool 58 with no Way: refused {refused:?} of {WAYS_B:?}; worst {worst:?}");
    }

    /// `TRASH_GAINS` holds every card that hears a trash, and each one is trashed here, or hears a
    /// Copper trashed, and gains only what its entry allows: a Ducat where it is on offer. It draws as
    /// many cards as its entry in `TRASH_DRAWS` says, none without one.
    #[test]
    fn every_card_that_hears_a_trash_says_what_it_gains() {
        use crate::decision::Choice;
        use crate::selfcheck::kit::{card, Game};
        let hears = |c: CardId| {
            let imp = Impl::of(c);
            let mut all = (0..).map_while(|i| imp.and_then(|imp| imp.trigger(i)));
            all.any(|t| t.when == When::Trash)
        };
        for r in RUNS.iter().filter(|r| r.on_trash > 0 || hears(r.card)) {
            let c = r.card;
            let entry = TRASH_GAINS.iter().find(|e| e.0 == c);
            let &(_, gains) = entry.unwrap_or_else(|| panic!("{} hears a trash: add it to TRASH_GAINS", c.name()));
            let landscape = info(c).class == Class::Landscape;
            let mut piles = vec!["Chapel", "Ducat", "Witch"];
            piles.extend((!landscape).then(|| c.name()));
            let on: Vec<&str> = landscape.then(|| c.name()).into_iter().collect();
            let (mut gained, mut drawn) = (Vec::new(), 0);
            // The card itself is trashed, then a Copper with the card in hand.
            for target in [Some(c).filter(|_| !landscape), Some(id::COPPER)].into_iter().flatten() {
                let mut g = Game::traits(&piles_of(&piles), &on, &[]);
                let held = (!landscape).then_some(c);
                let hand: Vec<CardId> = [id::CHAPEL, id::COPPER, id::COPPER].into_iter().chain(held).collect();
                g.arrange(P0, &hand, &[id::COPPER; 8], &[], &[]);
                if c == id::SEWERS {
                    g.own(P0, c);
                }
                let left = |g: &Game| g.s.kinds.slots().map(|k| g.s.count(Loc::Supply, k)).collect::<Vec<_>>();
                g.action_phase();
                let (before, deck) = (left(&g), g.size(Loc::Deck(P0)));
                g.play(id::CHAPEL);
                g.step(card(target));
                // A window asks under the Action phase too: with no Action left, the Buy phase
                // is the end of the play.
                while let Some((_, by, _)) = g.asks() {
                    if matches!(by, Asker::Turn(p) if p != Phase::Action) {
                        break;
                    }
                    let legal = g.legal();
                    let picks = legal.iter().copied().filter(|&c| c != Choice::Stop);
                    let pick = match by {
                        Asker::Card(id::CHAPEL) => Choice::Stop,
                        _ if legal.contains(&card(id::DUCAT)) => card(id::DUCAT),
                        _ => picks.chain([Choice::Stop]).next().expect("a choice"),
                    };
                    g.step(pick);
                }
                let slots = g.s.kinds.slots().zip(before).zip(left(&g));
                gained.extend(slots.filter(|((_, had), has)| has < had).map(|((k, _), _)| g.s.id(k)));
                drawn = drawn.max(deck - g.size(Loc::Deck(P0)));
            }
            let says = TRASH_DRAWS.iter().find(|d| d.0 == c).map_or(0, |d| d.1);
            assert_eq!(usize::from(drawn), says, "{} draws: say so in TRASH_DRAWS", c.name());
            for &d in &gained {
                assert!(gains.is_some_and(|may| may(d)), "{} gains {}: say so in TRASH_GAINS", c.name(), d.name());
            }
            assert_eq!(gains.is_some(), !gained.is_empty(), "{}: its entry and what it did", c.name());
        }
    }

    /// Each play with a group of its own is an effect of its own, as many as the copies can be
    /// played at once, and its cards wait: Gear two a play, an Archive two after its first, Crypt
    /// every Treasure. The worst kingdom fits, so setup refuses none for its groups.
    #[test]
    fn share_bounds_and_the_worst_kingdom() {
        let bound = |piles: &[&str]| Kingdom::from_names(piles, &[]).expect("a kingdom").shares_bound();
        assert_eq!(bound(&["Caravan"]), 10);
        assert_eq!(bound(&["Caravan", "Throne Room"]), 20);
        assert_eq!(bound(&["Caravan", "Throne Room", "Royal Carriage"]), 30);
        assert_eq!(bound(&["Swamp Hag", "Throne Room", "Royal Carriage"]), 60);
        assert_eq!(bound(&["Haven", "King's Court"]), 30);
        assert_eq!([bound(&["Astrolabe", "Throne Room"]), bound(&["Astrolabe", "Crown"])], [10, 20]);
        // The kinds with the highest bounds beside the cards that repeat them, as many as a kingdom takes.
        let kinds = RUNS.iter().map(|r| r.card).filter(|&c| info(c).class == Class::Kingdom && heading(c) == c);
        let mut kinds: Vec<(usize, &str)> =
            kinds.filter(|&c| c != id::KINGS_COURT).map(|c| (bound(&[c.name(), "King's Court"]), c.name())).collect();
        kinds.sort_unstable();
        kinds.reverse();
        let worst = |first: &[&'static str]| {
            let mut piles = first.to_vec();
            for &(_, c) in &kinds {
                if piles.len() < PILES && !piles.contains(&c) {
                    piles.push(c);
                }
            }
            let k = Kingdom::from_names(&piles, &[]).expect("a kingdom");
            let k = if k.has(id::HAVEN) { k.with_trait("Reckless", "Haven").expect("on an Action") } else { k };
            (k.shares_bound(), piles)
        };
        let worst = [
            &["King's Court", "Royal Carriage", "Haven"][..],
            &["King's Court", "Haven"],
            &["Crown", "Royal Carriage", "Haven"],
        ]
        .map(worst);
        println!("{worst:?}");
        assert_eq!(worst.iter().map(|w| w.0).max(), Some(SHARES_CAP));
    }

    #[test]
    fn group_bounds_and_the_worst_kingdom() {
        let b = |k: &Kingdom| (k.groups_bound(), k.waiting_bound());
        let k = |piles: &[&str]| Kingdom::from_names(piles, &[]).expect("runs");
        assert_eq!(b(&k(&["Gear"])), (10, 20));
        assert_eq!(b(&k(&["Archive"])), (10, 21));
        assert_eq!(b(&k(&["Gear", "Throne Room"])), (20, 40));
        assert_eq!(b(&k(&["Archive", "Throne Room", "Royal Carriage"])), (30, 61));
        assert_eq!(b(&k(&["Crypt"])), (10, 60 + 40 + 30));
        assert_eq!(k(&["Gear", "Archive", "Crypt"]).pending_bound(), 0, "no entry that merges");
        let worst = |r: &str| {
            let piles = ["King's Court", "Royal Carriage", "Gear", "Archive", "Crypt"];
            Kingdom::from_names(&piles, &["Reckless"]).and_then(|k| k.with_trait("Reckless", r)).expect("runs")
        };
        assert_eq!(["Gear", "Archive"].map(|r| worst(r).groups_bound()), [GROUPS_CAP; 2]);
        for by in ["Throne Room", "Crown", "Specialist"] {
            assert_eq!(k(&["Gear", by]).groups_bound(), 20, "{by}");
        }
        for by in ["King's Cache", "Crown", "Specialist"] {
            assert_eq!(k(&["Crypt", by]).groups_bound(), 10, "a Night card is not repeated by {by}");
        }
        // The most cards a search found: the largest piles, Potion costs, the Horses, the Wisps,
        // the Goats, the Cursed Gold and the Ruins beside them.
        let piles =
            ["King's Court", "Supplies", "Archive", "Crypt", "Gear", "Pixie", "Rats", "Pooka", "Cultist", "Possession"];
        let most =
            Kingdom::from_names(&piles, &["Reckless"]).and_then(|k| k.with_trait("Reckless", "Gear")).expect("runs");
        println!("the most cards that wait set aside: {} in {:?}", most.waiting_bound(), piles);
        assert_eq!((most.waiting_bound(), most.capacity()), (WAITING_CAP, Ok(())));
        for (n, pool) in [(60, &crate::selfcheck::GROUP_POOL[..]), (0, &crate::selfcheck::EVERY_CARD)] {
            let (mut rng, mut most) = (Rng::new(9 + n), (0, 0, 0));
            for _ in 0..20_000 {
                let k = crate::selfcheck::random_kingdom_of(&mut rng, pool);
                assert_eq!(k.capacity(), Ok(()), "{k:?}");
                most = (most.0.max(k.pending_bound()), most.1.max(k.groups_bound()), most.2.max(k.waiting_bound()));
            }
            println!("20,000 kingdoms of pool {n}: none refused; worst (pending, groups, waiting) {most:?}");
        }
    }

    /// What `moved_bound` rests on: of the cards that hear a card of another kind gained, trashed or
    /// discarded, none draws or discards for a Gold but the Market Square, which discards itself, and
    /// Sewers by way of the Rats it trashes. A
    /// card that comes later and does lets a Market Square return to the hand inside the windows
    /// its first copies opened, and has to be counted there before it is added here.
    #[test]
    fn nothing_that_hears_a_gold_draws_or_discards() {
        // Watchtower and Trappers' Lodge move the card. Tomb gives a token. Haggler hears a card bought, Hoard and
        // Groundskeeper a Victory card, Collection an Action, Galleria a card of 3 or 4. Priest gives coins. Sewers draws nothing itself, but the Rats it trashes from the
        // hand does, which `moved_bound` counts a level each. Swamp Hag gives a Curse for a card bought.
        // Growth brings a Treasure, and no Treasure draws or discards as it is gained.
        let known = [
            id::GROWTH,
            id::MARKET_SQUARE,
            id::WATCHTOWER,
            id::TOMB,
            id::HAGGLER,
            id::HOARD,
            id::COLLECTION,
            id::SEWERS,
            id::TRAPPERS_LODGE,
            id::GALLERIA,
            id::GROUNDSKEEPER,
            id::PRIEST,
            id::SWAMP_HAG,
        ];
        // These four only put the gained card on the deck.
        let onto = [id::TRACKER, id::WAY_OF_THE_SEAL, id::TRAVELLING_FAIR, id::TIARA];
        let moves = [When::Gain, When::Trash, When::Discard];
        let hears = |c: CardId| {
            let others = |imp: Impl| {
                (0..).map_while(|i| imp.trigger(i)).any(|t| moves.contains(&t.when) && t.live != Live::Moved)
            };
            Impl::of(c).is_some_and(others) || acts_each_time(c)
        };
        let sorted = |cards: Vec<CardId>| {
            let mut names: Vec<&str> = cards.into_iter().map(CardId::name).collect();
            names.sort_unstable();
            names
        };
        let found = (0..crate::CARD_COUNT as u16).map(CardId).filter(|&c| hears(c)).collect();
        assert_eq!(sorted(found), sorted([&known[..], &onto].concat()));
        for when in moves {
            assert!(!has_own_trigger(id::GOLD, when));
        }
        let treasures = (0..crate::CARD_COUNT as u16).map(CardId).filter(|&c| info(c).types.has(Types::TREASURE));
        let own = treasures.filter(|&c| Impl::of(c).is_some() && has_own_trigger(c, When::Gain));
        assert_eq!(
            sorted(own.collect()),
            ["Ducat", "Spices"],
            "Ducat trashes a Copper from the hand, Spices gives Coffers"
        );
    }

    /// Every card with a trigger of its own gain, by what `growth_bound` holds of it. A card that comes
    /// later and gains one as dear or dearer starts Growth's chain anew: it needs a term there. None draws
    /// for the player who gains it: one that does brings Market Squares back (`Kingdom::squares`).
    #[test]
    fn every_card_that_acts_as_it_is_gained_is_judged_for_growth() {
        let anew = [
            id::SKULK,
            id::CRUMBLING_CASTLE,
            id::HAUNTED_CASTLE,
            id::SPRAWLING_CASTLE,
            id::PORT,
            id::EXPERIMENT,
            id::CURSED_VILLAGE,
            id::FARMLAND,
        ];
        let trashes = [id::DUCAT, id::SOUK];
        // A Border Village's card is cheaper: a link of the chain (`links_from`). The others gain nothing.
        let nothing_dearer = [
            id::BORDER_VILLAGE,
            id::EMPORIUM,
            id::FLAG_BEARER,
            id::FORUM,
            id::GRAND_CASTLE,
            id::INN,
            id::LOST_CITY,
            id::NOMADS,
            id::LACKEYS,
            id::SPICES,
            id::SILK_MERCHANT,
        ];
        let own = |c: &CardId| Impl::of(*c).is_some() && has_own_trigger(*c, When::Gain);
        let mut found: Vec<&str> = (0..crate::CARD_COUNT as u16).map(CardId).filter(own).map(CardId::name).collect();
        let known = anew.iter().chain(&trashes).chain(&nothing_dearer).map(|c| c.name());
        let mut known: Vec<&str> = known.collect();
        found.sort_unstable();
        known.sort_unstable();
        assert_eq!(found, known);
        for name in found {
            let mut g = crate::selfcheck::kit::Game::new(&piles_of(&["Village", name]));
            let hand = [id::ESTATE, id::COPPER, id::COPPER];
            g.arrange(P0, &hand, &[id::COPPER; 8], &[], &[id::VILLAGE]);
            g.action_phase();
            let c = CardId::by_name(name).expect("a card");
            let mut watched = crate::view::Watched { inner: Rng::new(1), journal: Default::default() };
            g.gain_in_turn(c, &[P0], &mut watched);
            let mut logs = vec![watched.journal.in_order_seen_by(P0)];
            while g.asks().is_some_and(|(_, by, step)| !matches!((by, step), (Asker::Turn(_), 0))) {
                let c = g.legal()[0];
                logs.push(g.logged(c));
            }
            let draws = |e: &crate::view::Entry| {
                use crate::view::{Entry, Verb};
                matches!(e, Entry::Moved { player: P0, verb: Verb::Draw, count: 1.., .. })
            };
            assert!(!logs.iter().flatten().any(draws), "{name} draws as it is gained");
        }
    }

    /// The Hexes `growth_bound` counts below another gain: each is received over a deck and a hand that
    /// give it something to do, also when costs are lower, and what leaves the Supply or reaches the trash shows it.
    #[test]
    fn the_hexes_that_lead_to_a_gain() {
        use crate::selfcheck::kit::Game;
        let leads = |hex: CardId, pile: &str, cheaper: u8, top: &[CardId]| {
            let mut g = Game::new(&["Cursed Village", "Tunnel", "Village"]);
            let own = CardId::by_name(pile).expect("a card");
            g.arrange(P0, &[own, own, id::VILLAGE, id::SILVER, id::COPPER, id::ESTATE], top, &[], &[]);
            g.action_phase();
            g.s.turn.cheaper = cheaper;
            g.set_hexes(&[hex]);
            let sizes = |g: &Game| (g.size(Loc::Supply), g.size(Loc::Trash), g.count(Loc::Supply, id::GOLD));
            let before = sizes(&g);
            g.run_steps(&[crate::turn::Step::ReceiveHex { player: P0, hex: None }]);
            while g.asks().is_some_and(|(_, by, step)| !matches!((by, step), (Asker::Turn(_), 0))) {
                let legal = g.legal();
                let own = crate::decision::Choice::Card(own);
                g.step(if legal.contains(&own) { own } else { legal[0] });
            }
            let after = sizes(&g);
            (after.0 < before.0 || after.1 > before.1, after.2 < before.2)
        };
        let tops: [&[CardId]; 3] = [
            &[id::SILVER, id::COPPER, id::COPPER, id::COPPER],
            &[id::TUNNEL, id::VILLAGE, id::GOLD, id::GOLD],
            &[id::GOLD, id::TUNNEL, id::GOLD, id::GOLD],
        ];
        let some = |hex: CardId, pile: &str| {
            let seen = tops.iter().flat_map(|top| [0, 1].map(|cheaper| leads(hex, pile, cheaper, top)));
            seen.fold((false, false), |a, b| (a.0 || b.0, a.1 || b.1))
        };
        let of = |f: &dyn Fn(CardId) -> bool| HEXES.into_iter().filter(|&h| f(h)).map(CardId::name).collect::<Vec<_>>();
        let gains = |hex| leads(hex, "Village", 0, tops[0]).0;
        assert_eq!(of(&gains).len(), LEADING_HEXES, "{:?}", of(&gains));
        assert_eq!(of(&|hex| some(hex, "Tunnel").1).len(), DISCARDING_HEXES, "{:?}", of(&|hex| some(hex, "Tunnel").1));
        assert_eq!(of(&|hex| some(hex, "Tunnel").0).len(), LEADING_HEXES + 1, "Poverty's Tunnel");
    }

    /// Growth's bound reads what a landscape does at each gain, whose marks lie under each window of a
    /// chain, and counts three Market Squares for a trashed Cultist: more than the Golds, as with the
    /// twenty Rats.
    #[test]
    fn growth_s_bound_reads_landscapes_and_cultists() {
        let bound = |last: &str, more: &[&str]| {
            let piles = ["Poet", "Watchtower", "Market Square", last];
            Kingdom::from_names(&piles, &[&["Growth"], more].concat()).expect("runs").growth_bound(&RUNS)
        };
        let plain = bound("Smithy", &[]);
        let golds = pile_size(id::GOLD) as usize;
        let more = golds - kingdom_pile_size(id::MARKET_SQUARE) as usize;
        assert!(bound("Cultist", &[]) >= plain + more, "a chain for each");
        assert_eq!(bound("Cultist", &[]), bound("Rats", &[]));
        let squares = |piles: &[&str], redrawn| Kingdom::from_names(piles, &[]).expect("runs").squares(redrawn);
        let both = ["Market Square", "Cultist", "Rats"];
        assert_eq!([&both[..1], &both[..2], &both].map(|p| squares(p, true)), [(10, 10), (golds, 10), (golds, 10)]);
        assert_eq!((squares(&["Market Square", "Rats"], true), squares(&both, false)), ((golds, 30), (10, 10)));
        assert!(bound("Smithy", &["Travelling Fair"]) > plain, "marks");
    }

    /// The largest bounds without a Trait that climbs over every card found with Growth, alone and with
    /// the landscapes that add the most. A Priest gives each trash window its marks: beside it and
    /// Sewers setup refuses the kingdoms that chain the most trashes. It refuses none of 20,000 kingdoms
    /// that hold Watchtower, Market Square and Rats, nor with a Cultist for the Rats.
    #[test]
    fn the_largest_bounds_found_with_growth() {
        let held = ["Poet", "Watchtower", "Market Square"];
        let most = ["Hunting Grounds", "Squire", "Philosopher's Stone", "Collection", "Catacombs"];
        let priest = ["Hunting Grounds", "Squire", "Priest", "Tiara", "Catacombs"];
        let mouse = ["Growth", "Sewers", "Tomb", "Way of the Mouse", "Inheritance"];
        let sewers = &mouse[..2];
        for (draws, most, last, more, bound) in [
            ("Rats", &most, "Count", &mouse[..1], 594),
            ("Rats", &most, "Count", sewers, 659),
            ("Rats", &most, "Souk", &mouse, 749),
            ("Rats", &priest, "Count", &mouse[..1], 674),
            ("Rats", &priest, "Count", sewers, 802),
            ("Rats", &priest, "Souk", &mouse, 858),
            ("Cultist", &most, "Count", &mouse[..1], 599),
            ("Cultist", &most, "Count", sewers, 664),
            ("Cultist", &most, "Souk", &mouse, 779),
            ("Cultist", &priest, "Count", &mouse[..1], 674),
            ("Cultist", &priest, "Count", sewers, 802),
            ("Cultist", &priest, "Souk", &mouse, 888),
        ] {
            let piles = [&held[..], &[draws], most, &[last]].concat();
            let k = Kingdom::from_names(&piles, more).expect("cards the loop runs");
            let k = if more.contains(&"Way of the Mouse") { k.with_mouse("Vassal").expect("runs") } else { k };
            assert_eq!(k.stack_bound(), bound, "{draws} {more:?} {most:?}");
            assert_eq!(k.capacity().is_ok(), bound <= STACK_CAP, "{draws} {more:?} {most:?}");
        }
        let names: Vec<&str> = crate::selfcheck::EVERY_CARD
            .into_iter()
            .filter(|n| CardId::by_name(n).is_some_and(|c| info(c).class == Class::Kingdom && heading(c) == c))
            .collect();
        let alone = [&["Growth"][..], &["Growth", "Sewers"]];
        for (draws, more) in alone.map(|more| ("Rats", more)).into_iter().chain(alone.map(|more| ("Cultist", more))) {
            let mut rng = Rng::new(4);
            let (mut seen, mut worst) = (0, 0);
            for _ in 0..20_000 {
                let mut piles = [&held[..], &[draws]].concat();
                while piles.len() < 10 {
                    let c = names[rng.below(names.len() as u32) as usize];
                    if !piles.contains(&c) {
                        piles.push(c);
                    }
                }
                let Ok(k) = Kingdom::from_names(&piles, more) else { continue };
                seen += 1;
                worst = worst.max(k.stack_bound());
            }
            println!("{seen} kingdoms with {draws} and {more:?}: the largest bound {worst}");
            assert!(seen > 5_000 && worst <= STACK_CAP, "{seen}, {worst}");
        }
    }

    /// A climb from the kingdoms of the five cards that set the most aside, one pile or the Trait
    /// changed at a time, over every card there is.
    #[test]
    fn a_search_finds_no_kingdom_past_the_waiting_cap() {
        let names: Vec<&str> = crate::selfcheck::EVERY_CARD
            .into_iter()
            .filter(|n| CardId::by_name(n).is_some_and(|c| info(c).class != Class::Landscape))
            .collect();
        let value = |piles: &[&str], reckless: &str| {
            let k = Kingdom::from_names(piles, &["Reckless"]).and_then(|k| k.with_trait("Reckless", reckless));
            k.map_or((0, 0), |k| (k.waiting_bound(), k.cards()))
        };
        let mut rng = Rng::new(77);
        let mut found = 0;
        for _ in 0..2 {
            let mut piles = vec!["King's Court", "Royal Carriage", "Gear", "Archive", "Crypt"];
            while piles.len() < 10 {
                let c = names[rng.below(names.len() as u32) as usize];
                if !piles.contains(&c) {
                    piles.push(c);
                }
            }
            let (mut best, mut reckless) = (value(&piles, "Gear"), "Gear");
            loop {
                let before = best;
                for (i, &c) in (0..10).flat_map(|i| names.iter().map(move |c| (i, c))) {
                    if piles.contains(&c) {
                        continue;
                    }
                    let old = std::mem::replace(&mut piles[i], c);
                    match ["Gear", "Archive"].map(|r| (value(&piles, r), r)).into_iter().max() {
                        Some((v, r)) if v > best => (best, reckless) = (v, r),
                        _ => piles[i] = old,
                    }
                }
                if best == before {
                    break;
                }
            }
            println!("a climb ends at {} waiting cards: {piles:?}, Reckless on {reckless}", best.0);
            found = found.max(best.0);
        }
        assert_eq!(found, WAITING_CAP);
    }

    /// What the nine cards with a trigger of their own add to the bounds of a kingdom that trashes
    /// four cards at once: the frames of the deepest trigger (Squire's or Catacombs' question, and
    /// over the gain the trigger of a gained Lost City or Port) over the four windows. And the count
    /// of the kingdoms each of them makes setup refuse, put in place of a pile of the kingdoms of
    /// pool 42 that it accepts.
    #[test]
    fn trigger_bounds_and_the_kingdoms_setup_refuses() {
        let b = |piles: &[&str]| {
            let k = Kingdom::from_names(piles, &[]).expect("runs");
            (k.stack_bound(), k.pending_bound(), k.pinned_bound())
        };
        let alone = b(&["Chapel"]);
        let with = |more: &str| b(&["Chapel", more]).0;
        let depths = crate::selfcheck::TRIGGERS.map(|n| (n, with(n)));
        println!("Chapel alone {alone:?}, with each {depths:?}");
        assert!(depths.iter().all(|&(_, d)| d >= alone.0));
        assert!(b(&["Chapel", "Squire", "Port"]).0 > with("Squire"), "a gained card's own trigger comes over it");

        let mut rng = Rng::new(44);
        let (mut refused, mut worst) = ([0u32; 9], 0);
        for _ in 0..20_000 {
            let base = crate::selfcheck::random_kingdom_of(&mut rng, &crate::selfcheck::MAT_POOL);
            assert_eq!(base.capacity(), Ok(()));
            let taken = |i: &usize| base.traits.as_slice().iter().any(|&(p, _)| p == base.piles.as_slice()[*i]);
            let free = (0..base.piles.len()).find(|i| !taken(i)).expect("two Traits, ten piles");
            for (n, name) in crate::selfcheck::TRIGGERS.iter().enumerate() {
                let mut k = base;
                k.set_pile(free, CardId::by_name(name).expect("a card"));
                match k.capacity() {
                    Ok(()) => worst = worst.max(k.stack_bound()),
                    Err(_) => refused[n] += 1,
                }
            }
        }
        let refused: Vec<_> = crate::selfcheck::TRIGGERS.into_iter().zip(refused).collect();
        println!("20,000 kingdoms of pool 42 with each card: refused {refused:?}; worst accepted stack bound {worst}");
        assert!(refused.iter().all(|&(_, n)| n * 20 < 20_000), "{refused:?}");
    }

    /// Menagerie's Events beside the cards of pool 52: the kingdoms of pool 61 setup refuses are
    /// counted, and there is none.
    #[test]
    fn menagerie_event_bounds_and_the_kingdoms_setup_refuses() {
        let mut rng = Rng::new(61);
        let (mut refused, mut worst) = (0u32, 0);
        for _ in 0..20_000 {
            let k = crate::selfcheck::random_kingdom_of(&mut rng, &crate::selfcheck::MENAGERIE_EVENTS_POOL);
            match k.capacity() {
                Ok(()) => worst = worst.max(k.stack_bound()),
                Err(_) => refused += 1,
            }
        }
        println!("20,000 kingdoms of pool 61: refused {refused}; worst accepted stack bound {worst}");
        assert_eq!(refused, 0);
    }

    /// The kingdoms of pools 67 and 70: setup refuses none.
    #[test]
    fn debt_and_lasting_pool_bounds_and_the_kingdoms_setup_refuses() {
        for pool in [67, 70] {
            let cards = crate::selfcheck::pool(pool).expect("a pool");
            let mut rng = Rng::new(pool as u64);
            let (mut refused, mut worst) = (0u32, [0; 4]);
            for _ in 0..20_000 {
                let k = crate::selfcheck::random_kingdom_of(&mut rng, cards);
                let bounds = [k.stack_bound(), k.pending_bound(), k.each_time_bound(), k.pinned_bound()];
                match k.capacity() {
                    Ok(()) => worst.iter_mut().zip(bounds).for_each(|(w, b)| *w = b.max(*w)),
                    Err(_) => refused += 1,
                }
            }
            println!("20,000 kingdoms of pool {pool}: refused {refused}; worst accepted stack, pending, each, pinned {worst:?}");
            assert_eq!(refused, 0);
        }
    }

    /// The kingdoms of pool 68: setup refuses none.
    #[test]
    fn looks_b_pool_bounds_and_the_kingdoms_setup_refuses() {
        let mut rng = Rng::new(68);
        let (mut refused, mut worst) = (0u32, 0);
        for _ in 0..20_000 {
            let k = crate::selfcheck::random_kingdom_of(&mut rng, &crate::selfcheck::LOOKS_B_POOL);
            match k.capacity() {
                Ok(()) => worst = worst.max(k.stack_bound()),
                Err(_) => refused += 1,
            }
        }
        println!("20,000 kingdoms of pool 68: refused {refused}; worst accepted stack bound {worst}");
        assert_eq!(refused, 0);
    }

    /// Answers a shuffled pile's draws by a list of ranks, one a draw, and the rest from a seed.
    struct Ranks<'a> {
        ranks: &'a [u16],
        at: usize,
        /// Of how many cards each draw was.
        of: Vec<u16>,
        rng: Rng,
    }

    impl Chance for Ranks<'_> {
        fn card(&mut self, ev: &crate::DrawEvent<'_>) -> crate::DrawPick {
            if ev.kind() != crate::DrawKind::Pile {
                return self.rng.card(ev);
            }
            let r = self.ranks.get(self.at).copied().unwrap_or(0);
            self.at += 1;
            self.of.push(ev.total());
            ev.nth(r)
        }

        fn fate(&mut self, deck: crate::FateDeck, remaining: u16) -> u8 {
            self.rng.fate(deck, remaining)
        }
    }

    /// Fifty cards shuffled once and ten dealt, or each card drawn as it is turned up: every order of
    /// the first two cards is as likely. All 50 x 49 pairs of ranks are run through the engine and
    /// counted against the pairs of places in a shuffled fifty, ten of each kind.
    #[test]
    fn card_by_card_is_the_distribution_of_one_shuffle() {
        let kingdom = Kingdom::from_names(&["Cultist"], &[]).expect("a kingdom");
        let mut drawn: std::collections::BTreeMap<[CardId; 2], u32> = std::collections::BTreeMap::new();
        for first in 0..50 {
            for second in 0..49 {
                let ranks = [first, second];
                let mut chance = Ranks { ranks: &ranks, at: 0, of: Vec::new(), rng: Rng::new(1) };
                let mut s: State = kingdom.start(Rules::default(), &mut chance).expect("setup");
                let top = s.top_ruins().expect("a Ruins on top");
                let m = Move::Trash(top, Loc::Supply);
                s.zones.apply(&s.kinds, P0, P0, m, &mut chance);
                let next = s.top_ruins().expect("the next");
                assert_eq!(chance.of, [50, 49]);
                *drawn.entry([s.id(top), s.id(next)]).or_default() += 1;
            }
        }
        let mut shuffled: std::collections::BTreeMap<[CardId; 2], u32> = std::collections::BTreeMap::new();
        for (i, j) in (0..50).flat_map(|i| (0..50).map(move |j| (i, j))).filter(|(i, j)| i != j) {
            *shuffled.entry([RUINS[i / 10], RUINS[j / 10]]).or_default() += 1;
        }
        assert_eq!(drawn, shuffled);
    }

    /// The kingdoms of pools 65 and 71, as drawn and with the piles of several kinds put into each:
    /// setup refuses none, and the eight Castles, five Ruins and ten Knights leave the kinds under
    /// `MAX_KINDS`.
    #[test]
    fn column_bounds_and_the_kingdoms_setup_refuses() {
        let piles = [id::SETTLERS, id::PATRICIAN, id::HUMBLE_CASTLE, id::CULTIST, id::DAME_ANNA];
        let pools: [(u64, &[&str], usize); 2] =
            [(65, &crate::selfcheck::COLUMN_POOL, 3), (71, &crate::selfcheck::SHUFFLED_POOL, 5)];
        for ((pool, names, several), forced) in pools.into_iter().flat_map(|p| [(p, false), (p, true)]) {
            let several = &piles[..several];
            let mut rng = Rng::new(pool);
            let (mut refused, mut kinds, mut worst) = (0u32, 0, [0usize; 3]);
            for _ in 0..20_000 {
                let mut k = crate::selfcheck::random_kingdom_of(&mut rng, names);
                if forced {
                    let plain: Vec<usize> = (0..k.piles.len())
                        .filter(|&i| !several.contains(&k.piles.as_slice()[i]))
                        .filter(|&i| k.traits.as_slice().iter().all(|&(_, p)| p != k.piles.as_slice()[i]))
                        .collect();
                    let missing =
                        several.iter().filter(|&c| !k.piles.as_slice().contains(c)).copied().collect::<Vec<_>>();
                    for (i, c) in plain.into_iter().zip(missing) {
                        k.set_pile(i, c);
                    }
                }
                match k.capacity() {
                    Ok(()) => {
                        kinds = kinds.max(k.kinds().len());
                        let bounds = [k.stack_bound(), k.pending_bound(), k.waiting_bound()];
                        worst = [0, 1, 2].map(|i| worst[i].max(bounds[i]));
                    }
                    Err(_) => refused += 1,
                }
            }
            println!(
                "20,000 kingdoms of pool {pool}, such piles forced {forced}: refused {refused}; most kinds {kinds}; worst stack, pending, waiting {worst:?}"
            );
            assert_eq!(refused, 0);
            assert!(kinds <= MAX_KINDS);
        }
    }

    /// King's Court is ten more cards that play a card; the count of the kingdoms it makes setup
    /// refuse is printed. Forge, whose set is of any size, is not refused with Tomb.
    #[test]
    fn prosperity_bounds_and_the_kingdoms_setup_refuses() {
        let forge = Kingdom::from_names(&["Village", "Forge"], &["Tomb"]).expect("runs");
        assert!(forge.stack_bound() < STACK_CAP / 2, "{}", forge.stack_bound());
        // Twenty Rats have a window each where the cards of another kind share one frame.
        let with = |c| Kingdom::from_names(&["Forge", c], &[]).expect("runs").stack_bound();
        assert!(with("Rats") >= with("Market Square") + 19, "{} {}", with("Rats"), with("Market Square"));

        let mut rng = Rng::new(53);
        let (mut refused, mut had, mut worst, mut full) = (0u32, 0u32, 0, std::collections::BTreeSet::new());
        for _ in 0..20_000 {
            let mut k = crate::selfcheck::random_kingdom_of(&mut rng, &crate::selfcheck::PROSPERITY_POOL);
            assert_eq!(k.capacity(), Ok(()));
            if k.piles.as_slice().contains(&id::KINGS_COURT) {
                had += 1;
            } else {
                let free =
                    (0..k.piles.len()).find(|&i| k.traits.as_slice().iter().all(|&(_, p)| p != k.piles.as_slice()[i]));
                k.set_pile(free.expect("two Traits, ten piles"), id::KINGS_COURT);
            }
            match k.capacity() {
                Ok(()) => worst = worst.max(k.stack_bound()),
                Err(SetupError::Capacity { what, .. }) => {
                    refused += 1;
                    full.insert(what);
                }
                Err(e) => panic!("{e:?}"),
            }
        }
        println!("20,000 kingdoms of pool 53 with King's Court ({had} drew it): refused {refused}, for {full:?}; worst accepted stack bound {worst}");
        assert!(refused * 20 < 20_000, "{refused}");
    }

    /// A trash or a gain whose outcome a continuation waits for keeps three frames below what its
    /// window fires: the continuation, `Deliver` and the window. Each card that waits so, with a card
    /// that acts when it is trashed or gained and nothing deeper in the kingdom, on the pile
    /// followed twice, reaches the bound and does not pass it.
    #[test]
    fn a_continuation_that_waits_for_an_outcome_counts_its_window() {
        use crate::selfcheck::kit::{card, Game};
        let reached = |k: Kingdom, hand: &[CardId], top: CardId, script: &[CardId]| {
            let mut g = Game::of(k, Rules::default(), 17);
            g.arrange(P1, &[], &[top; 3], &[], &[]);
            g.arrange(P0, hand, &[id::COPPER; 3], &[], &[]);
            if hand[0] == id::WEREWOLF {
                g.set_hexes(&[id::LOCUSTS]);
                g.until(P0, Phase::Night);
            } else if hand[0] == id::HORN_OF_PLENTY {
                g.until(P0, Phase::Treasure);
            } else {
                g.action_phase();
            }
            for &c in script {
                g.step(card(c));
            }
            (g.max.stack, k.stack_bound())
        };
        let twice = |piles: &[&str]| {
            let k = Kingdom::from_names(piles, &["Reckless"]).expect("runs");
            k.with_trait("Reckless", piles[0]).expect("an Action pile")
        };
        let swindler = reached(twice(&["Swindler", "Squire"]), &[id::SWINDLER], id::SQUIRE, &[id::SWINDLER]);
        let (hand, script) = ([id::REPLACE, id::ESTATE], [id::REPLACE, id::PORT]);
        let replace = reached(twice(&["Replace", "Port"]), &hand, id::COPPER, &script);
        let locusts = reached(twice(&["Werewolf", "Squire"]), &[id::WEREWOLF], id::SQUIRE, &[id::WEREWOLF]);
        let hand = [id::HORN_OF_PLENTY, id::COPPER, id::SILVER, id::GOLD];
        let script = [id::COPPER, id::SILVER, id::GOLD, id::HORN_OF_PLENTY, id::PORT];
        let horn = reached(twice(&["Horn of Plenty", "Port"]), &hand, id::COPPER, &script);
        let soothsayer = reached(twice(&["Soothsayer"]), &[id::SOOTHSAYER], id::COPPER, &[id::SOOTHSAYER]);
        // Pixie waits for its own trash, which Market Square answers, then receives twice.
        let k = Kingdom::from_names(&["Pixie", "Market Square"], &[]).expect("runs");
        let pixie = reached(k, &[id::PIXIE, id::MARKET_SQUARE], id::COPPER, &[id::PIXIE]);
        let barbarian = reached(twice(&["Barbarian", "Squire"]), &[id::BARBARIAN], id::SQUIRE, &[id::BARBARIAN]);
        println!("Swindler {swindler:?}, Replace {replace:?}, Locusts {locusts:?}, Horn of Plenty {horn:?}, Soothsayer {soothsayer:?}, Barbarian {barbarian:?}, Pixie {pixie:?}");
        assert!(pixie.0 <= pixie.1, "{pixie:?}");
        // Small Castle, whose pile takes no Trait, trashes a Castle of the hand that gains a Silver. The
        // bound allows the deepest trigger of the kingdom in that window: Sprawling Castle's, which
        // comes with a gain only, so the trash stays below it.
        let k = Kingdom::from_names(&["Humble Castle"], &[]).expect("runs");
        let bound = k.stack_bound();
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::SMALL_CASTLE, id::CRUMBLING_CASTLE], &[id::COPPER; 3], &[], &[]);
        g.action_phase();
        g.step(card(id::SMALL_CASTLE));
        g.step(crate::decision::Choice::Mode(1));
        let small = (g.max.stack, bound);
        println!("Small Castle {small:?}");
        assert!(small.0 < small.1);
        // The bound of a Treasure holds the `PlayAll` below it, and "play all" never plays a Horn of
        // Plenty, which asks a question.
        let horn = (horn.0 + 1, horn.1);
        for (stack, bound) in [swindler, replace, locusts, horn, soothsayer, barbarian] {
            assert_eq!(stack, bound);
        }
        // Mining Village's trash is a mode, which `reached` cannot say. Its `PLAY` sets the bound;
        // the trash reaches the two frames of a play, `cont` and the second time's `Playing`.
        let k = twice(&["Mining Village"]);
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::MINING_VILLAGE], &[id::COPPER; 3], &[], &[]);
        g.action_phase();
        g.step(card(id::MINING_VILLAGE));
        g.step(crate::decision::Choice::Mode(1));
        assert_eq!(g.max.stack, 2 + 3 + 1);
        // Raze's trash of itself, with no other card in hand, reaches the same.
        let k = twice(&["Raze"]);
        let bound = k.stack_bound();
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::RAZE], &[id::COPPER; 3], &[], &[]);
        g.action_phase();
        g.step(card(id::RAZE));
        println!("Raze {:?}", (g.max.stack, bound));
        assert!(g.max.stack <= bound);
        // Engineer gains before its trash, so the trash reaches the same.
        let k = twice(&["Engineer"]);
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::ENGINEER], &[id::COPPER; 3], &[], &[]);
        g.action_phase();
        g.step(card(id::ENGINEER));
        g.step(card(id::SILVER));
        g.step(crate::decision::Choice::Mode(1));
        assert_eq!(g.max.stack, 2 + 3 + 1);
    }

    /// Sentinel's two trashes open their windows over its `Arrange` and the look that holds the
    /// other cards off the deck: three frames, as its `cont` says. Each card that acts when it is
    /// trashed, two of them among the five looked at, reaches the bound and does not pass it, with
    /// Reckless on Sentinel or without.
    #[test]
    fn a_trash_of_two_looked_at_cards_counts_the_look() {
        use crate::selfcheck::kit::{card, Choice, Game};
        for other in [id::CATACOMBS, id::SQUIRE, id::HUNTING_GROUNDS, id::MARKET_SQUARE] {
            for traits in [&[][..], &["Reckless"]] {
                let mut k = Kingdom::from_names(&["Sentinel", other.name()], traits).expect("runs");
                if !traits.is_empty() {
                    k = k.with_trait("Reckless", "Sentinel").expect("an Action pile");
                }
                // Market Square answers from the hand; the others are trashed themselves.
                let in_hand = other == id::MARKET_SQUARE;
                let (held, top) = if in_hand { (other, id::ESTATE) } else { (id::COPPER, other) };
                let mut g = Game::of(k, Rules::default(), 17);
                g.arrange(P0, &[id::SENTINEL, held], &[top; 6], &[], &[]);
                g.action_phase();
                g.play(id::SENTINEL);
                for _ in 0..60 {
                    if matches!(g.asks(), Some((_, Asker::Turn(_), 0)) | None) {
                        break;
                    }
                    let legal = g.legal();
                    let c: Choice = if legal.contains(&card(top)) { card(top) } else { legal[legal.len() - 1] };
                    g.step(c);
                }
                assert_eq!(g.max.stack, k.stack_bound(), "{} {traits:?}", other.name());
            }
        }
    }

    /// The called copy's record is not busy, and every record is in use, by idle cards that can
    /// settle: the replay makes the Carriage keep the Caravan (`Zones::keep`) before anything
    /// else, so both are fixed when the play is over and both stay through Clean-up.
    #[test]
    fn with_every_record_in_use_the_called_carriage_is_kept_and_stays_with_caravan() {
        use crate::selfcheck::kit::{card, Game};
        use crate::turn::GainTo;
        let rc = id::ROYAL_CARRIAGE;
        let mut g = Game::new(&["Royal Carriage", "Caravan"]);
        g.to_mat(P0, rc);
        g.arrange(P0, &[id::CARAVAN, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 7], &[], &[]);
        g.action_phase();
        let fill = [id::SILVER, id::GOLD].map(|c| g.slot(c));
        for i in 0..IN_PLAY_CAP {
            let k = fill[i % 2];
            g.s.zones.set_supply(k, g.s.zones.count(Loc::Supply, k).max(2));
            g.s.zones.apply(&g.s.kinds, P0, P0, Move::Gain(k, GainTo::Hand), &mut g.rng);
            let r = g.s.zones.enter_play(&g.s.kinds, P0, k, Loc::Hand(P0), g.s.pending.hosts(), &mut g.rng);
            g.s.zones.set_busy(r.expect("a free record"), false);
        }
        let records = |g: &Game| g.s.zones.records(g.s.pending.hosts());
        assert_eq!(records(&g), (IN_PLAY_CAP, 0));
        g.play(id::CARAVAN);
        g.step(card(rc));
        let action = Some((P0, Asker::Turn(Phase::Treasure), 0));
        assert_eq!((g.asks(), records(&g)), (action, (IN_PLAY_CAP, 2)), "the Caravan and the Carriage");
        g.next_turn();
        assert_eq!([rc, id::CARAVAN].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
    }

    /// Every kingdom of ten piles and a bane drawn from the kingdom cards the loop runs, Royal
    /// Carriage included, with a row shaped like the next unit's (a Duration, `pins` 1), is
    /// inside both caps. The pinned bound is one plus a term per pile, so the largest is that of
    /// the eleven largest terms; the stack bound is largest with every card player in.
    #[test]
    fn every_kingdom_of_today_s_cards_and_the_next_units_rows_fits() {
        let mut table: Vec<Runs> = RUNS.to_vec();
        table.push(row(id::LIGHTHOUSE, 1, 0, 0).pins(1));
        let plays = |c: CardId| Impl::of(c).is_some_and(Impl::plays_cards);
        let pinned = |piles: &[CardId]| kingdom_of(piles).pinned_bound_in(&table);
        let piles = table.iter().map(|r| r.card).filter(|&c| info(c).class == Class::Kingdom);
        let mut terms: Vec<(usize, CardId)> = piles.map(|c| (pinned(&[c]) - 1, c)).collect();
        terms.sort_by_key(|&(term, c)| (std::cmp::Reverse(term), !plays(c)));
        let worst: Vec<CardId> = terms.iter().take(11).map(|&(_, c)| c).collect();
        let sum: usize = terms.iter().take(11).map(|&(term, _)| term).sum();
        assert_eq!(pinned(&worst), 1 + sum, "a term per pile");
        assert_eq!(pinned(&worst), 111, "eleven piles of pins 1, ten copies each, and the play in progress");
        let stack = kingdom_of(&worst).stack_bound_in(&table, plays);
        println!("today's worst kingdom with the next rows: {} records, {stack} frames", pinned(&worst));
        assert!(pinned(&worst) <= IN_PLAY_CAP && stack <= STACK_CAP);
    }

    /// The largest game today's cards allow (ten piles of ten, one of them costing a Potion, with
    /// the Will-o'-Wisps and two Heirlooms: 300 cards, and Way of the Mouse would set aside one
    /// more) with one player's deck holding nearly all of it: the player plays a card that
    /// draws from that deck, the turn ends, and both players' observations place every card of
    /// the game (sizes add up to the game, every deck position of the big deck is read, and the
    /// position past its end is not). The zones' own test at the full capacity is
    /// `a_deck_at_the_full_capacity_draws_shuffles_and_looks_without_loss`.
    #[test]
    fn one_deck_holding_the_largest_game_of_today_s_cards_steps_and_is_observed() {
        use crate::encode::ZONES;
        use crate::selfcheck::kit::{Game, P0 as ME, P1 as THEM};
        use crate::{Position, Zone};
        let piles = ["Possession", "Druid", "Pooka", "Village", "Smithy", "Library", "Market", "Laboratory"];
        let piles = [&piles[..], &["Festival", "Witch"]].concat();
        let mut g = Game::new(&piles);
        let cards = |g: &Game, v| ZONES.iter().map(|&z| usize::from(g.s.observe(v).size(z))).sum::<usize>();
        assert_eq!(cards(&g, ME), 300, "the largest game of today's cards");
        let mut rest: Vec<CardId> = Vec::new();
        for k in g.s.kinds.slots() {
            rest.extend(std::iter::repeat(g.s.id(k)).take(usize::from(g.s.count(Loc::Supply, k))));
        }
        rest.remove(rest.iter().position(|&c| c == id::SMITHY).expect("a Smithy in the Supply"));
        g.arrange(ME, &[id::SMITHY], &[], &rest, &[]);
        let big = usize::from(g.size(Loc::Deck(ME)));
        assert!(big > 250, "one deck holds almost every card: {big}");
        g.action_phase();
        g.play(id::SMITHY);
        assert_eq!(usize::from(g.size(Loc::Deck(ME))), big - 3);
        g.next_turn();
        for (viewer, other) in [(ME, THEM), (THEM, ME)] {
            assert_eq!(cards(&g, viewer), 300, "the observation places every card");
            let obs = g.s.observe(viewer);
            let len = obs.size(Zone::Deck(ME));
            assert_eq!(usize::from(len), usize::from(g.size(Loc::Deck(ME))));
            assert!(usize::from(len) > 200, "the big deck is still big: {len}");
            assert!((0..len).all(|i| obs.deck_position(ME, i).is_some()), "every position of the deck is read");
            assert!(obs.deck_position(ME, len).is_none(), "and none past its end");
            assert!(matches!(obs.deck_position(other, 0), Some(Position::Unknown | Position::Known(_)) | None));
        }
    }

    /// Two depth samples, driven and measured, not the deepest plays: Throne Room playing Throne
    /// Room on two Militias, each of the four Attacks answered by Moat, and Library setting aside
    /// every card. Each maximum is above zero and stays within the bound setup derived for the
    /// kingdom. The deepest play is `the_deepest_chain_reaches_the_stack_bound`.
    #[test]
    fn depth_samples_stay_within_the_derived_bounds() {
        use crate::selfcheck::kit::{card, Game, P0 as ME, P1 as THEM};
        let piles = ["Throne Room", "Militia", "Moat", "Library", "Village"];
        let mut g = Game::new(&piles);
        let (stack, pending, pinned) = g.bounds(&piles);
        g.arrange(ME, &[id::THRONE_ROOM, id::THRONE_ROOM, id::MILITIA, id::MILITIA], &[], &[], &[]);
        g.arrange(THEM, &[id::MOAT, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::THRONE_ROOM));
        for _ in 0..2 {
            g.step(card(id::MILITIA));
            for _ in 0..2 {
                assert_eq!(g.asks().map(|a| a.0), Some(THEM), "a reaction window for each Militia play");
                g.step(card(id::MOAT));
            }
        }
        assert_eq!((g.coins(), g.size(Loc::Hand(THEM))), (8, 5));
        let attack = g.max;
        let mut lib = Game::new(&piles);
        lib.arrange(ME, &[id::LIBRARY], &[id::VILLAGE; 6], &[], &[id::MILITIA, id::MILITIA]);
        lib.action_phase();
        lib.play(id::LIBRARY);
        while lib.asks().map(|a| a.1) == Some(Asker::Card(id::LIBRARY)) {
            let drawn = lib.legal()[1];
            lib.step(drawn);
        }
        assert_eq!(lib.size(Loc::Discard(ME)), 8, "every card set aside, then discarded");
        println!("bounds: stack {stack} pending {pending} pinned {pinned}");
        println!("Throne Room on Throne Room on Militia with Moat: {attack:?}");
        println!("Library with every card set aside: {:?}", lib.max);
        for m in [attack, lib.max] {
            assert!(m.stack > 0 && m.pinned > 0 && m.records > 0, "measured: {m:?}");
            assert!(m.stack <= stack && m.pending <= pending && m.pinned <= pinned, "{m:?}");
        }
    }

    /// The deepest chain of plays the base set allows (the first review of pull request 17
    /// built it): a Throne Room plays a Vassal, which turns up a Throne Room and plays it, and so
    /// on through ten of each, the last Vassal turning up `leaf`; an Attack leaf is answered by
    /// Moat. Every card player is one level and the leaf's own play the deepest kind, so for each
    /// of the four Attacks the measured stack equals the bound setup derived; for any other leaf
    /// it stays within it. So it is with Reckless on Throne Room or on Vassal, whose ten copies
    /// each leave their second time waiting. The pending and pinned measurements stay within their bounds. The
    /// fillers are cards whose own rows stay below the Attacks' and Moat's (not Market, Sentry or
    /// Poacher, whose plan rows alone reach seven frames), so the Attack and Reaction rows set
    /// the bound and lowering one of them by one fails the equality.
    #[test]
    fn the_deepest_chain_reaches_the_stack_bound() {
        use crate::selfcheck::kit::{card, Choice, Game, P0 as ME, P1 as THEM};
        let fillers = ["Village", "Festival", "Laboratory", "Smithy", "Cellar", "Chapel", "Workshop"];
        let attacks = [id::MILITIA, id::WITCH, id::BANDIT, id::BUREAUCRAT];
        let actions = crate::selfcheck::KINGDOM_CARDS.iter().map(|n| CardId::by_name(n).expect("a card"));
        let leaves = actions.filter(|&c| info(c).types.has(Types::ACTION) && c != id::THRONE_ROOM && c != id::VASSAL);
        let mut lines = Vec::new();
        let on = [None, Some("Throne Room"), Some("Vassal")];
        for (leaf, on) in leaves.flat_map(|leaf| on.map(|on| (leaf, on))) {
            let mut piles = vec!["Throne Room", "Vassal", "Moat"];
            if leaf != id::MOAT {
                piles.push(leaf.name());
            }
            for f in fillers.into_iter().filter(|&f| f != leaf.name()) {
                if piles.len() < 10 {
                    piles.push(f);
                }
            }
            let mut k = Kingdom::from_names(&piles, &[]).expect("cards the loop runs");
            if let Some(pile) = on {
                k = k.with_trait("Reckless", pile).expect("takes it");
            }
            let mut g = Game::of(k, Rules::default(), 17);
            let (stack, pending, pinned) = (k.stack_bound(), k.pending_bound(), k.pinned_bound());
            let hand: Vec<CardId> = [id::THRONE_ROOM].into_iter().chain([id::VASSAL; 10]).collect();
            let top: Vec<CardId> = [id::THRONE_ROOM; 9].into_iter().chain([leaf]).collect();
            g.arrange(ME, &hand, &top, &[id::COPPER; 6], &[]);
            g.arrange(THEM, &[id::MOAT, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[], &[id::COPPER; 3], &[]);
            g.action_phase();
            g.play(id::THRONE_ROOM);
            let back = |g: &Game| matches!(g.asks(), Some((p, Asker::Turn(_), 0)) if p == ME);
            let mut keepers = 0;
            for _ in 0..1000 {
                if back(&g) {
                    break;
                }
                let legal = g.legal();
                let first = legal.iter().copied().find(|&c| c != Choice::Stop).unwrap_or(Choice::Stop);
                let vassal = card(id::VASSAL);
                let throne_room_picks = g.asks().map(|a| a.1) == Some(Asker::Card(id::THRONE_ROOM));
                g.step(if throne_room_picks && legal.contains(&vassal) { vassal } else { first });
                let (replays, kept) = g.s.zones.keeping();
                let in_play = |k| g.s.zones.count(Loc::InPlay(ME), k) as usize;
                let carriages = g.s.slot_of(id::ROYAL_CARRIAGE).map_or(0, in_play);
                assert!(
                    replays <= carriages,
                    "{}: only a called Royal Carriage replays a record, so only it fills `kept`",
                    leaf.name()
                );
                keepers = keepers.max(kept);
            }
            assert!(
                keepers >= 10,
                "{}: the chain keeps its plays ({keepers}), so the check above saw `keep` work",
                leaf.name()
            );
            assert!(back(&g), "{}: the chain ended at a phase decision of its player", leaf.name());
            let m = g.max;
            lines.push(format!(
                "{:12} Reckless {:11} stack {}/{stack} pinned {}/{pinned} pending {}/{pending}",
                leaf.name(),
                on.unwrap_or("-"),
                m.stack,
                m.pinned,
                m.pending
            ));
            assert!(m.stack <= stack && m.pinned <= pinned && m.pending <= pending, "{}: {m:?}", leaf.name());
            if attacks.contains(&leaf) {
                assert_eq!(
                    m.stack,
                    stack,
                    "{}: the Attack answered at the bottom of the chain reaches the bound",
                    leaf.name()
                );
            }
        }
        println!("{}", lines.join("\n"));
        assert_eq!(lines.len(), 30 * on.len(), "every Action the engine runs but Throne Room and Vassal");
    }

    /// A chain of plays in place: nine Throne Rooms from hand play one another, the last plays a
    /// Band of Misfits, which plays the last Throne Room of the Supply, which plays a Band of
    /// Misfits from hand, and so on through ten copies; the last plays the Supply Militia, which
    /// Moat answers. Each Band of Misfits is two levels, its own and the Throne Room's played
    /// where it lies: the chain stays within the bound that counts two per copy, and passes the
    /// one that would count one.
    #[test]
    fn a_chain_of_supply_throne_rooms_and_band_of_misfits_stays_within_the_bounds() {
        use crate::selfcheck::kit::{card, Choice, Game, P0 as ME, P1 as THEM};
        let piles = ["Band of Misfits", "Throne Room", "Militia", "Moat"];
        let mut g = Game::new(&piles);
        let (stack, pending, pinned) = g.bounds(&piles);
        let hand: Vec<CardId> = [id::THRONE_ROOM; 9].into_iter().chain([id::BAND_OF_MISFITS; 10]).collect();
        g.arrange(ME, &hand, &[], &[id::COPPER; 6], &[]);
        g.arrange(THEM, &[id::MOAT, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[], &[id::COPPER; 3], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        let back = |g: &Game| matches!(g.asks(), Some((p, Asker::Turn(_), 0)) if p == ME);
        let mut depth = 0;
        for _ in 0..5000 {
            if back(&g) {
                break;
            }
            let legal = g.legal();
            let pick = |c: CardId| legal.contains(&card(c)).then_some(card(c));
            let c = match g.asks().map(|a| a.1) {
                Some(Asker::Card(id::BAND_OF_MISFITS)) if g.count(Loc::Hand(ME), id::BAND_OF_MISFITS) > 0 => {
                    depth += 1;
                    card(id::THRONE_ROOM)
                }
                Some(Asker::Card(id::BAND_OF_MISFITS)) => card(id::MILITIA),
                Some(Asker::Card(id::THRONE_ROOM)) => {
                    pick(id::THRONE_ROOM).or(pick(id::BAND_OF_MISFITS)).unwrap_or(legal[0])
                }
                _ => {
                    pick(id::MOAT).unwrap_or(legal.iter().copied().find(|&c| c != Choice::Stop).unwrap_or(Choice::Stop))
                }
            };
            g.step(c);
        }
        assert!(back(&g), "the chain ended at a phase decision of its player");
        let m = g.max;
        println!(
            "chain of {depth}: stack {}/{stack} pinned {}/{pinned} pending {}/{pending}",
            m.stack, m.pinned, m.pending
        );
        assert!(depth >= 9 && m.stack <= stack && m.pinned <= pinned && m.pending <= pending, "{m:?}");
        assert!(m.stack > stack - 10, "one level per copy would not hold it: {m:?}");
    }

    /// The deepest chain with Royal Carriage: ten copies on the mat, nine Throne Rooms from hand
    /// playing one another, then Band of Misfits playing the Supply Throne Room, which plays a
    /// Band of Misfits from hand, through ten copies, then Caravans from hand (Band of Misfits
    /// cannot play a Duration card). Every offer is taken, so a replay of a card that plays a
    /// card starts a chain of its own inside the window of the play it repeats. The stack, the
    /// pinned records and the pending effects stay within the bounds setup derived, and calling
    /// makes the stack deeper than declining.
    #[test]
    fn a_chain_with_royal_carriage_band_of_misfits_and_caravan_stays_within_the_bounds() {
        use crate::selfcheck::kit::{card, Choice, Game};
        let piles = ["Royal Carriage", "Band of Misfits", "Throne Room", "Caravan"];
        let run = |call: bool| {
            let mut g = Game::new(&piles);
            for _ in 0..10 {
                g.to_mat(P0, id::ROYAL_CARRIAGE);
            }
            let hand: Vec<CardId> =
                [id::THRONE_ROOM; 9].into_iter().chain([id::BAND_OF_MISFITS; 10]).chain([id::CARAVAN; 10]).collect();
            g.arrange(P0, &hand, &[], &[id::COPPER; 6], &[]);
            g.action_phase();
            g.play(id::THRONE_ROOM);
            let back = |g: &Game| matches!(g.asks(), Some((p, Asker::Turn(_), 0)) if p == P0);
            for _ in 0..20_000 {
                if back(&g) {
                    break;
                }
                let legal = g.legal();
                let pick = |c: CardId| legal.contains(&card(c)).then_some(card(c));
                let rest = if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] };
                let c = match g.asks().map(|a| a.1) {
                    Some(Asker::Card(id::THRONE_ROOM)) => {
                        let first = pick(id::THRONE_ROOM).or(pick(id::BAND_OF_MISFITS));
                        first.or(pick(id::CARAVAN)).unwrap_or(rest)
                    }
                    _ if call => pick(id::ROYAL_CARRIAGE).unwrap_or(rest),
                    _ => rest,
                };
                g.step(c);
            }
            assert!(back(&g), "the chain ended at a phase decision of its player");
            let plays = [id::BAND_OF_MISFITS, id::CARAVAN].map(|c| g.s.played_this_turn(g.slot(c)));
            (g.max, g.count(Loc::Tavern(P0), id::ROYAL_CARRIAGE), plays, g.bounds(&piles))
        };
        let (m, left, plays, (stack, pending, pinned)) = run(true);
        let (declined, _, _, _) = run(false);
        println!(
            "with calls: stack {}/{stack} pinned {}/{pinned} pending {}/{pending}; declined: stack {}",
            m.stack, m.pinned, m.pending, declined.stack
        );
        assert_eq!(left, 0, "every copy was called");
        assert!(plays.iter().all(|&n| n > 0), "Band of Misfits and Caravan were played: {plays:?}");
        assert!(m.stack <= stack && m.pinned <= pinned && m.pending <= pending, "{m:?}");
        assert!(m.stack > declined.stack, "the calls deepen the stack: {m:?} {declined:?}");
    }

    /// One chain of replays under an Ally that hears each play and under one that hears none: each replay
    /// keeps a window of the Ally below it, which the bound counts once for each copy.
    #[test]
    fn a_landscape_that_hears_each_play_adds_a_window_for_each_replay() {
        use crate::selfcheck::kit::{card, Choice, Game};
        let run = |ally: &str| {
            let prophecy = info(CardId::by_name(ally).expect("a landscape")).types.has(Types::PROPHECY);
            let piles = ["Royal Carriage", "Throne Room", if prophecy { "Poet" } else { "Underling" }];
            let k = Kingdom::from_names(&piles, &[ally]).expect("runs");
            let bound = k.stack_bound();
            let mut g = Game::of(k, Rules::default(), 17);
            for _ in 0..10 {
                g.to_mat(P0, id::ROYAL_CARRIAGE);
            }
            g.arrange(P0, &[id::THRONE_ROOM; 10], &[], &[id::COPPER; 6], &[]);
            g.action_phase();
            if prophecy {
                g.set_sun(1);
                g.run_steps(&[crate::turn::Step::TakeSun { player: P0 }]);
            }
            g.play(id::THRONE_ROOM);
            // A Throne Room plays nothing until a Royal Carriage replays it: then it plays the next one,
            // so each replay goes on inside the last.
            let mut replayed = false;
            for _ in 0..20_000 {
                if matches!(g.asks(), Some((p, Asker::Turn(_), 0)) if p == P0) {
                    break;
                }
                let legal = g.legal();
                let wish = card(if replayed { id::THRONE_ROOM } else { id::ROYAL_CARRIAGE });
                let c = if legal.contains(&wish) { wish } else { Choice::Stop };
                replayed = c == card(id::ROYAL_CARRIAGE);
                g.step(c);
            }
            assert_eq!(g.count(Loc::Tavern(P0), id::ROYAL_CARRIAGE), 0, "every copy was called");
            println!("{ally}: stack {}/{bound}", g.max.stack);
            assert!(g.max.stack <= bound, "{ally}: {:?}", g.max);
            (g.max.stack, bound)
        };
        let (heard, unheard) = (run("Circle of Witches"), run("Cave Dwellers"));
        assert!(heard.0 >= unheard.0 + 8, "a window for each replay under the deepest: {heard:?} {unheard:?}");
        // One for each copy, and the frame by which Circle's trigger is deeper than Royal Carriage's.
        assert_eq!(heard.1, unheard.1 + 10 + 1);
        // A Prophecy that came true is asked as an Ally is, by the windows and by the bound alike:
        // without a window for each replay the bound would be below the stack reached.
        let (stack, bound) = run("Great Leader");
        assert!(stack > bound - 10, "{stack}/{bound}");
    }

    /// No kingdom of ten base-set cards is refused for a bound: the worst case holds both card
    /// players, Merchant, Moat and an Attack.
    #[test]
    fn no_kingdom_of_the_base_set_is_refused_for_a_bound() {
        let worst = [
            "Throne Room",
            "Vassal",
            "Merchant",
            "Moat",
            "Militia",
            "Bandit",
            "Sentry",
            "Poacher",
            "Market",
            "Library",
        ];
        let k = Kingdom::from_names(&worst, &[]).expect("runs");
        let bounds = (k.stack_bound(), k.pending_bound(), k.pinned_bound());
        println!("worst kingdom bounds: stack {} pending {} pinned {}", bounds.0, bounds.1, bounds.2);
        assert!(bounds.0 <= STACK_CAP && bounds.1 <= PENDING_CAP && bounds.2 <= IN_PLAY_CAP, "{bounds:?}");
        assert!(k.start(Rules::default(), &mut Rng::new(1)).is_ok());
        let mut rng = Rng::new(3);
        for _ in 0..2000 {
            let k = crate::selfcheck::random_kingdom(&mut rng);
            assert!(k.start(Rules::default(), &mut Rng::new(1)).is_ok());
        }
    }

    /// Every card of the game is somewhere, each player holds a first hand of the deck given, and
    /// the turn is the one asked for; cards the game does not have, and turn 0, are refused.
    #[test]
    fn a_game_taken_up_later_places_the_cards_named_and_no_others() {
        let k = Kingdom::from_names(&["Village", "Smithy"], &[]).expect("runs");
        let mut chance = crate::chance::Rng::new(7);
        let mine = [(id::COPPER, 4), (id::VILLAGE, 3), (id::SMITHY, 2)];
        let theirs = [(id::COPPER, 3), (id::ESTATE, 3)];
        let all = k.start(Rules::default(), &mut chance).expect("starts").zones.census();
        for (turn, mover) in [(1, Player::P0), (8, Player::P1), (9, Player::P0)] {
            let s = k
                .start_later(Rules::default(), turn, [&mine, &theirs], &[(id::COPPER, 5)], &mut chance)
                .expect("starts")
                .expect("the game has these cards");
            assert_eq!((s.turn.number, s.turn.player), (turn, mover));
            assert_eq!(s.zones.census(), all);
            let of = |p, c| s.owned_named(p, c);
            assert_eq!((s.owned(Player::P0), s.owned(Player::P1)), (9, 6));
            assert_eq!(
                (of(Player::P0, id::VILLAGE), of(Player::P0, id::SMITHY), of(Player::P1, id::ESTATE)),
                (3, 2, 3)
            );
            for p in [Player::P0, Player::P1] {
                assert_eq!(s.zones.size(Loc::Hand(p)), 5);
            }
        }
        let mut refused = |turn, cards: &[(CardId, u8)]| {
            let s = k.start_later(Rules::default(), turn, [cards, &[(id::VILLAGE, 5)]], &[], &mut chance);
            assert!(s.expect("starts").is_none());
        };
        refused(3, &[(id::VILLAGE, 6)]);
        refused(3, &[(id::WITCH, 1)]);
        refused(0, &mine);
    }

    /// Merchant registers one later effect, so each player can hold one entry: 2. It registers
    /// no host and plays no card, so one record is pinned. Caravan registers one later effect
    /// too, its own host: one more entry per player, and its ten copies pinned.
    #[test]
    fn merchant_needs_one_pending_entry_per_player() {
        let k = Kingdom::from_names(&["Merchant", "Moat", "Militia"], &[]).expect("runs");
        assert_eq!((k.pending_bound(), k.pinned_bound()), (2, 1));
        let k = Kingdom::from_names(&["Merchant", "Caravan"], &[]).expect("runs");
        assert_eq!((k.pending_bound(), k.pinned_bound()), (4, 11));
        let k = Kingdom::from_names(&["Merchant", "Caravan", "Outpost"], &[]).expect("runs");
        assert_eq!((k.pending_bound(), k.pinned_bound()), (6, 21), "Outpost's hold is one entry per player");
    }

    /// The pending and pinned bounds of kingdoms without a card that plays cards or registers a
    /// later effect: none pending, and only the play in progress pinned.
    #[test]
    fn kinds_that_play_no_card_and_register_nothing_need_no_pending_entry_and_one_pinned_record() {
        let k = Kingdom::from_names(&["Cellar", "Chapel", "Workshop", "Gardens", "Market"], &[]).expect("runs");
        assert_eq!((k.pending_bound(), k.pinned_bound()), (0, 1));
    }
}
