//! The self-check: complete games between simple agents over kingdoms drawn from the cards the
//! run loop runs, with the census, the zone invariants and the setup bounds checked after every
//! step, and a replay check of seeds and recorded choices.
//!
//! The turn cap is a property of this check, not a rule of the engine: a game that reaches it
//! is stopped and counted as capped.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;
use std::panic::{catch_unwind, AssertUnwindSafe};

use crate::card::{Live, Me, This};
use crate::cards::Impl;
use crate::chance::{Chance, DrawEvent, DrawPick, FateDeck, Rng};
use crate::decision::{Asker, Choice, Decision, Legal};
use crate::frame::{Counters, Frame, Measure, Paused, Started, Steps};
use crate::ids::{id, info, CardId, Class, Cost, Player, Slot, StateCard, Types, BOONS, HEXES};
use crate::observe::{Position, Zone};
use crate::par;
use crate::setup::{Kingdom, LANDSCAPES};
use crate::state::{Heir, Life, Rules, State};
use crate::turn::{About, EngineFrame, Flag, Phase, Step as TurnStep, TreasureAnswer, TurnKind, When};
use crate::view::{Entry, Journal, Play, Verb, Watched};
use crate::zones::{Counts, Loc, PlayRef, DECK_CAP};

#[path = "selfcheck/again.rs"]
mod again;
#[path = "selfcheck/allies.rs"]
mod allies;
#[cfg(test)]
#[path = "selfcheck/ally_scenes.rs"]
mod ally_scenes;
#[path = "selfcheck/alone.rs"]
mod alone;
#[path = "selfcheck/beside.rs"]
mod beside;
#[cfg(test)]
#[path = "selfcheck/bound_scenes.rs"]
mod bound_scenes;
#[path = "selfcheck/coffers.rs"]
mod coffers;
#[cfg(test)]
#[path = "selfcheck/coffers_scenes.rs"]
mod coffers_scenes;
#[path = "selfcheck/columns.rs"]
mod columns;
#[path = "selfcheck/favors.rs"]
mod favors;
#[path = "selfcheck/groups.rs"]
mod groups;
#[cfg(test)]
#[path = "selfcheck/join_scenes.rs"]
mod join_scenes;
#[path = "selfcheck/knights.rs"]
mod knights;
#[path = "selfcheck/landmarks.rs"]
mod landmarks;
#[path = "selfcheck/lasting.rs"]
mod lasting;
#[cfg(test)]
#[path = "selfcheck/lasting_scenes.rs"]
mod lasting_scenes;
#[path = "selfcheck/listeners.rs"]
mod listeners;
#[path = "selfcheck/mats.rs"]
mod mats;
#[path = "selfcheck/names.rs"]
mod names;
#[path = "selfcheck/nocturne.rs"]
mod nocturne;
#[cfg(test)]
#[path = "selfcheck/omen_scenes.rs"]
mod omen_scenes;
#[path = "selfcheck/owned.rs"]
mod owned;
#[cfg(test)]
#[path = "selfcheck/pile_scenes.rs"]
mod pile_scenes;
#[path = "selfcheck/prophecy.rs"]
mod prophecy;
#[path = "selfcheck/prosperity.rs"]
mod prosperity;
#[path = "selfcheck/repeats.rs"]
mod repeats;
#[path = "selfcheck/tallies.rs"]
mod tallies;
#[path = "selfcheck/tokens.rs"]
mod tokens;
#[path = "selfcheck/triggers.rs"]
mod triggers;
#[path = "selfcheck/villages.rs"]
mod villages;

pub use again::Again;
use again::AgainRecord;
use allies::AlliesRecord;
pub use alone::game_alone;
use beside::{Added, Beside};
use columns::ColumnRecord;
use groups::GroupRecord;
pub use landmarks::Landmarks;
pub use lasting::Lasting;
use lasting::LastingRecord;
use listeners::ListenerRecord;
pub use listeners::Listeners;
#[path = "selfcheck/moved.rs"]
mod moved;
#[path = "selfcheck/moved_b.rs"]
mod moved_b;
#[cfg(test)]
#[path = "selfcheck/moved_b_scenes.rs"]
mod moved_b_scenes;
use favors::FavorRecord;
pub use favors::Favors;
use mats::MatRecord;
pub use mats::Mats;
pub use moved::MovedOn;
use moved::MovedRecord;
pub use moved_b::MovedB;
use moved_b::MovedBRecord;
use names::NameRecord;
pub use owned::Owned;
use owned::OwnedRecord;
pub use prophecy::Prophecies;
use prophecy::ProphecyRecord;
use prosperity::ProsperityRecord;
use repeats::{Repeats, Told};
use tallies::Tallies;
use tokens::{cards_due, coins_due, next_hand, Lies, TokenRecord};
use triggers::TriggerRecord;
pub use triggers::Triggers;

#[path = "selfcheck/events.rs"]
mod events;
#[path = "selfcheck/looks.rs"]
mod looks;
#[path = "selfcheck/menagerie.rs"]
mod menagerie;
#[path = "selfcheck/rest_of_turn.rs"]
mod rest_of_turn;

#[cfg(test)]
#[path = "selfcheck/debt_b_scenes.rs"]
mod debt_b_scenes;

/// The 26 kingdom cards of the base set (Dominion2nd p.2). A self-check over these alone draws
/// the kingdoms it drew before the probe cards ran, seed for seed.
pub const BASE_SET: [&str; 26] = [
    "Artisan",
    "Bandit",
    "Bureaucrat",
    "Cellar",
    "Chapel",
    "Council Room",
    "Festival",
    "Gardens",
    "Harbinger",
    "Laboratory",
    "Library",
    "Market",
    "Merchant",
    "Militia",
    "Mine",
    "Moat",
    "Moneylender",
    "Poacher",
    "Remodel",
    "Sentry",
    "Smithy",
    "Throne Room",
    "Vassal",
    "Village",
    "Witch",
    "Workshop",
];

/// The default pool: the 33 kingdom cards the run loop ran before Pooka, which larger pools
/// (`pool`) add with the cards after it. In order: the base set, Caravan and Outpost (Seaside2nd p.4, p.5)
/// and Possession (Dominion-Alchemy-Rules p.5) in alphabetical order, then each card a later
/// unit made playable, in the order they came: Ratcatcher (Dominion-Adventures-Rules p.14) and
/// Band of Misfits (Dominion-Rules-DarkAges p.5), Royal Carriage (Dominion-Adventures-Rules
/// p.15) and Overlord (Q-0007). A self-check kingdom is ten of them, as the rulebook asks (Dominion2nd p.3). Appending keeps
/// every shorter prefix (`pool`) drawing the kingdoms it drew before the cards after it ran.
pub const KINGDOM_CARDS: [&str; 33] = [
    "Artisan",
    "Bandit",
    "Bureaucrat",
    "Caravan",
    "Cellar",
    "Chapel",
    "Council Room",
    "Festival",
    "Gardens",
    "Harbinger",
    "Laboratory",
    "Library",
    "Market",
    "Merchant",
    "Militia",
    "Mine",
    "Moat",
    "Moneylender",
    "Outpost",
    "Poacher",
    "Possession",
    "Remodel",
    "Sentry",
    "Smithy",
    "Throne Room",
    "Vassal",
    "Village",
    "Witch",
    "Workshop",
    "Ratcatcher",
    "Band of Misfits",
    "Royal Carriage",
    "Overlord",
];

/// `KINGDOM_CARDS` and Way of the Mouse (Dominion-Menagerie-Rules p.14), the first landscape
/// the run loop runs: pool 34. A landscape in a pool is not one of the ten piles: about half
/// the kingdoms drawn from it have it (`random_kingdom_of`).
pub const WAY_POOL: [&str; 34] = with_way();

const fn with_way() -> [&'static str; 34] {
    let mut out = [""; 34];
    let mut i = 0;
    while i < KINGDOM_CARDS.len() {
        out[i] = KINGDOM_CARDS[i];
        i += 1;
    }
    out[KINGDOM_CARDS.len()] = "Way of the Mouse";
    out
}

/// `WAY_POOL` and the Event Inheritance: pool 35. About half the kingdoms drawn from it have the
/// Event, drawn after the Way and apart from it (`with_ways`).
pub const EVENT_POOL: [&str; 35] = with_event();

const fn with_event() -> [&'static str; 35] {
    let mut out = [""; 35];
    let mut i = 0;
    while i < WAY_POOL.len() {
        out[i] = WAY_POOL[i];
        i += 1;
    }
    out[WAY_POOL.len()] = "Inheritance";
    out
}

/// `EVENT_POOL` and the Traits Cheap and Reckless: pool 36. About half the kingdoms drawn from it
/// have Cheap, Reckless or both on different piles, drawn after the Event (`with_ways`).
pub const TRAIT_POOL: [&str; 37] = with_traits();

const fn with_traits() -> [&'static str; 37] {
    let mut out = [""; 37];
    let mut i = 0;
    while i < EVENT_POOL.len() {
        out[i] = EVENT_POOL[i];
        i += 1;
    }
    out[EVENT_POOL.len()] = "Cheap";
    out[EVENT_POOL.len() + 1] = "Reckless";
    out
}

/// `TRAIT_POOL`, the Landmark Tomb, and Pooka with its Heirloom: pool 37. About half the kingdoms
/// drawn from it have Pooka in place of one of the ten piles, and about half have Tomb, each
/// drawn apart from the rest (`with_ways`).
pub const TOMB_POOL: [&str; 39] = with_tomb();

const fn with_tomb() -> [&'static str; 39] {
    let mut out = [""; 39];
    let mut i = 0;
    while i < TRAIT_POOL.len() {
        out[i] = TRAIT_POOL[i];
        i += 1;
    }
    out[TRAIT_POOL.len()] = "Tomb";
    out[TRAIT_POOL.len() + 1] = "Pooka";
    out
}

/// `TOMB_POOL` and Druid, with the Boons and Will-o'-Wisp it brings: pool 38. About half the
/// kingdoms drawn from it have Druid in place of one of the ten piles, or as Way of the Mouse's
/// card (`with_ways`).
pub const DRUID_POOL: [&str; 40] = with_druid();

const fn with_druid() -> [&'static str; 40] {
    let mut out = [""; 40];
    let mut i = 0;
    while i < TOMB_POOL.len() {
        out[i] = TOMB_POOL[i];
        i += 1;
    }
    out[TOMB_POOL.len()] = "Druid";
    out
}

/// `DRUID_POOL` and Werewolf, with the Hexes and the States it brings: pool 39. About half the
/// kingdoms drawn from it have Werewolf in place of one of the ten piles (`with_ways`).
pub const WEREWOLF_POOL: [&str; 41] = joined(&DRUID_POOL, &["Werewolf"]);

/// `TOMB_POOL` and the thirteen Seaside cards that needed nothing new of the kernel: pool 40. A
/// kingdom takes ten of its 46 pile cards, so each of the thirteen is in about one kingdom in
/// five.
pub const SEASIDE_POOL: [&str; 52] = joined(&TOMB_POOL, &SEASIDE);

const SEASIDE: [&str; 13] = [
    "Bazaar",
    "Fishing Village",
    "Merchant Ship",
    "Wharf",
    "Cutpurse",
    "Salvager",
    "Warehouse",
    "Lookout",
    "Sea Chart",
    "Tactician",
    "Sea Witch",
    "Tide Pools",
    "Astrolabe",
];

/// `SEASIDE_POOL` and the Plunder cards that needed nothing new of the kernel: pool 49.
pub const PLUNDER_POOL: [&str; 65] = joined(&SEASIDE_POOL, &PLUNDER);

const PLUNDER: [&str; 13] = [
    "Silver Mine",
    "Tools",
    "Pilgrim",
    "Maroon",
    "Swamp Shacks",
    "Pendant",
    "Crucible",
    "Figurine",
    "First Mate",
    "King's Cache",
    "Rope",
    "Longship",
    "Enlarge",
];

/// `SEASIDE_POOL` and the Empires cards that needed nothing new of the kernel: pool 45. Most of
/// its pile cards are older, so each new pile card is in about one kingdom in five, and each of
/// its Events in the games `with_ways` draws it for.
pub const EMPIRES_POOL: [&str; 65] = joined(&SEASIDE_POOL, &EMPIRES);

const EMPIRES: [&str; 13] = [
    "City Quarter",
    "Royal Blacksmith",
    "Sacrifice",
    "Chariot Race",
    "Delve",
    "Windfall",
    "Dominate",
    "Ritual",
    "Wedding",
    "Salt the Earth",
    "Legionary",
    "Advance",
    "Banquet",
];

/// The Events `with_ways` draws by their number, after every other landscape.
const EVENTS: [&str; 30] = joined(
    &joined::<24>(
        &[
            "Delve",
            "Windfall",
            "Dominate",
            "Ritual",
            "Wedding",
            "Salt the Earth",
            "Advance",
            "Banquet",
            "Amass",
            "Gather",
            "Sea Trade",
            "Ball",
            "Travelling Fair",
        ],
        &MENAGERIE_EVENTS,
    ),
    &["Expedition", "Quest", "Scouting Party", "Credit", "Asceticism", "Practice"],
);

/// `INTRIGUE_POOL` and the Menagerie Events that needed next to nothing new of the kernel: pool
/// 61.
pub const MENAGERIE_EVENTS_POOL: [&str; 88] = joined(&INTRIGUE_POOL, &MENAGERIE_EVENTS);

const MENAGERIE_EVENTS: [&str; 11] = [
    "Ride",
    "Stampede",
    "Bargain",
    "Alliance",
    "Toil",
    "Demand",
    "Gamble",
    "Desperation",
    "March",
    "Enhance",
    "Populate",
];

/// `DRUID_POOL` and the six Alchemy cards that needed nothing new of the kernel: pool 41.
pub const ALCHEMY_POOL: [&str; 46] = with_alchemy();

const ALCHEMY: [&str; 6] = ["Familiar", "University", "Apprentice", "Transmute", "Philosopher's Stone", "Vineyard"];

const fn with_alchemy() -> [&'static str; 46] {
    let mut out = [""; 46];
    let mut i = 0;
    while i < DRUID_POOL.len() {
        out[i] = DRUID_POOL[i];
        i += 1;
    }
    let mut j = 0;
    while j < ALCHEMY.len() {
        out[DRUID_POOL.len() + j] = ALCHEMY[j];
        j += 1;
    }
    out
}

/// `SEASIDE_POOL` and the Menagerie cards that needed nothing new of the kernel: pool 47. The
/// Horse pile comes with the cards that gain Horses and is no card of the pool.
pub const MENAGERIE_POOL: [&str; 58] = joined(&SEASIDE_POOL, &MENAGERIE_A);

const MENAGERIE_A: [&str; 6] = ["Supplies", "Groom", "Scrap", "Hunting Lodge", "Paddock", "Barge"];

/// `SEASIDE_POOL` and the Adventures cards that needed nothing new of the kernel: pool 46.
pub const ADVENTURES_A_POOL: [&str; 62] = joined(&SEASIDE_POOL, &ADVENTURES_A);

const ADVENTURES_A: [&str; 10] = [
    "Treasure Trove",
    "Artificer",
    "Magpie",
    "Trade",
    "Dungeon",
    "Amulet",
    "Guide",
    "Transmogrify",
    "Distant Lands",
    "Miser",
];

/// The Nocturne cards that needed next to nothing new of the kernel.
const NOCTURNE_B: [&str; 11] = [
    "Bard",
    "Tragic Hero",
    "Conclave",
    "Cobbler",
    "Raider",
    "Skulk",
    "Cursed Village",
    "Idol",
    "Shepherd",
    "Pixie",
    "Fool",
];

/// `INTRIGUE_POOL` and those eleven: pool 50.
pub const NOCTURNE_POOL: [&str; 88] = joined(&INTRIGUE_POOL, &NOCTURNE_B);

/// Every card setup accepts: pool 0. It grows with the engine, so its kingdoms change with every
/// card added and its games compare with no other version's; the pools that keep a number keep
/// their games. Cards of two of the lists joined here meet only in this pool, except where a
/// numbered pool says otherwise.
pub const EVERY_CARD: [&str; 330] = joined(&EVERY_CARD_BUT_OMENS, &OMENS);

const EVERY_CARD_BUT_OMENS: [&str; 325] = joined(&EVERY_CARD_BUT_PLAYED_AGAIN, &PLAYED_AGAIN);

const EVERY_CARD_BUT_PLAYED_AGAIN: [&str; 321] = joined(&EVERY_CARD_BUT_LASTING, &LASTING);

const EVERY_CARD_BUT_LASTING: [&str; 318] = joined(&EVERY_CARD_BUT_REST, &REST_CARDS);

const EVERY_CARD_BUT_REST: [&str; 309] = joined(&EVERY_CARD_BUT_FAVORS, &FAVORS);

const EVERY_CARD_BUT_FAVORS: [&str; 304] = joined(&EVERY_CARD_BUT_MOVED_B, &MOVED_B);

const EVERY_CARD_BUT_MOVED_B: [&str; 298] = joined(
    &joined::<291>(
        &joined::<281>(
            &joined::<279>(
                &joined::<273>(
                    &joined::<270>(
                        &joined::<263>(
                            &joined::<260>(&joined::<256>(&EVERY_CARD_BUT_COLUMNS, &TOKENS), &OWNED),
                            &COLUMNS,
                        ),
                        &VILLAGES,
                    ),
                    &MOVED,
                ),
                &AROUND_DEBT,
            ),
            &SHUFFLED,
        ),
        &COFFERS_CARDS,
    ),
    &LOOKS_B,
);

/// The cards whose effect lasts through the other player's turn, until their player's next one.
const LASTING: [&str; 3] = ["Swamp Hag", "Lighthouse", "Enchantress"];

/// `DEBT_POOL` and those cards: pool 70.
pub const LASTING_POOL: [&str; 105] = joined(&DEBT_POOL, &LASTING);

/// The cards that bring a shuffled pile: Cultist the Ruins, and Dame Anna, who names the Knights.
const SHUFFLED: [&str; 2] = ["Cultist", "Dame Anna"];

/// `COLUMN_POOL` and those: pool 71.
pub const SHUFFLED_POOL: [&str; 94] = joined(&COLUMN_POOL, &SHUFFLED);

/// The Liaison and the Allies, one of which is in every game with a Liaison.
const FAVORS: [&str; 5] = ["Underling", "Cave Dwellers", "Circle of Witches", "Trappers' Lodge", "Coastal Haven"];

/// `VILLAGE_POOL`, the cards that act after an Action has resolved, and those five: pool 72.
pub const FAVOR_POOL: [&str; 102] = joined(&joined::<97>(&VILLAGE_POOL, &["Baker"]), &FAVORS);

/// The Omens and the Prophecies, one of which is in every game with an Omen.
const OMENS: [&str; 5] = ["Rustic Village", "Poet", "Growth", "Great Leader", "Kind Emperor"];

/// `FAVOR_POOL` and those five, so that a game can have an Ally and a Prophecy: pool 79.
pub const OMEN_POOL: [&str; 107] = joined(&FAVOR_POOL, &OMENS);

/// The cards of Renaissance and Guilds around Coffers and Villagers.
const COFFERS_CARDS: [&str; 10] = [
    "Candlestick Maker",
    "Plaza",
    "Butcher",
    "Lackeys",
    "Spices",
    "Silk Merchant",
    "Recruiter",
    "Sculptor",
    "Villain",
    "Priest",
];

/// `INTRIGUE_POOL`, those ten and the partners they meet: pool 73.
pub const COFFERS_POOL: [&str; 91] =
    joined(&joined::<87>(&INTRIGUE_POOL, &COFFERS_CARDS), &["Sewers", "Watchtower", "Baker", "Ducat"]);

/// The cards that play a card again, wherever it is by then, or from the deck.
const PLAYED_AGAIN: [&str; 4] = ["Crown", "Procession", "Crystal Ball", "Specialist"];

/// `LASTING_POOL` and those cards: pool 77.
pub const PLAYED_AGAIN_POOL: [&str; 109] = joined(&LASTING_POOL, &PLAYED_AGAIN);

/// The cards that move the card just gained, that name their own place of gain, and that act when
/// discarded.
const MOVED: [&str; 3] = ["Watchtower", "Den of Sin", "Tunnel"];

const EVERY_CARD_BUT_EVENTS: [&str; 240] = joined(&WITHOUT_RENAISSANCE, &RENAISSANCE_RISING);

const EVERY_CARD_BUT_COLUMNS: [&str; 251] = joined(&EVERY_CARD_BUT_EVENTS, &MENAGERIE_EVENTS);

/// The piles of several kinds in a public order, each by its first card.
const COLUMNS: [&str; 3] = ["Settlers", "Patrician", "Humble Castle"];

/// `INTRIGUE_POOL`, the cards of `TRIGGERS`, the listeners and those piles: pool 65.
pub const COLUMN_POOL: [&str; 92] = joined(&LISTENER_POOL, &COLUMNS);

const WITHOUT_RENAISSANCE: [&str; 229] = joined(&WITHOUT_GROUPS, &SET_ASIDE_GROUPS);

const WITHOUT_GROUPS: [&str; 226] = joined(&WITHOUT_NOCTURNE, &NOCTURNE_B);

const WITHOUT_NOCTURNE: [&str; 215] = joined(
    &joined::<204>(
        &joined::<195>(
            &joined::<192>(
                &joined::<181>(
                    &joined::<169>(
                        &joined::<157>(&joined::<144>(&joined::<126>(&BATCH_ONE, &HINTERLANDS), &INTRIGUE), &EMPIRES),
                        &DARK_AGES,
                    ),
                    &PROSPERITY,
                ),
                &CORNUCOPIA,
            ),
            &LISTENING,
        ),
        &ALLIES,
    ),
    &LANDMARKS,
);

/// `INTRIGUE_POOL` and the nine Allies cards that needed nothing new of the kernel: pool 55.
pub const ALLIES_POOL: [&str; 86] = joined(&INTRIGUE_POOL, &ALLIES);

const ALLIES: [&str; 9] =
    ["Town", "Innkeeper", "Marquis", "Hunter", "Sentinel", "Modify", "Carpenter", "Courier", "Barbarian"];

/// The first cards of the spent tokens.
const TOKENS: [&str; 5] = ["Baker", "Relic", "Ducat", "Acting Troupe", "Ball"];

const SET_ASIDE_GROUPS: [&str; 3] = ["Archive", "Gear", "Crypt"];

/// `INTRIGUE_POOL` and the three cards whose plays set aside a group of their own: pool 60.
pub const GROUP_POOL: [&str; 80] = joined(&INTRIGUE_POOL, &SET_ASIDE_GROUPS);

const BATCH_ONE: [&str; 115] = joined(
    &joined::<106>(
        &joined::<93>(&joined::<83>(&joined::<70>(&BEFORE_M2, &MENAGERIE_A), &PLUNDER), &ADVENTURES_A),
        &joined::<13>(&WAYS_A, &WAYS_B),
    ),
    &TRIGGERS,
);

const BEFORE_M2: [&str; 64] = joined(&joined::<60>(&joined::<54>(&WEREWOLF_POOL, &SEASIDE), &ALCHEMY), &MATS);

/// `DRUID_POOL` and the Dark Ages cards that needed next to nothing new of the kernel: pool 43. A
/// kingdom takes ten of its 46 pile cards, so each of the twelve is in about one kingdom in
/// five.
pub const DARK_AGES_POOL: [&str; 52] = joined(&DRUID_POOL, &DARK_AGES);

const DARK_AGES: [&str; 12] = [
    "Altar",
    "Armory",
    "Count",
    "Forager",
    "Ironmonger",
    "Junk Dealer",
    "Poor House",
    "Sage",
    "Scavenger",
    "Storeroom",
    "Vagrant",
    "Wandering Minstrel",
];

/// Pools 41 and 40 together and the eighteen Intrigue cards that needed nothing new of the
/// kernel: pool 52.
pub const INTRIGUE_POOL: [&str; 77] = joined(&joined::<59>(&ALCHEMY_POOL, &SEASIDE), &INTRIGUE);

const INTRIGUE: [&str; 18] = [
    "Harem",
    "Duke",
    "Mill",
    "Courtyard",
    "Shanty Town",
    "Baron",
    "Trading Post",
    "Upgrade",
    "Ironworks",
    "Replace",
    "Swindler",
    "Wishing Well",
    "Steward",
    "Nobles",
    "Minion",
    "Torturer",
    "Pawn",
    "Courtier",
];

/// `INTRIGUE_POOL` and the Renaissance and Rising Sun cards and Events that needed nothing new of
/// the kernel: pool 56.
pub const RENAISSANCE_RISING_POOL: [&str; 88] = joined(&INTRIGUE_POOL, &RENAISSANCE_RISING);

const RENAISSANCE_RISING: [&str; 11] = [
    "Hideout",
    "Scholar",
    "Seer",
    "Old Witch",
    "Aristocrat",
    "Artist",
    "Rice",
    "Rice Broker",
    "Amass",
    "Gather",
    "Sea Trade",
];

/// The cards of pools 40 and 41 and the Hinterlands cards that needed nothing new of the kernel:
/// pool 51. A kingdom takes ten of its pile cards.
pub const HINTERLANDS_POOL: [&str; 70] = joined(&BEFORE_HINTERLANDS, &HINTERLANDS);

const BEFORE_HINTERLANDS: [&str; 59] = joined(&ALCHEMY_POOL, &SEASIDE);

const HINTERLANDS: [&str; 11] = [
    "Crossroads",
    "Oasis",
    "Margrave",
    "Stables",
    "Spice Merchant",
    "Wheelwright",
    "Witch's Hut",
    "Jack of All Trades",
    "Develop",
    "Cartographer",
    "Highway",
];

/// `ALCHEMY_POOL`, the Seaside cards of pools 40 and 42 and the first twelve Prosperity cards:
/// pool 53. Druid and the Alchemy cards meet the Seaside cards from here.
pub const PROSPERITY_POOL: [&str; 75] =
    joined(&joined::<63>(&joined::<59>(&ALCHEMY_POOL, &SEASIDE), &MATS), &PROSPERITY);

/// `PROSPERITY_POOL` and the first cards of the spent tokens: pool 59.
pub const TOKEN_POOL: [&str; 80] = joined(&PROSPERITY_POOL, &TOKENS);

const PROSPERITY: [&str; 12] = [
    "Worker's Village",
    "Monument",
    "Bank",
    "Expand",
    "Bishop",
    "Rabble",
    "City",
    "Magnate",
    "Vault",
    "Anvil",
    "Forge",
    "King's Court",
];

/// The Seaside cards that put cards on a mat or set them aside, and Treasure Map.
const MATS: [&str; 4] = ["Island", "Native Village", "Haven", "Treasure Map"];

/// `SEASIDE_POOL` and those four: pool 42.
pub const MAT_POOL: [&str; 56] = joined(&SEASIDE_POOL, &MATS);

/// The cards of pool 41 and the thirteen Seaside cards, and the six Ways that are no kind of card:
/// pool 48. About half its kingdoms without Way of the Mouse have one of the six (`with_ways`).
pub const WAYS_POOL: [&str; 65] = joined(&BEFORE_WAYS, &WAYS_A);

const BEFORE_WAYS: [&str; 59] = joined(&ALCHEMY_POOL, &SEASIDE);

/// The Ways that play no card: those of pool 48, those of pool 62 and that of pool 75.
const PLAIN_WAYS: [&str; 14] = joined(&joined::<13>(&WAYS_A, &WAYS_B), &["Way of the Seal"]);

const WAYS_A: [&str; 6] =
    ["Way of the Mole", "Way of the Owl", "Way of the Ox", "Way of the Rat", "Way of the Sheep", "Way of the Squirrel"];

pub(crate) const WAYS_B: [&str; 7] = [
    "Way of the Butterfly",
    "Way of the Goat",
    "Way of the Horse",
    "Way of the Monkey",
    "Way of the Mule",
    "Way of the Otter",
    "Way of the Pig",
];

/// The cards of Empires and Rising Sun around Debt.
const AROUND_DEBT: [&str; 6] = ["Root Cellar", "Imperial Envoy", "Forum", "Craftsman", "Gold Mine", "Engineer"];

/// `WAYS_B_POOL` and those six: pool 67.
pub const DEBT_POOL: [&str; 102] = joined(&WAYS_B_POOL, &AROUND_DEBT);

/// Cards and Events of Renaissance and Adventures that look, take and lower costs.
const LOOKS_B: [&str; 7] =
    ["Inventor", "Expedition", "Mountain Village", "Experiment", "Quest", "Raze", "Scouting Party"];

/// `DEBT_POOL` and those: pool 68.
pub const LOOKS_B_POOL: [&str; 109] = joined(&DEBT_POOL, &LOOKS_B);

/// `LISTENER_POOL` and seven more plain Ways: pool 62. Setup refuses Way of the Horse or Way of
/// the Butterfly beside an Action Duration that can be played again, so those kingdoms have no Way.
pub const WAYS_B_POOL: [&str; 96] = joined(&LISTENER_POOL, &WAYS_B);
/// The cards of Cornucopia and Guilds that needed nothing new of the kernel.
const CORNUCOPIA: [&str; 11] = [
    "Fairgrounds",
    "Shop",
    "Menagerie",
    "Hamlet",
    "Hunting Party",
    "Horn of Plenty",
    "Carnival",
    "Remake",
    "Advisor",
    "Jester",
    "Soothsayer",
];

/// `MAT_POOL` and those eleven: pool 54.
pub const CORNUCOPIA_POOL: [&str; 67] = joined(&MAT_POOL, &CORNUCOPIA);

/// The Dark Ages and Adventures cards that act when they are gained or trashed themselves, the
/// Reactions that leave the hand, and the Reserve card called after any Action.
pub(crate) const TRIGGERS: [&str; 9] = [
    "Rats",
    "Squire",
    "Hunting Grounds",
    "Catacombs",
    "Market Square",
    "Beggar",
    "Lost City",
    "Port",
    "Coin of the Realm",
];

/// `MAT_POOL` and those nine: pool 44.
pub const TRIGGER_POOL: [&str; 65] = joined(&MAT_POOL, &TRIGGERS);

const fn joined<const N: usize>(first: &[&'static str], then: &[&'static str]) -> [&'static str; N] {
    assert!(first.len() + then.len() == N);
    let mut out = [""; N];
    let mut i = 0;
    while i < N {
        out[i] = if i < first.len() { first[i] } else { then[i - first.len()] };
        i += 1;
    }
    out
}

/// The Landmarks that only score.
const LANDMARKS: [&str; 11] = [
    "Bandit Fort",
    "Fountain",
    "Keep",
    "Museum",
    "Obelisk",
    "Orchard",
    "Palace",
    "Tower",
    "Triumphal Arch",
    "Wall",
    "Wolf Den",
];

/// `INTRIGUE_POOL` and those eleven: pool 57. A kingdom drawn from it has up to two Landmarks,
/// Tomb among them (`with_ways`).
pub const LANDMARK_POOL: [&str; 88] = joined(&INTRIGUE_POOL, &LANDMARKS);

/// Up to three of them stand in a kingdom, though a player has two cubes.
const PROJECTS: [&str; 3] = ["Barracks", "Fair", "Sewers"];

/// The Projects, and the card that gives the Flag.
const OWNED: [&str; 4] = ["Flag Bearer", "Barracks", "Fair", "Sewers"];

/// `INTRIGUE_POOL`, the cards of `TRIGGERS`, which gain and trash in the windows Sewers acts in,
/// Ducat, whose gain trashes, and those four: pool 66.
pub const OWNED_POOL: [&str; 91] = joined(&joined::<87>(&joined::<86>(&INTRIGUE_POOL, &TRIGGERS), &["Ducat"]), &OWNED);

/// The cards that act each time their player gains a card for the rest of the turn.
const LISTENING: [&str; 3] = ["Haggler", "Collection", "Hoard"];

/// `INTRIGUE_POOL`, the cards of `TRIGGERS`, two of which act in the gain windows these three act
/// in, and those three: pool 58.
pub const LISTENER_POOL: [&str; 89] = joined(&joined::<86>(&INTRIGUE_POOL, &TRIGGERS), &LISTENING);

/// `LISTENER_POOL` and seven cards of Hinterlands and Intrigue: pool 63.
pub const VILLAGE_POOL: [&str; 96] = joined(&LISTENER_POOL, &VILLAGES);

const VILLAGES: [&str; 7] = ["Bridge", "Mining Village", "Nomads", "Border Village", "Farmland", "Inn", "Souk"];
/// `LISTENER_POOL`, Groom and the cards of `MOVED`: pool 64. Cards that gain, discard and look at
/// the deck beside every listener on a gain and those that act on the moved card itself.
pub const MOVED_POOL: [&str; 93] = joined(&joined::<90>(&LISTENER_POOL, &["Groom"]), &MOVED);

/// `INTRIGUE_POOL`, the cards of `MOVED_B` and those they act beside that it lacks: pool 75.
pub const MOVED_B_POOL: [&str; 89] = joined(&joined::<83>(&INTRIGUE_POOL, &MOVED_B), &MOVED_B_PARTNERS);

/// Cards that use the card just gained.
const MOVED_B: [&str; 6] = ["Ghost Town", "Night Watchman", "Tracker", "Way of the Seal", "Travelling Fair", "Tiara"];
const MOVED_B_PARTNERS: [&str; 6] = ["Watchtower", "Den of Sin", "Tunnel", "Haggler", "Highway", "Hoard"];

/// The cards of Rising Sun, Allies and Empires around Debt and the rest of the turn.
const REST_CARDS: [&str; 9] = [
    "Litter",
    "Credit",
    "Asceticism",
    "Change",
    "Snake Witch",
    "Practice",
    "Capital City",
    "Galleria",
    "Groundskeeper",
];

/// `INTRIGUE_POOL`, those and the partners it lacks: pool 74.
pub const REST_OF_TURN_POOL: [&str; 91] =
    joined(&joined::<86>(&INTRIGUE_POOL, &REST_CARDS), &["Gold Mine", "Engineer", "Highway", "Haggler", "Supplies"]);

/// Watchtower and Sewers in every kingdom whose bounds allow it (`has_both`), beside the cards that
/// act when they are gained or trashed and those whose record counts what a gain or a trash leaves:
/// pool 69. One effect moves a card another has just gained, or trashes inside its instructions.
pub const MOVED_AGAIN_POOL: [&str; 47] = [
    "Watchtower",
    "Barge",
    "Bard",
    "Border Village",
    "Catacombs",
    "Cobbler",
    "Crucible",
    "Cursed Village",
    "Den of Sin",
    "Ducat",
    "Farmland",
    "Flag Bearer",
    "Groom",
    "Haggler",
    "Hoard",
    "Humble Castle",
    "Hunting Grounds",
    "Lost City",
    "Market Square",
    "Militia",
    "Nomads",
    "Old Witch",
    "Patrician",
    "Port",
    "Possession",
    "Rats",
    "Scrap",
    "Settlers",
    "Skulk",
    "Souk",
    "Squire",
    "Throne Room",
    "Treasure Map",
    "Tunnel",
    "Vault",
    "Witch",
    "Workshop",
    "Druid",
    "Werewolf",
    "Sewers",
    "Tomb",
    "Reckless",
    "Trade",
    "Way of the Butterfly",
    "Way of the Goat",
    "Way of the Mouse",
    "Way of the Rat",
];

/// Whether each kingdom of the pool whose pile cards are `cards` has Watchtower and Sewers: the one
/// pool that names Watchtower first.
fn has_both(cards: &[&str]) -> bool {
    cards.first() == Some(&"Watchtower")
}

/// The pool numbered `n`, which up to 35 is its size: the base set alone (26), the first `n` of
/// `KINGDOM_CARDS`, from the 29 of the probe unit that ran Caravan, Outpost and Possession, all of
/// them and Way of the Mouse (34, `WAY_POOL`), those and Inheritance (35, `EVENT_POOL`), those and
/// the two Traits (36, `TRAIT_POOL`), those, Tomb and Pooka (37, `TOMB_POOL`), those and Druid
/// (38, `DRUID_POOL`), those and Werewolf (39, `WEREWOLF_POOL`), those of 37 and thirteen Seaside
/// cards (40, `SEASIDE_POOL`), those of 38 and the Alchemy cards (41, `ALCHEMY_POOL`), those of
/// 40 and four more Seaside cards (42, `MAT_POOL`), those of 38 and the Dark Ages cards (43, `DARK_AGES_POOL`), those of 42 and nine more (44,
/// `TRIGGER_POOL`), those of 40 and the Empires cards (45, `EMPIRES_POOL`), Adventures cards (46,
/// `ADVENTURES_A_POOL`), Menagerie cards (47, `MENAGERIE_POOL`) or Plunder cards (49,
/// `PLUNDER_POOL`), those of 40 and 41 and the plain Ways (48, `WAYS_POOL`), those of 52
/// and the Nocturne cards (50, `NOCTURNE_POOL`), the Hinterlands cards
/// (51, `HINTERLANDS_POOL`) or the Intrigue cards (52, `INTRIGUE_POOL`), those of 41 and 42 and the Prosperity cards
/// (53, `PROSPERITY_POOL`), those of 42 and the Cornucopia and Guilds cards (54,
/// `CORNUCOPIA_POOL`), those of 52 and the nine Allies cards (55, `ALLIES_POOL`), those of 52 and
/// the Renaissance and Rising Sun cards (56, `RENAISSANCE_RISING_POOL`), those of 52 and the
/// scoring Landmarks (57, `LANDMARK_POOL`), those of 52, the nine of 44 and the cards that act on
/// each gain (58, `LISTENER_POOL`), those of 53 and the first cards of the
/// spent tokens (59, `TOKEN_POOL`), those of 52 and Archive, Gear and Crypt (60, `GROUP_POOL`),
/// those of 52 and the Menagerie Events (61, `MENAGERIE_EVENTS_POOL`), those of 58 and seven
/// more plain Ways (62, `WAYS_B_POOL`), those of 58 and seven cards of Hinterlands and Intrigue
/// (63, `VILLAGE_POOL`), those of 58, Groom, Watchtower, Den of Sin and Tunnel (64, `MOVED_POOL`),
/// those of 58 and the piles of several kinds (65, `COLUMN_POOL`), those of 52, the nine of 44,
/// Ducat, the Projects and Flag Bearer (66, `OWNED_POOL`), those of 62 and the cards around Debt
/// (67, `DEBT_POOL`), those of 67 and cards and Events of Renaissance and Adventures (68,
/// `LOOKS_B_POOL`), Watchtower and Sewers beside the cards that act when gained or trashed
/// (69, `MOVED_AGAIN_POOL`), those of 67 and the cards whose effect lasts until their player's
/// next turn (70, `LASTING_POOL`), those of 65 and the cards with a shuffled pile (71, `SHUFFLED_POOL`),
/// those of 63, Underling and the Allies (72, `FAVOR_POOL`), those of 52 and ten cards around
/// Coffers and Villagers with their partners (73, `COFFERS_POOL`), those of 52 and the cards around Debt
/// and the rest of the turn (74, `REST_OF_TURN_POOL`), those of 52 and the cards that use the
/// card just gained (75, `MOVED_B_POOL`), those of 70 and the cards that play a card again or from
/// the deck (77, `PLAYED_AGAIN_POOL`), or those of 72, the Omens and the Prophecies (79,
/// `OMEN_POOL`). Each draws, seed for seed,
/// the kingdoms the self-check drew when its last card was the newest one the engine ran, so the
/// games of a kingdom without the newer cards compare byte for byte. Pool 0 is
/// every card setup accepts (`EVERY_CARD`), which has no such games.
pub fn pool(n: usize) -> Option<&'static [&'static str]> {
    match n {
        0 => Some(&EVERY_CARD),
        26 => Some(&BASE_SET),
        29..=33 => KINGDOM_CARDS.get(..n),
        34 => Some(&WAY_POOL),
        35 => Some(&EVENT_POOL),
        36 => Some(&TRAIT_POOL),
        37 => Some(&TOMB_POOL),
        38 => Some(&DRUID_POOL),
        39 => Some(&WEREWOLF_POOL),
        40 => Some(&SEASIDE_POOL),
        41 => Some(&ALCHEMY_POOL),
        42 => Some(&MAT_POOL),
        43 => Some(&DARK_AGES_POOL),
        44 => Some(&TRIGGER_POOL),
        45 => Some(&EMPIRES_POOL),
        46 => Some(&ADVENTURES_A_POOL),
        47 => Some(&MENAGERIE_POOL),
        48 => Some(&WAYS_POOL),
        49 => Some(&PLUNDER_POOL),
        50 => Some(&NOCTURNE_POOL),
        51 => Some(&HINTERLANDS_POOL),
        52 => Some(&INTRIGUE_POOL),
        53 => Some(&PROSPERITY_POOL),
        54 => Some(&CORNUCOPIA_POOL),
        55 => Some(&ALLIES_POOL),
        56 => Some(&RENAISSANCE_RISING_POOL),
        57 => Some(&LANDMARK_POOL),
        58 => Some(&LISTENER_POOL),
        59 => Some(&TOKEN_POOL),
        60 => Some(&GROUP_POOL),
        61 => Some(&MENAGERIE_EVENTS_POOL),
        62 => Some(&WAYS_B_POOL),
        63 => Some(&VILLAGE_POOL),
        64 => Some(&MOVED_POOL),
        75 => Some(&MOVED_B_POOL),
        65 => Some(&COLUMN_POOL),
        66 => Some(&OWNED_POOL),
        67 => Some(&DEBT_POOL),
        68 => Some(&LOOKS_B_POOL),
        69 => Some(&MOVED_AGAIN_POOL),
        70 => Some(&LASTING_POOL),
        71 => Some(&SHUFFLED_POOL),
        72 => Some(&FAVOR_POOL),
        73 => Some(&COFFERS_POOL),
        74 => Some(&REST_OF_TURN_POOL),
        77 => Some(&PLAYED_AGAIN_POOL),
        79 => Some(&OMEN_POOL),
        _ => None,
    }
}

/// Kingdom piles in a self-check game (Dominion2nd p.3).
const KINGDOM_SIZE: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Agent {
    /// Every legal choice equally likely.
    Uniform,
    /// Buys the most expensive card it can afford, plays every Treasure at once, plays an
    /// Action whenever it can, and chooses uniformly elsewhere.
    Greedy,
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub games: u64,
    pub seed: u64,
    pub agent: Agent,
    /// Turns after which a game is stopped and counted as capped.
    pub turn_cap: u16,
    /// The kingdom cards the games' kingdoms are drawn from: `KINGDOM_CARDS`, or `BASE_SET`.
    pub pool: &'static [&'static str],
}

/// Highest values over all games, beside the bounds setup derived for them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Maxima {
    pub stack: usize,
    pub stack_bound: usize,
    pub records: usize,
    pub pinned: usize,
    pub pinned_bound: usize,
    pub pending: usize,
    pub pending_bound: usize,
    pub deck: usize,
    pub cards: usize,
    /// The longest queue of extra turns waiting.
    pub extra_turn_queue: usize,
}

/// The most distinct failures a report names.
const DISTINCT: usize = 20;

#[derive(Clone, Debug)]
pub struct Distinct {
    pub game: u64,
    pub message: String,
}

impl Distinct {
    /// Whether `a` and `b` are one failure: the same message once every number is left out.
    fn alike(a: &str, b: &str) -> bool {
        let words = |m: &str| m.replace(|c: char| c.is_ascii_digit(), "");
        words(a) == words(b)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub agent: Option<Agent>,
    pub games: u64,
    /// Calls to `State::step`: every decision the engine returned.
    pub steps: u64,
    /// The steps whose decision had two or more legal choices. Games alternate
    /// `Rules::auto_single` on and off, so the forced decisions of the games with it off are
    /// steps and not decisions.
    pub decisions: u64,
    pub turns: u64,
    pub capped: u64,
    pub panics: u64,
    pub census_failures: u64,
    pub invariant_failures: u64,
    pub first_failure: Option<String>,
    /// Each distinct failure once, in the order of the first game with it.
    pub distinct: Vec<Distinct>,
    /// Plays per card, counted from the choices that play cards.
    pub plays: BTreeMap<CardId, u64>,
    /// Steps per decision kind: the asker (a phase or a card) and the pause's position.
    pub kinds: BTreeMap<String, u64>,
    pub wins: [u64; Player::COUNT],
    pub ties: u64,
    pub maxima: Maxima,
    /// Extra turns taken: Outpost turns, then possessed turns.
    pub extra_turns: [u64; 2],
    /// Extra turns not taken by the 2023 limits: Outpost turns, then possessed turns.
    pub extra_turns_not_taken: [u64; 2],
    pub reserve: Reserve,
    pub misfits: Misfits,
    pub overlords: Overlords,
    pub ways: Ways,
    pub events: Events,
    pub traits: Traits,
    pub tombs: Tombs,
    pub pookas: Pookas,
    pub druids: Druids,
    pub empires: Empires,
    pub werewolves: Werewolves,
    pub mats: Mats,
    pub triggers: Triggers,
    pub landmarks: Landmarks,
    pub listeners: Listeners,
    pub lasting: Lasting,
    /// The cards that play a card again or from the deck.
    pub again: Again,
    pub moved: MovedOn,
    pub moved_b: MovedB,
    pub owned: Owned,
    pub favors: Favors,
    pub prophecies: Prophecies,
}

/// Tomb: the games whose kingdom had it, and the victory tokens players took, which each game's
/// end compares with the cards they trashed, counted from the choices (`TrashRecord::differs`).
/// Of the tokens: those a possessed player took in the possessed turn, and those the victim of a
/// Bandit took in the other player's turn. Printed only when a game had Tomb.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tombs {
    pub games: u64,
    pub tokens: u64,
    pub possessed: u64,
    pub victims: u64,
}

impl Tombs {
    fn absorb(&mut self, later: &Tombs) {
        let Tombs { games, tokens, possessed, victims } = *later;
        self.games += games;
        self.tokens += tokens;
        self.possessed += possessed;
        self.victims += victims;
    }
}

/// Pooka and its Heirloom: the games whose kingdom had it, the Treasures its plays trashed, and
/// the plays of Cursed Gold. Printed only when a game had Pooka.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pookas {
    pub games: u64,
    pub trashed: u64,
    pub cursed_golds: u64,
}

impl Pookas {
    fn absorb(&mut self, later: &Pookas) {
        let Pookas { games, trashed, cursed_golds } = *later;
        self.games += games;
        self.trashed += trashed;
        self.cursed_golds += cursed_golds;
    }
}

/// Druid: the games that had it, the Boons received through it by kind (in the order of `BOONS`),
/// the Will-o'-Wisps gained, the cards a Will-o'-Wisp showed and left on the deck, and the draws
/// of The River's Gift at the end of a turn, all as `DruidRecord` counts them. Printed only when a
/// game had Druid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Druids {
    pub games: u64,
    pub received: [u64; BOONS.len()],
    pub wisps: u64,
    pub shown_left: u64,
    pub river_draws: u64,
}

impl Druids {
    fn absorb(&mut self, later: &Druids) {
        let Druids { games, received, wisps, shown_left, river_draws } = *later;
        self.games += games;
        self.received.iter_mut().zip(received).for_each(|(n, x)| *n += x);
        self.wisps += wisps;
        self.shown_left += shown_left;
        self.river_draws += river_draws;
    }
}

/// What a game with Druid should show, kept from the choices and the public log and never from
/// the engine's Boon decks or pending effects, which it is compared with after every step.
#[derive(Clone, Copy, Debug)]
struct DruidRecord {
    /// `TokenRecord::at_cleanup` after the latest step.
    token: Lies,
    /// The three Boons dealt for Druid, read from the first state.
    three: [CardId; 3],
    counts: Druids,
    /// The Boon chosen in the step in progress, and the player who receives it.
    chosen: Option<(Player, CardId)>,
    /// The turn in progress: The River's Gifts each player chose, and of them the draws made.
    rivers: [u8; Player::COUNT],
    /// Plays by Way of the Squirrel in the turn in progress, two cards each when it ends.
    squirrels: u16,
    /// The cards Coastal Haven keeps for the hand for the next turn.
    kept: u16,
    drawn: [u8; Player::COUNT],
    /// The possessed player's cards trashed before the turn in progress (`TrashRecord`).
    possessed: u64,
    /// Will-o'-Wisps a Way sent back to their pile, the Swamp's Gifts counted before the step, and
    /// the Wisps those have to have given: a Gift from an empty pile gives none.
    sent: u64,
    gifts: u64,
    due: u64,
    wrong: Option<&'static str>,
    /// Another card of the game takes Boons from the deck, so the nine move.
    deck_used: bool,
    /// The Swamp's Gifts received from the deck.
    deck_swamps: u64,
}

impl DruidRecord {
    /// A Way sent a card of kind `card` from play back to its pile.
    fn sent_back(&mut self, s: &State, card: crate::ids::Slot) {
        self.sent += u64::from(s.id(card) == id::WILL_O_WISP);
    }

    /// The record at the start of a game with Druid; `None` in a game without it.
    fn of(s: &State) -> Option<DruidRecord> {
        let three = s.fate.druid?.map(|b| b.id());
        let counts = Druids { games: 1, ..Druids::default() };
        Some(DruidRecord {
            token: Lies::No,
            three,
            counts,
            chosen: None,
            rivers: [0; 2],
            squirrels: 0,
            kept: 0,
            drawn: [0; 2],
            possessed: 0,
            sent: 0,
            gifts: 0,
            due: 0,
            wrong: None,
            deck_swamps: 0,
            deck_used: [id::BARD, id::IDOL, id::PIXIE, id::FOOL, id::TRACKER].iter().any(|&c| s.slot_of(c).is_some()),
        })
    }

    /// A choice, made in `s` when a caller made it: a Boon of Druid's, or the end-of-turn window's
    /// pick of The River's Gift. That pick comes when the hand for the next turn is drawn
    /// (Dominion-Nocturne-Rules p.11), once for each receipt.
    fn see(&mut self, s: Option<&State>, trashes: &TrashRecord, d: Decision, c: Choice) {
        let Choice::Card(card) = c else { return };
        let p = d.subject.index();
        match (d.kind.asker, d.kind.step) {
            (Asker::Card(id::DRUID), 0) => {
                let boon = BOONS.iter().position(|&b| b == card);
                match boon.filter(|_| self.three.contains(&card)) {
                    Some(i) => self.counts.received[i] += 1,
                    None => self.wrong = Some("Druid offered a card that is not one of its three Boons"),
                }
                self.chosen = Some((d.subject, card));
                // With the deck in use every River's Gift is counted from the log.
                self.rivers[p] += u8::from(card == id::THE_RIVERS_GIFT && !self.deck_used);
            }
            (Asker::Turn(_), 1) if card == id::THE_RIVERS_GIFT => {
                if let Some(s) = s {
                    let full = next_hand(s, self.token, u16::from(self.drawn[p]) + self.kept);
                    let with: Vec<u16> =
                        (0..=self.squirrels).flat_map(|n| full.iter().map(move |f| f + 2 * n)).collect();
                    if !self.holds(s, d.subject, &with, trashes) {
                        self.wrong = Some("The River's Gift drew before the hand for the next turn was drawn");
                    }
                }
                self.drawn[p] += 1;
                self.counts.river_draws += 1;
            }
            _ => {}
        }
    }

    /// Whether `p` holds one of the numbers of cards in `full`, or every card `p` could draw when
    /// they are fewer. The cards that came back at the end of a possessed turn may have come back
    /// too late to be drawn.
    fn holds(&self, s: &State, p: Player, full: &[u16], trashes: &TrashRecord) -> bool {
        let hand = s.size(Loc::Hand(p));
        let all = hand + s.size(Loc::Deck(p)) + s.size(Loc::Discard(p));
        let late = (trashes.possessed - self.possessed) as u16;
        full.iter().any(|&n| hand == n.min(all) || (hand < n && hand + late >= all.min(n)))
    }

    /// Whether the other player still knows the cards shown in this step and left on the deck, as
    /// a Will-o'-Wisp leaves one: those on top of it, one drawn since (by the next play, or as part of
    /// the next hand when the step runs through Clean-up) or taken there (Seer) in the hand. A card
    /// is followed until an act that could move it elsewhere.
    fn shown_stays_known(&mut self, s: &State, log: &[Entry]) -> bool {
        let known = |p: Player| {
            // In a log the cards of one reveal stand in the order of their kinds, not of their
            // places: of several, only which cards lie on top is compared. `taken` is checked as
            // `drawn` is, and not counted with it in `shown_left`.
            let (mut top, mut drawn, mut taken) = (Vec::new(), Vec::new(), Vec::new());
            // A step may show cards by a play the log of an earlier step has.
            let may_reorder = |last: Option<CardId>| {
                last.map_or(s.slot_of(id::WANDERING_MINSTREL).is_some(), |c| c == id::WANDERING_MINSTREL)
            };
            let mut last = None;
            for e in log {
                if let Entry::Played { card, .. } = e {
                    last = Some(*card);
                }
                match e {
                    Entry::Played { player, how: Play::Entered, .. } if *player == p => {
                        drawn.clear();
                        taken.clear();
                    }
                    Entry::Moved { player, verb, cards, .. } if *player == p => match verb {
                        // Cards of several names shown at once by Wandering Minstrel may go back
                        // in an order the other player does not learn: they are not followed.
                        Verb::RevealInPlace if may_reorder(last) && cards.windows(2).any(|w| w[0] != w[1]) => {
                            top.clear()
                        }
                        Verb::RevealInPlace => top.clone_from(cards),
                        // Of several, the log does not say which lay on top.
                        Verb::Draw if top.len() > 1 => top.clear(),
                        Verb::Draw => drawn.append(&mut top),
                        Verb::TopToHand => {
                            for c in cards {
                                if let Some(i) = top.iter().position(|t| t == c) {
                                    taken.push(top.remove(i));
                                }
                            }
                        }
                        Verb::Cleanup => {
                            drawn.clear();
                            taken.clear();
                        }
                        Verb::Shuffle | Verb::ReturnFromPlay => {}
                        _ => (top, drawn, taken) = (Vec::new(), Vec::new(), Vec::new()),
                    },
                    _ => {}
                }
            }
            if top.is_empty() && drawn.is_empty() && taken.is_empty() {
                return true;
            }
            self.counts.shown_left += (top.len() + drawn.len()) as u64;
            let seen = s.observe(p.other());
            let hand: Vec<CardId> = drawn.into_iter().chain(taken).collect();
            let copies = |c: CardId| hand.iter().filter(|&&d| d == c).count();
            let mut lie = top.clone();
            let mut on_top = |i| match seen.deck_position(p, i) {
                Some(Position::Known(c)) => lie.iter().position(|&l| l == c).map(|j| lie.swap_remove(j)).is_some(),
                _ => false,
            };
            (0..top.len()).all(|i| on_top(i as _))
                && hand.iter().all(|&c| usize::from(seen.known(Zone::Hand(p), c)) >= copies(c))
        };
        [Player::P0, Player::P1].map(known) == [true; 2]
    }

    /// The first difference after the step from `before` to `s`, whose public acts, in the order
    /// they were performed, are `log`.
    fn differs(&mut self, before: &State, s: &State, log: &[Entry], trashes: &TrashRecord) -> Option<String> {
        let swamp = BOONS.iter().position(|&b| b == id::THE_SWAMPS_GIFT).map_or(0, |i| self.counts.received[i]);
        let gained = |e: &Entry| match e {
            Entry::Moved { verb: Verb::Gain, cards, .. } => cards.iter().filter(|&&c| c == id::WILL_O_WISP).count(),
            _ => 0,
        };
        self.counts.wisps += log.iter().map(gained).sum::<usize>() as u64;
        let mut deck_swamps = 0;
        if self.deck_used {
            for e in log {
                match *e {
                    Entry::Received { player, fate: id::THE_RIVERS_GIFT } => self.rivers[player.index()] += 1,
                    Entry::Received { fate: id::THE_SWAMPS_GIFT, .. } if !self.three.contains(&id::THE_SWAMPS_GIFT) => {
                        deck_swamps += 1;
                    }
                    _ => {}
                }
            }
        }
        self.deck_swamps += deck_swamps;
        let left = s.slot_of(id::WILL_O_WISP).map_or(0, |k| u64::from(s.count(Loc::Supply, k)));
        let swamp = swamp + self.deck_swamps;
        let had = before.slot_of(id::WILL_O_WISP).map_or(0, |k| u64::from(before.count(Loc::Supply, k)));
        self.due += (swamp - self.gifts).min(had);
        self.gifts = swamp;
        let chosen = self.chosen.take();
        let (three, deck_used) = (self.three, self.deck_used);
        let received = log.iter().filter_map(move |e| match *e {
            Entry::Received { player, fate } if info(fate).types.has(Types::BOON) => {
                (!deck_used || three.contains(&fate)).then_some((player, fate))
            }
            _ => None,
        });
        let p = before.turn.player;
        let (over, next) = (s.result.is_some(), s.turn.number.wrapping_sub(before.turn.number));
        let ended = over || next > 0;
        let gifts = u16::from(self.rivers[p.index()]) + 2 * self.squirrels + self.kept;
        let full = next_hand(before, self.token, gifts);
        let wrong = if let Some(wrong) = self.wrong {
            Some(wrong.to_string())
        } else if s.fate.druid.map(|three| three.map(|b| b.id())) != Some(self.three) {
            Some(format!("Druid's Boons are {:?}, dealt {:?}", s.fate.druid, self.three))
        } else if !self.deck_used
            && (s.fate.boons.count_ones() != 9
                || s.fate.boons_discard != 0
                || s.tokens.iter().any(|t| t.kept_boons != 0))
            || BOONS.iter().enumerate().any(|(i, b)| {
                let kept = s.tokens.iter().fold(0, |m, t| m | t.kept_boons);
                let out = s.fate.boons | s.fate.boons_discard | s.fate.turned | kept;
                out >> i & 1 == 1 && self.three.contains(b)
            })
        {
            Some(format!("the nine Boons Druid does not have left their deck: {:?}", s.fate))
        } else if (self.counts.wisps, left) != (self.due, 12 + self.sent - self.due) {
            Some(format!("{} Will-o'-Wisps gained and {left} left, for {swamp} Swamp's Gifts", self.counts.wisps))
        } else if !self.shown_stays_known(s, log) {
            Some("a card shown on top of a deck and left there is not known to the other player".to_string())
        } else if !received.clone().eq(chosen) {
            Some(format!("the log shows the Boons {:?} received, chosen {chosen:?}", received.collect::<Vec<_>>()))
        } else if ended && self.rivers != self.drawn {
            Some(format!("{:?} The River's Gifts, {:?} drawn at the end of the turn", self.rivers, self.drawn))
        } else if (over || next == 1 && s.turn.player != p) && !self.holds(s, p, &full, trashes) {
            Some(format!("{} cards in the hand for the next turn, {full:?} drawn", s.size(Loc::Hand(p))))
        } else {
            None
        };
        if ended {
            (self.rivers, self.drawn, self.possessed) = ([0; 2], [0; 2], trashes.possessed);
        }
        wrong
    }
}

/// Werewolf: the games that had it, the Hexes turned over and received by kind (in the order of
/// `HEXES`), the times each State was taken (in the order of `StateCard::ALL`), the Deluded and
/// Envious returned, the cards Locusts and War trashed, and the points the States cost the players
/// of finished games, all as `HexRecord` counts them. Printed only when a game had Werewolf.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Werewolves {
    pub games: u64,
    pub turned: [u64; HEXES.len()],
    pub received: [u64; HEXES.len()],
    pub taken: [u64; StateCard::ALL.len()],
    pub returned: u64,
    pub trashed: u64,
    pub points: u64,
}

impl Werewolves {
    fn absorb(&mut self, later: &Werewolves) {
        let Werewolves { games, turned, received, taken, returned, trashed, points } = *later;
        self.games += games;
        self.turned.iter_mut().zip(turned).for_each(|(n, x)| *n += x);
        self.received.iter_mut().zip(received).for_each(|(n, x)| *n += x);
        self.taken.iter_mut().zip(taken).for_each(|(n, x)| *n += x);
        self.returned += returned;
        self.trashed += trashed;
        self.points += points;
    }
}

/// The States of one player, by the side that is up, as the Hexes received say
/// (Dominion-Nocturne-Rules p.10, p.11).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Held {
    /// Deluded or Envious.
    buying: Option<StateCard>,
    /// Miserable or Twice Miserable.
    misery: Option<StateCard>,
}

impl Held {
    /// The State a receipt of `hex` makes its receiver take, if any.
    fn takes(self, hex: CardId) -> Option<StateCard> {
        match hex {
            id::DELUSION if self.buying.is_none() => Some(StateCard::Deluded),
            id::ENVY if self.buying.is_none() => Some(StateCard::Envious),
            id::MISERY => match self.misery {
                None => Some(StateCard::Miserable),
                Some(StateCard::Miserable) => Some(StateCard::TwiceMiserable),
                Some(_) => None,
            },
            _ => None,
        }
    }

    fn take(&mut self, st: StateCard) {
        match st {
            StateCard::Deluded | StateCard::Envious => self.buying = Some(st),
            _ => self.misery = Some(st),
        }
    }

    fn points(self) -> i16 {
        match self.misery {
            Some(StateCard::Miserable) => -2,
            Some(_) => -4,
            None => 0,
        }
    }
}

/// What a game with Werewolf should show, kept from the choices and the public log and never from
/// the engine's Hex deck, States or turn flags, which it is compared with after every step.
#[derive(Clone, Copy, Debug)]
struct HexRecord {
    counts: Werewolves,
    /// The Hexes left in the deck, a bit per index in `HEXES`.
    left: u16,
    held: [Held; Player::COUNT],
    /// Deluded or Envious returned in the turn in progress.
    returned: Option<StateCard>,
    /// The latest play of any card, and of a Werewolf whether the other player showed a Moat to
    /// it (or to a later Attack).
    last: Option<(Player, CardId)>,
    protected: bool,
    /// Coin of the Realm chosen in a window at Night: after a Werewolf, an Action, it may be called
    /// (Dominion-Adventures-Rules p.11), and the log's next entry of it is that call.
    called: bool,
    /// Hexes the Werewolves played at Night have still to turn over.
    owed: u8,
    /// Who gained a Cursed Village whose Hex is still to turn over, and the Hexes followed then.
    gained: Option<(Player, u16)>,
    /// A State taken in its holder's own turn after the Buy phase began waits for the next one.
    late: [bool; Player::COUNT],
    /// A receipt or a State that must be the log's next entry of its kind.
    receipt: Option<(Player, CardId)>,
    state: Option<(Player, StateCard)>,
    /// The player who put a card back for Haunting in this step.
    haunted: Option<Player>,
    wrong: Option<&'static str>,
}

impl HexRecord {
    /// The record at the start of a game with Werewolf; `None` in a game without it.
    fn of(s: &State) -> Option<HexRecord> {
        [id::WEREWOLF, id::SKULK, id::CURSED_VILLAGE].iter().find_map(|&c| s.slot_of(c))?;
        Some(HexRecord {
            counts: Werewolves { games: 1, ..Werewolves::default() },
            left: (1 << HEXES.len()) - 1,
            held: [Held::default(); 2],
            returned: None,
            last: None,
            protected: false,
            called: false,
            owed: 0,
            gained: None,
            late: [false; 2],
            receipt: None,
            state: None,
            haunted: None,
            wrong: None,
        })
    }

    /// The Hexes one play of a Werewolf at Night turns over: Reckless on its pile follows it twice
    /// (DomPlunder p.8).
    fn times(s: &State) -> u8 {
        1 + u8::from(reckless_pile(s) == Some(id::WEREWOLF))
    }

    /// A choice made in `s`.
    fn see(&mut self, s: &State, d: Decision, c: Choice) {
        self.haunted = (d.kind.asker == Asker::Card(id::HAUNTING)).then_some(d.subject);
        let Choice::Card(card) = c else { return };
        let types = info(card).types;
        match (d.kind.asker, d.kind.step) {
            // Dominion-Nocturne-Rules p.3: only Night cards from the hand, and nothing bought.
            (Asker::Turn(Phase::Night), 0) if !types.has(Types::NIGHT) => {
                self.wrong = Some("a card that is no Night card chosen at the Night decision");
            }
            (Asker::Turn(Phase::Night), 1) if card == id::MOAT => self.protected = true,
            (Asker::Turn(Phase::Night), 1) if card == id::COIN_OF_THE_REALM => self.called = true,
            (Asker::Turn(Phase::Night), 2) if self.last.is_some_and(|l| l.1 == id::WEREWOLF) => {
                self.owed = self.owed.saturating_sub(HexRecord::times(s));
            }
            (Asker::Turn(_), 1) if card == id::MOAT && self.last.is_some_and(|l| l.1 == id::SKULK) => {
                self.protected = true;
            }
            (Asker::Turn(_), 2) if self.last.is_some_and(|l| l.1 == id::SKULK) => {
                self.owed = self.owed.saturating_sub(1 + u8::from(reckless_pile(s) == Some(id::SKULK)));
            }
            (Asker::Turn(Phase::Buy), 0) if self.returned == Some(StateCard::Deluded) && types.has(Types::ACTION) => {
                self.wrong = Some("an Action bought in a turn Deluded was returned in");
            }
            _ => {}
        }
    }

    /// One entry of the public log of a step from `before`, which came under the Hexes `under`.
    fn read(&mut self, before: &State, e: &Entry, under: u16) -> Result<(), String> {
        let night = before.turn.phase == Phase::Night;
        match *e {
            Entry::Played { player, card, .. } => {
                self.last = Some((player, card));
                if night && card == id::WEREWOLF {
                    self.protected = shielded(before, player.other());
                    self.owed += HexRecord::times(before);
                }
                if card == id::SKULK {
                    self.protected = shielded(before, player.other());
                    self.owed += 1 + u8::from(reckless_pile(before) == Some(id::SKULK));
                }
                let called = card == id::COIN_OF_THE_REALM && std::mem::take(&mut self.called);
                // A card can play a Treasure at Night: a Courier, played by the Mouse's Shop.
                let by_a_card = before.decision().is_some_and(|d| matches!(d.kind.asker, Asker::Card(_)));
                if night && info(card).types.has(Types::TREASURE) && !called && !by_a_card {
                    return Err(format!("{} played at Night", card.name()));
                }
            }
            Entry::Bought { .. } if night => return Err("an Event bought at Night".to_string()),
            Entry::Moved { player, verb: Verb::Gain, ref cards, .. } if cards.contains(&id::CURSED_VILLAGE) => {
                let possessed = before.turn.player == player && before.turn.controller != player;
                self.gained = Some((if possessed { before.turn.controller } else { player }, under));
            }
            Entry::State { state: StateCard::LostInTheWoods, .. } => {}
            Entry::Fate { deck: FateDeck::Hexes, index } => {
                let gainer = self.gained.take();
                let (Some((attacker, _)), true) =
                    (self.last.or(gainer.map(|g| (g.0, id::CURSED_VILLAGE))), gainer.is_some() || self.owed > 0)
                else {
                    return Err(format!("a Hex turned over in {:?} with {} owed", before.turn.phase, self.owed));
                };
                if self.receipt.is_some() {
                    return Err("a second Hex turned over before the first was received".to_string());
                }
                if gainer.is_none() {
                    self.owed -= 1;
                }
                // A Hex still being followed is not in the discard pile that is shuffled.
                if self.left == 0 {
                    self.left = ((1 << HEXES.len()) - 1) & !gainer.map_or(0, |g| g.1);
                }
                if self.left >> index & 1 == 0 {
                    return Err(format!("Hex {index} turned over, of {:b} left", self.left));
                }
                self.left &= !(1 << index);
                self.counts.turned[index as usize] += 1;
                let hex = HEXES[index as usize];
                let attacked = (!self.protected).then_some((attacker.other(), hex));
                self.receipt = gainer.map_or(attacked, |g| Some((g.0, hex)));
            }
            Entry::Received { player, fate } if info(fate).types.has(Types::HEX) => {
                if self.receipt.take() != Some((player, fate)) {
                    return Err(format!("{player:?} received {}, which was not turned over for them", fate.name()));
                }
                let i = HEXES.iter().position(|&h| h == fate).expect("a Hex");
                self.counts.received[i] += 1;
                self.state = self.held[player.index()].takes(fate).map(|st| (player, st));
            }
            Entry::State { player, state, taken: true } => {
                if self.state.take() != Some((player, state)) {
                    return Err(format!("{player:?} took {state:?}, which no Hex gave"));
                }
                self.held[player.index()].take(state);
                let past = matches!(before.turn.phase, Phase::Treasure | Phase::Buy | Phase::Night);
                self.late[player.index()] |= past && player == before.turn.player;
                let i = StateCard::ALL.iter().position(|&st| st == state).expect("a State");
                self.counts.taken[i] += 1;
            }
            Entry::State { player, state, taken: false } => {
                if self.held[player.index()].buying.take() != Some(state) {
                    return Err(format!("{player:?} returned {state:?}, which they did not hold"));
                }
                self.counts.returned += 1;
            }
            _ => {}
        }
        Ok(())
    }

    /// The first difference after the step from `before` to `s`, whose public log is `log`, and
    /// `latest` the part of it that belongs to the turn in progress in `s`. `under`: `Beside`'s Hexes
    /// still being followed at each entry.
    fn differs(
        &mut self,
        before: &State,
        s: &State,
        (log, under): (&[Entry], &[u16]),
        latest: &[Entry],
    ) -> Option<String> {
        // Of this step alone: `see` is not told of the next choice when it pays off Debt.
        let haunted = self.haunted.take();
        if let Some(wrong) = self.wrong {
            return Some(wrong.to_string());
        }
        let turns = s.turn.number.wrapping_sub(before.turn.number);
        let same_turn = turn_goes_on(before, s);
        if turns > 0 {
            self.returned = None;
            self.late = [false; 2];
        }
        for (e, &under) in log.iter().zip(under) {
            if let Err(e) = self.read(before, e, under) {
                return Some(e);
            }
        }
        let past_start = matches!(s.turn.phase, Phase::Treasure | Phase::Buy | Phase::Night);
        // A State's rule holds for the turn it is returned in (Dominion-Nocturne-Rules p.10), which
        // the step may have ended: Debt can leave a Buy phase nothing to ask.
        let returned = latest.iter().find_map(|e| match *e {
            // The Lost in the Woods goes from one player to the other.
            Entry::State { state, taken: false, .. } if state != StateCard::LostInTheWoods => Some(state),
            _ => None,
        });
        self.returned = returned.or(self.returned);
        if self.receipt.is_some() || self.state.is_some() {
            return Some(format!("a receipt {:?} or a State {:?} did not come", self.receipt, self.state));
        }
        let asks = s.decision().map(|d| (d.kind.asker, d.kind.step));
        if self.owed > 0 && (!same_turn || asks == Some((Asker::Turn(Phase::Night), 0))) {
            return Some(format!("{} Hexes not turned over for the Werewolves played at Night", self.owed));
        }
        if self.gained.is_some() && !same_turn {
            return Some("a Cursed Village gained brought no Hex".to_string());
        }
        if s.fate.hexes != self.left && !(s.fate.hexes == 0 && self.left == 0) {
            return Some(format!("the Hex deck is {:b}, by the log {:b}", s.fate.hexes, self.left));
        }
        // A Hex goes to the discard pile once it has been followed.
        let asking = HEXES.iter().position(|&h| asks.is_some_and(|a| a.0 == Asker::Card(h)));
        if let Some(i) = asking.filter(|i| s.fate.hexes_discard >> i & 1 != 0) {
            return Some(format!("{} asks and lies in the discard pile", HEXES[i].name()));
        }
        for p in [Player::P0, Player::P1] {
            let held = self.held[p.index()];
            let want = held.buying.into_iter().chain(held.misery).fold(0, |m, st| m | st.bit());
            if s.tokens[p.index()].states & !StateCard::LostInTheWoods.bit() != want {
                return Some(format!("{p:?} holds the States {:b}, by the log {held:?}", s.tokens[p.index()].states));
            }
        }
        // Famine shuffles back, and War discards, what they turned up: between two plays no card is
        // set aside (Dominion-Nocturne-Rules p.10, p.11).
        let left = |p| s.size(Loc::Aside(p)) > 0;
        if matches!(asks, Some((Asker::Turn(_), 0))) && (left(Player::P0) || left(Player::P1)) {
            return Some("a card a Hex turned up is still set aside".to_string());
        }
        // Dominion-Nocturne-Rules p.10: returned when the Buy phase begins, before a Treasure. The
        // window that returns it asks in the same phase.
        let window = asks == Some((Asker::Turn(Phase::Treasure), 1));
        let buyer = self.held[s.turn.player.index()].buying.filter(|_| past_start && !window);
        let buyer = buyer.filter(|_| !self.late[s.turn.player.index()]);
        if let (Some(st), None) = (buyer, s.result) {
            return Some(format!("{st:?} still held in the {:?} phase of its holder's turn", s.turn.phase));
        }
        let obs = s.observe(Player::P0);
        let flags = [obs.no_action_buys(), obs.envious_treasure()];
        let want = [StateCard::Deluded, StateCard::Envious].map(|st| self.returned == Some(st));
        if s.result.is_none() && flags != want {
            return Some(format!("the turn's rules are {flags:?} with {:?} returned in it", self.returned));
        }
        HexRecord::hides(before, s, log, haunted).filter(|_| same_turn)
    }

    /// What nobody, or only the owner, may know once a Hex is done: the card put back for Haunting
    /// (the owner's alone; `haunted` put one back in this step), and the deck that Famine shuffled
    /// (Dominion-Nocturne-Rules p.10). Read while no other Hex came after it in the step.
    fn hides(before: &State, s: &State, log: &[Entry], haunted: Option<Player>) -> Option<String> {
        let last = log.iter().rfind(|e| matches!(e, Entry::Fate { .. } | Entry::Received { .. }));
        if let (Some(p), None) = (haunted, last) {
            let back = |e: &Entry| matches!(*e, Entry::Moved { player, verb: Verb::Topdeck, .. } if player == p);
            let after = log.iter().rposition(back).map_or(&[][..], |i| &log[i + 1..]);
            let placed = HexRecord::placed(before, s, p, after);
            if HexRecord::knows_more(s, p.other(), p, placed.len() + 1, &placed) {
                return Some("the card put back for Haunting is known to the other player".to_string());
            }
        }
        if let Some(&Entry::Received { player: p, fate: id::FAMINE }) = last {
            let since = log.iter().rposition(|e| matches!(e, Entry::Received { .. })).unwrap_or(0);
            let placed = HexRecord::placed(before, s, p, &log[since..]);
            let known = |v| HexRecord::knows_more(s, v, p, usize::MAX, &placed);
            if known(p) || known(p.other()) {
                return Some("a card's place in the deck Famine shuffled is known".to_string());
            }
        }
        None
    }

    /// The cards that `log`, of the step from `before` to `s`, puts onto the deck of `p` in sight
    /// and leaves there, the top one last: a Cursed Village gained by a card with more to do
    /// (Replace, Develop) brings its Hex first.
    fn placed(before: &State, s: &State, p: Player, log: &[Entry]) -> Vec<CardId> {
        let in_hand = |s: &State, c| s.slot_of(c).map_or(0, |k| s.count(Loc::Hand(p), k));
        let drawn = |e: &Entry| matches!(e, Entry::Moved { player, verb: Verb::Draw, .. } if *player == p);
        let mut placed = Vec::new();
        for (i, e) in log.iter().enumerate() {
            match e {
                Entry::Moved { player, verb: Verb::DiscardToDeckShown, cards, .. } if *player == p => {
                    placed.extend_from_slice(cards);
                }
                // A gain that shows no discard pile went to the deck or the hand, or a later one
                // covered it. The log does not say which: with no draw after it, a hand that holds
                // more of the card than before took it.
                Entry::Moved { player, verb: Verb::Gain, cards, top: None, .. } if *player == p => {
                    let to_hand = |c| !log[i..].iter().any(&drawn) && in_hand(s, c) > in_hand(before, c);
                    placed.extend(cards.iter().copied().filter(|&c| !to_hand(c)));
                }
                Entry::Moved { player, verb: Verb::Draw | Verb::TopToHand, count, .. } if *player == p => {
                    placed.truncate(placed.len().saturating_sub(usize::from(*count)));
                }
                // The top card, shown where it lies: the Hex can come before the rest of a Poet.
                Entry::Moved { player, verb: Verb::RevealInPlace, cards, .. } if *player == p => {
                    if let [top] = cards[..] {
                        placed.pop();
                        placed.push(top);
                    }
                }
                _ => {}
            }
        }
        placed
    }

    /// Whether `viewer` knows, among the top `most` cards of the deck of `p`, one that is not the
    /// card of `placed` at that place.
    fn knows_more(s: &State, viewer: Player, p: Player, most: usize, placed: &[CardId]) -> bool {
        let obs = s.observe(viewer);
        (0..s.size(Loc::Deck(p))).take(most).any(|i| match obs.deck_position(p, i) {
            Some(Position::Known(c)) => placed.iter().rev().nth(usize::from(i)) != Some(&c),
            _ => false,
        })
    }

    /// The cards Locusts and War trashed in the step from `before`, which no choice names:
    /// `trashed`, by player (`Beside`). When one Hex alone came in the step, and its receiver moved
    /// no card in it before, it is what the receiver's deck and discard pile say.
    /// `own`: as in `EmpiresRecord::differs`; the turn the Hex did not come in trashes by itself.
    fn trashes(
        &mut self,
        before: &State,
        d: Decision,
        log: &[Entry],
        own: usize,
        trashed: [u64; Player::COUNT],
    ) -> Result<Option<(Player, u64)>, String> {
        let hexes = |e: &&Entry| matches!(e, Entry::Received { fate, .. } if info(*fate).types.has(Types::HEX));
        let (ended, begun) = log.split_at(own);
        let log = if ended.iter().any(|e| hexes(&e)) { ended } else { begun };
        let received: Vec<&Entry> = log.iter().filter(hexes).collect();
        let trashing = received.iter().find_map(|e| match **e {
            Entry::Received { player, fate: fate @ (id::LOCUSTS | id::WAR) } => Some((player, fate)),
            _ => None,
        });
        let Some((p, hex)) = trashing else { return Ok(None) };
        let n = trashed[p.index()];
        let costs = |c: Cost| c == Cost::coins(3) || c == Cost::coins(4);
        let hit = |k: Slot| hex == id::LOCUSTS || costs(before.cost_of(k));
        let piles = [Loc::Deck(p), Loc::Discard(p)];
        let there = before.kinds.slots().any(|k| hit(k) && piles.iter().any(|&at| before.count(at, k) > 0));
        let first = log.iter().position(|e| matches!(e, Entry::Received { .. })).unwrap_or(0);
        let moved = |e: &Entry| matches!(e, Entry::Moved { player, verb, .. } if *player == p && *verb != Verb::Gain);
        let moved = log[..first].iter().any(moved);
        if received.len() == 1 && d.subject != p && !moved && n != u64::from(there) {
            return Err(format!("{} trashed {n} cards of {p:?}", hex.name()));
        }
        self.counts.trashed += n;
        Ok(Some((p, n)))
    }
}

/// Empty Supply piles, counted over the cards that are Supply piles by the kingdom, not by the
/// engine's list of piles: not Way of the Mouse's card, an Heirloom or a pile beside the Supply. A
/// pile of several kinds is one, empty when every kind is gone (Dominion-Empires-Rules p.5).
fn empty_piles(s: &State) -> usize {
    use crate::ids::Class::{BasicSupply, Kingdom, SpecialSupply};
    let pile = |c: CardId| matches!(info(c).class, Kingdom | BasicSupply | SpecialSupply);
    let empty = |c: CardId| columns::heading(c) == c && columns::left_in_pile(s, c) == 0;
    let piles = s.kinds.slots().filter(|&k| s.landscapes.mouse != Some(k)).map(|k| s.id(k)).filter(|&c| pile(c));
    piles.filter(|&c| empty(c)).count()
}

/// Whether a finished game had reason to end: no Province left, or three empty Supply piles
/// (Dominion2nd p.6).
fn ends_for_a_reason(s: &State) -> bool {
    let provinces_gone = s.slot_of(id::PROVINCE).is_some_and(|k| s.count(Loc::Supply, k) == 0);
    s.result.is_none() || provinces_gone || empty_piles(s) >= 3
}

/// The decisions whose answer that names a card trashes that card, one card an answer: Chapel's
/// picks, and the one card of the others.
const TRASHING: [(CardId, u8); 73] = [
    (id::BUTCHER, 0),
    (id::RECRUITER, 0),
    (id::PRIEST, 0),
    (id::DAME_ANNA, 1),
    (id::DAME_JOSEPHINE, 1),
    (id::DAME_MOLLY, 1),
    (id::DAME_NATALIE, 1),
    (id::DAME_SYLVIA, 1),
    (id::SIR_BAILEY, 1),
    (id::SIR_DESTRY, 1),
    (id::SIR_MARTIN, 1),
    (id::SIR_MICHAEL, 1),
    (id::SIR_VANDER, 1),
    (id::DAME_ANNA, 2),
    (id::CHANGE, 1),
    (id::ASCETICISM, 1),
    (id::FARMLAND, 0),
    (id::SOUK, 0),
    (id::SMALL_CASTLE, 1),
    (id::GOAT, 0),
    (id::DUCAT, 0),
    (id::SEWERS, 0),
    (id::ENHANCE, 0),
    (id::ALTAR, 0),
    (id::FORAGER, 0),
    (id::JUNK_DEALER, 0),
    (id::BANDIT, 1),
    (id::CHAPEL, 0),
    (id::MINE, 0),
    (id::MONEYLENDER, 0),
    (id::POOKA, 0),
    (id::RATCATCHER, 0),
    (id::RATS, 1),
    (id::REMODEL, 0),
    (id::REMAKE, 0),
    (id::SALVAGER, 0),
    (id::LOOKOUT, 0),
    (id::APPRENTICE, 0),
    (id::TRANSMUTE, 0),
    (id::SPICE_MERCHANT, 0),
    (id::DEVELOP, 0),
    (id::JACK_OF_ALL_TRADES, 2),
    (id::THE_FLAMES_GIFT, 0),
    (id::SCRAP, 0),
    (id::MAROON, 0),
    (id::CRUCIBLE, 0),
    (id::ROPE, 1),
    (id::ENLARGE, 0),
    (id::ENLARGE, 3),
    (id::TRADE, 0),
    (id::AMULET, 2),
    (id::TRANSMOGRIFY, 0),
    (id::UPGRADE, 0),
    (id::REPLACE, 0),
    (id::TRADING_POST, 0),
    (id::STEWARD, 1),
    (id::HIDEOUT, 0),
    (id::OLD_WITCH, 0),
    (id::RICE_BROKER, 0),
    (id::SEA_TRADE, 0),
    (id::SACRIFICE, 0),
    (id::RITUAL, 1),
    (id::SALT_THE_EARTH, 0),
    (id::ADVANCE, 0),
    (id::EXPAND, 0),
    (id::BISHOP, 0),
    (id::BISHOP, 1),
    (id::FORGE, 0),
    (id::SENTINEL, 0),
    (id::MODIFY, 0),
    (id::CARPENTER, 0),
    (id::WAY_OF_THE_GOAT, 0),
    (id::RAZE, 1),
];

/// Two things the Dark Ages cards must leave true, read from the observation and the log. No card
/// shown into the open group goes back into the deck, except by a Famine that its holder received
/// in the step: Sage discards what it passes over. And once Wandering Minstrel's player has put a
/// card in its place, the other player knows no card on top of that deck (Q-0072; a possessor sees
/// what its player sees), unless the step went on to show cards again or ended the turn: the draw
/// for the next hand brings up a card further down, which both may know.
fn dark_ages_differs(before: &State, s: &State, d: Decision, c: Choice, log: &[Entry]) -> Option<String> {
    let mut famines = [0u32; Player::COUNT];
    for e in log {
        match *e {
            Entry::Received { player, fate: id::FAMINE } => famines[player.index()] += 1,
            Entry::Moved { player, verb: Verb::ShuffleAsideIntoDeck, .. } => {
                if famines[player.index()] == 0 {
                    return Some("cards shown went back into the deck".to_string());
                }
                famines[player.index()] -= 1;
            }
            _ => {}
        }
    }
    let shown = |e: &Entry| matches!(e, Entry::Moved { verb: Verb::RevealInPlace, .. });
    let placed = d.kind.asker == Asker::Card(id::WANDERING_MINSTREL) && matches!(c, Choice::Card(_));
    if !placed || !turn_goes_on(before, s) || log.iter().any(shown) {
        return None;
    }
    let possessed = s.turn.kind == TurnKind::Possessed && d.subject == s.turn.player;
    let known = matches!(s.observe(d.subject.other()).deck_position(d.subject, 0), Some(Position::Known(_)));
    (!possessed && known).then(|| "the other player knows the card put on top".to_string())
}

/// The open windows of `when` from the bottom up: where each stands, whom it asks and what it is
/// about.
fn windows(s: &State, when: When) -> impl Iterator<Item = (usize, Player, About)> + '_ {
    s.stack.as_slice().iter().enumerate().filter_map(move |(i, f)| match f {
        Frame::Engine(EngineFrame::Window(w)) if w.when == when => Some((i, w.player, w.about)),
        _ => None,
    })
}

/// How many windows of `when` were open under the step from `before` to `s` and still are. What
/// the step did waits for none of them.
fn outer_windows(before: &State, s: &State, when: When) -> usize {
    windows(before, when).zip(windows(s, when)).take_while(|(a, b)| a == b).count()
}

/// Whether a window of `when` is open above the `outer` ones: what the effect that opened it does
/// next is still to come.
fn asks_above(s: &State, when: When, outer: usize) -> bool {
    windows(s, when).count() > outer
}

/// Whether the step from `before` to `s` stopped at a window of `when` that it opened.
fn opened(before: &State, s: &State, when: When) -> bool {
    asks_above(s, when, outer_windows(before, s, when))
}

/// The cards gained to the hand by their own text, written out here apart from the cards' own
/// declarations.
const GAINED_TO_HAND: [CardId; 3] = [id::DEN_OF_SIN, id::GHOST_TOWN, id::NIGHT_WATCHMAN];

/// Whether the card the nearest window is about lay in the hand when the window opened.
fn gained_to_hand(s: &State) -> bool {
    let about = s.stack.as_slice().iter().rev().find_map(|f| match f {
        Frame::Engine(EngineFrame::Window(w)) => Some(w.about),
        _ => None,
    });
    matches!(about, Some(About::Moved(m)) if m.by.to_hand())
}

/// Forager's coins counted a second way, at the answer that trashes for it: one for each kind
/// that is a Treasure as printed and is in the trash or goes there with this answer (a possessed
/// player's card goes aside instead). Only with `auto_single` off, where a step holds one play's
/// coins; not with the last card of a hand or an empty one, not under another play, and not
/// while a window over the trash still asks.
fn forager_differs(before: &State, s: &State, d: Decision, c: Choice) -> Option<String> {
    // The count waits while a window over the trash asks (Tomb).
    let waits = |f: &Frame| f.card() == Some(id::FORAGER);
    // Nothing under the play that could give coins in the same step: a Reckless's second time,
    // a Throne Room's next play.
    let quiet = |f: &Frame| {
        waits(f)
            || matches!(f, Frame::Engine(EngineFrame::ActionPhase(_) | EngineFrame::Resolved { plays_left: 0, .. }))
    };
    let asked = (d.kind.asker, d.kind.step) == (Asker::Card(id::FORAGER), 0);
    // With the last card of the hand, a second play (Throne Room, Reckless) asks nothing and
    // counts in the same step.
    let last = before.size(Loc::Hand(d.subject)) < 2;
    let alone = before.stack.as_slice().iter().all(quiet);
    if before.rules.auto_single || !asked || last || !alone || s.stack.as_slice().iter().any(waits) {
        return None;
    }
    let aside = before.turn.kind == TurnKind::Possessed && d.subject == before.turn.player;
    let counts = |k: &crate::ids::Slot| {
        let c_id = before.id(*k);
        info(c_id).types.has(Types::TREASURE)
            && (before.count(Loc::Trash, *k) > 0 || (!aside && c == Choice::Card(c_id)))
    };
    let want = coins_due(before, before.kinds.slots().filter(counts).count() as u16);
    let got = s.turn.coins.checked_sub(before.turn.coins);
    (got != Some(want)).then(|| format!("Forager gave {got:?} coins, and the trash calls for {want}"))
}

/// Storeroom's and Poor House's coins counted a second way, from the public log: a coin for each
/// card of Storeroom's second discard; four, less one for each printed Treasure of the hand Poor
/// House showed. While the turn's player has Debt, the loss waits for that player's word (Q-0021):
/// the play's step then gives the four alone, and the step that goes on takes one for each printed
/// Treasure in hand. Only with `auto_single` off, where a step holds one play's coins, for a step
/// with one Poor House followed once, and with nothing under the play that could give coins after
/// it: a Reckless Vassal's second time.
fn counted_coins_differ(before: &State, s: &State, d: Decision, c: Choice, log: &[Entry]) -> Option<String> {
    let quiet = |f: &Frame| {
        f.card() == Some(id::STOREROOM)
            || matches!(
                f,
                Frame::Engine(
                    EngineFrame::ActionPhase(_)
                        | EngineFrame::Resolved { plays_left: 0, .. }
                        | EngineFrame::MayAct(_)
                        | EngineFrame::Step(TurnStep::Counter(_))
                )
            )
    };
    let alone = before.stack.as_slice().iter().all(quiet);
    // `MovedRecord` counts the coins once the cards discarded have asked.
    if opened(before, s, When::Discard) {
        return None;
    }
    if before.rules.auto_single || !alone || c.is_token_move(d.kind) || s.turn.number != before.turn.number {
        return None;
    }
    let (due, lost) = if (d.kind.asker, d.kind.step) == (Asker::Card(id::STOREROOM), 1) {
        let discarded = log.iter().map(|e| match *e {
            Entry::Moved { player, verb: Verb::DiscardTogether, count, .. } if player == d.subject => count,
            _ => 0,
        });
        (discarded.sum(), 0)
    } else if pays_before_loss(d) {
        let hand = before.kinds.slots().filter(|&k| info(before.id(k)).types.has(Types::TREASURE));
        (0, hand.map(|k| u16::from(before.count(Loc::Hand(d.subject), k))).sum())
    } else {
        let plays = |e: &Entry| if let Entry::Played { card, .. } = *e { Some(card) } else { None };
        let hands =
            |e| if let &Entry::Moved { verb: Verb::RevealHand, ref cards, .. } = e { Some(cards) } else { None };
        let (mut played, mut shown) = (log.iter().filter_map(plays), log.iter().filter_map(hands));
        let (Some(id::POOR_HOUSE), None) = (played.next(), played.next()) else { return None };
        let (Some(hand), None) = (shown.next(), shown.next()) else { return None };
        let treasures = hand.iter().filter(|&&c| info(c).types.has(Types::TREASURE)).count();
        let owes = s.tokens[s.turn.player.index()].debt > 0 && treasures > 0;
        let waits = s.decision().is_some_and(pays_before_loss);
        if waits != owes {
            return Some(format!("Poor House took {treasures} coins, Debt to pay {owes}, asked first {waits}"));
        }
        (4, if waits { 0 } else { treasures as u16 })
    };
    let (got, want) = (s.turn.coins, (before.turn.coins + coins_due(before, due)).saturating_sub(lost));
    (got != want).then(|| format!("{got} coins, and the log calls for {want}: {log:?}"))
}

/// Poor House's place to pay Debt before its coins go: the decision after its one own pause.
fn pays_before_loss(d: Decision) -> bool {
    (d.kind.asker, d.kind.step) == (Asker::Card(id::POOR_HOUSE), 1)
}

/// The cards each player of one game trashed, counted from the choices, never from the engine's
/// windows, moves or tokens: an answer of `TRASHING`, Sentry's fate `Trash`, Small Castle's mode that
/// trashes itself, or Count's mode that trashes the hand, which is as many cards as the hand then holds. Four sources ask nothing and come
/// from the public log: the cards of Locusts and War (`HexRecord::trashes`), what Treasure Map
/// trashed (`MatRecord`), the Knights that went with one (`KnightRecord`), and what
/// Procession trashed (`AgainRecord`).
#[derive(Clone, Copy, Debug, Default)]
struct TrashRecord {
    by: [u64; Player::COUNT],
    /// What the trash held when the record started: nothing, unless a test arranged the game.
    before: u64,
    /// Of them, a possessed player's own in the possessed turn, which come back at its end
    /// (Dominion-Alchemy-Rules p.5); and those a Bandit's or a Knight's victim trashed.
    possessed: u64,
    victims: u64,
    /// Pooka's.
    pooka: u64,
    /// Horns of Plenty trashed, and whether the one played last is among them: one play trashes
    /// its card once, however often it follows its instructions.
    horns: u64,
    horn_out: bool,
    /// Mining Villages and Engineers trashed by their own offer.
    villages: u64,
    engineers: u64,
    /// Reckless cards Procession trashed.
    processions: u64,
    /// Knights that went from play with the Knight they trashed (`KnightRecord`).
    knights: u64,
}

/// Count's second choice (pause 3), mode 1: the hand goes to the trash.
fn trashes_the_hand(d: Decision, c: Choice) -> bool {
    (d.kind.asker, d.kind.step, c) == (Asker::Card(id::COUNT), 3, Choice::Mode(1))
}

impl TrashRecord {
    /// Count's trash of the hand, in the state it is chosen in.
    fn see_hand(&mut self, s: &State, d: Decision, c: Choice) {
        if !trashes_the_hand(d, c) {
            return;
        }
        let n = u64::from(s.size(Loc::Hand(d.subject)));
        self.by[d.subject.index()] += n;
        if s.turn.kind == TurnKind::Possessed && d.actor != d.subject {
            self.possessed += n;
        }
    }

    /// The Reckless cards these trashes took out of play: Horns of Plenty, Mining Villages, Engineers
    /// or Knights, when theirs is the pile.
    fn reckless_gone(&self, s: &State) -> u64 {
        let by_offer = match reckless_pile(s) {
            Some(id::HORN_OF_PLENTY) => self.horns,
            Some(id::MINING_VILLAGE) => self.villages,
            Some(id::ENGINEER) => self.engineers,
            Some(id::DAME_ANNA) => self.knights,
            _ => 0,
        };
        by_offer + self.processions
    }

    /// The cards Procession trashed in a step from `before` (`AgainRecord`), but for those the records
    /// of the cards that trash themselves count, whoever sent them.
    fn see_procession(&mut self, before: &State, trashed: &[(Player, CardId)]) {
        const OWN: [CardId; 6] =
            [id::TREASURE_MAP, id::TRAGIC_HERO, id::PIXIE, id::ACTING_TROUPE, id::HORN_OF_PLENTY, id::RAZE];
        for &(player, card) in trashed.iter().filter(|(_, c)| !OWN.contains(c)) {
            self.by[player.index()] += 1;
            self.processions += u64::from(reckless_pile(before) == Some(card));
            let possessed = before.turn.kind == TurnKind::Possessed && before.turn.player == player;
            self.possessed += u64::from(possessed);
        }
    }

    fn see(&mut self, turn: TurnKind, d: Decision, c: Choice) {
        // A Horn of Plenty is played from the hand, in the Treasure phase or by King's Cache, or
        // from the discard pile by Courier.
        let plays = match d.kind.asker {
            Asker::Turn(_) => true,
            Asker::Card(by) => by == id::COURIER || plays_picked(by, d.kind.step).is_some(),
        };
        self.horn_out &= !(plays && c == Choice::Card(id::HORN_OF_PLENTY));
        let Asker::Card(by) = d.kind.asker else { return };
        // In a possessed turn Horn of Plenty gains nothing for itself and stays.
        let trashes = match c {
            Choice::Card(card) if names::horn_trashes(by, d.kind.step, card) => {
                let first = turn != TurnKind::Possessed && !self.horn_out;
                self.horns += u64::from(first);
                self.horn_out |= first;
                first
            }
            Choice::Card(_) => TRASHING.contains(&(by, d.kind.step)),
            Choice::Mode(1) if by == id::MINING_VILLAGE => {
                self.villages += 1;
                true
            }
            Choice::Mode(1) if by == id::ENGINEER => {
                self.engineers += 1;
                true
            }
            // Sentry's fate, Watchtower's trash, Small Castle's own card and Crystal Ball's look.
            Choice::Mode(m) => {
                [id::SENTRY, id::WATCHTOWER, id::SMALL_CASTLE, id::CRYSTAL_BALL].contains(&by)
                    && (d.kind.step, m) == (0, 0)
            }
            _ => false,
        };
        if !trashes {
            return;
        }
        self.by[d.subject.index()] += 1;
        // In a possessed turn the possessor answers for the possessed player, and for themselves
        // when they are a Bandit's victim.
        // Salt the Earth trashes a card of the Supply, which comes back to nobody.
        self.possessed += u64::from(turn == TurnKind::Possessed && d.actor != d.subject && by != id::SALT_THE_EARTH);
        self.victims += u64::from(by == id::BANDIT || knights::KNIGHTS.contains(&by) && d.kind.step == 1);
        self.pooka += u64::from(by == id::POOKA);
    }

    /// The Knights each player lost from play: a possessed player's comes back at the turn's end.
    fn lost_knights(&mut self, turn: TurnKind, gone: [u64; Player::COUNT]) {
        for (n, lost) in self.by.iter_mut().zip(gone) {
            *n += lost;
            self.knights += lost;
            self.possessed += if turn == TurnKind::Possessed { lost } else { 0 };
        }
    }

    /// A Swindler's or a Barbarian's trash is no choice. It owes one card to the trash for each player it reaches
    /// who has a card to trash, counted from the engine's attack loop and not from the card's own
    /// acts, which this judges.
    fn owe(&mut self, hits: &[(CardId, Player, bool)]) {
        for &(card, victim, has) in hits {
            self.by[victim.index()] += u64::from((card == id::SWINDLER || card == id::BARBARIAN) && has);
        }
    }

    /// The first difference between this record and a game that ended in `s`: the trash holds
    /// every card trashed but the possessed players' own; with Tomb each player has one token for
    /// each card that player trashed, on whoever's turn (Dominion-Empires-Rules p.14), and
    /// without it none. `given`: the tokens the Empires and Prosperity cards and Events owe beside them.
    fn differs(&self, s: &State, given: [i64; Player::COUNT]) -> Option<String> {
        let (trash, all) = (u64::from(s.size(Loc::Trash)), self.by.iter().sum::<u64>());
        if trash + self.possessed != self.before + all {
            let back = self.possessed;
            return Some(format!("the trash holds {trash} cards, of {all} trashed by the choices, {back} given back"));
        }
        let tokens = s.tokens.map(|t| i64::from(t.vp));
        let tomb = self.by.map(|n| if has_landscape(s, id::TOMB) { n as i64 } else { 0 });
        let owed = [tomb[0] + given[0], tomb[1] + given[1]];
        (tokens != owed).then(|| format!("{tokens:?} victory tokens, {owed:?} by the cards each player trashed"))
    }
}

/// What the Hinterlands cards count in a turn, read from the plays of the public log apart from
/// the engine's counters: the Highways, Bridges and Inventors played, which the turn's cost reduction must equal when
/// buying, as each kind's cost must be its printed cost less them and Cheap, and the Crossroads
/// played, of which only the first gives three Actions
/// (`docs/rules/cards/hinterlands.md`).
#[derive(Clone, Copy, Debug, Default)]
struct TurnCounts {
    /// Plays of Highway, Bridge and Inventor.
    cuts: u8,
    crossroads: u8,
    /// The latest play of the log, if it was one of those three, which a Way may replace.
    cut_last: Option<CardId>,
}

impl TurnCounts {
    /// A Highway, a Bridge or an Inventor played by a Way lowers no cost: its instructions do not
    /// run.
    fn see(&mut self, s: &State, c: Choice) {
        if c != Choice::Stop && chooses_way(s).is_some() {
            if let Some(card) = self.cut_last {
                self.cuts -= 1 + u8::from(reckless_pile(s) == Some(card));
            }
        }
    }

    fn read(&mut self, s: &State, log: &[Entry]) {
        let times = |card| 1 + u8::from(reckless_pile(s) == Some(card));
        for e in log {
            let Entry::Played { card, .. } = *e else { continue };
            self.cut_last = [id::HIGHWAY, id::BRIDGE, id::INVENTOR].contains(&card).then_some(card);
            if let Some(card) = self.cut_last {
                self.cuts += times(card);
            }
            if card == id::CROSSROADS {
                self.crossroads += 1;
            }
        }
    }

    /// The Actions a choice that plays Crossroads must leave: the play from the Action phase
    /// costs one, and the turn's first gives three each time it follows the instructions. `None`
    /// for another choice, and for a play that asks the Way choice before the instructions.
    fn actions_after(&self, s: &State, d: Decision, c: Choice) -> Option<u8> {
        let from_hand = d.kind.asker == Asker::Turn(Phase::Action);
        let repeated = matches!((d.kind.asker, d.kind.step), (Asker::Card(id::THRONE_ROOM | id::KINGS_COURT), 0));
        if c != Choice::Card(id::CROSSROADS) || !(from_hand || repeated) || asks_way(s, s.turn.player) {
            return None;
        }
        let times = 1 + u8::from(reckless_pile(s) == Some(id::CROSSROADS));
        let gained = if self.crossroads == 0 { 3 * times } else { 0 };
        Some(s.turn.actions - u8::from(from_hand) + gained)
    }

    /// The first difference after a step that started from turn `number`.
    fn differs(&mut self, s: &State, number: u16, actions: Option<u8>) -> Option<String> {
        if s.turn.number != number {
            *self = TurnCounts::default();
            return None;
        }
        if let Some(want) = actions.filter(|&want| want != s.turn.actions) {
            return Some(format!("{} Actions after a Crossroads, {want} by the plays", s.turn.actions));
        }
        // Only at the turn's own question: the choice of a Way comes before the play's instructions,
        // and a gain's Reactions before what the play does after the gain.
        if !s.decision().is_some_and(|d| d.kind.asker == Asker::Turn(Phase::Buy) && d.kind.step == 0) {
            return None;
        }
        let (has, want) = (s.turn.cheaper, self.cuts);
        if has != want {
            return Some(format!("costs lowered by {has}, {want} plays of Highway, Bridge and Inventor"));
        }
        let cheap = s.landscapes.traits.as_slice().iter().find(|&&(_, i)| s.landscape_id(i) == id::CHEAP);
        s.kinds.slots().find_map(|k| {
            let printed = info(s.id(k)).cost.unwrap_or_default().coins;
            let on_pile = cheap.is_some_and(|&(pile, _)| pile == columns::heading_slot(s, k));
            let want = printed.saturating_sub(want + u8::from(on_pile));
            let has = s.cost_of(k).coins;
            (has != want).then(|| format!("{} costs {has} in a purchase, {want} by the plays", s.id(k).name()))
        })
    }
}

/// The Duration cards that owe one effect a play at the start of their owner's next turn, and
/// that effect, written out here apart from the cards, whose registrations the record judges:
/// Actions, Buys, coins, cards drawn, cards discarded (`docs/rules/cards/seaside.md`). Tactician
/// owes it only for a play that discards a hand, Barge only for a play that put it off
/// (`docs/rules/cards/menagerie.md`), and Outpost owes none. Haven is not here: it owes one card
/// back to the hand for each card it sets aside. Amulet
/// owes a choice (`docs/rules/cards/adventures.md`).
const OWING: [(CardId, [i64; 5]); 23] = [
    (id::SWAMP_HAG, [0, 0, 3, 0, 0]),
    (id::LIGHTHOUSE, [0, 0, 1, 0, 0]),
    (id::ENCHANTRESS, [0, 0, 0, 2, 0]),
    // Cobbler owes a gain to the hand, counted as its choice is made (`OwedRecord::see`).
    (id::COBBLER, [0, 0, 0, 0, 0]),
    (id::RAIDER, [0, 0, 3, 0, 0]),
    (id::CARAVAN, [0, 0, 0, 1, 0]),
    (id::FISHING_VILLAGE, [1, 0, 1, 0, 0]),
    (id::MERCHANT_SHIP, [0, 0, 2, 0, 0]),
    (id::WHARF, [0, 1, 0, 2, 0]),
    (id::SEA_WITCH, [0, 0, 0, 2, 2]),
    (id::TIDE_POOLS, [0, 0, 0, 0, 2]),
    (id::ASTROLABE, [0, 1, 1, 0, 0]),
    (id::TACTICIAN, [1, 1, 0, 5, 0]),
    (id::BARGE, [0, 1, 0, 3, 0]),
    (id::LONGSHIP, [0, 0, 0, 2, 0]),
    // Rope and Enlarge may also trash at that start, which the choices say (`OwedRecord::see`).
    (id::ROPE, [0, 0, 0, 1, 0]),
    (id::ENLARGE, [0, 0, 0, 0, 0]),
    (id::DUNGEON, [0, 0, 0, 2, 2]),
    // Its effect is a choice, counted as the window takes it (`OwedRecord::see`).
    (id::AMULET, [0, 0, 0, 0, 0]),
    (id::DEN_OF_SIN, [0, 0, 0, 2, 0]),
    (id::GHOST_TOWN, [1, 0, 0, 1, 0]),
    // Projects: each owes this at every start of its owner's turn after the one that bought it
    // (`docs/rules/cards/renaissance.md`).
    (id::BARRACKS, [1, 0, 0, 0, 0]),
    (id::FAIR, [0, 1, 0, 0, 0]),
];

/// A Duration a Throne Room, King's Court, Crown, Specialist or King's Cache in play picked: it stays with the card it played
/// while that card owes an effect (`docs/rules/cards/plunder.md`, 共通の決まり).
#[derive(Clone, Copy, Debug)]
struct Kept {
    player: Player,
    by: CardId,
    host: PlayRef,
    card: CardId,
    /// Its plays still to show in the log, whether the first of them has, and what those shown
    /// owe.
    left: u8,
    entered: bool,
    owes: i64,
    /// What the plays it repeated owe of it: lost when it leaves play before the turn ends.
    again: i64,
}

/// The start-of-turn effects the Durations owe each player, read from the plays and discards of
/// the public log in the order they happened, never from the pending table. At each turn the
/// player starts, the table must hold exactly these, and each card that owes one must be in play;
/// when the start-of-turn window closes, the player must have what these effects give.
#[derive(Clone, Debug, Default)]
struct OwedRecord {
    by: [BTreeMap<CardId, i64>; Player::COUNT],
    /// The Projects each player has bought: those of `OWING` act at every start of their turns.
    projects: [Vec<CardId>; Player::COUNT],
    /// Throne Room's and King's Court's picks of the turn whose later plays the log has not all
    /// shown, the latest last
    /// (plays end in the reverse order they started), and whether that play owes nothing: the
    /// effect of a play repeated by a Throne Room that is not in play (played where it lies) is
    /// lost at the end of the turn (Q-0020).
    picks: Vec<(CardId, bool, u8)>,
    /// The latest play of the log when its card owes an effect: its player, its card and what it
    /// owes. The next play says whether it was by the Way.
    latest: Option<(Player, CardId, i64)>,
    /// The latest play of a Haven has lost its effect: what it sets aside does not come back.
    haven_lost: bool,
    /// The Durations kept by the card that played them, until their player's next turn starts,
    /// and which of them `latest` is a play of, a repeated one or not.
    kept: Vec<Kept>,
    latest_kept: Option<(usize, bool)>,
    repeats: Repeats,
    /// By the number of a turn whose start-of-turn window is open: what was owed at its start, and
    /// what its player had then. A turn may open and end in one step, after the next one has
    /// started, so the count is with its own turn.
    due: BTreeMap<u16, (BTreeMap<CardId, i64>, Counters)>,
    /// The Coffers and Villagers spent in such a window, by the number of its turn. The window can
    /// also give them (Lackeys that Transmogrify gains), so what was held says nothing of it.
    spent: BTreeMap<u16, (i64, i64)>,
    /// What the choices of a start-of-turn window did, in their order, each with the number of
    /// the turn it was asked in: an answer the run loop gives itself is seen before the start of
    /// its turn is read, and one step can hold the choices of two turns.
    acts: Vec<(u16, Act)>,
    /// The cards Specialists picked and have not yet asked about, the latest last.
    once: Vec<CardId>,
    returns: GroupReturns,
}

/// The cards the groups of Archive, Gear and Crypt gave back in the start-of-turn windows not yet
/// compared, one number for each effect in the order of the log. An Archive's first card, which
/// its play gives, is none of them. How many a group ought to give is `GroupRecord`'s to compare.
#[derive(Clone, Debug, Default)]
struct GroupReturns {
    counts: std::collections::VecDeque<i64>,
    /// The latest play was of an Archive, and it has set cards aside whose first is to come.
    archive: bool,
    first: bool,
}

impl GroupReturns {
    fn read(&mut self, e: &Entry) {
        match *e {
            Entry::Played { card, .. } => (self.archive, self.first) = (card == id::ARCHIVE, false),
            Entry::Moved { verb: Verb::GroupAside, count, .. } => self.first |= self.archive && count > 0,
            Entry::Moved { verb: Verb::GroupReturn, count, .. } => {
                if !std::mem::take(&mut self.first) {
                    self.counts.push_back(i64::from(count));
                }
            }
            _ => {}
        }
    }
}

/// What one choice of a start-of-turn window does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    /// An effect of a Duration or a call from the Tavern mat, by its card.
    Took(CardId),
    Coin,
    Trash,
    /// The cards a trashed Rats or Cultist draws, or a Lost City the possessor gains.
    Drew(i64),
    /// Cards gained to the discard pile, as Amulet's Silver.
    ToDiscard(i64),
    /// A card just gained, to the hand or elsewhere, that a Watchtower trashed (0) or put on the
    /// deck, as Trappers' Lodge does.
    Sent {
        hand: bool,
        to: u8,
    },
    /// Transmogrify's gain.
    ToHand,
    /// A card discarded to Lost in the Woods for a Boon.
    Lost,
    /// A Favor paid to Cave Dwellers: a card discarded, if there is one, then one drawn.
    Cave,
}

impl OwedRecord {
    /// The first turn opens inside setup: nothing is owed in it, and an Ally can act at its start.
    fn of(s: &State) -> OwedRecord {
        let mut r = OwedRecord::default();
        if s.decision().is_some_and(|d| d.kind.asker == Asker::Turn(Phase::Start)) {
            r.due.insert(s.turn.number, (BTreeMap::new(), Counters::of(s)));
        }
        r
    }

    /// Whether the record of a game of `s` reads moves as well as plays: Tactician's discard and
    /// the cards Haven and the cards of a group set aside.
    fn reads_moves(s: &State) -> bool {
        [id::TACTICIAN, id::HAVEN].iter().chain(&groups::CARDS).any(|&c| s.slot_of(c).is_some())
            || Repeats::reads_moves(s)
    }

    /// Whether an effect of `card` is owed to `p`, or was as a start of turn still open began.
    fn owes(&self, p: Player, card: CardId) -> bool {
        let some = |owed: &BTreeMap<CardId, i64>| owed.get(&card).is_some_and(|&n| n > 0);
        some(&self.by[p.index()]) || self.due.values().any(|(owed, _)| some(owed))
    }

    /// A choice of turn `number` of `whose`, `play` the play whose card asks it: the picks of the cards that
    /// play a card again, Barge put off, and what a start-of-turn window does. A card gained in a
    /// possessed turn goes to the possessor, so it changes neither hand nor discard pile of the
    /// player of the turn.
    fn see(
        &mut self,
        s: &State,
        (kind, number, whose): (TurnKind, u16, Player),
        play: Option<Me>,
        d: Decision,
        c: Choice,
    ) {
        self.repeats.see(play, d, c);
        // The card picked, the plays the picking card repeats it to, and whether the first is over.
        let picked = match (d.kind.asker, d.kind.step, c) {
            (Asker::Card(by @ (id::THRONE_ROOM | id::CROWN)), 0, Choice::Card(card)) => Some((by, card, 2, false)),
            (Asker::Card(by @ (id::KINGS_COURT | id::KINGS_CACHE)), 0, Choice::Card(card)) => {
                Some((by, card, 3, false))
            }
            (Asker::Card(by @ id::TIARA), 2, Choice::Card(card)) => Some((by, card, 2, false)),
            // Specialist asks after the first play, which it does not stay for.
            (Asker::Card(id::SPECIALIST), 0, Choice::Card(card)) => {
                self.once.push(card);
                None
            }
            (Asker::Card(by @ id::SPECIALIST), 2, Choice::Mode(m)) => {
                self.once.pop().filter(|_| m == 0).map(|card| (by, card, 2, true))
            }
            _ => None,
        };
        if let Some((by, card, times, entered)) = picked {
            let in_place = play.is_some_and(|me| me.in_play().is_none());
            if !matches!(by, id::KINGS_CACHE | id::TIARA) {
                self.picks.push((card, in_place, times - 1));
            }
            let owing = card == id::HAVEN || OWING.iter().any(|&(c, _)| c == card);
            if let (Some(me), true, false) = (play, owing, in_place) {
                self.kept.push(Kept {
                    player: d.subject,
                    by,
                    host: me.host,
                    card,
                    left: times - u8::from(entered),
                    entered,
                    owes: 0,
                    again: 0,
                });
            }
        }
        // A plain Way plays no set-aside card that the log would show: the play counted last owes
        // nothing.
        if let (Asker::Turn(_), 2, Choice::Card(way)) = (d.kind.asker, d.kind.step, c) {
            // With no Way in the game the choice is Enchantress's alone, and `read` leaves the play out.
            if way != id::WAY_OF_THE_MOUSE && s.has_way() {
                self.used_a_way();
            }
        }
        if let (Asker::Card(id::BARGE), 0, Choice::Mode(1), Some((p, id::BARGE, n))) =
            (d.kind.asker, d.kind.step, c, self.latest)
        {
            *self.by[p.index()].entry(id::BARGE).or_default() += n;
            self.keeps(n);
        }
        // The possessor's own gain in a possessed turn asks the possessor, for their own hand and
        // piles, which this record does not follow.
        let mine = kind != TurnKind::Possessed;
        let possessor = !mine && d.actor == d.subject;
        let own = d.actor == d.subject && mine;
        let trashed = TRASHING.iter().any(|&(by, step)| (Asker::Card(by), step) == (d.kind.asker, d.kind.step));
        let gains = match (d.kind.asker, d.kind.step) {
            (Asker::Card(id::ENLARGE | id::CATACOMBS | id::SQUIRE | id::TRANSMOGRIFY), 1) => own,
            (Asker::Card(id::GROWTH | id::KIND_EMPEROR), 0) => own,
            (Asker::Card(id::BORDER_VILLAGE), 0) | (Asker::Card(id::FARMLAND | id::COBBLER), 1) => mine,
            _ => false,
        };
        // A Watchtower trashes the card its window is about, which its answer does not name.
        let sent = match (d.kind.asker, c) {
            (Asker::Card(id::WATCHTOWER), Choice::Mode(0)) => moved::about(s),
            _ => None,
        };
        let coins = sent == Some(id::NOMADS) && own;
        if coins || c == Choice::Card(id::NOMADS) && (gains || trashed && !possessor) {
            self.acts.extend([(number, Act::Coin); 2]);
        }
        let in_pile = |card: CardId| s.slot_of(card).map_or(0, |k| i64::from(s.count(Loc::Supply, k)));
        // A gained Port or Experiment brings another one, a Skulk a Gold.
        let gained = |card: CardId| match card {
            id::PORT | id::EXPERIMENT => in_pile(card).min(2),
            id::SKULK => 1 + in_pile(id::GOLD).min(1),
            _ => 1,
        };
        // What a card gives to the discard pile when it is trashed, where the next draw can reach it.
        let left_by_trash = |card: CardId| match card {
            id::CRUMBLING_CASTLE => Some(Act::ToDiscard(in_pile(id::SILVER).min(1))),
            id::SIR_VANDER => Some(Act::ToDiscard(in_pile(id::GOLD).min(1))),
            _ => None,
        };
        let act = match (d.kind.asker, d.kind.step, c) {
            // An inherited card is called as the Estate.
            (Asker::Turn(Phase::Start), _, Choice::Card(id::ESTATE)) => match s.inherited(d.subject) {
                Heir::Bought(Some(k)) => Act::Took(s.id(k)),
                _ => Act::Took(id::ESTATE),
            },
            // Gained in the window by the possessor: the player of the turn draws.
            (Asker::Turn(Phase::Start), _, Choice::Card(id::LOST_CITY)) if kind == TurnKind::Possessed => Act::Drew(1),
            // The Hex of the Cursed Village the possessor gained is among `fates`.
            _ if possessor && c != Choice::Card(id::CURSED_VILLAGE) => return,
            // Its draw, noted at the trash, comes where its player puts it: after a Market Square's
            // reply there is a card to draw.
            (Asker::Turn(Phase::Start), 1, Choice::Card(card)) if draws_when_trashed(card) > 0 => {
                let drew = Act::Drew(draws_when_trashed(card));
                // With none noted, a Hex trashed it from the deck: its draw is in `fates`.
                let Some(i) = self.acts.iter().rposition(|&act| act == (number, drew)) else {
                    return;
                };
                self.acts.remove(i);
                drew
            }
            (Asker::Turn(Phase::Start), _, Choice::Card(id::CAVE_DWELLERS))
            | (Asker::Card(id::CAVE_DWELLERS), 1, Choice::Mode(0)) => Act::Cave,
            // What the other player gains, or a possessor, was in no hand of the turn's player.
            (Asker::Turn(Phase::Start), _, Choice::Card(id::TRAPPERS_LODGE)) if d.subject == s.turn.player => {
                Act::Sent { hand: gained_to_hand(s), to: 1 }
            }
            (Asker::Turn(Phase::Start), _, Choice::Card(card)) => Act::Took(card),
            (Asker::Card(id::AMULET), 0, Choice::Mode(0)) => Act::Coin,
            (Asker::Card(id::AMULET), 0, Choice::Mode(1))
            | (Asker::Card(id::ROPE), 1, Choice::Card(_))
            | (Asker::Card(id::ENLARGE), 3, Choice::Card(_)) => Act::Trash,
            // A Ducat gained in a possessed turn is the possessor's, and so is the Copper. For an answer of
            // the run loop's own `s` is the state after the step, which may be in the next turn.
            (Asker::Card(id::DUCAT | id::SEWERS), 0, Choice::Card(_)) if d.subject == whose => Act::Trash,
            (Asker::Card(id::SOUK | id::FARMLAND), 0, Choice::Card(_)) if mine => Act::Trash,
            (Asker::Card(id::BORDER_VILLAGE), 0, Choice::Card(card))
            | (Asker::Card(id::ENLARGE | id::CATACOMBS | id::SQUIRE | id::FARMLAND), 1, Choice::Card(card))
            | (Asker::Card(id::GROWTH), 0, Choice::Card(card))
                if own =>
            {
                if GAINED_TO_HAND.contains(&card) {
                    Act::ToHand
                } else {
                    Act::ToDiscard(gained(card))
                }
            }
            (Asker::Card(id::WATCHTOWER), 0, Choice::Mode(to)) if own => Act::Sent { hand: gained_to_hand(s), to },
            (Asker::Card(id::HUNTING_GROUNDS), 0, Choice::Mode(m)) if own => {
                Act::ToDiscard(if m == 0 { in_pile(id::DUCHY).min(1) } else { in_pile(id::ESTATE).min(3) })
            }
            (Asker::Card(id::AMULET), 0, Choice::Mode(2)) if own => Act::ToDiscard(in_pile(id::SILVER).min(1)),
            (Asker::Card(id::TRANSMOGRIFY | id::COBBLER), 1, Choice::Card(card))
            | (Asker::Card(id::KIND_EMPEROR), 0, Choice::Card(card))
                if own =>
            {
                self.acts.push((number, Act::ToDiscard(gained(card) - 1)));
                Act::ToHand
            }
            (Asker::Card(id::LOST_IN_THE_WOODS), _, Choice::Card(_)) => Act::Lost,
            // Amulet's, Ratcatcher's and Transmogrify's trash is counted with the choice before it.
            (Asker::Card(by), step, Choice::Card(card))
                if draws_when_trashed(card) > 0 && TRASHING.contains(&(by, step)) =>
            {
                Act::Drew(draws_when_trashed(card))
            }
            (Asker::Card(by), step, Choice::Card(card))
                if own && TRASHING.contains(&(by, step)) && left_by_trash(card).is_some() =>
            {
                let Some(act) = left_by_trash(card) else { return };
                act
            }
            _ => return,
        };
        self.acts.push((number, act));
        match (act, c) {
            (Act::Trash, Choice::Card(card)) if draws_when_trashed(card) > 0 => {
                self.acts.push((number, Act::Drew(draws_when_trashed(card))));
            }
            (Act::Sent { .. }, _) if sent.is_some_and(|c| draws_when_trashed(c) > 0) => {
                self.acts.push((number, Act::Drew(sent.map_or(0, draws_when_trashed))));
            }
            // Counted at the trash: no draw comes before its player takes the card.
            (Act::Trash, Choice::Card(card)) if own && left_by_trash(card).is_some() => {
                self.acts.extend(left_by_trash(card).map(|act| (number, act)));
            }
            (Act::Took(id::MARKET_SQUARE | id::TUNNEL), _) if own => {
                self.acts.push((number, Act::ToDiscard(in_pile(id::GOLD).min(1))));
            }
            _ => {}
        }
    }

    /// The latest play owes `n` more, for which the card that picked its card stays.
    fn keeps(&mut self, n: i64) {
        if let Some((i, again)) = self.latest_kept {
            self.kept[i].owes += n;
            self.kept[i].again += if again { n } else { 0 };
        }
    }

    /// The card of `host` left play: nothing stays for it, and the plays it repeated owe nothing.
    fn repeater_gone(&mut self, host: PlayRef) {
        for k in self.kept.iter().filter(|k| k.host == host) {
            *self.by[k.player.index()].entry(k.card).or_default() -= k.again;
        }
        self.kept.retain(|k| k.host != host);
        self.latest_kept = None;
    }

    /// The latest play was by a Way: it did not follow its own instructions, so it owes nothing.
    /// Tactician's and Barge's plays are counted by what follows them, which now does not.
    fn used_a_way(&mut self) {
        if let Some((p, card, n)) = self.latest.take() {
            if card != id::TACTICIAN && card != id::BARGE {
                *self.by[p.index()].entry(card).or_default() -= n;
                self.keeps(-n);
            }
        }
    }

    /// Which pick the play in the log is of. The first play of a pick enters play straight after it; the
    /// ones after it play that card again. Any other play of the name is another card's, one a
    /// Vassal plays in between for one.
    fn of_kept(&mut self, player: Player, card: CardId, how: Play, replay: bool) {
        let of = |k: &Kept| {
            let its_own = how == Play::Again || !k.entered;
            (k.player, k.card) == (player, card) && k.left > 0 && its_own
        };
        if let Some(i) = self.kept.iter().rposition(of).filter(|_| !replay) {
            self.kept[i].left -= 1;
            self.kept[i].entered = true;
            self.latest_kept = Some((i, how == Play::Again));
        }
    }

    /// The public acts of one step in the order performed. `call`: the step's choice called a
    /// Royal Carriage, whose replay is the first card played again. A play owes its card's effect
    /// once each time it follows the instructions (twice on the Reckless pile), not when it was
    /// by the Way (the set-aside card is played right after it), nor when a Throne Room that is
    /// not in play repeated it. Tactician's play owes it once, when the next act is its discard,
    /// and Barge's at each pick of the next turn (`see`).
    /// `other`: the play in `log` whose instructions an Enchantress replaced (`replaced`) owes nothing.
    fn read(&mut self, s: &State, mut call: bool, log: &[Entry], other: Option<usize>) {
        for (i, e) in log.iter().enumerate() {
            self.returns.read(e);
            if let Told::Gone(hosts) = self.repeats.read(s, e) {
                hosts.into_iter().for_each(|h| self.repeater_gone(h));
            }
            match *e {
                Entry::Bought { player, event } if OWING.iter().any(|&(c, _)| c == event) => {
                    self.projects[player.index()].push(event);
                }
                Entry::Played { player, card, how } => {
                    if how == Play::Aside {
                        self.used_a_way();
                    }
                    let mut lost = false;
                    let replay = how == Play::Again && std::mem::take(&mut call);
                    if how == Play::Again && !replay {
                        if let Some(i) = self.picks.iter().rposition(|&(c, ..)| c == card) {
                            lost = self.picks[i].1;
                            self.picks[i].2 -= 1;
                            self.picks.truncate(i + usize::from(self.picks[i].2 > 0));
                        }
                    }
                    self.latest = None;
                    self.latest_kept = None;
                    if card == id::HAVEN {
                        self.haven_lost = lost;
                        self.of_kept(player, card, how, replay);
                    } else if OWING.iter().any(|&(c, _)| c == card) && !lost && other != Some(i) {
                        // Tactician's and Barge's are owed by what follows the play.
                        let later = card == id::TACTICIAN || card == id::BARGE;
                        let n = if later { 1 } else { 1 + i64::from(reckless_pile(s) == Some(card)) };
                        let owed = if later { 0 } else { n };
                        if !later {
                            *self.by[player.index()].entry(card).or_default() += n;
                        }
                        self.latest = Some((player, card, n));
                        self.of_kept(player, card, how, replay);
                        self.keeps(owed);
                    }
                }
                Entry::Moved { player, verb, count, .. } => {
                    if verb == Verb::SetAsideDown && !self.haven_lost {
                        *self.by[player.index()].entry(id::HAVEN).or_default() += i64::from(count);
                        self.keeps(i64::from(count));
                    }
                    if let Some((p, id::TACTICIAN, n)) = self.latest {
                        self.latest = None;
                        if (player, verb) == (p, Verb::DiscardTogether) {
                            *self.by[p.index()].entry(id::TACTICIAN).or_default() += n;
                            self.keeps(n);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// The first difference at the start of a turn. Every play of a step comes before the turns
    /// that start in it: each play from a hand is a choice of the agent's.
    fn started(&mut self, s: &State, t: &Started) -> Option<String> {
        self.picks.clear();
        let next = t.player;
        self.repeats.turn_started();
        let mut owed = std::mem::take(&mut self.by[next.index()]);
        owed.retain(|_, n| *n != 0);
        let mut held = BTreeMap::new();
        for e in t.pending.entries() {
            let card = e.frame.and_then(|f| f.card());
            if let (true, true, Some(card)) = (e.player == next, e.policy.life == Life::NextStart, card) {
                *held.entry(card).or_insert(0) += i64::from(e.count);
            }
        }
        // `GroupRecord` compares these, which owe by the cards their groups hold.
        held.retain(|c, _| !groups::CARDS.contains(c));
        if held != owed {
            return Some(format!("{next:?} started a turn with {held:?} to come, {owed:?} owed by its plays"));
        }
        for (p, by) in [(next, &owed), (next.other(), &self.by[next.other().index()])] {
            let in_play = &t.in_play[p.index()];
            let gone = by.iter().find(|&(&card, &n)| n > 0 && s.slot_of(card).is_none_or(|k| in_play.get(k) == 0));
            if let Some((card, _)) = gone {
                return Some(format!("{p:?}'s {} owes an effect and is not in play", card.name()));
            }
        }
        let keeping: Vec<&Kept> = self.kept.iter().filter(|k| k.owes > 0).collect();
        for k in &keeping {
            let hosts = keeping.iter().filter(|o| (o.player, o.by) == (k.player, k.by)).map(|o| o.host);
            let hosts = hosts.fold(Vec::new(), |mut seen, h| {
                if !seen.contains(&h) {
                    seen.push(h);
                }
                seen
            });
            let held = s.slot_of(k.by).map_or(0, |slot| t.in_play[k.player.index()].get(slot));
            if usize::from(held) < hosts.len() {
                let (p, by, card) = (k.player, k.by.name(), k.card.name());
                return Some(format!("{p:?} has {held} {by} in play, {} keeping a {card}", hosts.len()));
            }
        }
        self.kept.retain(|k| k.player != next);
        self.latest_kept = None;
        owed.extend(self.projects[next.index()].iter().map(|&c| (c, 1)));
        if s.holder(crate::ids::Artifact::Key) == Some(next) {
            self.acts.push((t.number, Act::Coin));
        }
        self.due.insert(t.number, (owed, t.has));
        None
    }

    fn spent_a_token(&mut self, number: u16, c: Choice) {
        let spent = self.spent.entry(number).or_default();
        if c == Choice::SPEND_COFFERS {
            spent.0 += 1;
        } else {
            spent.1 += 1;
        }
    }

    /// The first difference when the start-of-turn window of turn `number` closes, its player
    /// having `now`. A turn starts with one Action, one Buy and no coins (Dominion2nd p.4, p.5), and in
    /// the window only the owed effects add to them and only Debt takes coins. The hand is
    /// replayed from the window's choices in their order: each effect draws and discards what
    /// `OWING` says, as far as there are cards, and Haven's returns one card; a call of Ratcatcher
    /// or of Transmogrify trashes one, and Transmogrify gains one to hand; a call of Guide
    /// discards the hand and draws five (`docs/rules/cards/adventures.md`); a trashed Rats draws one,
    /// and a Market Square that answers a trash leaves the hand. A gained Cursed Village brings a
    /// Hex and Lost in the Woods a Boon for a card: `fates`, what each added, in their order.
    /// Every effect owed is taken once. `forums`: the Buys Forum brought by its gains in the turn.
    fn opened(&mut self, number: u16, now: &Counters, fates: &[Added], forums: u8) -> Option<String> {
        let Some((owed, at)) = self.due.remove(&number) else {
            return Some(format!("the start-of-turn window of turn {number} closed and the turn did not start"));
        };
        let mut sum = [0; 5];
        for (card, effect) in OWING {
            let n = owed.get(&card).copied().unwrap_or(0);
            sum.iter_mut().zip(effect).for_each(|(total, e)| *total += n * e);
        }
        let [actions, buys, coins, ..] = sum;
        let acts: Vec<Act> = self.acts.iter().filter(|&&(n, _)| n == number).map(|&(_, act)| act).collect();
        self.acts.retain(|&(n, _)| n > number);
        let coins = coins + acts.iter().filter(|&&act| act == Act::Coin).count() as i64;
        let brought = acts.iter().filter(|a| matches!(a, Act::Took(id::CURSED_VILLAGE) | Act::Lost)).count();
        if brought != fates.len() {
            return Some(format!("turn {number}: {} Boons and Hexes received, {brought} by {acts:?}", fates.len()));
        }
        let given = |of: fn(&Added) -> i64| fates.iter().map(of).sum::<i64>();
        let (coffers, villagers) = self.spent.remove(&number).unwrap_or_default();
        // The -1 coin token takes one of the first coins, a Coffers' or a Boon's too.
        let coins = coins + given(|f| f.coins + f.nomads);
        let coins = coins - i64::from(at.minus_coin && coins + coffers > 0);
        let has = [now.actions - villagers, now.buys, now.coins + at.debt - now.debt - coffers];
        let buys = buys + given(|f| f.buys) + i64::from(forums);
        let due = [1 + actions + given(|f| f.actions), 1 + buys, coins];
        if has != due {
            return Some(format!("turn {number} opened with {has:?} Actions, Buys and coins, {due:?} by {owed:?}"));
        }
        let calls = |act: &&Act| matches!(act, Act::Took(id::RATCATCHER | id::GUIDE | id::TRANSMOGRIFY));
        let left_mat = acts.iter().filter(calls).count() as i64;
        if at.tavern - now.tavern != left_mat {
            return Some(format!("turn {number}: the Tavern mat lost {}, {left_mat} called", at.tavern - now.tavern));
        }
        for (card, _) in OWING {
            let taken = acts.iter().filter(|&&act| act == Act::Took(card)).count() as i64;
            let n = owed.get(&card).copied().unwrap_or(0);
            if taken != n {
                return Some(format!("turn {number} took {taken} effects of {}, {n} owed", card.name()));
            }
        }
        // The cards of hand, and of deck and discard pile together.
        let (mut hand, mut left) = (at.hand, at.to_draw);
        // The -1 Card token takes one card of the first draw, also of one that finds no card.
        let mut token = i64::from(at.minus_card);
        let mut less = |n: i64| {
            let taken = token.min(n);
            token -= taken;
            n - taken
        };
        let mut fates = fates.iter();
        for &act in &acts {
            match act {
                Act::Lost => (hand, left) = (hand - 1, left + 1),
                Act::Cave => (hand, left) = (hand - hand.min(1), left + hand.min(1)),
                _ => {}
            }
            match act {
                Act::Took(id::CURSED_VILLAGE) | Act::Lost => {
                    let f = fates.next().expect("as many as the acts");
                    // A draw of the Boon's takes the -1 Card token.
                    if f.left < 0 || f.token {
                        less(1);
                    }
                    (hand, left) = (hand + f.hand, left + f.left);
                }
                Act::Took(id::GUIDE) => {
                    left += hand;
                    hand = left.min(less(5));
                    left -= hand;
                }
                Act::Took(id::RATCATCHER | id::TRANSMOGRIFY) | Act::Trash => hand -= hand.min(1),
                Act::Took(id::HAVEN) => hand += 1,
                Act::Took(card) if groups::CARDS.contains(&card) => {
                    let Some(n) = self.returns.counts.pop_front() else {
                        return Some(format!("turn {number}: a group of {} gave nothing back", card.name()));
                    };
                    hand += n;
                }
                Act::Took(id::MARKET_SQUARE) => (hand, left) = (hand - 1, left + 1),
                Act::Drew(n) => {
                    let n = left.min(less(n));
                    (hand, left) = (hand + n, left - n);
                }
                Act::Cave => {
                    let drawn = less(1).min(left);
                    (hand, left) = (hand + drawn, left - drawn);
                }
                Act::Took(card) => {
                    let [_, _, _, drawn, discarded] = OWING.iter().find(|o| o.0 == card).map_or([0; 5], |o| o.1);
                    let n = less(drawn).min(left);
                    hand += n;
                    let gone = discarded.min(hand);
                    hand -= gone;
                    left += gone - n;
                }
                Act::ToHand => hand += 1,
                Act::Sent { hand: from, to } => {
                    hand -= i64::from(from);
                    left += i64::from(from) - i64::from(to == 0);
                }
                Act::ToDiscard(n) => left += n,
                Act::Coin => {}
            }
        }
        (now.hand != hand).then(|| format!("turn {number} opened with {} cards in hand, {hand} by {acts:?}", now.hand))
    }
}

/// The cards a possessed player trashed go to their discard pile as that turn ends
/// (`docs/rules/cards/alchemy.md`), and lie there unless the step shuffled it.
fn possessed_cards_lost(before: &State, s: &State, log: &[Entry]) -> Option<String> {
    let p = before.turn.player;
    if before.turn.kind != TurnKind::Possessed || s.turn.number == before.turn.number || s.result.is_some() {
        return None;
    }
    let shuffled = |e: &Entry| matches!(e, Entry::Moved { player, verb: Verb::Shuffle, .. } if *player == p);
    let (aside, pile) = (Loc::PossessedTrash(p), Loc::Discard(p));
    let shuffled = log.iter().any(shuffled);
    let lost = |&k: &Slot| s.count(aside, k) > 0 || !shuffled && s.count(pile, k) < before.count(aside, k);
    let lost = before.kinds.slots().find(lost)?;
    Some(format!("a {} trashed in a possessed turn did not come back", s.id(lost).name()))
}

/// What the Adventures cards count, taken from the choices and compared with what the step left
/// (`docs/rules/cards/adventures.md`): Treasure Trove's two gains, Trade's Silvers, Artificer's
/// exact cost, Transmogrify's cost limit, Amulet's coin or Silver, and Miser's Coppers and coins.
#[derive(Clone, Copy, Debug, Default)]
struct AdventureRecord {
    /// Cards picked so far by Trade to trash, and by Artificer to discard.
    traded: u8,
    discarded: u8,
    /// The cost of the card Transmogrify trashed.
    transmogrified: Option<Cost>,
    /// Coppers Miser put onto each player's mat.
    saved: [u8; Player::COUNT],
    /// Once Trade's picks are over, until its gains have run: the Silvers owed and the pile's
    /// size then. What a trashed card triggers (Tomb, Squire, Hunting Grounds) can ask between.
    silver: Option<(u64, u64)>,
    /// Silvers that what Trade trashed has brought since, out of the same pile.
    brought: u64,
    /// Silvers gained in the step in progress beside the card in play (`Beside`).
    beside: u64,
    /// Treasure Troves played whose gains a window may still stop, the piles they gain from as they
    /// were, and the gain windows open under the play.
    trove: Option<(u64, [(CardId, u64); 2], usize)>,
    /// The Golds, Coppers and Silvers Growth brought in the step in progress.
    grown: [u64; 3],
}

impl AdventureRecord {
    /// A choice, the run loop's own too, by what the card it names was when it was asked: the first
    /// wrong cost of a gain.
    fn see(&mut self, d: Decision, c: Choice, named: Option<(Types, Cost)>) -> Option<String> {
        let Asker::Card(by) = d.kind.asker else { return None };
        let cost = named.map(|(_, cost)| cost);
        match (by, d.kind.step, c) {
            (id::GROWTH, _, Choice::Card(card)) => {
                if let Some(i) = [id::GOLD, id::COPPER, id::SILVER].iter().position(|&c| c == card) {
                    self.grown[i] += 1;
                }
            }
            (id::TRADE, 0, Choice::Card(_)) => self.traded += 1,
            (id::ARTIFICER, 0, Choice::Card(_)) => self.discarded += 1,
            (id::ARTIFICER, 1, Choice::Card(_) | Choice::Stop) => {
                let n = std::mem::take(&mut self.discarded);
                if let Choice::Card(card) = c {
                    let exact = cost.is_some_and(|x| x.coins == n && !x.potion && x.debt == 0);
                    return (!exact).then(|| format!("Artificer gained {} for {n} discarded", card.name()));
                }
            }
            (id::TRANSMOGRIFY, 0, Choice::Card(_)) => self.transmogrified = cost,
            (id::TRANSMOGRIFY, 1, Choice::Card(card)) => {
                // Up to one coin more, and no Potion or Debt the trashed card does not have.
                let old = self.transmogrified.take();
                let within = old.zip(cost).is_some_and(|(old, x)| {
                    x.coins <= old.coins + 1 && (old.potion || !x.potion) && x.debt <= old.debt
                });
                return (!within)
                    .then(|| format!("Transmogrify gained {}, after trashing a cost of {old:?}", card.name()));
            }
            _ => {}
        }
        None
    }

    /// The first difference after the step that answered `d` with `c`, `plays` the plays it
    /// started; `window`: the choice was made in the start-of-turn window.
    fn step(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        plays: &BTreeMap<CardId, u64>,
        window: bool,
    ) -> Option<String> {
        let supply = |s: &State, card: CardId| s.slot_of(card).map_or(0, |k| u64::from(s.count(Loc::Supply, k)));
        let left = |card: CardId| (supply(before, card), supply(s, card));
        let gains = |card: CardId, n: u64| {
            let (had, has) = left(card);
            (had - n.min(had) != has).then(|| format!("{} Supply went from {had} to {has}, {n} gains", card.name()))
        };
        let same_turn = s.turn.number == before.turn.number;
        // Only for a card played from hand with nothing else in progress: an outer card (a Throne
        // Room's second play, a Vassal followed twice) can give coins of its own in the same
        // step. The stack is then the phase, the play and the pause.
        let alone = same_turn && before.stack.len() == 3;
        let coins = |n: u16| {
            let got = i64::from(s.turn.coins) - i64::from(before.turn.coins);
            let n = coins_due(before, n);
            (alone && got != i64::from(n)).then(|| format!("{:?} gave {got} coins, {n} counted", d.kind.asker))
        };
        let mut wrong = None;
        if let Some(&n) = plays.get(&id::TREASURE_TROVE) {
            // On the Reckless pile a play follows the card twice.
            let n = n * (1 + u64::from(reckless_pile(s) == Some(id::TREASURE_TROVE)));
            let piles = [id::GOLD, id::COPPER].map(|c| (c, supply(before, c)));
            self.trove = Some((n, piles, outer_windows(before, s, When::Gain)));
        }
        let grown = std::mem::take(&mut self.grown);
        for ((_, had), n) in self.trove.iter_mut().flat_map(|t| &mut t.1).zip(grown) {
            *had -= n.min(*had);
        }
        // The window of one of its gains can ask before the next.
        if let Some((n, piles, _)) = self.trove.filter(|t| !asks_above(s, When::Gain, t.2)) {
            self.trove = None;
            wrong = piles.into_iter().find_map(|(card, had)| {
                let has = supply(s, card);
                (had - n.min(had) != has).then(|| format!("{} Supply went from {had} to {has}, {n} gains", card.name()))
            });
        }
        let asks_trade = s.decision().is_some_and(|next| next.kind.asker == Asker::Card(id::TRADE));
        if d.kind.asker == Asker::Card(id::TRADE) && !asks_trade {
            self.silver = Some((std::mem::take(&mut self.traded).into(), supply(before, id::SILVER)));
        }
        if self.silver.is_some() {
            self.brought += self.beside + grown[2];
        }
        // The trash, with all it triggers, comes before the gains: until the turn asks a question of
        // its own again, a window or a card asks.
        let waits = same_turn
            && s.decision().is_some_and(|next| match next.kind.asker {
                Asker::Turn(phase) => phase == Phase::Buy && next.kind.step == 1,
                Asker::Card(_) => true,
            });
        if let (false, Some((n, had))) = (waits, self.silver) {
            self.silver = None;
            let (has, taken) = (supply(s, id::SILVER), n + self.brought);
            if had - taken.min(had) != has {
                wrong = Some(format!("Silver Supply went from {had} to {has}, {n} trashed by Trade"));
            }
        }
        if self.silver.is_none() {
            self.brought = 0;
        }
        match (d.kind.asker, d.kind.step, c) {
            // In a start-of-turn window other effects follow in the same step (`OwedRecord`).
            (Asker::Card(id::AMULET), 0, Choice::Mode(0)) if !window => wrong = coins(1),
            (Asker::Card(id::AMULET), 0, Choice::Mode(2)) => wrong = gains(id::SILVER, 1),
            (Asker::Card(id::MISER), 0, Choice::Mode(m @ (0 | 1))) => {
                let p = d.subject.index();
                if m == 1 {
                    wrong = coins(self.saved[p].into());
                } else if before.slot_of(id::COPPER).is_some_and(|k| before.count(Loc::Hand(d.subject), k) > 0) {
                    self.saved[p] += 1;
                }
            }
            _ => {}
        }
        if s.slot_of(id::MISER).is_some() {
            let on_mat =
                [Player::P0, Player::P1].map(|p| s.slot_of(id::COPPER).map_or(0, |k| s.count(Loc::Tavern(p), k)));
            if on_mat != self.saved {
                wrong = Some(format!("{on_mat:?} Coppers on the mats, {:?} put there", self.saved));
            }
        }
        wrong
    }
}

/// What a step of a Plunder card gains, draws and adds, recomputed from the states around it.
/// Each rule is written here apart from the cards (`docs/rules/cards/plunder.md`).
#[derive(Clone, Debug, Default)]
struct CountRecord {
    /// The coins of the card Enlarge trashed last, and as of the agent's choice: the step after
    /// it can trash again.
    enlarged: u8,
    gaining: u8,
    /// The cards whose questions the run loop answered in the step, and whether one answer was
    /// First Mate's Stop.
    again: Vec<CardId>,
    mate_stopped: bool,
}

impl CountRecord {
    /// An answer the run loop gave inside the step of the agent's choice.
    fn auto(&mut self, d: Decision, c: Choice, named: Option<(Types, Cost)>) {
        if let Asker::Card(by) = d.kind.asker {
            self.again.push(by);
            self.mate_stopped |= by == id::FIRST_MATE && c == Choice::Stop;
        }
        self.see(d, c, named);
    }

    /// A choice, the agent's or the run loop's own: Enlarge's trash.
    fn see(&mut self, d: Decision, c: Choice, named: Option<(Types, Cost)>) {
        if let (Asker::Card(id::ENLARGE), 0 | 3, Choice::Card(_)) = (d.kind.asker, d.kind.step, c) {
            self.enlarged = named.map_or(0, |(_, cost)| cost.coins);
        }
    }

    /// The first difference in the step the agent's choice `c` of `d` made, from `before` to
    /// `s`, showing `log`.
    /// `gave`: `villages::gave` of the step, read from the log with what a Boon or Hex did.
    fn differs(&self, before: &State, s: &State, d: Decision, c: Choice, log: &[Entry], gave: u16) -> Option<String> {
        let p = d.subject;
        let asked = match d.kind.asker {
            Asker::Card(by) => Some((by, d.kind.step)),
            Asker::Turn(_) => None,
        };
        let card = match c {
            Choice::Card(card) => before.slot_of(card).map(|k| (card, k)),
            _ => None,
        };
        if let (Some((by, step)), Some((name, k))) = (asked, card) {
            let in_play = |q| before.count(Loc::InPlay(q), k) > 0;
            let ok = match (by, step) {
                (id::SILVER_MINE, 0) => before
                    .slot_of(by)
                    .is_some_and(|m| info(name).types.has(Types::TREASURE) && before.cost_of(k).lt(before.cost_of(m))),
                (id::TOOLS, 0) => in_play(Player::P0) || in_play(Player::P1),
                (id::ENLARGE, 1) => before.cost_of(k).coins <= self.gaining + 2,
                _ => true,
            };
            if !ok {
                return Some(format!("{} gained {}, which it may not", by.name(), name.name()));
            }
        }
        // Counted only when the step ran the effect out: a window (Tomb's at a trash) or a step
        // still to run waits for a later one.
        let waiting = |f: &Frame| matches!(f, Frame::Engine(EngineFrame::Window(_) | EngineFrame::Step(_)));
        // A token move asks the same decision again. A step can also run through Clean-up (no
        // purchase is offered in Debt), whose draw replaces the hand.
        let cleaned = s.turn.phase == Phase::Cleanup;
        let turned = s.turn.number != before.turn.number || cleaned;
        // A count is of one card's effect. A card under this one that has something left to do
        // (a Reckless's second time, a Throne Room's next play, a First Mate's draw) does it in
        // the same step.
        let by = asked.map(|(by, _)| by);
        let done = |f: &Frame| match f {
            Frame::Engine(f) => matches!(
                f,
                EngineFrame::ActionPhase(_)
                    | EngineFrame::Treasures(_)
                    | EngineFrame::Resolved { plays_left: 0, .. }
                    | EngineFrame::NextPlay { plays_left: 0, .. }
            ),
            f => f.card() == by,
        };
        let all_done = before.stack.as_slice().iter().all(done);
        if c.is_token_move(d.kind) || turned || !all_done || s.stack.as_slice().iter().any(waiting) {
            return None;
        }
        let held = |s: &State| i64::from(s.size(Loc::Hand(p)));
        let coins = i64::from(s.turn.coins) - i64::from(before.turn.coins);
        let buys = i64::from(s.turn.buys) - i64::from(before.turn.buys);
        let paid = |n: i64| i64::from(coins_due(before, n as u16));
        let drawn = |n: i64| i64::from(cards_due(before, p, &[], n as u16));
        let left = i64::from(before.size(Loc::Deck(p))) + i64::from(before.size(Loc::Discard(p)));
        let wrong =
            |what: &str, got: i64, want: i64| (got != want).then(|| format!("{what}: {got}, {want} by the count"));
        match (asked.filter(|(by, _)| !self.again.contains(by)), card) {
            (Some((id::CRUCIBLE, 0)), Some((_, k))) => {
                // Priest played earlier in the turn pays for this trash too.
                let priests = 2 * villages::priests_waiting(before);
                let trashed = u16::from(before.cost_of(k).coins) + gave + priests;
                return wrong("Crucible's coins", coins, paid(trashed.into()));
            }
            (Some((id::FIGURINE, 0)), _) => {
                let given = i64::from(card.is_some());
                return wrong("Figurine's coins", coins, paid(given)).or_else(|| wrong("Figurine's Buys", buys, given));
            }
            (Some((id::MAROON, 0)), Some((_, k))) => {
                // A trashed Rats or Cultist draws its trasher cards first (`cards/dark_ages.md`).
                let first = draws_when_trashed(before.id(k));
                // What its draws could take: what they took and what deck and discard pile still
                // hold. A card gained before them (a trashed Squire's Attack) is among these.
                let kept = held(before) - 1;
                let could = held(s) - kept + i64::from(s.size(Loc::Deck(p)) + s.size(Loc::Discard(p)));
                let drawn = drawn(2 * i64::from(before.types_of(k).0.count_ones()) + first).min(could);
                return wrong("the hand after Maroon", held(s), kept + drawn);
            }
            _ => {}
        }
        let picks_mate = c == Choice::Card(id::FIRST_MATE) && d.kind.asker == Asker::Turn(Phase::Action);
        if (matches!(asked, Some((id::FIRST_MATE, _))) && c == Choice::Stop) || (picks_mate && self.mate_stopped) {
            let h = held(before) - i64::from(picks_mate);
            return wrong("the hand after First Mate", held(s), h.max((h + left).min(6)));
        }
        let mut plays = 0;
        let mut only = None;
        for e in log {
            if let Entry::Played { card, .. } = *e {
                if only.is_some_and(|c| c != card) {
                    return None;
                }
                only = Some(card);
                plays += 1;
            }
        }
        let twice = |c| 1 + i64::from(reckless_pile(s) == Some(c));
        match only {
            Some(id::PENDANT) => {
                let treasure = |&k: &Slot| s.count(Loc::InPlay(p), k) > 0 && info(s.id(k)).types.has(Types::TREASURE);
                let names = s.kinds.slots().filter(treasure).count() as i64;
                wrong("Pendant's coins", coins, paid(plays * twice(id::PENDANT) * names))
            }
            // Where the Way choice is asked the step may end at it, before the effect.
            Some(id::SWAMP_SHACKS) if !asks_way(before, p) => {
                let from_action = d.kind.asker == Asker::Turn(Phase::Action);
                if !from_action && !matches!(asked, Some((id::THRONE_ROOM | id::KINGS_COURT, 0))) {
                    return None;
                }
                let n = plays * twice(id::SWAMP_SHACKS);
                let actions = i64::from(s.turn.actions) - i64::from(before.turn.actions);
                let drawn = drawn(n * i64::from(s.size(Loc::InPlay(p)) / 3)).min(left);
                wrong("Swamp Shacks' Actions", actions, 2 * n - i64::from(from_action))
                    .or_else(|| wrong("the hand after Swamp Shacks", held(s), held(before) - 1 + drawn))
            }
            _ => None,
        }
    }
}

/// The Empires Events, in the order the report prints them.
const BOUGHT_EVENTS: [CardId; 8] =
    [id::DELVE, id::WINDFALL, id::DOMINATE, id::RITUAL, id::WEDDING, id::SALT_THE_EARTH, id::ADVANCE, id::BANQUET];

/// The Empires kingdom cards whose counts `EmpiresRecord` keeps.
const EMPIRES_PLAYS: [CardId; 5] =
    [id::CITY_QUARTER, id::ROYAL_BLACKSMITH, id::SACRIFICE, id::CHARIOT_RACE, id::LEGIONARY];

/// The games with an Empires card: the times each Event of `BOUGHT_EVENTS` was bought, the
/// victory tokens the cards and Events owe, and the steps whose counts were compared. Printed
/// only when a game had one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Empires {
    pub games: u64,
    pub bought: [u64; BOUGHT_EVENTS.len()],
    pub tokens: u64,
    pub checked: u64,
    /// Legionary's Attacks whose victim's discards and draws were compared.
    pub attacks: u64,
}

impl Empires {
    fn absorb(&mut self, later: &Empires) {
        let Empires { games, bought, tokens, checked, attacks } = *later;
        self.games += games;
        self.bought.iter_mut().zip(bought).for_each(|(n, x)| *n += x);
        self.tokens += tokens;
        self.checked += checked;
        self.attacks += attacks;
    }
}

/// Debt, from the purchases, the payments and the instructions that give it (`docs/rules/cards/
/// empires.md`, Debt; `rising_sun.md`). A purchase gives the turn's controller the printed Debt of
/// what is bought, and nothing is bought while the turn's player holds Debt. Root Cellar gives 3,
/// Imperial Envoy 2 and Craftsman 2 each time their instructions are followed: at each play, twice
/// on a Reckless pile, not where a Way stood in, and Litter 1 the same way. Gold Mine gives 4 each
/// time they are taken. With a card gained, Change gives the difference in coins and Credit the cost
/// (`rest_of_turn`). All of it goes to the turn's controller. A payment takes one from the turn's player, and nothing else
/// changes anybody's Debt. What the engine still has planned has not arrived yet.
#[derive(Clone, Copy, Debug, Default)]
struct DebtRecord([i64; Player::COUNT]);

impl DebtRecord {
    /// The Debt a play of `card` gives before anyone chooses anything.
    fn given(card: CardId) -> i64 {
        match card {
            id::ROOT_CELLAR => 3,
            id::IMPERIAL_ENVOY | id::CRAFTSMAN => 2,
            id::LITTER => 1,
            _ => 0,
        }
    }

    fn of(s: &State) -> DebtRecord {
        DebtRecord([Player::P0, Player::P1].map(|p| i64::from(s.tokens[p.index()].debt)))
    }

    /// The Debt the stack of `s` has still to give, all of it to the turn's controller.
    fn planned(s: &State) -> i64 {
        let of_play = |me: &Me, times: u8| Self::given(s.id(me.card)) * i64::from(times);
        let planned = s.stack.as_slice().iter().map(|f| match f {
            Frame::Engine(EngineFrame::Step(TurnStep::Counter(crate::turn::Counter::Debt(n)))) => i64::from(*n),
            Frame::Engine(EngineFrame::Playing { me, follow, .. }) => of_play(me, *follow),
            Frame::Engine(EngineFrame::ChooseWay(w)) => of_play(&w.me, w.follow),
            _ => 0,
        });
        planned.sum()
    }

    /// The first difference after the choice `c` of `d`, made in `before`, led to `s`.
    fn differs(&mut self, before: &State, s: &State, d: Decision, c: Choice, log: &[Entry]) -> Option<String> {
        let player = before.turn.player;
        let controller = if before.turn.kind == TurnKind::Possessed { player.other() } else { player };
        let times = |card| 1 + i64::from(reckless_pile(s) == Some(card));
        let mut wrong = None;
        if c == Choice::PAY_DEBT {
            self.0[player.index()] -= 1;
        } else if let (Asker::Turn(Phase::Buy), 0, Choice::Card(bought)) = (d.kind.asker, d.kind.step, c) {
            if self.0[player.index()] > 0 {
                wrong = Some(format!("{bought:?} bought by a player who holds Debt"));
            }
            self.0[controller.index()] += info(bought).cost.map_or(0, |c| i64::from(c.debt));
        } else if d.kind.asker == Asker::Card(id::GOLD_MINE) && c == Choice::Mode(1) {
            self.0[controller.index()] += 4;
        } else if let Some(Frame::Engine(EngineFrame::ChooseWay(w))) = before.stack.as_slice().last() {
            if matches!(c, Choice::Card(_)) {
                let card = before.id(w.me.card);
                self.0[controller.index()] -= Self::given(card) * times(card);
            }
        }
        for e in log {
            if let Entry::Played { card, .. } = *e {
                self.0[controller.index()] += Self::given(card) * times(card);
            }
        }
        let mut due = self.0;
        due[controller.index()] -= Self::planned(s);
        // The controller of a turn that has just begun is not the one the step's plays were for.
        let held = DebtRecord::of(s).0;
        wrong.or_else(|| (held != due).then(|| format!("{held:?} Debt, {due:?} by the purchases, payments and plays")))
    }
}

/// Whether the entry trashes or gains a card whose own trigger then draws or gains.
fn acts_by_itself(e: &Entry) -> bool {
    let Entry::Moved { verb, cards, .. } = e else { return false };
    let listeners: &[CardId] = match verb {
        Verb::Trash | Verb::TrashTogether => &[
            id::SIR_VANDER,
            id::RATS,
            id::CULTIST,
            id::SQUIRE,
            id::HUNTING_GROUNDS,
            id::CATACOMBS,
            id::CRUMBLING_CASTLE,
        ],
        Verb::Gain => &[
            id::LOST_CITY,
            id::PORT,
            id::EXPERIMENT,
            id::CRUMBLING_CASTLE,
            id::HAUNTED_CASTLE,
            id::SPRAWLING_CASTLE,
            id::BORDER_VILLAGE,
            id::FARMLAND,
            id::INN,
            id::SOUK,
        ],
        _ => &[],
    };
    cards.iter().any(|c| listeners.contains(c))
}

/// What a step should add to the turn's counts, by the cards' text.
#[derive(Clone, Copy, Debug, Default)]
struct Due {
    actions: i64,
    buys: i64,
    coins: i64,
    drawn: i64,
}

/// What the Empires cards count and owe, kept from the choices and the public log and never from
/// the cards' steps. Victory tokens are summed over the game and compared at its end
/// (`TrashRecord::differs`). The counts of a turn and the cards drawn are compared after a step
/// in which nothing else acts: the play of one of `EMPIRES_PLAYS` from the hand in a game without
/// a Way, Sacrifice's trash, or an Event's purchase.
#[derive(Clone, Debug, Default)]
struct EmpiresRecord {
    /// An Event whose gains go on while the window of one asks: those made, and those by its text.
    /// Last, the gain windows open under it.
    gaining: Option<(CardId, Vec<CardId>, Vec<CardId>, usize)>,
    counts: Empires,
    tokens: [i64; Player::COUNT],
    /// The card of the latest play in the log.
    latest: Option<CardId>,
    /// Chariot Race's card drawn and shown, until the other top card shows.
    mine: Option<CardId>,
    due: Due,
    /// A player revealed Moat against the latest play.
    immune: bool,
    attack: Option<Cut>,
}

/// Legionary's Attack while it runs: the hand is cut to two cards, then one card is drawn.
#[derive(Clone, Copy, Debug)]
struct Cut {
    victim: Player,
    /// The cards to discard, and those discarded so far.
    due: u16,
    discarded: u16,
    /// The cards to draw (none with nothing to draw from), and those drawn so far.
    draws: u16,
    drawn: u16,
    /// The discard windows open under the play.
    outer: usize,
}

impl Cut {
    /// Adds what the victim discarded and drew. A draw before the cut is made is wrong.
    fn see(&mut self, player: Player, verb: Verb, count: u16) -> Option<String> {
        if player == self.victim {
            match verb {
                Verb::DiscardTogether => self.discarded += count,
                Verb::Draw if self.discarded != self.due => {
                    return Some(format!("Legionary's victim drew after {} of {} discards", self.discarded, self.due));
                }
                Verb::Draw => self.drawn += count,
                _ => {}
            }
        }
        None
    }
}

impl EmpiresRecord {
    fn of(s: &State) -> Option<EmpiresRecord> {
        let has = |&c: &CardId| s.slot_of(c).is_some() || has_landscape(s, c);
        EMPIRES_PLAYS
            .iter()
            .chain(&BOUGHT_EVENTS)
            .any(has)
            .then(|| EmpiresRecord { counts: Empires { games: 1, ..Empires::default() }, ..EmpiresRecord::default() })
    }

    /// A choice: the card Sacrifice or Ritual trashes, by the types and the cost it had when the
    /// decision was asked (`State::named`).
    fn see(&mut self, d: Decision, card: Option<(Types, Cost)>) {
        let (Asker::Card(by), Some((t, cost))) = (d.kind.asker, card) else { return };
        let p = d.subject.index();
        match (by, d.kind.step) {
            (id::SACRIFICE, 0) => {
                if t.has(Types::ACTION) {
                    self.due.actions += 2;
                    self.due.drawn += 2;
                }
                if t.has(Types::TREASURE) {
                    self.due.coins += 2;
                }
                if t.has(Types::VICTORY) {
                    self.tokens[p] += 2;
                }
            }
            (id::RITUAL, 1) => self.tokens[p] += i64::from(cost.coins),
            _ => {}
        }
    }

    /// The first difference after the choice `c` of `d`, made in `before`, led to `s` by the
    /// public acts `log`.
    /// `own`: how many entries of `log` came before the turn that began in the step, if one did.
    fn differs(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        log: &[Entry],
        own: usize,
        gave: u16,
    ) -> Option<String> {
        let chosen = match c {
            Choice::Card(card) => Some(card),
            _ => None,
        };
        let step = (d.kind.asker, d.kind.step);
        let play = chosen.filter(|c| step == (Asker::Turn(Phase::Action), 0) && EMPIRES_PLAYS.contains(c));
        let play = play.filter(|_| !asks_way(before, before.turn.player));
        let event = chosen.filter(|c| step == (Asker::Turn(Phase::Buy), 0) && BOUGHT_EVENTS.contains(c));
        let times = i64::from(1 + u8::from(play.is_some() && reckless_pile(before) == play));
        match play {
            Some(id::CITY_QUARTER) => self.due.actions += 2 * times,
            Some(id::ROYAL_BLACKSMITH) => self.due.drawn += 5 * times,
            Some(id::CHARIOT_RACE) => {
                self.due.actions += times;
                self.due.drawn += times;
            }
            Some(id::LEGIONARY) => self.due.coins += 3 * times,
            _ => {}
        }
        // A Gold shown: the victim ends with two cards at most, and one drawn card more.
        if step == (Asker::Card(id::LEGIONARY), 0) && chosen == Some(id::GOLD) && !self.immune {
            let victim = d.subject.other();
            let held = before.size(Loc::Hand(victim));
            let due = held.saturating_sub(2);
            let any = due + before.size(Loc::Deck(victim)) + before.size(Loc::Discard(victim)) > 0;
            let draws = cards_due(before, victim, &[], u16::from(any));
            let outer = windows(before, When::Discard).count();
            self.attack = Some(Cut { victim, due, discarded: 0, draws, drawn: 0, outer });
        }
        let shows = |e: &Entry| {
            matches!(e, Entry::Moved { player, verb: Verb::Reveal, cards, .. }
            if *player == d.subject && cards.contains(&id::GOLD))
        };
        if step == (Asker::Card(id::LEGIONARY), 0) && chosen == Some(id::GOLD) && !log.iter().any(shows) {
            return Some("Legionary showed no Gold".to_string());
        }
        // As they were at the choice: the state after the step may be in the next turn, where no
        // Highway lowers a cost.
        let types = |c: CardId| before.slot_of(c).map(|k| before.types_of(k));
        let cost = |c: CardId| before.slot_of(c).map(|k| before.cost_of(k));
        let left = |c: CardId| before.slot_of(c).map_or(0, |k| before.count(Loc::Supply, k));
        // `coppers`: the Coppers of the hand Royal Blacksmith showed in this step, not yet
        // discarded.
        let (mut drawn, mut coppers, mut discarded) = (0, None, 0i64);
        let (mut gained, mut gains) = (Vec::new(), Vec::new());
        let mut buyer = None;
        for (i, e) in log.iter().enumerate() {
            if let (Some(cut), Entry::Moved { player, verb, count, .. }) = (&mut self.attack, e) {
                if let Some(wrong) = cut.see(*player, *verb, *count) {
                    return Some(wrong);
                }
            }
            match e {
                Entry::Played { player, card, .. } => {
                    self.latest = Some(*card);
                    self.mine = None;
                    self.immune = shielded(before, player.other());
                }
                Entry::Moved { player, verb, count, cards, .. } => match (verb, self.latest) {
                    (Verb::Draw, _) => drawn += i64::from(*count),
                    (Verb::Reveal, _) if cards.contains(&id::MOAT) => self.immune = true,
                    // A card is drawn for each Action held.
                    (Verb::RevealHand, Some(id::CITY_QUARTER)) => {
                        let actions = cards.iter().filter(|&&c| types(c).is_some_and(|t| t.has(Types::ACTION)));
                        self.due.drawn += actions.count() as i64;
                    }
                    (Verb::RevealHand, Some(id::ROYAL_BLACKSMITH)) => {
                        coppers = Some(cards.iter().filter(|&&c| c == id::COPPER).count() as i64);
                    }
                    // Until the last Copper shown: a later discard in the step is another effect's.
                    (Verb::Discard, Some(id::ROYAL_BLACKSMITH)) if coppers.is_some_and(|n| n > 0) => {
                        coppers = coppers.map(|n| n - i64::from(*count));
                        discarded += i64::from(*count);
                        if cards.iter().any(|&c| c != id::COPPER) {
                            return Some(format!("Royal Blacksmith discarded {cards:?}"));
                        }
                    }
                    // The player's own top card first, then the other's.
                    (Verb::RevealInPlace, Some(id::CHARIOT_RACE)) if *player == before.turn.player => {
                        self.mine = cards.first().copied();
                    }
                    (Verb::RevealInPlace, Some(id::CHARIOT_RACE)) => {
                        let pair = self.mine.take().and_then(cost).zip(cards.first().copied().and_then(cost));
                        // Dearer in some part and cheaper in none (Empires rulebook p.8).
                        let dearer = pair.is_some_and(|(a, b)| {
                            a != b && a.coins >= b.coins && a.debt >= b.debt && a.potion >= b.potion
                        });
                        if dearer {
                            self.tokens[player.other().index()] += 1;
                            self.due.coins += 1;
                        }
                    }
                    (Verb::Gain, _) => {
                        if i < own {
                            gained.extend_from_slice(cards);
                        }
                        if cards.contains(&id::PROVINCE) && buyer == Some((*player, id::DOMINATE)) {
                            self.tokens[player.index()] += 9;
                        }
                    }
                    _ => {}
                },
                Entry::Bought { player, event } => {
                    let Some(i) = BOUGHT_EVENTS.iter().position(|b| b == event) else { continue };
                    self.counts.bought[i] += 1;
                    buyer = Some((*player, *event));
                    gained.clear();
                    let one = |c: CardId| if left(c) > 0 { vec![c] } else { Vec::new() };
                    match *event {
                        id::DELVE => {
                            self.due.buys += 1;
                            gains = one(id::SILVER);
                        }
                        id::WINDFALL => {
                            let empty = before.size(Loc::Deck(*player)) + before.size(Loc::Discard(*player)) == 0;
                            gains = vec![id::GOLD; usize::from(if empty { left(id::GOLD).min(3) } else { 0 })];
                        }
                        id::DOMINATE => gains = one(id::PROVINCE),
                        id::RITUAL => gains = one(id::CURSE),
                        id::WEDDING => {
                            self.tokens[player.index()] += 1;
                            gains = one(id::GOLD);
                        }
                        id::SALT_THE_EARTH => self.tokens[player.index()] += 1,
                        // Banquet's third card is the player's choice, held below to its limit.
                        id::BANQUET => gains = vec![id::COPPER; usize::from(left(id::COPPER).min(2))],
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        let due = std::mem::take(&mut self.due);
        // A card with a trigger of its own (`TRIGGERS`) trashed or gained draws or gains by itself,
        // so this step's draws and gains are not the Empires card's alone. Only Nomads gives coins
        // (`gave`), none Actions or Buys: these are still compared.
        let others = log.iter().any(acts_by_itself);
        if let Some(n) = coppers.filter(|&n| n != 0) {
            return Some(format!("Royal Blacksmith left {n} Coppers of the hand it showed"));
        }
        // What Advance and Banquet let their buyer gain: an Action card up to six coins, a card that
        // is no Victory card up to five, neither with a Potion or Debt in its cost.
        let offered = |of: CardId, k: crate::ids::Slot| {
            let (t, price) = (before.types_of(k), before.cost_of(k));
            let (kind, most) = match of {
                id::ADVANCE => (t.has(Types::ACTION), 6),
                _ => (!t.has(Types::VICTORY), 5),
            };
            kind && !price.potion && price.debt == 0 && price.coins <= most
        };
        let may = |of: CardId, c: CardId| before.slot_of(c).is_some_and(|k| offered(of, k));
        // A step that reached the turn's next decision has made every gain the card owes.
        let over = s.decision().is_some_and(|d| matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 0);
        let owes = |of: CardId| {
            let supply = before.kinds.slots().filter(|&k| before.in_supply(k));
            over && { supply }
                .any(|k| before.count(Loc::Supply, k) > u8::from(before.id(k) == id::COPPER) * 2 && offered(of, k))
        };
        let picked = match step {
            (Asker::Card(of @ id::ADVANCE), 1) | (Asker::Card(of @ id::BANQUET), 0) => chosen.map(|c| (of, c)),
            _ => None,
        };
        if let Some((of, pick)) = picked.filter(|&(of, pick)| !may(of, pick) || (!others && gained != [pick])) {
            return Some(format!("{of:?} let {pick:?} be picked and gained {gained:?}"));
        }
        if step == (Asker::Card(id::ADVANCE), 0) {
            if let Some(trashed) = chosen {
                if !types(trashed).is_some_and(|t| t.has(Types::ACTION)) {
                    return Some(format!("Advance trashed {trashed:?}, no Action"));
                }
                if gained.is_empty() && !others && owes(id::ADVANCE) {
                    return Some("Advance trashed an Action and gained nothing".to_string());
                }
            }
        }
        // The window of one gain can ask before the next: the Event's gains are judged together.
        let (event_made, gained, gains, outer) = match self.gaining.take() {
            Some((of, made, gains, outer)) => (Some(of), [made, gained].concat(), gains, outer),
            None => (event, gained, gains, outer_windows(before, s, When::Gain)),
        };
        if let Some(of) = event_made.filter(|_| !others && asks_above(s, When::Gain, outer)) {
            if !gained.starts_with(&gains) && !gains.starts_with(&gained) {
                return Some(format!("{of:?} gained {gained:?}, {gains:?} by its text"));
            }
            self.gaining = Some((of, gained, gains, outer));
        } else if event_made == Some(id::BANQUET) && !others {
            let extra = gained.strip_prefix(gains.as_slice());
            let fits = extra.is_some_and(|x| match x {
                [] => !owes(id::BANQUET),
                [one] => may(id::BANQUET, *one),
                _ => false,
            });
            if !fits {
                return Some(format!("Banquet gained {gained:?}, {gains:?} and one card by its text"));
            }
        } else if event_made.is_some() && !others && gained != gains {
            return Some(format!("{c:?} gained {gained:?}, {gains:?} by its text"));
        }
        let picking = |d: Decision| d.kind.asker == Asker::Card(id::LEGIONARY) && d.kind.step == 2;
        if !s.decision().is_some_and(picking) {
            if let Some(c) = self.attack.take_if(|c| !asks_above(s, When::Discard, c.outer)) {
                self.counts.attacks += 1;
                if (c.discarded, c.drawn) != (c.due, c.draws) {
                    let (had, due) = ((c.discarded, c.drawn), (c.due, c.draws));
                    return Some(format!("Legionary's victim discarded and drew {had:?}, {due:?} by its text"));
                }
            }
        }
        // Legionary's coins come before it asks for the Gold.
        let asks_gold = |d: Decision| d.kind.asker == Asker::Card(id::LEGIONARY) && d.kind.step == 0;
        if play == Some(id::LEGIONARY) && s.decision().is_some_and(asks_gold) {
            let (has, want) = (s.turn.coins, before.turn.coins + coins_due(before, 3));
            if has != want {
                return Some(format!("Legionary left {has} coins, {want} by its text"));
            }
        }
        // Its gifts alone follow the trash when the card was played from the hand with nothing left
        // to follow: the phase, the play and the choice. A replay below would act in the same step.
        let trash = step == (Asker::Card(id::SACRIFICE), 0) && before.stack.as_slice().len() == 3;
        // Only a step that ran to the next decision of the turn itself has run the whole effect:
        // a trash or gain window can pause it in the middle.
        let done = s.decision().is_some_and(|d| matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 0);
        if (play.is_none() && event.is_none() && !trash) || !done || s.turn.number != before.turn.number {
            return None;
        }
        self.counts.checked += 1;
        let (a, b, p) = (&before.turn, &s.turn, before.turn.player);
        // A Priest that waits pays two for each card its player trashed in the step.
        let priests = 2 * villages::priests_waiting(before) * villages::trashed_by(p, log);
        let coins = i64::from(coins_due(before, due.coins as u16 + gave + priests));
        let draws = i64::from(cards_due(before, p, &[], due.drawn as u16));
        let paid = event.and_then(|e| info(e).cost).map_or(0, |c| i64::from(c.coins));
        let has = [i64::from(b.actions), i64::from(b.buys), i64::from(b.coins)];
        let want = [
            i64::from(a.actions) - i64::from(play.is_some()) + due.actions,
            i64::from(a.buys) - i64::from(event.is_some()) + due.buys,
            i64::from(a.coins) - paid + coins,
        ];
        // A draw takes what the deck and discard pile hold, at most. A Reckless Royal
        // Blacksmith's second draw can take back the Coppers its first discarded.
        let held = i64::from(before.size(Loc::Deck(p))) + i64::from(before.size(Loc::Discard(p)));
        let can = draws.min(held)..=draws.min(held + discarded);
        if has != want {
            Some(format!("{c:?} left {has:?} Actions, Buys and coins, {want:?} by its text"))
        } else if !others && !can.contains(&drawn) {
            Some(format!("{c:?} drew {drawn} cards, {can:?} by its text"))
        } else {
            None
        }
    }
}

/// Whether buying `c` gains nothing: an Event or a Project.
fn is_landscape(c: CardId) -> bool {
    info(c).class == Class::Landscape
}

fn has_landscape(s: &State, c: CardId) -> bool {
    s.landscapes.ids.as_slice().contains(&c)
}

/// The Heirloom each kingdom card brings (Dominion-Nocturne-Rules p.2, p.7), written out here
/// apart from the cards' own declarations, which setup reads.
const HEIRLOOMS: [(CardId, CardId); 5] = [
    (id::POOKA, id::CURSED_GOLD),
    (id::SHEPHERD, id::PASTURE),
    (id::PIXIE, id::GOAT),
    (id::FOOL, id::LUCKY_COIN),
    (id::TRACKER, id::POUCH),
];

/// The cards a game starts with: each player 3 Estates and 7 Coppers, a Copper replaced by each
/// Heirloom of the kingdom; the other Coppers of the 60 in the pile; no Heirloom in the Supply,
/// and none in a game without its card (Dominion2nd p.3, Dominion-Nocturne-Rules p.2).
fn check_start(s: &State) -> Found {
    let count = |c: CardId, p: Player| s.slot_of(c).map_or(0, |k| cards_of(s, p).get(k));
    let mut wrong = None;
    let mut heirlooms = 0;
    for (card, heirloom) in HEIRLOOMS {
        let n = u8::from(s.slot_of(card).is_some());
        heirlooms += n;
        let out = s.slot_of(heirloom).is_none_or(|k| s.count(Loc::Supply, k) == 0 && !s.in_supply(k));
        if [Player::P0, Player::P1].map(|p| count(heirloom, p)) != [n; 2] || !out {
            wrong = Some(heirloom);
        }
    }
    for p in [Player::P0, Player::P1] {
        let (coppers, estates) = (count(id::COPPER, p), count(id::ESTATE, p));
        if (coppers, estates) != (7 - heirlooms, 3) || cards_of(s, p).total() != 10 {
            wrong = Some(if coppers == 7 - heirlooms { id::ESTATE } else { id::COPPER });
        }
    }
    let pile = s.slot_of(id::COPPER).map_or(0, |k| s.count(Loc::Supply, k));
    if pile != 60 - 2 * (7 - heirlooms) {
        wrong = Some(id::COPPER);
    }
    wrong.map(|c| (Failure::Census, format!("the starting decks and the Supply hold the wrong count of {}", c.name())))
}

/// Traits. The games whose kingdom had each, and the engine's counts, which each game's end
/// compares with the counts taken from the choices (`TraitRecord::differs`): the times a play
/// followed its card's instructions again, and the cards returned from play to their pile.
/// Printed only when a game had a Trait.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traits {
    pub games: u64,
    pub cheap: u64,
    pub reckless: u64,
    pub both: u64,
    pub followed_again: u64,
    pub returned: u64,
}

impl Traits {
    fn absorb(&mut self, later: &Traits) {
        let Traits { games, cheap, reckless, both, followed_again, returned } = *later;
        self.games += games;
        self.cheap += cheap;
        self.reckless += reckless;
        self.both += both;
        self.followed_again += followed_again;
        self.returned += returned;
    }
}

/// The kind of the pile Reckless is on.
fn reckless_pile(s: &State) -> Option<CardId> {
    let on = s.landscapes.traits.as_slice().iter().find(|&&(_, i)| s.landscape_id(i) == id::RECKLESS);
    on.map(|&(pile, _)| s.id(pile))
}

/// What the choices of one game say its plays did, counted apart from the engine's run of them:
/// every play but one that used the Way follows its card's instructions once, and a card of the
/// Reckless pile's twice; and every card of that pile put into play has gone back to the pile by
/// the end, but for those on a Tavern mat or in play and those that moved themselves out of play
/// (Island, Treasure Map).
#[derive(Clone, Copy, Debug, Default)]
struct TraitRecord {
    /// Way choices answered with the Way, and those of them by a Reckless card.
    ways: u64,
    reckless_ways: u64,
    /// Reckless cards put into play from a hand, a deck or a discard pile.
    entered: u64,
    /// Reckless cards a Way sent from play back to their pile.
    sent: u64,
}

impl TraitRecord {
    /// A Way sent a card of kind `card` from play back to its pile.
    fn sent_back(&mut self, s: &State, card: crate::ids::Slot) {
        self.sent += u64::from(Some(columns::heading(s.id(card))) == reckless_pile(s));
    }

    fn see(&mut self, s: &State, d: Decision, c: Choice) {
        let reckless = reckless_pile(s);
        let on = |card: CardId| Some(columns::heading(card)) == reckless;
        match (d.kind.asker, d.kind.step, c) {
            (Asker::Turn(_), 2, Choice::Card(_)) => {
                self.ways += 1;
                self.reckless_ways += u64::from(chooses_way(s).is_some_and(|k| on(s.id(k))));
            }
            (Asker::Turn(Phase::Treasure), 0, Choice::Mode(TreasureAnswer::PLAY_ALL_MODE)) => {
                let kinds = s.kinds.slots().filter(|&k| on(s.id(k)) && autoplays(s, k));
                self.entered += kinds.map(|k| u64::from(s.count(Loc::Hand(d.subject), k))).sum::<u64>();
            }
            (Asker::Turn(Phase::Action | Phase::Treasure | Phase::Night), 0, Choice::Card(card)) => {
                self.entered += u64::from(on(card));
            }
            (Asker::Card(by), step, Choice::Card(card))
                if (by, step) == (id::THRONE_ROOM, 0)
                    || (by, step) == (id::VASSAL, 1)
                    || (by, step) == (id::COURIER, 0)
                    || plays_picked(by, step).is_some() =>
            {
                self.entered += u64::from(on(card));
            }
            // The card Crystal Ball looked at, played from the deck.
            (Asker::Card(id::CRYSTAL_BALL), 0, Choice::Mode(2)) => {
                self.entered += u64::from(s.known_top(d.subject, 0).is_some_and(|k| on(s.id(k))));
            }
            _ => {}
        }
    }

    /// The first difference between the engine's counts of a game that ended in `s` and this
    /// record's, with `plays` the plays counted from the choices, and `gone` the Reckless cards
    /// that left play for a mat or the trash by their own instructions.
    fn differs(&self, s: &State, m: &Measure, plays: &BTreeMap<CardId, u64>, gone: u64) -> Option<String> {
        let reckless = reckless_pile(s);
        let on = |c: CardId| Some(columns::heading(c)) == reckless;
        let doubled = plays.iter().filter(|(&c, _)| on(c)).map(|(_, n)| n).sum::<u64>() - self.reckless_ways;
        let followed = plays.values().sum::<u64>() - self.ways + doubled;
        if (m.followed, m.followed_again) != (followed, doubled) {
            return Some(format!(
                "plays followed their instructions {} times, {} of them again; counted {followed} and {doubled}",
                m.followed, m.followed_again
            ));
        }
        let zones = [Player::P0, Player::P1].map(|p| [Loc::Tavern(p), Loc::InPlay(p)]).concat();
        let in_zones = |k| zones.iter().map(|&at| u64::from(s.count(at, k))).sum::<u64>();
        let left = s.kinds.slots().filter(|&k| on(s.id(k))).map(in_zones).sum::<u64>();
        let gone = gone + self.sent;
        (m.returned + left + gone != self.entered).then(|| {
            format!(
                "{} cards returned from play to their pile, {left} on a mat or in play and {gone} gone by themselves, of \
                 {} put into play",
                m.returned, self.entered
            )
        })
    }
}

/// Inheritance, counted from the decisions: games whose kingdom had it, purchases (a Buy
/// decision answered with it), those of them with no card to set aside, and Estates played. At
/// the end of each game the purchases each player made are compared with the players' tokens,
/// which the engine keeps. Printed only when a game had the Event.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Events {
    pub games: u64,
    pub bought: u64,
    pub no_card: u64,
    pub estate_plays: u64,
}

impl Events {
    fn absorb(&mut self, later: &Events) {
        let Events { games, bought, no_card, estate_plays } = *later;
        self.games += games;
        self.bought += bought;
        self.no_card += no_card;
        self.estate_plays += estate_plays;
    }
}

/// The Way choices, counted from the decisions (the run loop never answers one: it always has two
/// answers). Printed only when a game had a Way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ways {
    /// Games whose kingdom had a Way.
    pub games: u64,
    /// Way choices asked, and those answered with the Way: with Way of the Mouse, each a play of
    /// the set-aside card.
    pub offered: u64,
    pub chosen: u64,
    /// Of the Way's choices: on a Duration card, on a Supply card played where it lies, in a
    /// possessed turn.
    pub durations: u64,
    pub in_place: u64,
    pub possessed: u64,
    /// Of the chosen, the plays by each plain Way, in `PLAIN_WAYS` order: no play of another card.
    pub plain: [u64; PLAIN_WAYS.len()],
}

impl Ways {
    fn see(&mut self, s: &State, d: Decision, c: Choice) {
        let Some(&Frame::Engine(EngineFrame::ChooseWay(w))) = s.stack.as_slice().last() else { return };
        if c == Choice::Card(id::ENCHANTRESS) {
            return;
        }
        debug_assert!(matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 2);
        self.offered += 1;
        if c == Choice::Stop {
            return;
        }
        self.chosen += 1;
        if let Choice::Card(way) = c {
            if let Some(i) = PLAIN_WAYS.iter().position(|&w| w == way.name()) {
                self.plain[i] += 1;
            }
        }
        let played = w.me.in_play().and_then(|r| s.zones.find(r)).map_or(w.me.card(), |rec| rec.card());
        self.durations += u64::from(info(s.id(played)).types.has(Types::DURATION));
        self.in_place += u64::from(w.me.this() == This::Supply);
        self.possessed += u64::from(s.turn.kind == TurnKind::Possessed);
    }

    fn absorb(&mut self, later: &Ways) {
        let Ways { games, offered, chosen, durations, in_place, possessed, plain } = *later;
        self.plain.iter_mut().zip(plain).for_each(|(total, n)| *total += n);
        self.games += games;
        self.offered += offered;
        self.chosen += chosen;
        self.durations += durations;
        self.in_place += in_place;
        self.possessed += possessed;
    }
}

/// The card the Way choice in progress would send back to its pile: the played card while in play.
fn in_play_at_the_way(s: &State) -> Option<crate::ids::Slot> {
    let Some(&Frame::Engine(EngineFrame::ChooseWay(w))) = s.stack.as_slice().last() else { return None };
    s.zones.find(w.me.in_play()?).map(|rec| rec.card())
}

/// What a plain Way gives, counted from the choice and the state before it, apart from the
/// engine's run of it: the turn's Actions, Buys and coins, its player's hand and, for Way of the
/// Rat, the pile of the played card, compared at the next choice of the turn that is not the Way's own
/// (not inside a play whose instructions are followed again);
/// and the cards Way of the Squirrel adds to the next hand.
#[derive(Clone, Copy, Debug, Default)]
struct WayRecord {
    /// As `DruidRecord::token`.
    token: Lies,
    due: Option<WayDue>,
    /// The kind the latest Way of the Rat was used on.
    copy: Option<Slot>,
    /// Plays by Way of the Squirrel this turn.
    squirrels: u16,
    wrong: Option<(WayDue, [u16; 5])>,
}

#[derive(Clone, Copy, Debug)]
struct WayDue {
    way: CardId,
    player: Player,
    turn: u16,
    /// Actions, coins, cards in hand, cards in the copied pile, Buys.
    has: [u16; 5],
    /// A First Mate played the card: once its plays end it draws up to six, maybe in this step.
    mate: bool,
    /// The cards Way of the Mole draws, when it found fewer: what its discard brings (a Tunnel's
    /// Gold) can be drawn too.
    short: Option<u16>,
    /// The gain and discard windows open when the Way was chosen.
    outer: [usize; 2],
}

impl WayRecord {
    fn now(s: &State, p: Player, copy: Option<Slot>) -> [u16; 5] {
        let pile = copy.map_or(0, |k| u16::from(s.count(Loc::Supply, k)));
        [u16::from(s.turn.actions), s.turn.coins, s.size(Loc::Hand(p)), pile, u16::from(s.turn.buys)]
    }

    fn see(&mut self, s: &State, d: Decision, c: Choice) {
        // The gain of Way of the Rat goes on while a window of the gained card (Port's) asks.
        // So does the discard of Way of the Mole while a card discarded asks.
        if let Some(due) = self.due {
            let asks = [When::Gain, When::Discard].iter().zip(due.outer).any(|(&w, n)| asks_above(s, w, n));
            if d.kind.asker != Asker::Card(due.way) && !asks {
                self.due = None;
                let has = WayRecord::now(s, due.player, self.copy);
                let mut drawn_up = due.has;
                let left = s.size(Loc::Deck(due.player)) + s.size(Loc::Discard(due.player));
                drawn_up[2] = drawn_up[2].max((has[2] + left).min(6));
                // A Way used at Night can have no further choice before Clean-up's, by when the
                // next hand has replaced the one the Way left: the hand alone is not read then.
                let mut has = has;
                // It drew all there was to draw, or all it draws.
                let mut due = due;
                if let Some(n) = due.short {
                    due.has[2] = due.has[2].max(n.min(has[2] + left));
                }
                if s.turn.phase == Phase::Cleanup {
                    (has[2], drawn_up[2]) = (due.has[2], due.has[2]);
                }
                if due.turn == s.turn.number && due.has != has && !(due.mate && has == drawn_up) {
                    self.wrong = Some((due, has));
                }
            }
        }
        // A token may move at a decision of the turn, the Way's own among them (Q-0021): a Debt
        // paid is one coin less, a Coffers one more, and neither answers what the Way asked.
        if c.is_token_move(d.kind) {
            if let Some(due) = &mut self.due {
                match c {
                    Choice::SPEND_VILLAGER => due.has[0] += 1,
                    _ => due.has[1] = after_token(s, c, due.has[1]),
                }
            }
            return;
        }
        // A play whose instructions a Trait follows again adds to the counts before anyone chooses:
        // what a Way gave inside it is not read.
        let again = s.stack.as_slice().iter().any(|f| matches!(f, Frame::Engine(EngineFrame::Playing { .. })));
        let mate = s.stack.as_slice().iter().any(|f| f.card() == Some(id::FIRST_MATE));
        let mut due = |way, player, has| {
            let outer = [When::Gain, When::Discard].map(|w| windows(s, w).count());
            self.due = (!again).then_some(WayDue { way, player, turn: s.turn.number, has, mate, short: None, outer });
        };
        let p = d.subject;
        match (d.kind.asker, d.kind.step, c) {
            (Asker::Turn(_), 2, Choice::Card(way)) if way != id::WAY_OF_THE_MOUSE => {
                let Some(&Frame::Engine(EngineFrame::ChooseWay(w))) = s.stack.as_slice().last() else { return };
                let p = w.me.owner();
                let back = in_play_at_the_way(s).filter(|_| way == id::WAY_OF_THE_HORSE);
                self.copy = chooses_way(s).filter(|_| way == id::WAY_OF_THE_RAT).or(back);
                let [actions, coins, hand, pile, buys] = WayRecord::now(s, p, self.copy);
                let drawable = s.size(Loc::Deck(p)) + s.size(Loc::Discard(p));
                if way == id::WAY_OF_THE_MOLE {
                    let n = cards_due(s, p, &[], 3);
                    due(way, p, [actions + 1, coins, n.min(hand + drawable), pile, buys]);
                    if let Some(due) = &mut self.due {
                        due.short = (n > hand + drawable).then_some(n);
                    }
                } else if way == id::WAY_OF_THE_OWL {
                    due(way, p, [actions, coins, hand.max((hand + drawable).min(6)), pile, buys]);
                } else if way == id::WAY_OF_THE_OX {
                    due(way, p, [actions + 2, coins, hand, pile, buys]);
                } else if way == id::WAY_OF_THE_SHEEP {
                    due(way, p, [actions, coins + coins_due(s, 2), hand, pile, buys]);
                } else if way == id::WAY_OF_THE_OTTER {
                    due(way, p, [actions, coins, hand + drawable.min(cards_due(s, p, &[], 2)), pile, buys]);
                } else if way == id::WAY_OF_THE_PIG {
                    due(way, p, [actions + 1, coins, hand + drawable.min(cards_due(s, p, &[], 1)), pile, buys]);
                } else if way == id::WAY_OF_THE_MONKEY {
                    due(way, p, [actions, coins + coins_due(s, 1), hand, pile, buys + 1]);
                } else if way == id::WAY_OF_THE_SEAL {
                    due(way, p, [actions, coins + coins_due(s, 1), hand, pile, buys]);
                } else if way == id::WAY_OF_THE_MULE {
                    due(way, p, [actions + 1, coins + coins_due(s, 1), hand, pile, buys]);
                } else if way == id::WAY_OF_THE_HORSE {
                    let returned = u16::from(back.is_some());
                    due(
                        way,
                        p,
                        [actions + 1, coins, hand + drawable.min(cards_due(s, p, &[], 2)), pile + returned, buys],
                    );
                } else if way == id::WAY_OF_THE_SQUIRREL {
                    self.squirrels += 1;
                    due(way, p, [actions, coins, hand, pile, buys]);
                }
            }
            (Asker::Card(by), 0, c) if by == id::WAY_OF_THE_RAT => {
                let [actions, coins, hand, pile, buys] = WayRecord::now(s, p, self.copy);
                let taken = u16::from(c != Choice::Stop);
                // A card beside the Supply (a Will-o'-Wisp) is not gained. A gained Port brings another
                // one; a Lost City draws for the player who did not gain it, here a possessed one.
                let copy = self.copy.filter(|&k| s.in_supply(k)).map(|k| s.id(k));
                let gained = match copy {
                    Some(id::PORT | id::EXPERIMENT) => (2 * taken).min(pile),
                    Some(_) => taken.min(pile),
                    None => 0,
                };
                let drawn = if copy == Some(id::LOST_CITY) && s.turn.kind == TurnKind::Possessed {
                    cards_due(s, p, &[], gained)
                } else {
                    0
                };
                due(by, p, [actions, coins, hand - taken + drawn, pile - gained, buys]);
            }
            _ => {}
        }
    }

    /// What the own trigger of a gained card takes from what is due while its windows last, for the
    /// run loop's own choices too: Souk and Farmland trash from the hand, Sewers one more at their
    /// trash, Border Village and
    /// Farmland gain one more. What a trashed card or a Watchtower does is `beside`'s.
    fn brought(&mut self, s: &State, d: Decision, c: Choice) {
        let (Some(due), Asker::Card(by), Choice::Card(card)) = (&mut self.due, d.kind.asker, c) else { return };
        match (by, d.kind.step) {
            (id::SOUK | id::FARMLAND | id::SEWERS | id::DUCAT, 0) => {
                due.has[2] -= u16::from(d.subject == due.player);
            }
            (id::BORDER_VILLAGE, 0) | (id::FARMLAND, 1) => {
                due.has[3] -= u16::from(self.copy.is_some_and(|k| s.id(k) == card));
                let possessed = s.turn.kind == TurnKind::Possessed;
                due.has[2] += u16::from(if possessed { card == id::LOST_CITY } else { GAINED_TO_HAND.contains(&card) });
            }
            _ => {}
        }
    }

    /// Procession trashed these cards once the plays, the Way's among them, were over: one that draws or
    /// gains by itself ends the count.
    fn trashed(&mut self, cards: &[(Player, CardId)]) {
        self.due.take_if(|_| cards.iter().any(|(_, c)| TRIGGERS.contains(&c.name())));
    }

    /// Adds to what a Way must have left what came beside it in the step.
    fn beside(&mut self, s: &State, beside: &Beside) {
        let Some(due) = &mut self.due else { return };
        let Added { actions, coins, hand, buys, .. } = beside.added[due.player.index()];
        let copied = |c: &&CardId| self.copy.is_some_and(|k| s.id(k) == **c);
        let of_trash = beside.gained_by_trashed.iter().map(|(_, c)| c);
        let pile = -(beside.gained.iter().chain(of_trash).filter(copied).count() as i64);
        let hand = hand + beside.by_trashed[due.player.index()];
        for (n, more) in due.has.iter_mut().zip([actions, coins, hand, pile, buys]) {
            *n = n.saturating_add_signed(more as i16);
        }
    }

    /// Galleria's Buys for a card the Way gained (`RestRecord::landed_buys`), which are the turn's
    /// player's.
    fn landed(&mut self, before: &State, buys: u8) {
        if let Some(due) = self.due.as_mut().filter(|due| due.player == before.turn.player) {
            due.has[4] += u16::from(buys);
        }
    }

    /// The first difference after the step from `before` to `s`. `rivers`: The River's Gifts of
    /// the turn player, which draw at the same time as Way of the Squirrel. `gave`:
    /// `villages::gave` of the step.
    fn differs(&mut self, before: &State, s: &State, rivers: u16, gave: u16) -> Option<String> {
        if let Some(due) = &mut self.due {
            due.has[1] += gave;
        }
        if let Some((due, has)) = self.wrong {
            let names = "Actions, coins, hand, copied pile and Buys";
            return Some(format!("{} left {has:?} {names}, {:?} due", due.way.name(), due.has));
        }
        let (over, next) = (s.result.is_some(), s.turn.number.wrapping_sub(before.turn.number));
        if !over && next == 0 {
            return None;
        }
        let squirrels = std::mem::take(&mut self.squirrels);
        let p = before.turn.player;
        if squirrels == 0 || !(over || next == 1 && s.turn.player != p) {
            return None;
        }
        let hand = s.size(Loc::Hand(p));
        let all = hand + s.size(Loc::Deck(p)) + s.size(Loc::Discard(p));
        // A possessed player's trashed cards reach the discard pile after the draws.
        let full = next_hand(before, self.token, 2 * squirrels + rivers);
        let short = before.turn.kind == TurnKind::Possessed && hand < full[0];
        let drawn = short || full.iter().any(|&n| hand == n.min(all));
        (!drawn).then(|| format!("{hand} cards in the next hand, {full:?} drawn with {squirrels} Squirrels"))
    }
}

/// Whether `c` is a Reserve card the engine calls: a trigger of it is live on the Tavern mat.
fn on_the_mat(c: CardId) -> bool {
    Impl::of(c).is_some_and(|imp| (0..).map_while(|i| imp.trigger(i)).any(|t| t.live == Live::Tavern))
}

/// The plays and calls of Reserve cards (a trigger live on the Tavern mat: Ratcatcher), counted
/// from the choices. Printed only when a Reserve card was played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reserve {
    /// Games in which one was played, and in which one was called.
    pub played_games: u64,
    pub called_games: u64,
    /// Calls: a window's choice of a card on the deciding player's mat.
    pub calls: u64,
    /// Turns in which two or more were called.
    pub turns_with_two_calls: u64,
    pub possessed_calls: u64,
    /// Calls made while the hand held no card.
    pub empty_hand_calls: u64,
    /// Throne Room's choices of one.
    pub throne_room_plays: u64,
    /// Royal Carriage's calls, each one a replay, by the kind of the card replayed (`REPLAYED`,
    /// the last place: any other kind).
    pub replays: [u64; REPLAYED.len() + 1],
    /// Royal Carriage's calls whose replayed play `Resolving` cannot tell: the public log says
    /// which card was played again (`replayed`).
    pub calls_unseen: u64,
    /// The turn of the last call and the calls in it, while a game runs.
    turn: (u16, u64),
}

/// The times a card picked at step `step` of `by`'s pauses is played, for the cards that play
/// from hand beside Throne Room: First Mate's two picks, Shop's, Conclave's and Cultist's once, King's Cache's
/// and King's Court's three times, Crown's and Procession's twice, and Specialist's once, before its question.
pub(crate) fn plays_picked(by: CardId, step: u8) -> Option<u8> {
    match (by, step) {
        (id::FIRST_MATE, 0 | 1) | (id::SHOP | id::CONCLAVE, 0) | (id::CULTIST, 1) => Some(1),
        // Events: Toil from the hand, March from the discard pile, Gamble the card just put there.
        (id::TOIL | id::MARCH, 0) | (id::GAMBLE, 1) => Some(1),
        (id::PRACTICE, 0) => Some(2),
        (id::KINGS_CACHE | id::KINGS_COURT, 0) => Some(3),
        (id::CROWN | id::PROCESSION, 0) => Some(2),
        (id::SPECIALIST, 0) => Some(1),
        (id::TIARA, 2) => Some(2),
        _ => None,
    }
}

/// `coins` after the token move `c` made in `s`: a Coffers gives one, less a -1 coin token, and a Debt
/// takes one (Q-0021).
pub(crate) fn after_token(s: &State, c: Choice, coins: u16) -> u16 {
    match c {
        Choice::SPEND_COFFERS => coins + coins_due(s, 1),
        Choice::PAY_DEBT => coins.saturating_sub(1),
        _ => coins,
    }
}

/// Whether a First Mate finished in the step from `before` to `s`: it draws up to six then,
/// whatever card was played above it. Its second time (Reckless) or next play can ask in the same
/// step, so those still to come are counted with the ones on the stack.
pub(crate) fn mate_left(before: &State, s: &State) -> bool {
    let to_finish = |s: &State| {
        let mate = |me: &Me| s.id(me.card()) == id::FIRST_MATE;
        let times = |f: &Frame| match f {
            f if f.card() == Some(id::FIRST_MATE) => 1,
            Frame::Engine(EngineFrame::Playing { me, follow, .. }) if mate(me) => *follow,
            Frame::Engine(
                EngineFrame::Resolved { me, plays_left, .. } | EngineFrame::NextPlay { me, plays_left, .. },
            ) if mate(me) => *plays_left,
            _ => 0,
        };
        s.stack.as_slice().iter().map(times).sum::<u8>()
    };
    to_finish(s) < to_finish(before)
}

/// Whether the turn of `before` goes on in `s` with its cards where the plays left them. A turn
/// keeps its number after its Clean-up when it ends the game, and while the window at its end asks:
/// hand, play, and the top of the deck are then those of the next turn.
pub(crate) fn turn_goes_on(before: &State, s: &State) -> bool {
    let at_end = |f: &Frame| matches!(f, Frame::Engine(EngineFrame::Window(w)) if w.when == When::TurnEnd);
    s.turn.number == before.turn.number && s.result.is_none() && !s.stack.as_slice().iter().any(at_end)
}

/// Whether more than the play of `card` can have run in the step from `before` to `s`: the turn
/// ended, or a card around the play had still to follow its instructions again (Reckless) or to be
/// played again.
pub(crate) fn ran_on(before: &State, s: &State, card: CardId) -> bool {
    !turn_goes_on(before, s) || goes_on_around(before, card)
}

/// Whether a card around the play of `card` has still to follow its instructions again (Reckless)
/// or to be played again when that play is done.
pub(crate) fn goes_on_around(before: &State, card: CardId) -> bool {
    before.stack.as_slice().iter().any(|f| match f {
        Frame::Engine(EngineFrame::Playing { me, follow, .. }) => *follow > 0 && before.id(me.card()) != card,
        Frame::Engine(EngineFrame::Resolved { me, plays_left, .. } | EngineFrame::NextPlay { me, plays_left, .. }) => {
            *plays_left > 0 && before.id(me.card()) != card
        }
        _ => false,
    })
}

/// The cards a card draws whoever trashes it (`docs/rules/cards/dark_ages.md`).
pub(crate) fn draws_when_trashed(c: CardId) -> i64 {
    match c {
        id::RATS => 1,
        id::CULTIST => 3,
        _ => 0,
    }
}

/// The cards whose hook plays a Supply card where it lies, once in each of their plays (Band of
/// Misfits, Dominion-Rules-DarkAges p.5; Overlord, Q-0007): their pick starts one play of the
/// picked card, which has no record of its own.
pub(crate) fn plays_in_place(c: CardId) -> bool {
    c == id::BAND_OF_MISFITS || c == id::OVERLORD
}

/// Whether a play of `c` may end without asking for the card it plays.
fn may_end_unasked(c: CardId) -> bool {
    c == id::VASSAL || c == id::SHOP
}

/// The cards whose own instructions move them out of play: a play of one is followed by no
/// window, unless it used the Way and the card stayed. Mining Village and Engineer move themselves
/// only when their player says so (`Resolving::see`). Another copy may stay in play that way,
/// so the public zones alone do not say which play's card left.
const MOVES_ITSELF: [CardId; 10] = [
    id::ACTING_TROUPE,
    id::ROYAL_CARRIAGE,
    id::RATCATCHER,
    id::GUIDE,
    id::TRANSMOGRIFY,
    id::DISTANT_LANDS,
    id::ISLAND,
    id::TREASURE_MAP,
    id::HORSE,
    id::EXPERIMENT,
];

/// The kinds of card whose replay by a Royal Carriage the self-check counts apart.
const REPLAYED: [(CardId, &str); 6] = [
    (id::CARAVAN, "caravan"),
    (id::THRONE_ROOM, "throne_room"),
    (id::BAND_OF_MISFITS, "band_of_misfits"),
    (id::VASSAL, "vassal"),
    (id::OUTPOST, "outpost"),
    (id::RATCATCHER, "ratcatcher"),
];

/// A play `Resolving` names: its card and, among the turn's plays of that card with a record of
/// their own, its place (for a Throne Room, its place among the turn's Throne Rooms).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Open {
    pub(crate) card: CardId,
    pub(crate) nth: u16,
}

/// What `Resolving` says of a Royal Carriage call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Call {
    /// The call replays this play.
    Replays(Open),
    /// The record cannot tell which play the window is about, so the oracles skip what the
    /// replay changes.
    Unknown,
}

/// One card's plays that `Resolving` keeps: two plays of the card a Throne Room played, one of
/// any other.
#[derive(Clone, Copy, Debug)]
struct Plays {
    open: Open,
    times: u8,
    /// The end of each play is a window when a Carriage waits on the mat: the card stays in play
    /// while it resolves and has a record of its own. Not for a card of `MOVES_ITSELF`, a replay
    /// (it runs inside its target's window) or a card played where it lies.
    shows: bool,
    /// The plays not yet over, the one resolving included: at least `lo`, at most `hi`.
    lo: u8,
    hi: u8,
    /// Asks known to be past: Throne Room's and Band of Misfits' pick each time a play starts to
    /// follow the instructions, Vassal's offer of the card it turned up (at most once each time).
    asked: u8,
    /// Plays that have asked the Way choice: in a game with Way of the Mouse every play with a
    /// record asks it once, as it starts.
    started: u8,
    /// A card of `MOVES_ITSELF` with a record of its own that has not yet moved itself out of
    /// play: a play of it by the Way leaves it in play, where its end is a window.
    moves: bool,
    /// A replay by a Royal Carriage of the play below it.
    replay: bool,
    /// First Mate's name is chosen and its Stop has not come: its next pick is this record's.
    naming: bool,
    /// Times each play follows the card's instructions (Reckless: 2), so how often each asks.
    follow: u8,
}

impl Plays {
    fn new(open: Open, times: u8, shows: bool, follow: u8) -> Plays {
        let (lo, hi, asked, started) = (times, times, 0, 0);
        Plays { open, times, shows, lo, hi, asked, started, moves: false, replay: false, naming: false, follow }
    }

    /// Asks are left: each play asks once each time it follows the instructions.
    fn asks_left(&self) -> bool {
        self.asked < self.times * self.follow
    }

    /// The plays not over when the next ask comes, the asking one included.
    fn left(&self) -> u8 {
        self.times - self.asked / self.follow
    }

    fn can_ask(&self) -> bool {
        self.asks_left() && self.left() >= self.lo.max(1)
    }
}

/// The plays of the turn whose resolution the choices have not yet shown to be over, the
/// latest last: what a player at the table keeps in mind to know which Action has just finished
/// when a Royal Carriage may be called (Dominion-Adventures-Rules p.15). Built from the choices,
/// the legal list and the public zones (the Tavern mat and what is in play) alone, never from the
/// engine's frames, so that the card a call replays is the oracles' answer and not the engine's.
///
/// The rule: a play may be called on only when its own resolution ends, and only while a
/// Carriage is on its owner's mat and the card is in play. Plays end in the reverse order they
/// started. So the end of a play that stays in play is a window exactly when a Carriage waits;
/// with none on the mat it passes unseen, and so does every end of a card that moved itself out
/// of play, a replay or a card played where it lies. A Carriage reaches the mat only through a choice that
/// plays it, and leaves only through a call, so the record knows the count between choices.
///
/// What each choice shows:
/// - Before any choice: if the mat held no Carriage since the last choice, any of the plays may
///   have ended unseen (each one's `lo` falls to 0); the ends that show nothing may have passed
///   whatever the mat holds.
/// - A choice of the turn (playing a card from hand, buying): nothing is resolving.
/// - Throne Room's or Band of Misfits' pick: it starts one play of that card, the latest one
///   with picks left (each play picks once), so every play above it is over and that card has
///   exactly its unpicked plays and this one left.
/// - Specialist's question: the play it picked is over with all it started, and one more of that card
///   starts when the answer is to play it again.
/// - First Mate's pick of its next card, or its Stop: the play that chose the name is resolving,
///   so every play above it is over, the card it played before among them.
/// - Vassal's offer: one play of Vassal is resolving and has not offered yet. If two records of
///   Vassal could be that play (the upper one may have ended unseen without offering), the record
///   cannot tell.
/// - A window: it ends the topmost play that may still be resolving, shows, and is in play. If
///   the plays above a candidate may all be over and a lower one is also a candidate (the case
///   of the review of pull request 32: Throne Room plays Vassal, Vassal's first play ends unseen
///   with an empty mat, its second play plays a Carriage, and the window after it is declined),
///   the record cannot tell whether the next window is the Vassal's or the Throne Room's.
/// - The Way choice (Way of the Mouse): every play with a record asks it once, as it starts, and
///   the set-aside card's play never does. So it starts the next play of the topmost record with
///   plays not yet started, and every play above that record is over. Answered with the Way,
///   that play does not ask (Throne Room, Band of Misfits, Overlord, Vassal), and a card of
///   `MOVES_ITSELF` stays in play, so its end is a window; answered with its own instructions,
///   such a card still in play moves out of it, and a replay that does so takes its target out
///   of play. The set-aside card is not in the Supply, so a
///   card of its kind asking is the set-aside play, which has no record.
///
/// - A card of the Reckless pile follows its instructions twice in one play, and asks each time.
///   So the asks of a play are counted in pairs (`Plays::left`), and only the end of the play is
///   a window; the Way choice is asked once a play and answers for both.
///
/// When the record cannot tell, it says so: a call then is `Call::Unknown`, and every later call
/// is too until the next choice of the turn (the record does not know what the unknown replay
/// started).
/// What `Resolving::heir_ask` finds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HeirAsk {
    No,
    /// The play of the Estate at this record asks, through the card under the token.
    Estate(usize),
    Unsure,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Resolving {
    open: Vec<Plays>,
    /// Plays started this turn with a record of their own, by kind, for `Open::nth`.
    fresh: BTreeMap<CardId, u16>,
    turn: u16,
    /// Carriages on the mat of the player whose turn it is, read at each agent's choice and
    /// followed through the choices the run loop makes itself.
    mat: u8,
    /// The record could not place a choice; it is not used again until the next choice of the
    /// turn.
    lost: bool,
    /// The records there were when each Specialist whose question is still to come picked its card.
    first_plays: Vec<(usize, Option<Plays>)>,
    /// The card set aside for Way of the Mouse, read at each agent's choice.
    mouse: Option<CardId>,
    /// The card under the Estate token of the player whose turn it is (Inheritance), read at
    /// each agent's choice.
    heir: Option<CardId>,
    /// The kind of the pile Reckless is on, read at each agent's choice.
    reckless: Option<CardId>,
}

impl Resolving {
    /// How often one play of `card` can ask: an Estate asks through the card under the token.
    fn follow(&self, card: CardId) -> u8 {
        let asking = if card == id::ESTATE { self.heir } else { Some(card) };
        1 + u8::from(asking.is_some() && asking == self.reckless)
    }

    /// Forgets the plays of an earlier turn.
    pub(crate) fn at_turn(&mut self, number: u16) {
        if self.turn != number {
            *self = Resolving { turn: number, ..Resolving::default() };
        }
    }

    /// Takes one decision and its choice, in the order made (the run loop's own answers after
    /// the choice that led to them). `before`: the state the choice was made in, given for the
    /// choices an agent makes, the only ones that can call a Carriage. Returns what a call
    /// replays.
    pub(crate) fn see(&mut self, before: Option<&State>, d: Decision, c: Choice) -> Option<Call> {
        if let Some(s) = before {
            self.mat = s.slot_of(id::ROYAL_CARRIAGE).map_or(0, |k| s.count(Loc::Tavern(s.turn.player), k));
            self.mouse = s.landscapes.mouse.map(|k| s.id(k));
            self.reckless = reckless_pile(s);
            self.heir = match s.inherited(s.turn.player) {
                Heir::Bought(Some(k)) => Some(s.id(k)),
                _ => None,
            };
        }
        for p in &mut self.open {
            if self.mat == 0 || !p.shows {
                p.lo = 0;
            }
        }
        let Asker::Card(by) = d.kind.asker else {
            return match d.kind.step {
                0 => {
                    self.open.clear();
                    self.first_plays.clear();
                    self.lost = false;
                    match c {
                        Choice::Card(card) if matches!(d.kind.asker, Asker::Turn(Phase::Action | Phase::Night)) => {
                            self.fresh_play(card, 1);
                        }
                        // A Treasure that is an Action too (Crown).
                        Choice::Card(card)
                            if d.kind.asker == Asker::Turn(Phase::Treasure) && info(card).types.has(Types::ACTION) =>
                        {
                            self.fresh_play(card, 1);
                        }
                        _ => {}
                    }
                    None
                }
                1 => self.window(before?, d, c),
                2 => {
                    self.way(c != Choice::Stop);
                    None
                }
                _ => None,
            };
        };
        // An Event has no record: the card it plays is a play of its own, as from the turn's
        // decision.
        if info(by).types.has(Types::EVENT) {
            if let (Some(times), Choice::Card(card)) = (plays_picked(by, d.kind.step), c) {
                self.fresh_play(card, times);
            }
            return None;
        }
        // Crystal Ball has no record; the card it looks at has, when it plays it and it is an Action.
        if let (id::CRYSTAL_BALL, 0, Choice::Mode(2)) = (by, d.kind.step, c) {
            match before.and_then(|s| s.known_top(d.subject, 0).map(|k| (s.id(k), s.types_of(k)))) {
                Some((card, types)) if types.has(Types::ACTION) => self.fresh_play(card, 1),
                Some(_) => {}
                None => self.lost = true,
            }
            return None;
        }
        if (by, d.kind.step) == (id::SPECIALIST, 2) {
            self.plays_again(c == Choice::Mode(0));
            return None;
        }
        // King's Cache has no record; the Action it can play (Crown) has.
        if let (id::KINGS_CACHE, 0, Choice::Card(card)) = (by, d.kind.step, c) {
            if info(card).types.has(Types::ACTION) {
                self.fresh_play(card, 3);
            }
            return None;
        }
        let times = match (by, d.kind.step) {
            (b, 0) if b == id::THRONE_ROOM => 2,
            (id::CROWN | id::PROCESSION, 0) => 2,
            (id::SPECIALIST, 0) => 1,
            (b, 0) if b == id::KINGS_COURT => 3,
            (b, 0) if plays_in_place(b) => 1,
            (b, 1) if b == id::VASSAL => 1,
            (b, 0 | 1) if b == id::FIRST_MATE => 1,
            (b, 0) if b == id::SHOP || b == id::CONCLAVE => 1,
            (id::CULTIST, 1) => 1,
            (b, 0) if b == id::COURIER => 1,
            // Raze trashing itself, in its own play: an Estate's, a Command card's or a Way of the
            // Mouse's Raze is not in play and stays where it lies.
            (b, 0) if b == id::RAZE && c == Choice::Mode(0) && self.answering() == Some(b) => {
                self.left();
                return None;
            }
            (id::MINING_VILLAGE, 0) | (id::ENGINEER, 1) if c == Choice::Mode(1) => {
                self.left();
                return None;
            }
            (id::SNAKE_WITCH, 1) if c == Choice::Mode(0) => {
                self.left();
                return None;
            }
            _ => return None,
        };
        // First Mate's later picks belong to the play its first pick counted.
        let mate = by == id::FIRST_MATE && Some(by) != self.mouse;
        let later = by == id::FIRST_MATE && d.kind.step == 1;
        let heir = if self.lost || later { HeirAsk::No } else { self.heir_ask(by) };
        match heir {
            // Throne Room picks and Vassal offers at most once each time a play follows them: so
            // does the card under the token in each play of the Estate.
            HeirAsk::Estate(i) => self.asks(i, true),
            HeirAsk::Unsure => self.lost = true,
            HeirAsk::No => {}
        }
        if !self.lost && Some(by) != self.mouse && heir == HeirAsk::No && !later {
            let asker = if may_end_unasked(by) {
                self.offering(by)
            } else {
                self.open.iter().rposition(|p| p.open.card == by && p.asks_left())
            };
            match asker {
                Some(i) => self.asks(i, may_end_unasked(by)),
                None => self.lost = true,
            }
        }
        if mate && !self.lost {
            if later {
                self.next_pick(c);
            } else if let (Choice::Card(_), Some(asking)) = (c, self.open.last_mut()) {
                // The record that asked is the topmost: `asks` ended the plays above it.
                asking.naming = true;
            }
        }
        if let (id::SPECIALIST, Choice::Card(_)) = (by, c) {
            self.first_plays.push((self.open.len(), None));
        }
        match c {
            Choice::Card(card) if plays_in_place(by) && !self.lost => {
                self.open.push(Plays::new(Open { card, nth: 0 }, 1, false, self.follow(card)));
            }
            // These also play a Treasure, which no window follows: it gets no record, as a
            // Treasure of the Treasure phase gets none.
            Choice::Card(card) if [id::COURIER, id::CROWN, id::SPECIALIST].contains(&by) => {
                let types = before.and_then(|s| s.slot_of(card).map(|k| s.types_of(k)));
                if types.unwrap_or(info(card).types).has(Types::ACTION) {
                    self.fresh_play(card, times);
                }
            }
            Choice::Card(card) if !plays_in_place(by) => self.fresh_play(card, times),
            _ => {}
        }
        if let (id::SPECIALIST, Choice::Card(_), Some((n, first))) = (by, c, self.first_plays.last_mut()) {
            *first = self.open.get(*n).copied();
        }
        None
    }

    /// Whether an ask by `by` is the play of the card under the Estate token, which has no
    /// record, as the Way's card has none: one of that kind, inside the play of the topmost
    /// Estate record that may still be resolving and still ask, every play above it over. An
    /// Estate's play asks nothing of its own, and the card under the token asks at most once in
    /// each play of the Estate, so an Estate whose asks were all seen is not the one asking. A
    /// Throne Room picks in every play it does not give to the Way, so a Throne Room record with
    /// picks left above the Estate is the one asking. A Vassal may end without offering: when a
    /// Vassal record with offers left above the Estate could be the one asking, the record
    /// cannot tell, as with two Vassal records (`offering`). For the same reason, a Vassal
    /// record with offers left below the Estate, down to the first record known to be
    /// resolving, could be the one asking once the Estate's play has ended without offering:
    /// the record does not read the discard pile, where the Vassal's turned-up card shows it.
    fn heir_ask(&self, by: CardId) -> HeirAsk {
        if Some(by) != self.heir {
            return HeirAsk::No;
        }
        let mut other = false;
        for (i, p) in self.open.iter().enumerate().rev() {
            if p.open.card == id::ESTATE && p.hi > 0 && p.asks_left() {
                let mut below = false;
                if may_end_unasked(by) {
                    for q in self.open[..i].iter().rev() {
                        below |= q.open.card == by && q.asks_left();
                        if q.lo > 0 {
                            break;
                        }
                    }
                }
                return if other || below { HeirAsk::Unsure } else { HeirAsk::Estate(i) };
            }
            if p.open.card == by && p.asks_left() && !may_end_unasked(by) {
                return HeirAsk::No;
            }
            other |= p.open.card == by && p.asks_left();
            if p.lo > 0 {
                break;
            }
        }
        HeirAsk::No
    }

    /// The Way choice of the next play of the topmost record with plays not yet started;
    /// `way`: answered with the Way.
    fn way(&mut self, way: bool) {
        if self.lost {
            return;
        }
        let Some(i) = self.open.iter().rposition(|p| p.started < p.times) else {
            self.lost = true;
            return;
        };
        self.at(i);
        let carriage = u8::from(self.open[i].open.card == id::ROYAL_CARRIAGE);
        let p = &mut self.open[i];
        p.started += 1;
        (p.lo, p.hi) = (p.times + 1 - p.started, p.times + 1 - p.started);
        p.asked = p.asked.max((p.started - u8::from(!way)) * p.follow);
        if p.replay {
            if !way && i > 0 && self.open[i - 1].moves {
                let target = &mut self.open[i - 1];
                (target.moves, target.shows) = (false, false);
                self.mat += carriage;
            }
        } else if p.moves {
            p.shows = way;
            if !way {
                p.moves = false;
                self.mat += carriage;
            }
        }
    }

    /// Specialist asks after the play it picked: every play since its pick is over, and it plays that
    /// card once more (`again`), with a window of its own while the card is in play.
    fn plays_again(&mut self, again: bool) {
        let first = self.first_plays.pop();
        if self.lost {
            return;
        }
        let Some((n, first)) = first.filter(|f| f.0 <= self.open.len()) else {
            self.lost = true;
            return;
        };
        // A Treasure it played has no record. The record of a play whose last window was passed by is
        // closed; whether its card moved itself out of play is not known then.
        let played = self.open.get(n).copied().or(first);
        if again && self.open.len() == n && first.is_some_and(|p| p.moves) {
            self.lost = true;
            return;
        }
        self.open.truncate(n);
        for p in &mut self.open {
            p.lo = p.lo.max(1);
        }
        if let (Some(p), true) = (played, again) {
            self.open.push(Plays { moves: p.moves, ..Plays::new(p.open, 1, p.shows, p.follow) });
        }
    }

    /// The card of the play that `left` speaks of.
    fn answering(&self) -> Option<CardId> {
        let mut i = self.open.len().checked_sub(1)?;
        if self.open[i].replay && i > 0 {
            i -= 1;
        }
        Some(self.open[i].open.card)
    }

    /// The card of the play that just answered left play: no window of it shows.
    fn left(&mut self) {
        if self.lost {
            return;
        }
        let Some(mut i) = self.open.len().checked_sub(1) else { return };
        if self.open[i].replay && i > 0 {
            i -= 1;
        }
        (self.open[i].shows, self.open[i].moves) = (false, false);
    }

    /// First Mate's pick of its next card, or its Stop, by the topmost play that named one. A
    /// First Mate it played has stopped before it asks again.
    fn next_pick(&mut self, c: Choice) {
        let Some(i) = self.open.iter().rposition(|p| p.naming) else {
            self.lost = true;
            return;
        };
        self.at(i);
        let p = &mut self.open[i];
        p.lo = p.lo.max(1);
        p.naming = c != Choice::Stop;
    }

    /// The play of `open[i]` asks. Throne Room and Band of Misfits pick once each time a play
    /// follows them, so the card has exactly this play and its unpicked ones left; Vassal offers at
    /// most once each time, so at most that many.
    fn asks(&mut self, i: usize, at_most: bool) {
        self.at(i);
        let p = &mut self.open[i];
        let left = p.left();
        (p.lo, p.hi) = if at_most { (p.lo.max(1), p.hi.min(left)) } else { (left, left) };
        p.asked += 1;
    }

    /// The record of the Vassal or Shop play that offers: the topmost one of `by` that can still
    /// offer, if no other below it could be the one resolving.
    fn offering(&self, by: CardId) -> Option<usize> {
        let mut found = None;
        for (i, p) in self.open.iter().enumerate().rev() {
            if p.open.card == by && p.can_ask() {
                if found.is_some() {
                    return None;
                }
                found = Some(i);
            }
            if p.lo > 0 {
                break;
            }
        }
        found
    }

    /// A play of `card`, `times` over, with a record of its own; counted for `Open::nth` even
    /// when the record is lost, so that later plays keep their place.
    fn fresh_play(&mut self, card: CardId, times: u8) {
        let nth = self.fresh.entry(card).or_default();
        let open = Open { card, nth: *nth };
        *nth += 1;
        self.mat += u8::from(card == id::ROYAL_CARRIAGE);
        if !self.lost {
            let moves = MOVES_ITSELF.contains(&card);
            self.open.push(Plays { moves, ..Plays::new(open, times, !moves, self.follow(card)) });
        }
    }

    /// The play of `open[i]` is resolving: the plays above it are over, and those below it are
    /// not.
    fn at(&mut self, i: usize) {
        self.open.truncate(i + 1);
        for p in &mut self.open[..i] {
            p.lo = p.lo.max(1);
        }
    }

    /// A window that offers the subject's Carriage: a call replays the play it ends once more,
    /// inside its window; Stop closes that window.
    fn window(&mut self, s: &State, d: Decision, c: Choice) -> Option<Call> {
        let carriage = s.slot_of(id::ROYAL_CARRIAGE)?;
        if s.count(Loc::Tavern(d.subject), carriage) == 0 || !s.legal().contains(Choice::Card(id::ROYAL_CARRIAGE)) {
            return None;
        }
        let call = c == Choice::Card(id::ROYAL_CARRIAGE);
        self.mat = self.mat.saturating_sub(u8::from(call));
        if self.lost {
            return call.then_some(Call::Unknown);
        }
        let in_play = |card| s.slot_of(card).is_some_and(|k| s.count(Loc::InPlay(d.subject), k) > 0);
        let mut found = None;
        for (i, p) in self.open.iter().enumerate().rev() {
            if p.shows && p.hi > 0 && in_play(p.open.card) {
                if found.is_some() {
                    self.lost = true;
                    return call.then_some(Call::Unknown);
                }
                found = Some(i);
                if p.lo > 0 {
                    break;
                }
            }
        }
        let i = found?;
        self.at(i);
        let p = &mut self.open[i];
        p.lo = p.lo.max(1);
        p.asked = p.asked.max((p.times + 1 - p.hi) * p.follow);
        if call {
            let open = p.open;
            self.open.push(Plays { replay: true, ..Plays::new(open, 1, false, self.follow(open.card)) });
            return Some(Call::Replays(open));
        }
        // Another card called here (Coin of the Realm) leaves the window open.
        if c != Choice::Stop {
            return None;
        }
        (p.lo, p.hi) = (p.lo - 1, p.hi - 1);
        if p.hi == 0 {
            self.open.pop();
        }
        None
    }
}

impl Reserve {
    /// `call`: what the oracle's `Resolving` says a Carriage call replays.
    fn see(&mut self, s: &State, d: Decision, c: Choice, call: Option<Call>) {
        let Choice::Card(id) = c else { return };
        if !on_the_mat(id) {
            return;
        }
        match d.kind.asker {
            Asker::Turn(_)
                if d.kind.step == 1 && s.slot_of(id).is_some_and(|k| s.count(Loc::Tavern(d.subject), k) > 0) =>
            {
                self.calls += 1;
                self.possessed_calls += u64::from(s.turn.kind == TurnKind::Possessed);
                self.empty_hand_calls += u64::from(s.size(Loc::Hand(d.subject)) == 0);
                self.turn =
                    if self.turn.0 == s.turn.number { (s.turn.number, self.turn.1 + 1) } else { (s.turn.number, 1) };
                self.turns_with_two_calls += u64::from(self.turn.1 == 2);
                match call {
                    Some(Call::Replays(r)) => {
                        let kind = REPLAYED.iter().position(|&(k, _)| k == r.card);
                        self.replays[kind.unwrap_or(REPLAYED.len())] += 1;
                    }
                    Some(Call::Unknown) => self.calls_unseen += 1,
                    None => {}
                }
            }
            Asker::Card(by) if by == id::THRONE_ROOM && d.kind.step == 0 => self.throne_room_plays += 1,
            _ => {}
        }
    }

    /// Adds one game's counts; `played`: the game played a Reserve card.
    fn absorb(&mut self, game: &Reserve, played: bool) {
        self.played_games += u64::from(played);
        self.called_games += u64::from(game.calls > 0);
        self.calls += game.calls;
        self.turns_with_two_calls += game.turns_with_two_calls;
        self.possessed_calls += game.possessed_calls;
        self.empty_hand_calls += game.empty_hand_calls;
        self.throne_room_plays += game.throne_room_plays;
        self.replays.iter_mut().zip(game.replays).for_each(|(n, x)| *n += x);
        self.calls_unseen += game.calls_unseen;
    }
}

/// Band of Misfits' cases, counted from the choices, those the run loop answers itself
/// (`Steps::take_auto`) included. Printed only when one was played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Misfits {
    pub played_games: u64,
    /// Its choices of the Supply Throne Room, and of the Supply Ratcatcher.
    pub supply_throne_rooms: u64,
    pub supply_ratcatchers: u64,
    /// Throne Room's choices of one from hand, by a Throne Room in play or in the Supply.
    pub throne_room_plays: u64,
    /// A Supply Throne Room's choices of a Duration card from hand, which it plays twice.
    pub supply_throne_room_durations: u64,
    /// Its choices in a possessed turn.
    pub possessed_choices: u64,
}

impl Misfits {
    fn see(&mut self, s: &State, d: Decision, c: Choice) {
        self.count(s.turn.kind, s.deciding_play(), d, c);
    }

    /// Counts a choice made in a turn of `turn`, asked by the card of the play `play`: those
    /// the agent made and those the run loop made itself (`Steps::take_auto`).
    fn count(&mut self, turn: TurnKind, play: Option<Me>, d: Decision, c: Choice) {
        let Choice::Card(id) = c else { return };
        match d.kind.asker {
            Asker::Card(by) if by == id::BAND_OF_MISFITS => {
                self.supply_throne_rooms += u64::from(id == id::THRONE_ROOM);
                self.supply_ratcatchers += u64::from(id == id::RATCATCHER);
                self.possessed_choices += u64::from(turn == TurnKind::Possessed);
            }
            Asker::Card(by) if by == id::THRONE_ROOM && d.kind.step == 0 => {
                self.throne_room_plays += u64::from(id == id::BAND_OF_MISFITS);
                let in_place = play.is_some_and(|me| me.this() == This::Supply);
                self.supply_throne_room_durations += u64::from(in_place && info(id).types.has(Types::DURATION));
            }
            _ => {}
        }
    }

    fn absorb(&mut self, game: &Misfits, played: bool) {
        self.played_games += u64::from(played);
        self.supply_throne_rooms += game.supply_throne_rooms;
        self.supply_ratcatchers += game.supply_ratcatchers;
        self.throne_room_plays += game.throne_room_plays;
        self.supply_throne_room_durations += game.supply_throne_room_durations;
        self.possessed_choices += game.possessed_choices;
    }
}

/// Overlord's and Debt's cases, counted from the choices (those the run loop answers itself
/// included) and from the tokens before and after each step. Printed only when an Overlord was
/// bought or played.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Overlords {
    pub played_games: u64,
    pub bought: u64,
    /// Debt tokens taken, by either player.
    pub tokens_taken: u64,
    /// Debt paid off at a decision of a turn phase, and at a decision of a card.
    pub paid_at_phase: u64,
    pub paid_at_card: u64,
    /// Turns after which their player still held Debt.
    pub turns_ended_with_debt: u64,
    /// Buy decisions with a Buy left at which the player's Debt refused every card.
    pub buys_refused: u64,
    /// Its choices of the Supply Throne Room.
    pub supply_throne_rooms: u64,
    /// Throne Room's choices of an Overlord from hand, and Royal Carriage's calls on one.
    pub throne_room_plays: u64,
    pub carriage_replays: u64,
    /// In possessed turns: its choices, Debt paid off, and Debt taken (by the possessor).
    pub possessed_choices: u64,
    pub possessed_payments: u64,
    pub possessed_tokens: u64,
}

impl Overlords {
    fn see(&mut self, s: &State, d: Decision, c: Choice, call: Option<Call>) {
        let possessed = s.turn.kind == TurnKind::Possessed;
        if c == Choice::PAY_DEBT {
            match d.kind.asker {
                Asker::Turn(_) => self.paid_at_phase += 1,
                Asker::Card(_) => self.paid_at_card += 1,
            }
            self.possessed_payments += u64::from(possessed);
            return;
        }
        if c.is_token_move(d.kind) {
            return;
        }
        if d.kind.asker == Asker::Turn(Phase::Buy) && d.kind.step == 0 {
            let t = &s.turn;
            self.buys_refused += u64::from(s.tokens[t.player.index()].debt > 0 && t.buys > 0);
            self.bought += u64::from(c == Choice::Card(id::OVERLORD));
        }
        if let Some(Call::Replays(open)) = call {
            self.carriage_replays += u64::from(open.card == id::OVERLORD);
        }
        self.count(s.turn.kind, d, c);
    }

    /// Counts a choice made in a turn of `turn`: those the agent made and those the run loop
    /// made itself (`Steps::take_auto`).
    fn count(&mut self, turn: TurnKind, d: Decision, c: Choice) {
        let Choice::Card(id) = c else { return };
        match d.kind.asker {
            Asker::Card(by) if by == id::OVERLORD => {
                self.supply_throne_rooms += u64::from(id == id::THRONE_ROOM);
                self.possessed_choices += u64::from(turn == TurnKind::Possessed);
            }
            Asker::Card(by) if by == id::THRONE_ROOM && d.kind.step == 0 => {
                self.throne_room_plays += u64::from(id == id::OVERLORD);
            }
            _ => {}
        }
    }

    /// The tokens one step took, and whether a turn ended with its player in Debt.
    fn stepped(&mut self, before: &State, after: &State) {
        for p in [Player::P0, Player::P1] {
            let taken = u64::from(after.tokens[p.index()].debt.saturating_sub(before.tokens[p.index()].debt));
            self.tokens_taken += taken;
            self.possessed_tokens += if before.turn.kind == TurnKind::Possessed { taken } else { 0 };
        }
        let ended = after.turn.number != before.turn.number || after.status().over().is_some();
        self.turns_ended_with_debt += u64::from(ended && after.tokens[before.turn.player.index()].debt > 0);
    }

    fn absorb(&mut self, game: &Overlords, played: bool) {
        let mut g = *game;
        g.played_games = u64::from(played);
        self.absorb_report(&g);
    }

    /// Adds the counts of the games after this one's.
    fn absorb_report(&mut self, later: &Overlords) {
        let Overlords {
            played_games,
            bought,
            tokens_taken,
            paid_at_phase,
            paid_at_card,
            turns_ended_with_debt,
            buys_refused,
            supply_throne_rooms,
            throne_room_plays,
            carriage_replays,
            possessed_choices,
            possessed_payments,
            possessed_tokens,
        } = *later;
        self.played_games += played_games;
        self.bought += bought;
        self.tokens_taken += tokens_taken;
        self.paid_at_phase += paid_at_phase;
        self.paid_at_card += paid_at_card;
        self.turns_ended_with_debt += turns_ended_with_debt;
        self.buys_refused += buys_refused;
        self.supply_throne_rooms += supply_throne_rooms;
        self.throne_room_plays += throne_room_plays;
        self.carriage_replays += carriage_replays;
        self.possessed_choices += possessed_choices;
        self.possessed_payments += possessed_payments;
        self.possessed_tokens += possessed_tokens;
    }
}

impl Maxima {
    /// The higher of each pair of values.
    fn absorb(&mut self, other: Maxima) {
        let Maxima {
            stack,
            stack_bound,
            records,
            pinned,
            pinned_bound,
            pending,
            pending_bound,
            deck,
            cards,
            extra_turn_queue,
        } = other;
        self.stack = self.stack.max(stack);
        self.stack_bound = self.stack_bound.max(stack_bound);
        self.records = self.records.max(records);
        self.pinned = self.pinned.max(pinned);
        self.pinned_bound = self.pinned_bound.max(pinned_bound);
        self.pending = self.pending.max(pending);
        self.pending_bound = self.pending_bound.max(pending_bound);
        self.deck = self.deck.max(deck);
        self.cards = self.cards.max(cards);
        self.extra_turn_queue = self.extra_turn_queue.max(extra_turn_queue);
    }
}

impl Misfits {
    /// Adds the counts of the games after this one's.
    fn absorb_report(&mut self, later: &Misfits) {
        let Misfits {
            played_games,
            supply_throne_rooms,
            supply_ratcatchers,
            throne_room_plays,
            supply_throne_room_durations,
            possessed_choices,
        } = *later;
        self.played_games += played_games;
        self.supply_throne_rooms += supply_throne_rooms;
        self.supply_ratcatchers += supply_ratcatchers;
        self.throne_room_plays += throne_room_plays;
        self.supply_throne_room_durations += supply_throne_room_durations;
        self.possessed_choices += possessed_choices;
    }
}

impl Reserve {
    /// Adds the counts of the games after this one's. `turn` follows a game in progress and is
    /// not part of a report.
    fn absorb_report(&mut self, later: &Reserve) {
        let Reserve {
            played_games,
            called_games,
            calls,
            turns_with_two_calls,
            possessed_calls,
            empty_hand_calls,
            throne_room_plays,
            replays,
            calls_unseen,
            turn: _,
        } = *later;
        self.played_games += played_games;
        self.called_games += called_games;
        self.calls += calls;
        self.turns_with_two_calls += turns_with_two_calls;
        self.possessed_calls += possessed_calls;
        self.empty_hand_calls += empty_hand_calls;
        self.throne_room_plays += throne_room_plays;
        self.replays.iter_mut().zip(replays).for_each(|(n, x)| *n += x);
        self.calls_unseen += calls_unseen;
    }
}

impl Report {
    /// Adds the report of the games after this one's: counts are sums, the maps are summed by
    /// key (printed in the keys' order, not the order they were filled in), the maxima are
    /// maxima, and the first failure stays the earlier one's.
    fn absorb(&mut self, later: Report) {
        let Report {
            agent: _,
            games,
            steps,
            decisions,
            turns,
            capped,
            panics,
            census_failures,
            invariant_failures,
            first_failure,
            distinct,
            plays,
            kinds,
            wins,
            ties,
            maxima,
            extra_turns,
            extra_turns_not_taken,
            reserve,
            misfits,
            overlords,
            ways,
            events,
            traits,
            tombs,
            pookas,
            druids,
            empires,
            werewolves,
            mats,
            triggers,
            landmarks,
            listeners,
            lasting,
            again,
            moved,
            moved_b,
            owned,
            favors,
            prophecies,
        } = later;
        self.games += games;
        self.steps += steps;
        self.decisions += decisions;
        self.turns += turns;
        self.capped += capped;
        self.panics += panics;
        self.census_failures += census_failures;
        self.invariant_failures += invariant_failures;
        if self.first_failure.is_none() {
            self.first_failure = first_failure;
        }
        distinct.into_iter().for_each(|d| self.keep_distinct(d));
        for (c, n) in plays {
            *self.plays.entry(c).or_default() += n;
        }
        for (k, n) in kinds {
            *self.kinds.entry(k).or_default() += n;
        }
        for (n, x) in self.wins.iter_mut().zip(wins) {
            *n += x;
        }
        self.ties += ties;
        self.maxima.absorb(maxima);
        for (n, x) in self.extra_turns.iter_mut().zip(extra_turns) {
            *n += x;
        }
        for (n, x) in self.extra_turns_not_taken.iter_mut().zip(extra_turns_not_taken) {
            *n += x;
        }
        self.reserve.absorb_report(&reserve);
        self.misfits.absorb_report(&misfits);
        self.overlords.absorb_report(&overlords);
        self.ways.absorb(&ways);
        self.events.absorb(&events);
        self.traits.absorb(&traits);
        self.tombs.absorb(&tombs);
        self.pookas.absorb(&pookas);
        self.druids.absorb(&druids);
        self.empires.absorb(&empires);
        self.werewolves.absorb(&werewolves);
        self.mats.absorb(&mats);
        self.triggers.absorb(&triggers);
        self.landmarks.absorb(&landmarks);
        self.listeners.absorb(&listeners);
        self.lasting.absorb(&lasting);
        self.again.absorb(&again);
        self.moved.absorb(&moved);
        self.moved_b.absorb(&moved_b);
        self.owned.absorb(&owned);
        self.favors.absorb(&favors);
        self.prophecies.absorb(&prophecies);
    }

    /// Records game `game`'s failure; games come here in their order.
    fn failed(&mut self, game: u64, message: String) {
        self.first_failure.get_or_insert_with(|| format!("game {game}: {message}"));
        self.keep_distinct(Distinct { game, message });
    }

    fn keep_distinct(&mut self, new: Distinct) {
        if self.distinct.len() < DISTINCT && !self.distinct.iter().any(|d| Distinct::alike(&d.message, &new.message)) {
            self.distinct.push(new);
        }
    }

    pub fn failures(&self) -> u64 {
        self.panics + self.census_failures + self.invariant_failures
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = &self.maxima;
        writeln!(
            f,
            "selfcheck agent={:?} games={} steps={} decisions={} turns={} capped={} panics={} census_failures={} \
             invariant_failures={}",
            self.agent.unwrap_or(Agent::Uniform),
            self.games,
            self.steps,
            self.decisions,
            self.turns,
            self.capped,
            self.panics,
            self.census_failures,
            self.invariant_failures
        )?;
        let plays: Vec<String> = self.plays.iter().map(|(c, n)| format!("{}={n}", c.name())).collect();
        writeln!(f, "plays {}", plays.join(" "))?;
        let kinds: Vec<String> = self.kinds.iter().map(|(k, n)| format!("{k}={n}")).collect();
        writeln!(f, "decision_kinds {}", kinds.join(" "))?;
        writeln!(f, "results p0_wins={} p1_wins={} ties={}", self.wins[0], self.wins[1], self.ties)?;
        writeln!(
            f,
            "extra_turns outpost={} possessed={} queue_max={} outpost_not_taken={} possessed_not_taken={}",
            self.extra_turns[0],
            self.extra_turns[1],
            self.maxima.extra_turn_queue,
            self.extra_turns_not_taken[0],
            self.extra_turns_not_taken[1]
        )?;
        let r = &self.reserve;
        if r.played_games > 0 {
            writeln!(
                f,
                "reserve played_games={} called_games={} calls={} turns_with_two_calls={} possessed_calls={} \
                 empty_hand_calls={} throne_room_plays={}",
                r.played_games,
                r.called_games,
                r.calls,
                r.turns_with_two_calls,
                r.possessed_calls,
                r.empty_hand_calls,
                r.throne_room_plays
            )?;
        }
        if self.plays.get(&id::ROYAL_CARRIAGE).is_some_and(|&n| n > 0) {
            let by_kind: Vec<String> = REPLAYED
                .iter()
                .map(|&(_, name)| name)
                .chain(["other"])
                .zip(r.replays)
                .map(|(k, n)| format!("{k}={n}"))
                .collect();
            let calls = r.replays.iter().sum::<u64>() + r.calls_unseen;
            writeln!(f, "carriage calls={calls} calls_unseen={} replays={}", r.calls_unseen, by_kind.join(" "))?;
        }
        let x = &self.misfits;
        if x.played_games > 0 {
            writeln!(
                f,
                "misfits played_games={} supply_throne_rooms={} supply_ratcatchers={} throne_room_plays={} \
                 supply_throne_room_durations={} possessed_choices={}",
                x.played_games,
                x.supply_throne_rooms,
                x.supply_ratcatchers,
                x.throne_room_plays,
                x.supply_throne_room_durations,
                x.possessed_choices
            )?;
        }
        let w = &self.ways;
        if w.games > 0 {
            writeln!(
                f,
                "way games={} offered={} chosen={} durations={} in_place={} possessed={}",
                w.games, w.offered, w.chosen, w.durations, w.in_place, w.possessed
            )?;
            if w.plain.iter().any(|&n| n > 0) {
                let each = PLAIN_WAYS.iter().zip(w.plain).filter(|&(_, n)| n > 0);
                let each: Vec<String> = each.map(|(name, n)| format!("{name}={n}")).collect();
                writeln!(f, "plain ways {}", each.join(", "))?;
            }
        }
        let e = &self.events;
        if e.games > 0 {
            writeln!(
                f,
                "event games={} bought={} no_card={} estate_plays={}",
                e.games, e.bought, e.no_card, e.estate_plays
            )?;
        }
        let t = &self.traits;
        if t.games > 0 {
            writeln!(
                f,
                "traits games={} cheap={} reckless={} both={} followed_again={} returned={}",
                t.games, t.cheap, t.reckless, t.both, t.followed_again, t.returned
            )?;
        }
        if !self.landmarks.is_empty() {
            writeln!(f, "{}", self.landmarks)?;
        }
        let t = &self.tombs;
        if t.games > 0 {
            writeln!(f, "tomb games={} tokens={} possessed={} victims={}", t.games, t.tokens, t.possessed, t.victims)?;
        }
        let p = &self.pookas;
        if p.games > 0 {
            writeln!(f, "pooka games={} trashed={} cursed_golds_played={}", p.games, p.trashed, p.cursed_golds)?;
        }
        let d = &self.druids;
        if d.games > 0 {
            write!(
                f,
                "druid games={} wisps_gained={} wisp_shown_left={} river_draws={} received",
                d.games, d.wisps, d.shown_left, d.river_draws
            )?;
            for (boon, n) in BOONS.iter().zip(d.received) {
                write!(f, " {}={n}", boon.name())?;
            }
            writeln!(f)?;
        }
        let e = &self.empires;
        if e.games > 0 {
            write!(f, "empires games={} tokens={} checked={}", e.games, e.tokens, e.checked)?;
            for (event, n) in BOUGHT_EVENTS.iter().zip(e.bought) {
                write!(f, " {}={n}", event.name().replace(' ', "_"))?;
            }
            write!(f, " attacks={}", e.attacks)?;
            writeln!(f)?;
        }
        let w = &self.werewolves;
        if w.games > 0 {
            write!(f, "werewolf games={} trashed={} points_lost={} taken", w.games, w.trashed, w.points)?;
            for (st, n) in StateCard::ALL.iter().zip(w.taken).filter(|&(_, n)| n > 0) {
                write!(f, " {st:?}={n}")?;
            }
            write!(f, " returned={} turned/received", w.returned)?;
            for (hex, (t, r)) in HEXES.iter().zip(w.turned.iter().zip(w.received)) {
                write!(f, " {}={t}/{r}", hex.name())?;
            }
            writeln!(f)?;
        }
        let t = &self.mats;
        if t.games > 0 {
            writeln!(
                f,
                "mats games={} islands={} put={} hidden={} taken={} held={} returned={} stranded={} maps={} alone={} golds={}",
                t.games, t.islands, t.put, t.hidden, t.taken, t.held, t.returned, t.stranded, t.pairs, t.alone, t.golds
            )?;
        }
        let t = &self.triggers;
        if t.games > 0 {
            let ([rats, squires, grounds, catacombs, _], [cities, ports, ..]) = (t.trashed, t.gained);
            writeln!(
                f,
                "triggers games={} trashed: rats={rats} squires={squires} hunting_grounds={grounds} \
                 catacombs={catacombs} possessed={} together={} gained: lost_cities={cities} ports={ports} \
                 second_ports={} market_squares={} again={} beggars={} again={} calls={} calls_gone={}",
                t.games,
                t.possessed,
                t.together,
                t.plain_ports,
                t.reactions[0],
                t.again[0],
                t.reactions[1],
                t.again[1],
                t.calls,
                t.calls_gone
            )?;
            let ([.., nomads], [_, _, villages @ ..]) = (t.trashed, t.gained);
            if nomads + villages.iter().sum::<u64>() > 0 {
                let [gained, borders, farmlands, inns, souks] = villages;
                writeln!(
                    f,
                    "villages nomads trashed={nomads} gained: nomads={gained} border_villages={borders} \
                     farmlands={farmlands} inns={inns} souks={souks}"
                )?;
            }
        }
        let t = &self.favors;
        if t.games > 0 {
            writeln!(
                f,
                "favors games={} caves={} circles={} of them without a Curse={} lodges={} of them out of turn={} kept={}",
                t.games, t.caves, t.circles, t.no_curse, t.lodges, t.out_of_turn, t.kept
            )?;
        }
        let t = &self.prophecies;
        if t.games > 0 {
            writeln!(
                f,
                "prophecies games={} suns={} came true={} Omens after the last Sun={} grown={} led={} sent={}",
                t.games, t.suns, t.came, t.late, t.grown, t.led, t.sent
            )?;
        }
        let t = &self.owned;
        if t.games > 0 {
            writeln!(
                f,
                "owned games={} projects={} second={} flags={} captured={} longer hands={} starts={} \
                 sewers={} of {} trashed",
                t.games, t.bought, t.second, t.flags, t.captured, t.hands, t.starts, t.sewers, t.heard
            )?;
        }
        let t = &self.listeners;
        if t.games > 0 {
            let [hagglers, hoards, collections] = t.acts;
            writeln!(
                f,
                "listeners games={} acts: hagglers={hagglers} hoards={hoards} collections={collections} \
                 gains with several={} most={}",
                t.games, t.together, t.most
            )?;
        }
        let t = &self.lasting;
        if t.games > 0 {
            writeln!(
                f,
                "lasting games={} curses={} most={} attacks_kept_off={} first_actions_replaced={} by_a_way={}",
                t.games, t.curses, t.most, t.kept_off, t.replaced, t.ways
            )?;
        }
        let t = &self.again;
        if t.games > 0 {
            let [crown, procession, crystal, specialist] = t.picks;
            writeln!(
                f,
                "again games={} played by: crown={crown} procession={procession} crystal_ball={crystal} \
                 specialist={specialist} second={} copies={} trashed={} gone={} gained={} compared={}",
                t.games, t.second, t.copies, t.trashed, t.gone, t.gained, t.compared
            )?;
        }
        let on = &self.moved;
        if on.games > 0 {
            writeln!(
                f,
                "moved games={} trashed={} onto_deck={} on_deck_already={} tunnels={} shown={} dens={}",
                on.games, on.trashed, on.decked, on.stayed, on.tunnels, on.shown, on.dens
            )?;
        }
        let on = &self.moved_b;
        if on.games > 0 {
            writeln!(f, "moved_b games={} asked={} onto_deck={} again={}", on.games, on.asked, on.decked, on.again)?;
        }
        let o = &self.overlords;
        if o.played_games > 0 || o.bought > 0 {
            writeln!(
                f,
                "overlord played_games={} bought={} tokens_taken={} paid_at_phase={} paid_at_card={} \
                 turns_ended_with_debt={} buys_refused={} supply_throne_rooms={} throne_room_plays={} \
                 carriage_replays={} possessed_choices={} possessed_payments={} possessed_tokens={}",
                o.played_games,
                o.bought,
                o.tokens_taken,
                o.paid_at_phase,
                o.paid_at_card,
                o.turns_ended_with_debt,
                o.buys_refused,
                o.supply_throne_rooms,
                o.throne_room_plays,
                o.carriage_replays,
                o.possessed_choices,
                o.possessed_payments,
                o.possessed_tokens
            )?;
        }
        write!(
            f,
            "maxima stack={} stack_bound={} in_play_records={} pinned_records={} pinned_bound={} pending={} \
             pending_bound={} deck={} cards_in_game={}",
            m.stack, m.stack_bound, m.records, m.pinned, m.pinned_bound, m.pending, m.pending_bound, m.deck, m.cards
        )?;
        if let Some(e) = &self.first_failure {
            write!(f, "\nfirst_failure {e}")?;
        }
        for d in &self.distinct {
            write!(f, "\nfailure game {}: {}", d.game, d.message)?;
        }
        Ok(())
    }
}

/// Ten of `KINGDOM_CARDS`, each set of ten equally likely.
pub fn random_kingdom(rng: &mut Rng) -> Kingdom {
    random_kingdom_of(rng, &KINGDOM_CARDS)
}

/// `card` and nine others of `pool`, each set of nine equally likely; when `pool` lacks `card`,
/// the same as `random_kingdom_of`. The observation checks force Possession into some of their
/// kingdoms this way: random agents seldom buy it.
pub fn random_kingdom_with(rng: &mut Rng, pool: &[&str], card: &str) -> Kingdom {
    let (cards, ways) = split_pool(pool);
    if !cards.contains(&card) {
        return random_kingdom_of(rng, pool);
    }
    let mut names: Vec<&str> = cards.iter().copied().filter(|&n| n != card).collect();
    let n = (KINGDOM_SIZE - 1).min(names.len());
    for i in usize::from(has_both(&names))..n {
        let j = i + rng.below((names.len() - i) as u32) as usize;
        names.swap(i, j);
    }
    names.truncate(n);
    names.push(card);
    with_ways(rng, &names, &cards, &ways)
}

/// Ten of `pool`, each set of ten equally likely; the whole pool when it holds fewer. Over
/// `BASE_SET` it draws the kingdoms it drew before the probe cards ran, seed for seed.
///
/// A pool with Way of the Mouse (`WAY_POOL`) then draws, with the same `rng`, whether the
/// kingdom has it (one chance in two), and its card: uniformly among the pool's cards it
/// accepts out of the kingdom (`Kingdom::mouse_refusal`). One with the plain Ways (`PLAIN_WAYS`)
/// draws whether a kingdom without the Mouse has one of them (one chance in two), and which. A
/// pool without a landscape draws nothing more, so its kingdoms are the ones it drew before a Way
/// ran.
pub fn random_kingdom_of(rng: &mut Rng, pool: &[&str]) -> Kingdom {
    let (mut names, ways) = split_pool(pool);
    let all = names.clone();
    let n = KINGDOM_SIZE.min(names.len());
    for i in usize::from(has_both(&names))..n {
        let j = i + rng.below((names.len() - i) as u32) as usize;
        names.swap(i, j);
    }
    with_ways(rng, &names[..n], &all, &ways)
}

/// The ten piles' cards of a pool, and what `with_ways` draws after the piles: its landscapes,
/// Pooka, Druid and Werewolf. Each in the pool's order.
pub(crate) fn split_pool<'a>(pool: &[&'a str]) -> (Vec<&'a str>, Vec<&'a str>) {
    let landscape = |n: &str| CardId::by_name(n).is_some_and(|c| info(c).class == crate::ids::Class::Landscape);
    pool.iter().copied().partition(|&n| !landscape(n) && !["Pooka", "Druid", "Werewolf"].contains(&n))
}

fn has_type(n: &str, t: Types) -> bool {
    CardId::by_name(n).is_some_and(|c| info(c).types.has(t))
}

/// The kingdom of `piles`; first, when `ways` holds Pooka, with one chance in two Pooka in place of
/// the first pile (a caller that forces a card puts it last), and then, when it holds Druid, with
/// one chance in two Druid in place of the second, and when it holds Werewolf, with one chance in two
/// Werewolf in place of the third, and when it holds Allies, with one chance in two Underling in
/// place of the fourth. A kingdom with a Liaison, the Mouse's card too, then draws one of the Allies,
/// each equally likely, the next one when a capacity does not hold it. When it holds Prophecies, an Omen
/// takes the place of the fifth in the same way, and a kingdom with one draws a Prophecy. A Druid out of the piles is one of the cards the Way draws from.
/// Then, when `ways` holds Way of the Mouse, the Way with one chance in two and its card drawn from
/// `cards`; then, when `ways` holds plain Ways and the kingdom has no Mouse, one of them with one
/// chance in two; then, when `ways` holds Inheritance, the Event with one chance in two, left out of
/// a kingdom with Way of the Rat, which refuses it. A pool without Inheritance draws what it drew
/// before the Event ran. A kingdom whose bounds the Event would take past a capacity
/// (`Kingdom::capacity`) is drawn without it: setup would refuse it. Then, when `ways` holds the
/// Traits, with one chance in two Cheap, Reckless or both, equally likely, each on a pile that
/// takes one, drawn uniformly and not the other's; a Trait whose pile takes the bounds past a
/// capacity is left out in the same way. Then, when `ways` holds Tomb, the Landmark with one chance
/// in two, left out in the same way; then the Event Trade in the same way. Last, when `ways` holds Events of `EVENTS`, some of them: a
/// number from none to all that the kingdom has room for, each number equally likely, and that
/// many different ones. After all of that, when `ways` holds Landmarks of `LANDMARKS`, some of
/// them: none to as many as leave the kingdom two Landmarks, Tomb counted, each number equally
/// likely. Last, when `ways` holds Projects, some of them: none to as many as there is room for, or
/// Sewers in each kingdom of `MOVED_AGAIN_POOL`.
pub(crate) fn with_ways(rng: &mut Rng, piles: &[&str], cards: &[&str], ways: &[&str]) -> Kingdom {
    let mut piles = piles.to_vec();
    if ways.contains(&"Pooka") && rng.below(2) == 1 {
        piles[0] = "Pooka";
    }
    let druid = ways.contains(&"Druid");
    if druid && rng.below(2) == 1 {
        piles[1] = "Druid";
    }
    if ways.contains(&"Werewolf") && rng.below(2) == 1 {
        piles[2] = "Werewolf";
    }
    let allies: Vec<&str> = ways.iter().copied().filter(|n| has_type(n, Types::ALLY)).collect();
    // A pool that lost its Liaison (`batch`'s, to what a row cannot say) has no use for the Allies.
    if !allies.is_empty()
        && cards.contains(&"Underling")
        && piles.len() > 3
        && !piles.contains(&"Underling")
        && rng.below(2) == 1
    {
        piles[3] = "Underling";
    }
    let prophecies: Vec<&str> = ways.iter().copied().filter(|n| has_type(n, Types::PROPHECY)).collect();
    let omens: Vec<&str> = cards.iter().copied().filter(|n| has_type(n, Types::OMEN)).collect();
    if !prophecies.is_empty()
        && !omens.is_empty()
        && piles.len() > 4
        && !piles.iter().any(|n| has_type(n, Types::OMEN))
        && rng.below(2) == 1
    {
        piles[4] = omens[rng.below(omens.len() as u32) as usize];
    }
    let piles = &piles[..];
    let k = Kingdom::from_names(piles, &[]).expect("the cards the run loop runs");
    let mut k = match ways.contains(&"Way of the Mouse") && rng.below(2) == 1 {
        false => k,
        true => {
            let eligible: Vec<&str> = cards
                .iter()
                .copied()
                .chain(druid.then_some("Druid"))
                .filter(|&n| CardId::by_name(n).is_some_and(|c| k.mouse_refusal(c).is_none()))
                .collect();
            match eligible.is_empty() {
                true => k,
                false => {
                    let mouse = eligible[rng.below(eligible.len() as u32) as usize];
                    let way = Kingdom::from_names(piles, &["Way of the Mouse"]);
                    way.and_then(|k| k.with_mouse(mouse)).expect("the Way and a card it accepts")
                }
            }
        }
    };
    let wants = [k.liaison().map(|_| &allies), k.omen().map(|_| &prophecies)];
    for of in wants.into_iter().flatten() {
        let first = rng.below(of.len() as u32) as usize;
        let with = |i: usize| {
            let l = of[(first + i) % of.len()];
            k.clone().with_landscape(l).expect("a landscape the run loop runs")
        };
        let fits = |k: &Kingdom| k.capacity().is_ok();
        k = (0..of.len()).map(with).find(fits).unwrap_or_else(|| with(0));
    }
    let plain: Vec<&str> = ways.iter().copied().filter(|w| PLAIN_WAYS.contains(w)).collect();
    if !plain.is_empty() && !k.has_mouse_way() && rng.below(2) == 1 {
        // Refused: Way of the Horse or Way of the Butterfly beside an Action Duration that can be
        // played again.
        if let Ok(with) = k.clone().with_landscape(plain[rng.below(plain.len() as u32) as usize]) {
            if with.capacity().is_ok() {
                k = with;
            }
        }
    }
    if ways.contains(&"Inheritance") && rng.below(2) == 1 {
        // Refused with Way of the Rat.
        if let Ok(with) = k.with_landscape("Inheritance") {
            if with.capacity().is_ok() {
                k = with;
            }
        }
    }
    if ways.contains(&"Reckless") && rng.below(2) == 1 {
        let names: &[&str] = [&["Cheap"][..], &["Reckless"], &["Cheap", "Reckless"]][rng.below(3) as usize];
        let mut takers: Vec<&str> =
            piles.iter().copied().filter(|&n| CardId::by_name(n).is_some_and(|c| k.takes_trait(c))).collect();
        for &name in names.iter().take(takers.len()) {
            let pile = takers.swap_remove(rng.below(takers.len() as u32) as usize);
            let with = k.with_trait(name, pile).expect("a Trait the run loop runs, on a pile that takes it");
            if with.capacity().is_ok() {
                k = with;
            }
        }
    }
    // An Ally and a Prophecy beside the Way, Inheritance and both Traits leave no room.
    if ways.contains(&"Tomb") && rng.below(2) == 1 && k.landscapes.len() < LANDSCAPES {
        let with = k.with_landscape("Tomb").expect("the Landmark the run loop runs");
        if with.capacity().is_ok() {
            k = with;
        }
    }
    // An Ally beside the Way, Inheritance, both Traits and Tomb leaves no room.
    if ways.contains(&"Trade") && rng.below(2) == 1 && k.landscapes.len() < LANDSCAPES {
        let with = k.with_landscape("Trade").expect("the Event the run loop runs");
        if with.capacity().is_ok() {
            k = with;
        }
    }
    let mut events: Vec<&str> = EVENTS.iter().copied().filter(|n| ways.contains(n)).collect();
    if !events.is_empty() {
        let room = LANDSCAPES - k.landscapes.len();
        for _ in 0..rng.below(room.min(events.len()) as u32 + 1) {
            let name = events.swap_remove(rng.below(events.len() as u32) as usize);
            match k.with_landscape(name) {
                Ok(with) if with.capacity().is_ok() => k = with,
                Ok(_) => {}
                // Practice is refused beside a Way that sends a card back and an Action Duration.
                Err(crate::setup::SetupError::Way {
                    card: id::WAY_OF_THE_HORSE | id::WAY_OF_THE_BUTTERFLY, ..
                }) if name == "Practice" => {}
                Err(e) => panic!("the Event {name} the run loop runs: {e:?}"),
            }
        }
    }
    let mut landmarks: Vec<&str> = LANDMARKS.iter().copied().filter(|n| ways.contains(n)).collect();
    if !landmarks.is_empty() {
        let tomb = usize::from(k.landscapes.as_slice().contains(&id::TOMB));
        let room = (2 - tomb).min(LANDSCAPES - k.landscapes.len());
        for _ in 0..rng.below(room.min(landmarks.len()) as u32 + 1) {
            let name = landmarks.swap_remove(rng.below(landmarks.len() as u32) as usize);
            k = k.with_landscape(name).expect("a Landmark the run loop runs, with room for it");
        }
    }
    let mut projects: Vec<&str> = PROJECTS.iter().copied().filter(|n| ways.contains(n)).collect();
    if !projects.is_empty() {
        let room = LANDSCAPES - k.landscapes.len();
        let most = room.min(projects.len());
        for _ in 0..if has_both(cards) { most } else { rng.below(most as u32 + 1) as usize } {
            let name = projects.swap_remove(rng.below(projects.len() as u32) as usize);
            let with = k.with_landscape(name).expect("a Project the run loop runs, with room for it");
            if with.capacity().is_ok() {
                k = with;
            }
        }
    }
    k
}

/// `Rng` that hands out at most a fixed number of cards. A game that never ends loops inside
/// the run loop, where no step returns to the caller, but it keeps drawing; past the cap a draw
/// panics with a message, so the game fails instead of hanging. The cap belongs to the tests
/// and the self-check, not to the engine's rules.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Capped {
    rng: Rng,
    cap: u64,
    drawn: u64,
}

impl Capped {
    pub(crate) fn new(seed: u64, cap: u64) -> Capped {
        Capped { rng: Rng::new(seed), cap, drawn: 0 }
    }

    /// The cap for a self-check game: in this unit no card goes back to a deck during a turn,
    /// so a player draws at most every card in the game per turn (`DECK_CAP`); the setup draws
    /// and the turn the cap stops in are the two turns added.
    fn for_turns(seed: u64, turn_cap: u16) -> Capped {
        Capped::new(seed, (turn_cap as u64 + 2) * DECK_CAP as u64)
    }

    /// A unit test's source: the games tests build by hand last a few turns, far below 10,000
    /// draws.
    #[cfg(test)]
    pub(crate) fn test(seed: u64) -> Capped {
        Capped::new(seed, 10_000)
    }
}

impl Chance for Capped {
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
        assert!(self.drawn < self.cap, "{} cards drawn and the game goes on: a game that does not end", self.cap);
        self.drawn += 1;
        self.rng.card(ev)
    }

    fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8 {
        self.rng.fate(deck, remaining)
    }
}

/// The seeds of game `g`: the chance source's and the agent's, apart. Public so that
/// `examples/capped.rs` plays a game again move for move.
pub fn seeds(seed: u64, g: u64) -> (u64, u64) {
    let mut r = Rng::new(seed ^ g.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    (r.next_u64(), r.next_u64())
}

/// The agent's choice at `d`.
pub fn choose(agent: Agent, d: Decision, legal: &Legal, rng: &mut Rng) -> Choice {
    let all = legal.as_slice();
    let uniform = |rng: &mut Rng| all[rng.below(all.len() as u32) as usize];
    if agent == Agent::Uniform {
        return uniform(rng);
    }
    match d.kind.asker {
        Asker::Turn(Phase::Buy) if d.kind.step == 0 => {
            let cost = |c: &Choice| match *c {
                Choice::Card(id) => info(id).cost.map_or(-1, |c| c.coins as i32),
                _ => -1,
            };
            let best = all.iter().map(cost).max().unwrap_or(-1);
            let top: Vec<Choice> = all.iter().copied().filter(|c| cost(c) == best).collect();
            top[rng.below(top.len() as u32) as usize]
        }
        Asker::Turn(Phase::Treasure) if d.kind.step == 0 => {
            let all_mode = Choice::Mode(TreasureAnswer::PLAY_ALL_MODE);
            if legal.contains(all_mode) {
                all_mode
            } else {
                Choice::Stop
            }
        }
        Asker::Turn(Phase::Action) if d.kind.step == 0 && all.len() > 1 => {
            let plays: Vec<Choice> = all.iter().copied().filter(|&c| c != Choice::Stop).collect();
            plays[rng.below(plays.len() as u32) as usize]
        }
        _ => uniform(rng),
    }
}

/// A read-only copy of what `examples/capped.rs` reports about a state at a decision: the turn
/// in progress, the counts of the turn and each player's Debt, the cards each player owns, and
/// the Supply piles. It changes no game.
#[derive(Clone, Debug)]
pub struct Glance {
    pub number: u16,
    pub player: Player,
    pub phase: Phase,
    pub actions: u8,
    pub buys: u8,
    pub coins: u16,
    pub debt: [u32; Player::COUNT],
    /// What each player owns, a card and its count for each kind present, in slot order.
    pub owned: [Vec<(CardId, u8)>; Player::COUNT],
    /// The cards each player has in play, in the same form.
    pub in_play: [Vec<(CardId, u8)>; Player::COUNT],
    /// How many cards each player has in hand, deck, discard pile, in play and on the Tavern mat.
    pub sizes: [[u16; 5]; Player::COUNT],
    /// The landscapes of the game (Events and Ways), and the card set aside for Way of the Mouse.
    pub landscapes: Vec<CardId>,
    pub mouse: Option<CardId>,
    /// Each Supply pile: its card, the cards left, and its cost in this game.
    pub supply: Vec<(CardId, u8, Cost)>,
}

/// The glance at `s`.
pub fn glance(s: &State) -> Glance {
    let owned = |p: Player| s.zones.owned(p).iter().map(|(k, n)| (s.id(k), n)).collect();
    let in_play = |p: Player| {
        s.kinds.slots().filter_map(|k| Some((s.id(k), s.count(Loc::InPlay(p), k))).filter(|&(_, n)| n > 0)).collect()
    };
    Glance {
        number: s.turn.number,
        player: s.turn.player,
        phase: s.turn.phase,
        actions: s.turn.actions,
        buys: s.turn.buys,
        coins: s.turn.coins,
        debt: [s.tokens[0].debt, s.tokens[1].debt],
        owned: [owned(Player::P0), owned(Player::P1)],
        in_play: [in_play(Player::P0), in_play(Player::P1)],
        sizes: [Player::P0, Player::P1].map(|p| {
            [Loc::Hand(p), Loc::Deck(p), Loc::Discard(p), Loc::InPlay(p), Loc::Tavern(p)].map(|at| s.size(at) as u16)
        }),
        landscapes: s.landscapes.ids.as_slice().to_vec(),
        mouse: s.landscapes.mouse.map(|m| s.id(m)),
        supply: s.kinds.slots().map(|k| (s.id(k), s.count(Loc::Supply, k), s.cost_of(k))).collect(),
    }
}

/// The number of the turn in progress: what the turn cap is compared with.
pub fn turn_number(s: &State) -> u16 {
    s.turn.number
}

/// `s` without the counters that only count, so that two states with the same form play on alike
/// under the same choices and chance outcomes:
/// - the turn number, kept only as whether it is past 0: play reads nothing else of it (`start_turn`
///   and `previous_was_mine` in turn.rs); the turn cap and the result's turn count read it, and are
///   not play;
/// - each player's count of normal turns, kept only as their difference: play reads only which
///   player has taken fewer (who takes the next normal turn, and the tie-break);
/// - the count of extra turns dropped, which only the checks read;
/// - the in-play records' indices and generations, put in the observation's canonical form with
///   every handle the frames and pending effects hold (`Zones::canonical_records`): a free record's
///   generation counts the plays into its index, and the observation holds that a player's view of
///   the records does not depend on either.
/// Every other field is kept, VP tokens among them (the score reads them).
pub fn without_counters(s: &State) -> State {
    use crate::frame::{Hidden, Holds};
    struct Moved<'a>(crate::zones::Relabel<'a>);
    impl Hidden for Moved<'_> {
        fn drawn(&mut self, _: Player, _: Types, _: &mut crate::ids::Slot) {}
        fn unreached(&mut self, _: &'static str) {}
        fn record(&mut self, r: &mut crate::zones::PlayRef) {
            *r = self.0.handle(*r);
        }
        fn repeater(&mut self, ix: &mut u8) {
            *ix = self.0.index_of(*ix);
        }
    }
    let mut c = *s;
    c.turn.number = c.turn.number.min(1);
    let least = c.tokens[0].normal_turns.min(c.tokens[1].normal_turns);
    for t in &mut c.tokens {
        t.normal_turns -= least;
    }
    c.extra.dropped = 0;
    let mut places = [0u64; crate::zones::IN_PLAY_CAP];
    let mut moved = Moved(c.zones.canonical_records(&mut places, false));
    for f in c.stack.as_mut_slice() {
        f.hidden(&mut moved);
    }
    for e in c.pending.entries_mut() {
        if let Some(f) = &mut e.frame {
            f.hidden(&mut moved);
        }
    }
    c.pending.moved(|ix| moved.0.index_of(ix));
    c
}

/// Whether `a` and `b` are the same state apart from the counters `without_counters` drops.
pub fn same_apart_from_counters(a: &State, b: &State) -> bool {
    without_counters(a) == without_counters(b)
}

/// The turn, the frame stack and the pending effects of `s` as text, for a game that stops
/// where it should not.
pub fn describe(s: &State) -> String {
    format!("turn {:?}\nstack {:?}\npending {:?}", s.turn, s.stack, s.pending)
}

/// Whether "play all" plays `p`'s cards of kind `k`: a Treasure marked safe.
fn autoplays(s: &State, k: crate::ids::Slot) -> bool {
    let safe = s.behavior(k).autoplay() == crate::card::Autoplay::Safe;
    safe && info(s.id(k)).types.has(Types::TREASURE)
}

/// The cards a choice plays: an Action or a Treasure by name, every Treasure in hand that
/// "play all" plays, a card Throne Room plays twice (Dominion2nd p.14), the card Vassal
/// turned up and plays (p.14), or the Supply card Band of Misfits or Overlord plays once where it
/// lies (Dominion-Rules-DarkAges p.5, Q-0007).
fn plays_of(s: &State, d: Decision, c: Choice, out: &mut BTreeMap<CardId, u64>) {
    let p = d.subject;
    match (d.kind.asker, d.kind.step, c) {
        (Asker::Turn(Phase::Action | Phase::Treasure | Phase::Night), 0, Choice::Card(id)) => {
            played(s, p, id, 1, out);
        }
        // The Way choice: Way of the Mouse plays its set-aside card once (Dominion-Menagerie-Rules
        // p.14), one play of that card's kind; the card that used the Way was counted already.
        (Asker::Turn(_), 2, Choice::Card(way)) if way == id::WAY_OF_THE_MOUSE => {
            let mouse = s.landscapes.mouse.expect("only a game with Way of the Mouse asks the Way choice");
            *out.entry(s.id(mouse)).or_default() += 1;
        }
        // Its own instructions: for an Estate, the play of the card under its player's token.
        (Asker::Turn(_), 2, Choice::Stop) => {
            if let Some(&Frame::Engine(EngineFrame::ChooseWay(w))) = s.stack.as_slice().last() {
                if chooses_way(s).is_some_and(|k| s.id(k) == id::ESTATE) {
                    heir_play(s, w.me.owner(), 1, out);
                }
            }
        }
        (Asker::Card(by), 0, Choice::Card(id)) if by == id::THRONE_ROOM => {
            played(s, p, id, 2, out);
        }
        (Asker::Card(by), step, Choice::Card(id)) if plays_picked(by, step).is_some() => {
            played(s, p, id, plays_picked(by, step).map_or(0, u64::from), out);
        }
        (Asker::Card(by), 1, Choice::Card(id)) if by == id::VASSAL => {
            played(s, p, id, 1, out);
        }
        (Asker::Card(id::CRYSTAL_BALL), 0, Choice::Mode(2)) => {
            let top = s.known_top(p, 0).expect("the card it looks at");
            played(s, p, s.id(top), 1, out);
        }
        // The card of the last play that is over: the one its question is about.
        (Asker::Card(id::SPECIALIST), 2, Choice::Mode(0)) => {
            let card = s.stack.last().and_then(|&f| asked_about(f)).expect("the Specialist asks");
            played(s, p, s.id(card), 1, out);
        }
        (Asker::Card(by), 0, Choice::Card(id)) if by == id::COURIER => {
            played(s, p, id, 1, out);
        }
        (Asker::Card(by), 0, Choice::Card(id)) if plays_in_place(by) => {
            *out.entry(id).or_default() += 1;
        }
        (Asker::Turn(Phase::Treasure), 0, Choice::Mode(TreasureAnswer::PLAY_ALL_MODE)) => {
            for k in s.kinds.slots() {
                if autoplays(s, k) {
                    let n = s.zones.count(Loc::Hand(p), k) as u64;
                    if n > 0 {
                        *out.entry(s.id(k)).or_default() += n;
                    }
                }
            }
        }
        _ => {}
    }
}

/// The card whose play asks the Way choice in progress.
fn chooses_way(s: &State) -> Option<crate::ids::Slot> {
    let Some(&Frame::Engine(EngineFrame::ChooseWay(w))) = s.stack.as_slice().last() else { return None };
    Some(w.me.in_play().and_then(|r| s.zones.find(r)).map_or(w.me.card(), |rec| rec.card()))
}

/// The card a Specialist's question is about.
fn asked_about(mut f: Frame) -> Option<crate::ids::Slot> {
    use crate::frame::{Hidden, Holds};
    struct Play(Option<crate::ids::Slot>);
    impl Hidden for Play {
        fn drawn(&mut self, _: Player, _: Types, _: &mut crate::ids::Slot) {}
        fn unreached(&mut self, _: &'static str) {}
        fn play(&mut self, card: crate::ids::Slot) {
            self.0 = Some(card);
        }
    }
    let mut play = Play(None);
    f.hidden(&mut play);
    play.0
}

/// `n` plays of `p`'s `card`. An Estate's play is an Estate's only in a turn where Estates are
/// Actions, by Inheritance; it plays the card under its player's token, read from the token,
/// which is public (`docs/rules/cards/adventures.md`, Inheritance). In a game with a Way each of
/// those plays asks the Way choice first, and the answer says which card it plays.
fn played(s: &State, p: Player, card: CardId, n: u64, out: &mut BTreeMap<CardId, u64>) {
    *out.entry(card).or_default() += n;
    if card == id::ESTATE && !asks_way(s, p) {
        heir_play(s, p, n, out);
    }
}

/// Whether a Lighthouse keeps the other player's Attacks off `p`: read from the engine's table, which
/// `LastingRecord` judges by the plays.
fn shielded(s: &State, p: Player) -> bool {
    s.pending.unaffected_by(p.other(), p)
}

/// Whether an effect the other player left hears the gains of the turn's player (Swamp Hag): its
/// place in the window is the gainer's to choose, so what the gained card does may come after it.
/// Read from the engine's table, which `LastingRecord` judges by the plays.
fn cursing(s: &State) -> bool {
    let p = s.turn.player;
    s.pending.entries().iter().any(|e| e.when == crate::turn::When::Gain && e.player != p && e.hears(p))
}

/// Whether `p`'s next Action play asks the Way choice: always with a Way, and for the turn's first
/// under an Enchantress, whose answer says that the card's own instructions do not run.
fn asks_way(s: &State, p: Player) -> bool {
    let replaced = |e: &crate::state::Listener| e.when == crate::turn::When::Instructions && e.hears(p);
    s.has_way() || s.first_action(p) && s.pending.entries().iter().any(replaced)
}

/// The place in `log`, the acts of the step from `before` to `s` that the choice `c` of `d` made, of
/// the play whose instructions an Enchantress replaces: the turn's first Action, of the turn the step
/// began in or of the one that began after the first `own` acts. It asks what to do before anything
/// else is played, so a step has one at most. Every other play follows its own instructions, save in
/// a game with a Way, where this says nothing.
fn replaced(before: &State, s: &State, (d, c): (Decision, Choice), (log, own): (&[Entry], usize)) -> Option<usize> {
    if s.has_way() {
        return None;
    }
    // A card called from the Tavern mat shows as played and is not.
    let mut called = match (d.kind.asker, d.kind.step, c) {
        (Asker::Turn(_), 1, Choice::Card(card)) => Some(card),
        _ => None,
    };
    let mut first = |p: Player, from: usize, to: usize| {
        let acts = log.iter().enumerate().take(to).skip(from);
        let mut plays = acts.filter_map(|(i, e)| match *e {
            Entry::Played { player, card, .. } => Some((i, player, card)),
            _ => None,
        });
        plays.find(|&(_, player, card)| {
            let calls = called.take_if(|x| *x == card).is_some();
            !calls && player == p && before.slot_of(card).is_some_and(|k| before.types_of(k).has(Types::ACTION))
        })
    };
    let p = before.turn.player;
    let mut found = if asks_way(before, p) { first(p, 0, own) } else { None };
    if own < log.len() && s.turn.number != before.turn.number {
        let next = s.turn.player;
        let stands = |e: &crate::state::Listener| e.when == crate::turn::When::Instructions && e.hears(next);
        if s.pending.entries().iter().any(stands) {
            found = found.or_else(|| first(next, own, log.len()));
        }
    }
    found.map(|f| f.0)
}

/// `n` plays of the card under `p`'s Estate token; none when no card qualified.
fn heir_play(s: &State, p: Player, n: u64, out: &mut BTreeMap<CardId, u64>) {
    if let Heir::Bought(Some(k)) = s.inherited(p) {
        *out.entry(s.id(k)).or_default() += n;
    }
}

/// The card a called Royal Carriage played again, by the public log of the call's step: the first
/// card played again in it, as the replay starts at once (Dominion-Adventures-Rules p.15).
fn replayed(log: &[Entry]) -> Option<CardId> {
    log.iter().find_map(|e| match *e {
        Entry::Played { card, how: Play::Again, .. } => Some(card),
        _ => None,
    })
}

/// Plays the stack still owes, by kind: the plays left of a repeated play (`Resolved`,
/// `NextPlay`), play steps not run yet, and the Treasures "play all" has yet to play. A Throne
/// Room's second play waits there while the first one pauses at a decision, and "play all"
/// waits while a Silver's window asks for Merchant's coin.
fn owed(s: &State) -> Counts {
    let mut owed = Counts::default();
    for f in s.stack.as_slice() {
        if let Frame::Engine(EngineFrame::PlayAll(p)) = *f {
            for k in s.kinds.slots() {
                if autoplays(s, k) {
                    for _ in 0..s.zones.count(Loc::Hand(p), k) {
                        owed.bump(k);
                    }
                }
            }
            continue;
        }
        let (card, n, owner) = match *f {
            Frame::Engine(
                EngineFrame::Resolved { me, plays_left, .. } | EngineFrame::NextPlay { me, plays_left, .. },
            ) => {
                let there = me.in_play().and_then(|r| s.zones.find(r));
                (there.map_or(me.card(), |c| c.card()), plays_left, me.owner())
            }
            Frame::Engine(EngineFrame::Step(TurnStep::Play { card, times, owner, .. })) => (card, times, owner),
            Frame::Engine(EngineFrame::Step(TurnStep::PlayAside { card, me })) => (card, 1, me.owner()),
            _ => continue,
        };
        // An Estate's play still owed will play the card under its player's token too, as
        // `played` counts it.
        let heir = match s.inherited(owner) {
            Heir::Bought(Some(k)) if s.id(card) == id::ESTATE && !asks_way(s, owner) => Some(k),
            _ => None,
        };
        for _ in 0..n {
            owed.bump(card);
            if let Some(k) = heir {
                owed.bump(k);
            }
        }
    }
    owed
}

/// The plays counted from a choice against the engine's own count, when the step stayed in one
/// turn: the plays the engine made this step, plus what the stack owes now less what it owed
/// before, equal the plays the choice asked for.
fn plays_match(s: &State, before: &State, plays: &BTreeMap<CardId, u64>) -> Option<(Failure, String)> {
    if s.turn.number != before.turn.number {
        return None;
    }
    let (owed_now, owed_before) = (owed(s), owed(before));
    s.kinds.slots().find_map(|k| {
        let engine = s.turn.played.get(k) as i64 - before.turn.played.get(k) as i64 + owed_now.get(k) as i64
            - owed_before.get(k) as i64;
        let counted = plays.get(&s.id(k)).copied().unwrap_or(0) as i64;
        (engine != counted)
            .then(|| (Failure::Invariant, format!("{} played {engine} times, counted {counted}", s.id(k).name())))
    })
}

/// Forum's Buy is its gainer's alone, in their own turn, and `before` already holds those that
/// came in the step (`Beside::landed_buys`). Beside them and a Boon's, a purchase uses one Buy, a
/// Craftsman's pick none, and a step in which a Forum reaches the other player changes no Buys when
/// no card is played in it. Judged where the turn went on.
fn forum_buys(before: &State, s: &State, d: Decision, c: Choice, log: &[Entry], beside: &Beside) -> Option<String> {
    let landscape = matches!(c, Choice::Card(card) if is_landscape(card));
    let event = matches!(d.kind.asker, Asker::Card(by) if info(by).types.has(Types::EVENT));
    let played = log.iter().any(|e| matches!(e, Entry::Played { .. }));
    let used = match (d.kind.asker, d.kind.step, c) {
        (Asker::Turn(Phase::Buy), 0, Choice::Card(_)) if !landscape => 1,
        (Asker::Card(id::CRAFTSMAN), 0, Choice::Card(_)) => 0,
        _ if beside.forum_elsewhere && !landscape && !event && !played => 0,
        _ => return None,
    };
    if s.slot_of(id::FORUM).is_none() || s.turn.number != before.turn.number {
        return None;
    }
    let boons = beside.added[before.turn.player.index()].buys - i64::from(beside.landed_buys);
    let want = i64::from(before.turn.buys) - used + boons;
    (i64::from(s.turn.buys) != want).then(|| format!("{} Buys after {c:?}, {want} with Forum's", s.turn.buys))
}

/// Engineer's two gains, from its offers and the choices (`docs/rules/cards/empires.md`): no card
/// with Debt or a Potion in its cost, or costing more than four coins, is offered, and a trash of
/// itself brings a second gain before a card is played or the turn goes on.
#[derive(Clone, Copy, Debug, Default)]
struct EngineerRecord {
    second: bool,
}

impl EngineerRecord {
    fn offered(s: &State, d: Decision, legal: &Legal) -> Option<String> {
        if (d.kind.asker, d.kind.step) != (Asker::Card(id::ENGINEER), 0) {
            return None;
        }
        legal.as_slice().iter().find_map(|&c| {
            let Choice::Card(card) = c else { return None };
            let cost = s.cost_of(s.slot_of(card)?);
            (!cost.le(Cost::coins(4))).then(|| format!("Engineer offers {}, which costs {cost:?}", card.name()))
        })
    }

    /// A choice, the agent's or the run loop's own.
    fn see(&mut self, d: Decision, c: Choice) {
        if d.kind.asker == Asker::Card(id::ENGINEER) {
            self.second = (d.kind.step, c) == (1, Choice::Mode(1));
        }
    }

    /// The second gain still to come after a step that led to `s`.
    fn differs(&mut self, before: &State, s: &State, log: &[Entry]) -> Option<String> {
        let gone = s.turn.number != before.turn.number
            || s.decision().is_none_or(|d| matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 0)
            || log.iter().any(|e| matches!(e, Entry::Played { .. }));
        if !(self.second && gone) {
            return None;
        }
        self.second = false;
        // With one of these on its pile there is a card to gain.
        let there = [id::COPPER, id::CURSE, id::ESTATE, id::SILVER];
        let there = there.iter().any(|&c| s.slot_of(c).is_some_and(|k| s.count(Loc::Supply, k) > 0));
        there.then(|| "Engineer trashed itself and gained no second card".to_string())
    }
}

/// Philosopher's Stone's coins, from the sizes of the deck and the discard pile, which both
/// players see: a fifth of the sum, rounded down, for each time the play follows the card.
fn stone_coins(before: &State, s: &State, d: Decision, c: Choice) -> Option<String> {
    if d.kind.asker != Asker::Turn(Phase::Treasure) || c != Choice::Card(id::PHILOSOPHERS_STONE) {
        return None;
    }
    let fifth = (before.size(Loc::Deck(d.subject)) + before.size(Loc::Discard(d.subject))) / 5;
    let follows = 1 + u16::from(reckless_pile(before) == Some(id::PHILOSOPHERS_STONE));
    let (got, want) = (s.turn.coins - before.turn.coins, coins_due(before, follows * fifth));
    (got != want).then(|| format!("Philosopher's Stone gave {got} coins, the pile sizes say {want}"))
}

/// The choices of a card "costing up to" a number of coins alone, which is never a card with a
/// Potion in its cost (Dominion-Alchemy-Rules p.2): read from the printed costs, apart from the
/// comparison the cards make.
const COINS_ALONE: [CardId; 9] = [
    id::IRONWORKS,
    id::WORKSHOP,
    id::ARTISAN,
    id::OVERLORD,
    id::BAND_OF_MISFITS,
    id::UNIVERSITY,
    id::INHERITANCE,
    id::ARMORY,
    id::CREDIT,
];

/// Also the gains of The Earth's Gift and Altar, and of Remodel, Mine and Wheelwright when the card they
/// trashed or discarded has no Potion in its cost (`trashed_potion`). Develop gains an exact cost,
/// so both its gains have a Potion exactly when the card it trashed has one.
fn potion_offered(d: Decision, legal: &Legal, trashed_potion: bool) -> Option<String> {
    let Asker::Card(by) = d.kind.asker else { return None };
    // The Potion every card offered must have, or must lack, in its cost.
    let potion = match (by, d.kind.step) {
        (id::DEVELOP, 1 | 2) => trashed_potion,
        (_, 0) if COINS_ALONE.contains(&by) => false,
        (id::THE_EARTHS_GIFT | id::ALTAR, 1) => false,
        (_, 1) if CAPPED_BY_A_CARD.contains(&by) && !trashed_potion => false,
        (id::MODIFY, 2) if !trashed_potion => false,
        _ => return None,
    };
    let wrong = legal.as_slice().iter().find_map(|&c| match c {
        Choice::Card(card) if info(card).cost.is_some_and(|cost| cost.potion) != potion => Some(card),
        _ => None,
    })?;
    let cost = if potion { "lacks a Potion in its cost" } else { "costs a Potion" };
    Some(format!("{} offers {}, which {cost}", by.name(), wrong.name()))
}

/// The cards whose gain is capped by the cost of the card they trash or discard first.
const CAPPED_BY_A_CARD: [CardId; 6] = [id::REMODEL, id::MINE, id::REPLACE, id::UPGRADE, id::WHEELWRIGHT, id::CARPENTER];

/// Keeps in `trashed_potion` whether the card last chosen first by one of `CAPPED_BY_A_CARD`, or
/// by Develop, has a Potion in its cost.
fn see_trash_to_gain(d: Decision, c: Choice, trashed_potion: &mut bool) {
    if let (Asker::Card(by), 0, Choice::Card(card)) = (d.kind.asker, d.kind.step, c) {
        if CAPPED_BY_A_CARD.contains(&by) || by == id::DEVELOP || by == id::MODIFY {
            *trashed_potion = info(card).cost.is_some_and(|cost| cost.potion);
        }
    }
}

/// The turn's Potions to spend: none when a turn begins, one more for each Potion played
/// (the engine's count of plays, which `plays_match` checks), one less for a card bought with a
/// Potion in its cost (Dominion-Alchemy-Rules p.2).
fn potion_money(before: &State, s: &State, d: Decision, c: Choice) -> Option<String> {
    let bought = match (d.kind.asker, d.kind.step, c) {
        (Asker::Turn(Phase::Buy), 0, Choice::Card(card)) => info(card).cost.is_some_and(|cost| cost.potion),
        _ => false,
    };
    let played = |s: &State| s.slot_of(id::POTION).map_or(0, |k| i64::from(s.turn.played.get(k)));
    let want = match s.turn.number == before.turn.number {
        true => i64::from(before.turn.potions) + played(s) - played(before) - i64::from(bought),
        false => 0,
    };
    let got = i64::from(s.turn.potions);
    (got != want).then(|| format!("the turn has {got} Potions to spend, the plays and purchases say {want}"))
}

/// Victory points recounted from the cards each player has, with the printed values of the
/// cards the run loop runs, for comparison with the engine's result. Gardens is worth one point
/// per full ten cards its owner has (Dominion2nd p.12). Each victory token is a point; how many
/// tokens a player should have is `TrashRecord`'s to say. Miserable is two points less and Twice
/// Miserable four (Dominion-Nocturne-Rules p.11); who should hold them is `HexRecord`'s to say.
pub(crate) fn recount(s: &State) -> [i16; Player::COUNT] {
    let value = |c: CardId, cards: u16| match c {
        c if c == id::ESTATE => 1,
        c if c == id::ISLAND || c == id::TUNNEL => 2,
        c if c == id::DUCHY => 3,
        c if c == id::PROVINCE => 6,
        c if c == id::CURSE => -1,
        c if c == id::GARDENS => (cards / 10) as i16,
        c if c == id::MILL => 1,
        c if c == id::HAREM || c == id::NOBLES || c == id::FARMLAND => 2,
        id::CRUMBLING_CASTLE => 1,
        id::SMALL_CASTLE | id::HAUNTED_CASTLE | id::DAME_JOSEPHINE => 2,
        id::OPULENT_CASTLE => 3,
        id::SPRAWLING_CASTLE => 4,
        id::GRAND_CASTLE => 5,
        _ => 0,
    };
    [Player::P0, Player::P1].map(|p| {
        let owned = cards_of(s, p);
        // Vineyard: a point per three cards printed as Actions (Dominion-Alchemy-Rules p.6).
        let actions = owned.iter().filter(|&(k, _)| info(s.id(k)).types.has(Types::ACTION));
        let actions: u16 = actions.map(|(_, n)| u16::from(n)).sum();
        let grounds = names::fairgrounds(owned.iter().count());
        let castles = owned.iter().filter(|&(k, _)| info(s.id(k)).types.has(Types::CASTLE));
        let castles = castles.map(|(_, n)| i16::from(n)).sum::<i16>();
        // Duke: a point per Duchy the owner has.
        let duchies = owned.iter().filter(|&(k, _)| s.id(k) == id::DUCHY).map(|(_, n)| i16::from(n)).sum::<i16>();
        // Pasture: a point per Estate the owner has.
        let estates = owned.iter().filter(|&(k, _)| s.id(k) == id::ESTATE).map(|(_, n)| i16::from(n)).sum::<i16>();
        let other = |c: CardId| match c {
            c if c == id::PASTURE => estates,
            c if c == id::VINEYARD => (actions / 3) as i16,
            c if c == id::FAIRGROUNDS => grounds,
            c if c == id::DUKE => duchies,
            id::HUMBLE_CASTLE => castles,
            id::KINGS_CASTLE => 2 * castles,
            c => value(c, owned.total()),
        };
        let cards: i16 = owned.iter().map(|(k, n)| other(s.id(k)) * n as i16).sum();
        let misery = match (s.holds_state(p, StateCard::Miserable), s.holds_state(p, StateCard::TwiceMiserable)) {
            (_, true) => -4,
            (true, false) => -2,
            (false, false) => 0,
        };
        // Distant Lands scores only on the mat (Dominion-Adventures-Rules p.11).
        let far = s.slot_of(id::DISTANT_LANDS).map_or(0, |k| i16::from(s.count(Loc::Tavern(p), k)));
        cards + 4 * far + s.tokens[p.index()].vp + misery + landmarks::points(s, p)
    })
}

/// Every card `p` has, counted zone by zone apart from `Zones::owned`: the player's zones, and
/// the card under the player's Estate token, read from the token (`docs/rules/cards/adventures.md`,
/// Inheritance: it is the player's card at the end of the game).
fn cards_of(s: &State, p: Player) -> Counts {
    let zones = [Loc::Hand(p), Loc::Deck(p), Loc::Discard(p), Loc::InPlay(p), Loc::Tavern(p), Loc::Aside(p)];
    let mut c = Counts::default();
    for k in s.kinds.slots() {
        let n: u8 = zones
            .iter()
            .chain(&[Loc::PossessedTrash(p), Loc::IslandMat(p), Loc::VillageMat(p), Loc::Stranded(p)])
            .map(|&at| s.count(at, k))
            .sum();
        let waits = |w: &&crate::zones::Waiting| w.group.owner() == p && w.card.card().is_some_and(|(c, _)| c == k);
        c = c.with(k, n + s.zones.waiting.as_slice().iter().filter(waits).count() as u8);
    }
    if let Heir::Bought(Some(k)) = s.inherited(p) {
        c = c.with(k, c.get(k) + 1);
    }
    c
}

/// What one game found.
struct Game {
    steps: u64,
    decisions: u64,
    capped: bool,
    failure: Option<(Failure, String)>,
    plays: BTreeMap<CardId, u64>,
    kinds: BTreeMap<String, u64>,
    reserve: Reserve,
    resolving: Resolving,
    misfits: Misfits,
    overlords: Overlords,
    ways: Ways,
    traits: TraitRecord,
    trashes: TrashRecord,
    prosperity: ProsperityRecord,
    tokens: TokenRecord,
    owed: OwedRecord,
    menagerie: menagerie::MenagerieRecord,
    moving: menagerie::MovingWays,
    counted: CountRecord,
    adventures: AdventureRecord,
    names: NameRecord,
    counts: TurnCounts,
    druid: Option<DruidRecord>,
    empires: Option<EmpiresRecord>,
    debts: DebtRecord,
    engineer: EngineerRecord,
    hexes: Option<HexRecord>,
    nocturne: Option<nocturne::NocturneRecord>,
    beside: Beside,
    way_gifts: WayRecord,
    mats: Option<MatRecord>,
    groups: Option<GroupRecord>,
    columns: Option<ColumnRecord>,
    knights: Option<knights::KnightRecord>,
    triggers: Option<TriggerRecord>,
    listeners: Option<ListenerRecord>,
    lasting: Option<LastingRecord>,
    again: Option<AgainRecord>,
    moved: Option<MovedRecord>,
    moved_b: Option<MovedBRecord>,
    owned: Option<OwnedRecord>,
    favors: Option<FavorRecord>,
    prophecy: Option<ProphecyRecord>,
    villages: villages::VillageRecord,
    allies: Option<AlliesRecord>,
    rest: Option<rest_of_turn::RestRecord>,
    tallies: Tallies,
    /// Inheritance bought by each player, counted from the choices.
    inherited: [u64; Player::COUNT],
    /// The last turn an Expedition was bought in, and how many were, from the choices.
    expeditions: (u16, u8),
    looks: looks::LooksRecord,
    /// `see_trash_to_gain`.
    trashed_potion: bool,
    end: Option<State>,
    measure: Measure,
    bounds: Bounds,
    totals: Counts,
    cards: usize,
    checks: Checks,
    /// Test only: the path of the game so far (`fold_step`).
    #[cfg(test)]
    path: std::collections::hash_map::DefaultHasher,
    /// Test only: a 64-bit digest of the whole path of the game (`fold_step`) and of its end: the
    /// engine's result (each player's points, the winner or a tie, the turn count), whether the
    /// turn cap ended it, and the last turn's number.
    #[cfg(test)]
    digest: u64,
}

/// Test only: folds one step of a game into its digest: the decision, the choice, the number of
/// legal choices, and the public counts after the step (each player's hand, deck, discard, cards
/// in play and Tavern, the Supply, the trash, the turn's number, actions, buys and coins, the
/// stack and the pending entries). No record of the in-play table enters it, so a rule that
/// settles records differently must leave it as it was.
#[cfg(test)]
fn fold_step(h: &mut std::collections::hash_map::DefaultHasher, d: Decision, c: Choice, legal: usize, s: &State) {
    use std::hash::Hash;
    (d.actor.index(), d.subject.index(), d.kind, c, legal).hash(h);
    for p in [Player::P0, Player::P1] {
        for at in [Loc::Hand(p), Loc::Deck(p), Loc::Discard(p), Loc::InPlay(p), Loc::Tavern(p)] {
            s.size(at).hash(h);
        }
    }
    let t = &s.turn;
    (s.size(Loc::Supply), s.size(Loc::Trash), t.number, t.actions, t.buys, t.coins, s.stack.len(), s.pending.len())
        .hash(h);
}

type Bounds = (usize, usize, usize);
type Found = Option<(Failure, String)>;

/// The checks a game runs: after every step, on the plays of every step, and at the end. `run`
/// uses `CHECKS`; a test passes failing ones to show that `run` calls each and counts what it
/// reports.
#[derive(Clone, Copy)]
struct Checks {
    step: fn(&State, &Counts, Bounds) -> Found,
    plays: fn(&State, &State, &BTreeMap<CardId, u64>) -> Found,
    end: fn(&State, &Measure, usize) -> Found,
    /// The card every game's kingdom holds (`random_kingdom_with`), where a test names one.
    holds: Option<&'static str>,
    /// Test only: each game settles every record the rule allows at every entry into play.
    #[cfg(test)]
    eager: bool,
}

const CHECKS: Checks = Checks {
    step: check,
    plays: plays_match,
    end: check_end,
    holds: None,
    #[cfg(test)]
    eager: false,
};

/// The name of a decision kind in the report: the phase or the card that asks, and the pause's
/// position in its frame list.
fn kind_name(d: Decision) -> String {
    match d.kind.asker {
        Asker::Turn(phase) => format!("{phase:?}/{}", d.kind.step),
        Asker::Card(c) => format!("{}/{}", c.name(), d.kind.step),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Failure {
    Census,
    Invariant,
}

/// The checks after every step: the census against the setup totals, the zone invariants, the
/// stack bound, no pending effect past its bound, no selection marks except the subject's of a
/// set pick in progress, and a decision with a legal choice.
fn check(s: &State, totals: &Counts, bounds: Bounds) -> Found {
    if s.zones.census() != *totals {
        return Some((Failure::Census, "the census differs from the setup totals".to_string()));
    }
    let picking = s.stack.last().filter(|f| f.is_pick()).and_then(|f| f.asking(s)).map(|a| a.subject);
    let broken = s.zones.violation().or_else(|| {
        let (stack_bound, pending_bound, _) = bounds;
        if s.stack.len() > stack_bound {
            Some(format!("stack {} past its bound {stack_bound}", s.stack.len()))
        } else if s.pending.len() > pending_bound {
            Some(format!("{} pending entries past the bound {pending_bound}", s.pending.len()))
        } else if [Player::P0, Player::P1].iter().any(|&p| s.zones.selected(p).total() > 0 && picking != Some(p)) {
            Some("a selection outlived its pick".to_string())
        } else if s.decision().is_some() && s.legal().is_empty() {
            Some("a decision with no legal choice".to_string())
        } else {
            None
        }
    });
    broken.map(|e| (Failure::Invariant, e))
}

/// The checks at the end of a game: every card of the census is one player's, in the Supply,
/// in the trash, or Way of the Mouse's card set aside for the game with no owner, counted once; the engine's points against a recount from the cards; the
/// pinned in-play records measured against their bound; and no set pick of the game closed
/// below its effective minimum (counted when the set closed, `Steps::closed_set`). The recount
/// reads the players' cards zone by zone and from the Estate tokens (`cards_of`), and those are
/// compared with `Zones::owned`, which scoring reads; the census reads every zone on its own.
fn check_end(s: &State, measure: &Measure, pinned_bound: usize) -> Found {
    let owned: u16 = [Player::P0, Player::P1].map(|p| s.zones.owned(p).total()).iter().sum();
    // The census has every card a shuffled pile can hold, more than the pile has (`Loc::Supply`'s size).
    let supply: u16 = s.kinds.slots().map(|k| u16::from(s.count(Loc::Supply, k))).sum();
    let (trash, census) = (s.size(Loc::Trash), s.zones.census().total());
    let mouse = s.landscapes.mouse.map_or(0, |m| u16::from(s.zones.unowned_aside().get(m)));
    if owned + supply + trash + mouse != census || mouse != u16::from(s.landscapes.mouse.is_some()) {
        let e = format!(
            "the players own {owned} cards, the Supply holds {supply}, the trash {trash} and the Mouse's place \
             {mouse}, the census {census}"
        );
        return Some((Failure::Invariant, e));
    }
    if let Some(p) = [Player::P0, Player::P1].into_iter().find(|&p| cards_of(s, p) != s.zones.owned(p)) {
        return Some((Failure::Invariant, format!("{p:?}'s cards counted apart differ from the engine's")));
    }
    let recounted = s.status().over().map(|r| r.vp).filter(|&vp| vp != recount(s));
    if let Some(vp) = recounted {
        return Some((Failure::Invariant, format!("result {vp:?}, recount {:?}", recount(s))));
    }
    if let Some(e) = landmarks::obelisk_violation(s) {
        return Some((Failure::Invariant, e));
    }
    if measure.short_sets > 0 {
        return Some((Failure::Invariant, format!("{} set picks closed below their minimum", measure.short_sets)));
    }
    (measure.pinned > pinned_bound)
        .then(|| (Failure::Invariant, format!("{} pinned records past the bound {pinned_bound}", measure.pinned)))
}

impl Game {
    /// The trash record's difference from `s`, with the tokens the other records owe.
    fn trash_differs(&self, s: &State) -> Option<String> {
        let (empires, prosperity) = (self.empires.as_ref().map_or([0; 2], |r| r.tokens), self.prosperity.tokens);
        let listeners = self.listeners.as_ref().map_or([0; 2], |r| r.tokens);
        let columns = self.columns.as_ref().map_or([0; 2], |r| r.tokens);
        let rest = self.rest.map_or([0; 2], |r| r.tokens);
        self.trashes.differs(s, [0, 1].map(|p| empires[p] + prosperity[p] + listeners[p] + columns[p] + rest[p]))
    }

    /// The records of a game at its first state `s`, which is checked.
    fn of(s: &State, bounds: Bounds, checks: Checks) -> Game {
        let totals = s.zones.census();
        Game {
            steps: 0,
            decisions: 0,
            capped: false,
            failure: (checks.step)(s, &totals, bounds).or_else(|| check_start(s)),
            plays: BTreeMap::new(),
            kinds: BTreeMap::new(),
            reserve: Reserve::default(),
            resolving: Resolving::default(),
            misfits: Misfits::default(),
            overlords: Overlords::default(),
            ways: Ways { games: u64::from(s.has_way()), ..Ways::default() },
            traits: TraitRecord::default(),
            trashes: TrashRecord { before: s.size(Loc::Trash).into(), ..TrashRecord::default() },
            prosperity: ProsperityRecord::default(),
            tokens: TokenRecord::of(s),
            owed: OwedRecord::of(s),
            way_gifts: WayRecord::default(),
            menagerie: menagerie::MenagerieRecord::of(s),
            moving: menagerie::MovingWays::default(),
            counted: CountRecord::default(),
            adventures: AdventureRecord::default(),
            names: NameRecord::default(),
            counts: TurnCounts::default(),
            druid: DruidRecord::of(s),
            empires: EmpiresRecord::of(s),
            debts: DebtRecord::of(s),
            engineer: EngineerRecord::default(),
            hexes: HexRecord::of(s),
            nocturne: nocturne::NocturneRecord::of(s),
            beside: Beside::default(),
            mats: MatRecord::of(s),
            groups: GroupRecord::of(s),
            columns: ColumnRecord::of(s),
            knights: knights::KnightRecord::of(s),
            triggers: TriggerRecord::of(s),
            listeners: ListenerRecord::of(s),
            lasting: LastingRecord::of(s),
            again: AgainRecord::of(s),
            moved: MovedRecord::of(s),
            moved_b: MovedBRecord::of(s),
            owned: OwnedRecord::of(s),
            favors: FavorRecord::of(s),
            prophecy: ProphecyRecord::of(s),
            villages: Default::default(),
            allies: AlliesRecord::of(s),
            rest: rest_of_turn::RestRecord::of(s),
            tallies: Tallies::default(),
            inherited: [0; Player::COUNT],
            expeditions: (0, 0),
            looks: looks::LooksRecord::default(),
            trashed_potion: false,
            end: None,
            measure: Measure::default(),
            bounds,
            cards: totals.total() as usize,
            totals,
            checks,
            #[cfg(test)]
            path: std::collections::hash_map::DefaultHasher::new(),
            #[cfg(test)]
            digest: 0,
        }
    }

    /// Takes the agent's choice `c` in `s` and checks the step.
    fn step(&mut self, s: &mut State, c: Choice, chance: &mut Capped, steps: &mut Steps) {
        let d = s.decision().expect("a decision to answer");
        let potion = potion_offered(d, &s.legal(), self.trashed_potion);
        let offered = self.names.offered(s, d, &s.legal());
        let offered = offered.or_else(|| self.columns.as_ref().and_then(|r| r.offered(d, &s.legal())));
        let offered = offered.or_else(|| EngineerRecord::offered(s, d, &s.legal()));
        let legal = s.legal().len();
        let named = s.named(c);
        let mut plays = BTreeMap::new();
        let mut call = None;
        // A token move plays nothing and asks the same decision again: no oracle sees it.
        if c.is_token_move(d.kind) && c != Choice::PAY_DEBT {
            self.owed.spent_a_token(s.turn.number, c);
        }
        if !c.is_token_move(d.kind) {
            plays_of(s, d, c, &mut plays);
            self.resolving.at_turn(s.turn.number);
            call = self.resolving.see(Some(s), d, c);
            if let Some(Call::Replays(r)) = call {
                played(s, s.turn.player, r.card, 1, &mut plays);
            }
            self.traits.see(s, d, c);
            self.reserve.see(s, d, c, call);
            self.misfits.see(s, d, c);
            self.trashes.see(s.turn.kind, d, c);
            self.trashes.see_hand(s, d, c);
            if (d.kind.asker, d.kind.step, c) == (Asker::Card(id::SNAKE_WITCH), 1, Choice::Mode(0)) {
                if let Some(k) = s.slot_of(id::SNAKE_WITCH) {
                    self.traits.sent_back(s, k);
                }
            }
            see_trash_to_gain(d, c, &mut self.trashed_potion);
            self.names.see(d, named);
            self.prosperity.see(d, c, named);
            self.owed.see(s, (s.turn.kind, s.turn.number, s.turn.player), s.deciding_play(), d, c);
            self.counts.see(s, c);
            self.menagerie.see(s, s.turn.kind, d, c, named);
            if let Some((owner, card)) = self.moving.see(s, d, c, named) {
                self.menagerie.sent_back(s, card);
                self.traits.sent_back(s, card);
                if let Some(r) = &mut self.druid {
                    r.sent_back(s, card);
                }
                self.resolving.left();
                if let Some(r) = &mut self.mats {
                    r.sent_back(s, owner, card);
                }
            }
            self.counted.see(d, c, named);
            (self.counted.again, self.counted.mate_stopped) = (Vec::new(), false);
            self.counted.gaining = self.counted.enlarged;
            if let Some(r) = &mut self.empires {
                r.see(d, named);
            }
            if let Some(r) = &mut self.druid {
                r.see(Some(s), &self.trashes, d, c);
            }
            if let Some(r) = &mut self.hexes {
                r.see(s, d, c);
            }
            if let Some(r) = &mut self.nocturne {
                r.see(Some(s), d, c);
            }
            self.beside.see(s, d, c);
            if let Some(r) = &mut self.mats {
                r.see(s.deciding_play(), d, c);
            }
            if let Some(r) = &mut self.triggers {
                r.see(Some(s), d, c);
            }
            if let Some(r) = &mut self.listeners {
                r.see(s, d, c, named);
            }
            if let Some(r) = &mut self.lasting {
                r.see(s.deciding_play(), d, c);
            }
            if let Some(r) = &mut self.groups {
                r.see(s.deciding_play(), d, c);
            }
            if let Some(r) = &mut self.moved {
                r.see(s, d, c);
            }
            if let Some(r) = &mut self.moved_b {
                r.see(s, d, c);
            }
            self.tokens.paid(d, c);
            if let Some(r) = &mut self.favors {
                r.see(d, c);
            }
            if let Some(r) = &mut self.prophecy {
                r.see(d, c, s.turn.number);
            }
            if let Some(r) = &mut self.owned {
                r.see(d, c);
            }
            self.villages.see(s, d, c, named);
            self.engineer.see(d, c);
            if let Some(r) = &mut self.rest {
                r.see(s, d, c);
            }
        } else if let Some(r) = &mut self.moved {
            r.token(s, c);
        }
        let again_offered = self.again.as_ref().and_then(|r| r.offers(s, d, &s.legal()));
        let allies_offered = self.allies.as_ref().and_then(|r| r.offers(s, d, &s.legal()));
        if let (Some(r), false) = (&mut self.allies, c.is_token_move(d.kind)) {
            r.see(d, c);
        }
        self.overlords.see(s, d, c, call);
        self.ways.see(s, d, c);
        self.way_gifts.see(s, d, c);
        self.way_gifts.brought(s, d, c);
        if d.kind.asker == Asker::Turn(Phase::Buy) && c == Choice::Card(id::INHERITANCE) {
            self.inherited[d.subject.index()] += 1;
        }
        if d.kind.asker == Asker::Turn(Phase::Buy) && c == Choice::Card(id::EXPEDITION) {
            let n = if self.expeditions.0 == s.turn.number { self.expeditions.1 } else { 0 };
            self.expeditions = (s.turn.number, n + 1);
        }
        let before = *s;
        let window = !self.owed.due.is_empty();
        let actions = self.counts.actions_after(s, d, c);
        let judged = self.tallies.judges(s, d, c);
        // The log keeps the moves only in the games where a record reads them: they cost time. In all
        // of the game's steps or in none: `Beside` follows what one step leaves open into the next.
        let records = self.druid.is_some()
            || self.hexes.is_some()
            || self.nocturne.is_some()
            || self.empires.is_some()
            || self.mats.is_some()
            || self.groups.is_some()
            || self.columns.is_some()
            || self.knights.is_some()
            || self.triggers.is_some()
            || self.listeners.is_some()
            || self.lasting.is_some()
            || self.again.is_some()
            || self.moved.is_some()
            || self.moved_b.is_some()
            || self.owned.is_some()
            || self.favors.is_some()
            || self.prophecy.is_some()
            || self.allies.is_some()
            || self.rest.is_some()
            || villages::VillageRecord::reads_moves(s);
        let dark = [id::SAGE, id::WANDERING_MINSTREL, id::STOREROOM, id::POOR_HOUSE];
        let dark = dark.iter().any(|&c| s.slot_of(c).is_some());
        let moves = records
            || OwedRecord::reads_moves(s)
            || NameRecord::reads_moves(s)
            || ProsperityRecord::reads_moves(s)
            || TokenRecord::reads_moves(s)
            || Tallies::reads_moves(s)
            || events::reads_moves(s)
            || looks::reads_moves(s)
            || [id::FORUM, id::POSSESSION, id::PRIEST].iter().any(|&c| s.slot_of(c).is_some())
            || dark;
        let journal = if moves { Journal::default() } else { Journal::of_plays() };
        let mut watched = Watched { inner: *chance, journal };
        s.step_with(c, &mut watched, steps).expect("a choice from the legal list");
        *chance = watched.inner;
        let log = watched.journal.in_order_seen_by(Player::P0);
        let latest = watched.journal.latest_turn_seen_by(Player::P0);
        let began = s.turn.number != before.turn.number;
        let own = log.len() - if began { latest.len() } else { 0 };
        let other = replaced(&before, s, (d, c), (&log, own));
        let autos = steps.take_auto();
        let looked_taken = std::iter::once((d, c))
            .chain(autos.iter().map(|a| (a.decision, a.choice)))
            .filter(|&(d, c)| matches!(c, Choice::Card(_)) && (d.kind.asker, d.kind.step) == (Asker::Card(id::RAZE), 3))
            .count() as u16;
        self.tokens.read(&before, s, d, c, &log, other, &mut self.trashes, looked_taken);
        self.tokens.starts(&before, s, &log, &self.owed);
        self.way_gifts.token = self.tokens.at_cleanup;
        if let Some(r) = &mut self.druid {
            r.token = self.tokens.at_cleanup;
        }
        autos.iter().for_each(|a| self.beside.picked(a.decision, a.choice, a.number));
        let (rest, beside) = match self.beside.read(&before, s, &log, latest.len()) {
            Ok(rest) => (rest, None),
            Err(e) => (None, Some(e)),
        };
        // The log without what `Beside` reads, and how much of it came before
        // the turn that began in the step, if one did.
        let (plain, plain_own) = rest.as_ref().map_or((&log[..], own), |(rest, own)| (&rest[..], *own));
        let plain_other = replaced(&before, s, (d, c), (plain, plain_own));
        self.way_gifts.beside(s, &self.beside);
        let mut galleria = 0;
        let mut rest = None;
        if let Some(r) = &mut self.rest {
            galleria = r.landed_buys(&before, s, &log);
            rest = r.differs(&before, s, d, c, &log);
        }
        self.way_gifts.landed(&before, galleria);
        // The records from here on count a card's Actions and Buys: Conclave's and Great Leader's
        // Actions and Forum's and Galleria's Buys, when they came in the step, are counted as there before it.
        let before = {
            let mut raised = before;
            raised.turn.actions += self.beside.landed;
            raised.turn.buys += self.beside.landed_buys + galleria;
            // The next hand by the Outpost and the Expeditions of the turn, not by the engine's count.
            if has_landscape(&raised, id::EXPEDITION) {
                let usual = if raised.turn.has(Flag::OutpostPlayed) { 3 } else { 5 };
                let (turn, n) = self.expeditions;
                raised.turn.cleanup_draw = usual + if turn == raised.turn.number { 2 * n } else { 0 };
            }
            raised
        };
        let actions = actions.map(|n| n + self.beside.landed);
        let gave = villages::gave(&before, s, (d, c), &log);
        let hits = steps.take_hits();
        self.trashes.owe(&hits);
        let mut unshown = None;
        if call == Some(Call::Unknown) {
            match replayed(&log) {
                Some(card) => played(&before, before.turn.player, card, 1, &mut plays),
                None => unshown = Some("the log shows no play again by the Royal Carriage called".to_string()),
            }
        }
        let mut asks = Vec::new();
        // A choice with one legal answer is made by the run loop inside the step: Band of
        // Misfits' choice of a pile has no Stop, so the play it starts is counted from it here.
        let looks = self.looks.stepped(&before, s, d, c, &autos, (&log, &self.beside.causes));
        let mut wrong = self.adventures.see(d, c, named);
        for a in autos {
            self.counted.auto(a.decision, a.choice, a.card);
            self.tokens.auto(&a);
            plays_of(s, a.decision, a.choice, &mut plays);
            self.traits.see(s, a.decision, a.choice);
            self.trashes.see(a.turn, a.decision, a.choice);
            see_trash_to_gain(a.decision, a.choice, &mut self.trashed_potion);
            self.prosperity.see(a.decision, a.choice, a.card);
            if let Some(r) = &mut self.druid {
                r.see(None, &self.trashes, a.decision, a.choice);
            }
            if let Some(r) = &mut self.mats {
                r.see(a.play, a.decision, a.choice);
            }
            if let Some(r) = &mut self.triggers {
                r.see(None, a.decision, a.choice);
            }
            if let Some(r) = &mut self.nocturne {
                r.see(None, a.decision, a.choice);
            }
            if let Some(r) = &mut self.listeners {
                r.see(&before, a.decision, a.choice, a.card);
            }
            self.tokens.paid(a.decision, a.choice);
            if let Some(r) = &mut self.favors {
                r.see(a.decision, a.choice);
            }
            if let Some(r) = &mut self.prophecy {
                r.see(a.decision, a.choice, a.number);
            }
            if let Some(r) = &mut self.lasting {
                r.see(a.play, a.decision, a.choice);
            }
            if let Some(r) = &mut self.groups {
                r.see(a.play, a.decision, a.choice);
            }
            if let Some(r) = &mut self.again {
                r.auto(a.decision, a.choice);
            }
            if let Some(r) = &mut self.owned {
                r.see(a.decision, a.choice);
            }
            self.villages.see(&before, a.decision, a.choice, a.card);
            if let Some(r) = &mut self.rest {
                r.see(&before, a.decision, a.choice);
            }
            self.engineer.see(a.decision, a.choice);
            self.resolving.see(None, a.decision, a.choice);
            if let Some(r) = &mut self.allies {
                r.see(a.decision, a.choice);
            }
            self.way_gifts.brought(&before, a.decision, a.choice);
            self.misfits.count(a.turn, a.play, a.decision, a.choice);
            self.names.see(a.decision, a.card);
            if names::shop_asks(a.decision) && a.number == before.turn.number {
                asks.push(a.plays);
            }
            self.owed.see(s, (a.turn, a.number, a.player), a.play, a.decision, a.choice);
            self.menagerie.see(s, a.turn, a.decision, a.choice, a.card);
            self.moving.answered(a.decision, a.choice, a.card);
            wrong = wrong.or_else(|| self.adventures.see(a.decision, a.choice, a.card));
            if let Some(r) = &mut self.empires {
                r.see(a.decision, a.card);
            }
            self.overlords.count(a.turn, a.decision, a.choice);
            #[cfg(test)]
            fold_step(&mut self.path, a.decision, a.choice, 1, s);
        }
        #[cfg(test)]
        fold_step(&mut self.path, d, c, legal, s);
        self.overlords.stepped(&before, s);
        self.steps += 1;
        self.decisions += (legal >= 2) as u64;
        *self.kinds.entry(kind_name(d)).or_default() += 1;
        self.owed.read(s, call.is_some(), &log, other);
        self.counts.read(s, &log);
        let counted = self.counts.differs(s, before.turn.number, actions);
        let tallied = self.tallies.differs(judged, &before, s, d, c, (&log, other), &self.beside.causes);
        let turns = steps.take_started();
        let owed = turns.iter().find_map(|t| self.owed.started(s, t));
        let owed = owed.or_else(|| self.groups.as_mut().and_then(|r| r.differs(s, &log, &turns)));
        let owed = owed.or_else(|| self.columns.as_mut().and_then(|r| r.differs(&before, s, &log)));
        let owed = owed
            .or_else(|| self.knights.as_mut().and_then(|r| r.differs(&before, s, &hits, (&log, &self.beside.causes))));
        let owed = owed.or_else(|| knights::ruins_differ(&before, s, &hits, &log));
        if let Some(r) = &mut self.knights {
            self.trashes.lost_knights(before.turn.kind, r.take_gone());
        }
        let owed = owed.or_else(|| {
            steps.take_opened().iter().find_map(|(n, has)| {
                // A step can close the window and end the turn, and run through the next one whole, in
                // which nobody chooses anything. What the possessor of the turn received changes nothing
                // its player has.
                let (fates, forums, player): (&[_], _, _) = if *n == s.turn.number {
                    (&self.beside.of_turn, self.beside.forum_of_turn, s.turn.player)
                } else if *n == before.turn.number {
                    (&self.beside.of_last_turn, self.beside.forum_of_last_turn, before.turn.player)
                } else {
                    (&[], 0, s.turn.player)
                };
                let of = |&(p, added): &(Player, Added)| if p == player { added } else { Added::default() };
                let fates = fates.iter().map(of).collect::<Vec<_>>();
                self.owed.opened(*n, has, &fates, forums)
            })
        });
        if s.decision().is_some_and(names::shop_asks) && s.turn.number == before.turn.number {
            asks.push(s.turn.played.total());
        }
        let started = before.turn.played.total();
        asks.iter_mut().for_each(|n| *n = n.saturating_sub(started));
        let names = offered
            .or_else(|| self.names.differs(&before, s, d, (plain, plain_other), &self.beside.rest_causes, &asks));
        self.adventures.beside = self.beside.gained_beside(id::SILVER, &[]).into();
        self.failure = (self.checks.step)(s, &self.totals, self.bounds)
            .or_else(|| (self.checks.plays)(s, &before, &plays))
            .or_else(|| possessed_cards_lost(&before, s, &log).map(|e| (Failure::Invariant, e)))
            .or_else(|| {
                let added = wrong.or_else(|| self.adventures.step(&before, s, d, c, &plays, window));
                let found = beside
                    .or(names)
                    .or(unshown)
                    .or(owed)
                    .or(added)
                    .or(counted)
                    .or(tallied)
                    .or_else(|| stone_coins(&before, s, d, c))
                    .or_else(|| forum_buys(&before, s, d, c, &log, &self.beside))
                    .or_else(|| self.engineer.differs(&before, s, &log))
                    .or(potion);
                let found = found.or_else(|| potion_money(&before, s, d, c));
                let found = found.or_else(|| self.counted.differs(&before, s, d, c, plain, gave));
                found.map(|e| (Failure::Invariant, e))
            });
        // After the answers the run loop gave itself: Change's gain may be one.
        if let Some(r) = &mut self.rest {
            let controller = usize::from(before.turn.kind == TurnKind::Possessed) ^ before.turn.player.index();
            self.debts.0[controller] += r.take_debt();
        }
        if let Some(e) = rest {
            self.failure.get_or_insert((Failure::Invariant, e));
        }
        let debt = self.debts.differs(&before, s, d, c, &log);
        if self.failure.is_none() {
            self.failure = debt.map(|e| (Failure::Invariant, e));
        }
        if let Some(r) = &mut self.nocturne {
            for (i, n) in r.trashes(&before, &log).into_iter().enumerate() {
                self.trashes.by[i] += n;
                let possessed = before.turn.kind == TurnKind::Possessed && before.turn.player.index() == i;
                self.trashes.possessed += if possessed { n } else { 0 };
            }
        }
        if let Some(r) = &mut self.again {
            let wrong = again_offered.or_else(|| r.differs(&before, s, (d, c), (&log, own), other));
            self.failure = self.failure.take().or(wrong.map(|e| (Failure::Invariant, e)));
            self.trashes.see_procession(&before, &r.trashed);
            self.way_gifts.trashed(&r.trashed);
        }
        if let Some(e) = self.nocturne.as_mut().and_then(|r| r.differs(&before, s, (&log, other))) {
            self.failure.get_or_insert((Failure::Invariant, e));
        }
        if let Some(r) = &mut self.hexes {
            let wrong = match r.trashes(&before, d, &log, own, self.beside.trashed) {
                Ok(trashed) => {
                    trashed.into_iter().for_each(|(p, n)| self.trashes.by[p.index()] += n);
                    r.differs(&before, s, (&log, &self.beside.under), &latest)
                }
                Err(e) => Some(e),
            };
            self.failure = self.failure.take().or(wrong.map(|e| (Failure::Invariant, e)));
        }
        let rivers = self.beside.rivers[before.turn.player.index()];
        let kept = self.favors.as_ref().map_or(0, FavorRecord::kept);
        let gifts = rivers + 2 * self.way_gifts.squirrels + kept;
        // The River's Gift record allows for the cards Way of the Squirrel drew in the same turn.
        if let Some(r) = &mut self.druid {
            (r.squirrels, r.kept) = (self.way_gifts.squirrels, kept);
        }
        if self.failure.is_none() {
            self.failure = self
                .way_gifts
                .differs(&before, s, rivers + kept, coins_due(&before, gave))
                .map(|e| (Failure::Invariant, e));
        }
        if let Some(wrong) = self.moving.stepped(&before, s) {
            self.failure = self.failure.take().or(Some((Failure::Invariant, wrong)));
        }
        let gave_all = (gave, villages::priests_paid(&before, s, &log));
        let counted = self.menagerie.stepped(&before, s, d, c, plain, chooses_way(s).is_some(), &self.beside, gave_all);
        self.failure = self.failure.take().or_else(|| counted.map(|e| (Failure::Invariant, e)));
        self.failure = self.failure.take().or_else(|| looks.map(|e| (Failure::Invariant, e)));
        if self.failure.is_none() {
            let dark = forager_differs(&before, s, d, c)
                .or_else(|| dark_ages_differs(&before, s, d, c, plain))
                .or_else(|| counted_coins_differ(&before, s, d, c, plain));
            self.failure = dark.map(|e| (Failure::Invariant, e));
        }
        if let (None, Some(r)) = (&self.failure, &mut self.druid) {
            self.failure = r.differs(&before, s, &log, &self.trashes).map(|e| (Failure::Invariant, e));
        }
        if let Some(r) = &mut self.empires {
            let wrong = r.differs(&before, s, d, c, plain, plain_own, gave);
            if self.failure.is_none() && !c.is_token_move(d.kind) {
                self.failure = wrong.map(|e| (Failure::Invariant, e));
            }
        }
        if let Some(r) = &mut self.allies {
            let wrong = allies_offered.or_else(|| r.differs(&before, s, d, c, &log));
            self.failure = self.failure.take().or(wrong.map(|e| (Failure::Invariant, e)));
        }
        if let (None, Some(r)) = (&self.failure, &mut self.triggers) {
            let fired = steps.measured().unwrap_or_default();
            // A Watchtower asks in the window of a gain, before what the gained card does.
            let listened = before.slot_of(id::WATCHTOWER).is_some()
                || cursing(&before)
                || self.listeners.as_ref().is_some_and(|l| l.made_in(&before, &log));
            let acts = (&log[..], &self.beside.causes[..]);
            self.failure = r.differs(&before, s, acts, &fired, listened).map(|e| (Failure::Invariant, e));
        }
        if self.failure.is_none() {
            self.failure = self.villages.differs(&before, s, d, c, &log).map(|e| (Failure::Invariant, e));
        }
        let lasting = self.lasting.as_mut().and_then(|r| {
            // What a Hex or a Boon gives in a purchase (Plague's Curse) is not the purchase's.
            let wrong = r.differs(&before, s, (d, c), (plain, plain_own), &turns, &hits);
            if let Some(l) = &mut self.listeners {
                l.curses = r.curses();
            }
            wrong
        });
        self.failure = self.failure.take().or(lasting.map(|e| (Failure::Invariant, e)));
        if let (None, Some(r)) = (&self.failure, &mut self.listeners) {
            self.failure = r.differs(&before, s, (&log, plain), &self.beside).map(|e| (Failure::Invariant, e));
        }
        if let (None, Some(r)) = (&self.failure, &mut self.moved) {
            let logs = [log.clone(), watched.journal.in_order_seen_by(Player::P1)];
            self.failure = r.differs(&before, s, d, &logs).map(|e| (Failure::Invariant, e));
        }
        if let (None, Some(r)) = (&self.failure, &mut self.moved_b) {
            self.failure = r.differs(&before, s, &log).map(|e| (Failure::Invariant, e));
        }
        if let (None, Some(r)) = (&self.failure, &mut self.owned) {
            let token = self.tokens.at_cleanup;
            let step = owned::Step { before: &before, s, d, c, log: &log, own, token, gifts };
            self.failure = r.differs(&step).map(|e| (Failure::Invariant, e));
        }
        // After the last record that reads the cards kept (`gifts`).
        let favors = self.favors.as_mut().and_then(|r| r.differs((&before, s), d, c, &log, own));
        if let (None, Some(e)) = (&self.failure, favors) {
            self.failure = Some((Failure::Invariant, e));
        }
        let prophecy = self.prophecy.as_mut().and_then(|r| r.differs((&before, s), d, c, &log, (own, other)));
        if let (None, Some(e)) = (&self.failure, prophecy) {
            self.failure = Some((Failure::Invariant, e));
        }
        // A step that paid Debt can still play: the one choice it leaves is made inside it.
        if self.failure.is_none() {
            self.failure = self.prosperity.differs(&before, s, d, c, plain).map(|e| (Failure::Invariant, e));
        }
        if self.failure.is_none() {
            self.failure = self.tokens.differs(&before, s, gifts).map(|e| (Failure::Invariant, e));
        }
        if let (None, Some(r)) = (&self.failure, &mut self.mats) {
            let logs = [log, watched.journal.in_order_seen_by(Player::P1)];
            let wrong = r.differs(&before, s, &logs, &self.beside.causes, reckless_pile(s), &mut self.trashes);
            self.failure = wrong.map(|e| (Failure::Invariant, e));
        }
        for (c, n) in plays {
            *self.plays.entry(c).or_default() += n;
        }
    }
}

/// Plays game `g` of `cfg`'s run; `watch` sees each state, the choice about to be taken in it
/// and the generator, before the step.
fn play_one(cfg: &Config, g: u64, checks: Checks, watch: &mut dyn FnMut(&State, Choice, &Capped)) -> Game {
    let (chance_seed, agent_seed) = seeds(cfg.seed, g);
    let mut chance = Capped::for_turns(chance_seed, cfg.turn_cap);
    let mut agent = Rng::new(agent_seed);
    let kingdom = match checks.holds {
        Some(card) => random_kingdom_with(&mut agent, cfg.pool, card),
        None => random_kingdom_of(&mut agent, cfg.pool),
    };
    // The records read a play that Enchantress replaces from the answer that says so, as a Way's: the
    // answer is asked for and not given by the run loop inside the play's own step. So these games
    // never run the records over steps with `auto_single` on; that the engine then reaches the same
    // states is held by `lasting_scenes::enchantress::the_run_loop_s_own_answers_change_no_enchantress_game`.
    let replaces = kingdom.has(id::ENCHANTRESS);
    let rules = Rules { auto_single: g % 2 == 0 && !replaces };
    let bounds = (kingdom.stack_bound(), kingdom.waiting_effects_bound(), kingdom.pinned_bound());
    let mut s = kingdom.start(rules, &mut chance).expect("a kingdom of cards the run loop runs");
    #[cfg(test)]
    if checks.eager {
        s.zones.settle_eagerly();
    }
    let mut steps = Steps::measuring();
    let mut game = Game::of(&s, bounds, checks);
    while game.failure.is_none() {
        let Some(d) = s.decision() else { break };
        if s.turn.number > cfg.turn_cap {
            game.capped = true;
            break;
        }
        let c = choose(cfg.agent, d, &s.legal(), &mut agent);
        watch(&s, c, &chance);
        game.step(&mut s, c, &mut chance, &mut steps);
    }
    #[cfg(test)]
    {
        use std::hash::{Hash, Hasher};
        let over = s.status().over().map(|r| (r.vp, r.winner.map(Player::index), r.turns));
        (over, game.capped, s.turn.number).hash(&mut game.path);
        game.digest = game.path.finish();
    }
    game.measure = steps.measured().unwrap_or_default();
    if game.failure.is_none() {
        game.failure = (checks.end)(&s, &game.measure, bounds.2);
    }
    if game.failure.is_none() {
        let gone = game.mats.as_ref().map_or(0, |r| r.reckless_gone)
            + game.groups.as_ref().map_or(0, |r| r.reckless_gone)
            + game.trashes.reckless_gone(&s)
            + game.nocturne.as_ref().map_or(0, |r| r.reckless_gone)
            + game.tokens.reckless_gone
            + game.looks.reckless_gone;
        let e = game.traits.differs(&s, &game.measure, &game.plays, gone);
        game.failure = e.map(|e| (Failure::Invariant, e));
    }
    if game.failure.is_none() {
        game.failure = game.trash_differs(&s).map(|e| (Failure::Invariant, e));
    }
    if game.failure.is_none() && !ends_for_a_reason(&s) {
        let e = "the game ended with Provinces left and fewer than three empty Supply piles";
        game.failure = Some((Failure::Invariant, e.to_string()));
    }
    if game.failure.is_none() {
        let tokens = [Player::P0, Player::P1].map(|p| u64::from(s.inherited(p) != Heir::NotBought));
        if tokens != game.inherited {
            let e = format!("Inheritance bought {:?} times by each player, the tokens say {tokens:?}", game.inherited);
            game.failure = Some((Failure::Invariant, e));
        }
    }
    game.end = Some(s);
    game
}

/// Plays `cfg.games` games and checks every step, on `par::threads()` threads: the report is the
/// one a single thread would build.
pub fn run(cfg: &Config) -> Report {
    run_with(cfg, CHECKS, par::threads())
}

fn run_with(cfg: &Config, checks: Checks, threads: usize) -> Report {
    let ranges = par::ranges(cfg.games, threads);
    let mut r = Report { agent: Some(cfg.agent), ..Report::default() };
    for part in par::map(&ranges, threads, |range| run_range(cfg, checks, range)) {
        r.absorb(part);
    }
    r
}

fn run_range(cfg: &Config, checks: Checks, range: Range<u64>) -> Report {
    let mut r = Report { agent: Some(cfg.agent), ..Report::default() };
    for g in range {
        r.games += 1;
        let game = match catch_unwind(AssertUnwindSafe(|| play_one(cfg, g, checks, &mut |_, _, _| {}))) {
            Ok(game) => game,
            Err(e) => {
                r.panics += 1;
                let msg =
                    e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|m| m.to_string()));
                r.failed(g, format!("panic {}", msg.unwrap_or_default()));
                continue;
            }
        };
        r.steps += game.steps;
        r.decisions += game.decisions;
        r.capped += game.capped as u64;
        if let Some((kind, e)) = game.failure {
            match kind {
                Failure::Census => r.census_failures += 1,
                Failure::Invariant => r.invariant_failures += 1,
            }
            r.failed(g, e);
        }
        let reserve_played = game.plays.iter().any(|(&c, &n)| n > 0 && on_the_mat(c));
        r.reserve.absorb(&game.reserve, reserve_played);
        r.misfits.absorb(&game.misfits, game.plays.get(&id::BAND_OF_MISFITS).is_some_and(|&n| n > 0));
        r.overlords.absorb(&game.overlords, game.plays.get(&id::OVERLORD).is_some_and(|&n| n > 0));
        r.ways.absorb(&game.ways);
        if let Some(end) = game.end.as_ref().filter(|e| e.landscapes.ids.as_slice().contains(&id::INHERITANCE)) {
            let none = [Player::P0, Player::P1].iter().filter(|&&p| end.inherited(p) == Heir::Bought(None)).count();
            r.events.absorb(&Events {
                games: 1,
                bought: game.inherited.iter().sum(),
                no_card: none as u64,
                estate_plays: game.plays.get(&id::ESTATE).copied().unwrap_or(0),
            });
        }
        if let Some(end) = game.end.as_ref().filter(|e| !e.landscapes.traits.as_slice().is_empty()) {
            let has = |t: CardId| u64::from(end.landscapes.ids.as_slice().contains(&t));
            let (cheap, reckless) = (has(id::CHEAP), has(id::RECKLESS));
            r.traits.absorb(&Traits {
                games: 1,
                cheap,
                reckless,
                both: cheap * reckless,
                followed_again: game.measure.followed_again,
                returned: game.measure.returned,
            });
        }
        if let Some(end) = &game.end {
            r.landmarks.absorb(&Landmarks::of(end));
        }
        if game.end.as_ref().is_some_and(|e| has_landscape(e, id::TOMB)) {
            let TrashRecord { by, possessed, victims, .. } = game.trashes;
            r.tombs.absorb(&Tombs { games: 1, tokens: by.iter().sum(), possessed, victims });
        }
        if game.end.as_ref().is_some_and(|e| e.slot_of(id::POOKA).is_some()) {
            let cursed_golds = game.plays.get(&id::CURSED_GOLD).copied().unwrap_or(0);
            r.pookas.absorb(&Pookas { games: 1, trashed: game.trashes.pooka, cursed_golds });
        }
        if let Some(d) = &game.druid {
            r.druids.absorb(&d.counts);
        }
        if let Some(e) = &game.empires {
            let tokens = e.tokens.iter().sum::<i64>() as u64;
            r.empires.absorb(&Empires { tokens, ..e.counts });
        }
        if let Some(h) = &game.hexes {
            let over = game.end.as_ref().is_some_and(|s| s.status().over().is_some());
            let points = if over { h.held.iter().map(|h| u64::from(h.points().unsigned_abs())).sum() } else { 0 };
            r.werewolves.absorb(&Werewolves { points, ..h.counts });
        }
        if let Some(m) = &game.mats {
            r.mats.absorb(&m.counts);
        }
        if let Some(t) = &game.triggers {
            r.triggers.absorb(&t.counts);
        }
        if let Some(t) = &game.favors {
            r.favors.absorb(&t.counts);
        }
        if let Some(t) = &game.prophecy {
            r.prophecies.absorb(&t.counts);
        }
        if let Some(t) = &game.owned {
            r.owned.absorb(&t.counts);
        }
        if let Some(t) = &game.listeners {
            r.listeners.absorb(&t.counts);
        }
        if let Some(t) = &game.again {
            r.again.absorb(&t.counts);
        }
        if let Some(t) = &game.lasting {
            r.lasting.absorb(&t.counts);
        }
        if let Some(t) = &game.moved {
            r.moved.absorb(&t.counts);
        }
        if let Some(t) = &game.moved_b {
            r.moved_b.absorb(&t.counts);
        }
        for (c, n) in game.plays {
            *r.plays.entry(c).or_default() += n;
        }
        for (k, n) in game.kinds {
            *r.kinds.entry(k).or_default() += n;
        }
        if let Some(end) = &game.end {
            r.turns += end.turn.number as u64;
            match end.status().over().map(|o| o.winner) {
                Some(Some(p)) => r.wins[p.index()] += 1,
                Some(None) => r.ties += 1,
                None => {}
            }
        }
        for (n, x) in r.extra_turns.iter_mut().zip(game.measure.extra_turns) {
            *n += x as u64;
        }
        for (n, x) in r.extra_turns_not_taken.iter_mut().zip(game.measure.extra_turns_not_taken) {
            *n += x as u64;
        }
        let (m, x) = (&mut r.maxima, game.measure);
        m.stack = m.stack.max(x.stack);
        m.records = m.records.max(x.records);
        m.pinned = m.pinned.max(x.pinned);
        m.pending = m.pending.max(x.pending);
        m.deck = m.deck.max(x.deck);
        m.extra_turn_queue = m.extra_turn_queue.max(x.queue);
        m.cards = m.cards.max(game.cards);
        m.stack_bound = m.stack_bound.max(game.bounds.0);
        m.pending_bound = m.pending_bound.max(game.bounds.1);
        m.pinned_bound = m.pinned_bound.max(game.bounds.2);
    }
    r
}

#[derive(Clone, Debug, Default)]
pub struct ReplayReport {
    pub games: u64,
    /// Games whose replay from the seed and the recorded choices ended in a state equal to the
    /// original's.
    pub replays_equal: u64,
    /// Games in which, at a decision drawn at random, a copy stepped with the original's choice
    /// ended equal to the original stepped with it, and a copy stepped with another choice and
    /// played to its end left the original equal to a copy saved before.
    pub copies_independent: u64,
    pub first_failure: Option<String>,
}

impl ReplayReport {
    /// Adds the report of the games after this one's.
    fn absorb(&mut self, later: ReplayReport) {
        let ReplayReport { games, replays_equal, copies_independent, first_failure } = later;
        self.games += games;
        self.replays_equal += replays_equal;
        self.copies_independent += copies_independent;
        if self.first_failure.is_none() {
            self.first_failure = first_failure;
        }
    }
}

impl fmt::Display for ReplayReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "replay games={} replays_equal={} copies_independent={}",
            self.games, self.replays_equal, self.copies_independent
        )?;
        if let Some(e) = &self.first_failure {
            write!(f, "\nfirst_failure {e}")?;
        }
        Ok(())
    }
}

/// Plays a copy of `s` from its decision to the end or the turn cap: `first`, then uniform
/// choices.
fn play_copy(mut s: State, mut chance: Capped, first: Choice, rng: &mut Rng, turn_cap: u16) {
    s.step(first, &mut chance).expect("legal");
    while let Some(d) = s.decision() {
        if s.turn.number > turn_cap {
            break;
        }
        let legal = s.legal();
        s.step(choose(Agent::Uniform, d, &legal, rng), &mut chance).expect("legal");
    }
}

/// For each game: play it while recording the choices. At one decision drawn at random, step a
/// copy of the state and the chance source with the original's choice, and compare it with the
/// original after its own step; and play another copy to its end from another choice, then
/// compare the original with a copy saved before. Finally replay the seed and the choices and
/// compare the end states.
///
/// What it proves: a step is a function of the state and the chance source (no hidden global,
/// no dependence on iteration order), and a game is a function of its seed and its choices. It
/// does not prove that copies are independent: `State` is `Copy` and holds no reference, so
/// the comparison of the original with the copy saved before cannot fail in safe code.
pub fn replay_check(cfg: &Config) -> ReplayReport {
    replay_check_with(cfg, Fault::None, par::threads())
}

/// A fault a test plants in `replay_check_with` to show that it reports what it compares.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fault {
    None,
    /// The replay draws from another seed.
    Replay,
    /// The copy is stepped with another chance source.
    Step,
}

fn replay_check_with(cfg: &Config, fault: Fault, threads: usize) -> ReplayReport {
    let ranges = par::ranges(cfg.games, threads);
    let mut r = ReplayReport::default();
    for part in par::map(&ranges, threads, |range| replay_range(cfg, fault, range)) {
        r.absorb(part);
    }
    r
}

fn replay_range(cfg: &Config, fault: Fault, range: Range<u64>) -> ReplayReport {
    let mut r = ReplayReport::default();
    for g in range {
        r.games += 1;
        let (chance_seed, agent_seed) = seeds(cfg.seed, g);
        let mut agent = Rng::new(agent_seed);
        let kingdom = random_kingdom_of(&mut agent, cfg.pool);
        let rules = Rules { auto_single: g % 2 == 0 };
        let mut chance = Capped::for_turns(chance_seed, cfg.turn_cap);
        let mut s = kingdom.start(rules, &mut chance).expect("a kingdom of cards the run loop runs");
        let fork_at = agent.below(64) as u64;
        let mut choices = Vec::new();
        let mut independent = true;
        while let Some(d) = s.decision() {
            if s.turn.number > cfg.turn_cap {
                break;
            }
            let legal = s.legal();
            let c = choose(cfg.agent, d, &legal, &mut agent);
            let same = (choices.len() as u64 == fork_at).then(|| {
                let saved = s;
                let other = legal.as_slice().iter().copied().find(|&o| o != c).unwrap_or(c);
                play_copy(s, chance, other, &mut Rng::new(agent_seed ^ 1), cfg.turn_cap);
                independent &= s == saved;
                let (mut copy, mut copy_chance) = (s, chance);
                if fault == Fault::Step {
                    copy_chance = Capped::for_turns(chance_seed ^ 1, cfg.turn_cap);
                }
                copy.step(c, &mut copy_chance).expect("legal");
                (copy, copy_chance)
            });
            choices.push(c);
            s.step(c, &mut chance).expect("legal");
            if let Some(same) = same {
                independent &= (s, chance) == same;
            }
        }
        let replay_seed = if fault == Fault::Replay { chance_seed ^ 1 } else { chance_seed };
        let mut again_chance = Capped::for_turns(replay_seed, cfg.turn_cap);
        let mut again = kingdom.start(rules, &mut again_chance).expect("the same kingdom");
        for &c in &choices {
            if again.step(c, &mut again_chance).is_err() {
                break;
            }
        }
        if again == s {
            r.replays_equal += 1;
        } else {
            r.first_failure.get_or_insert_with(|| format!("game {g}: the replay ended in another state"));
        }
        if independent {
            r.copies_independent += 1;
        } else {
            r.first_failure.get_or_insert_with(|| format!("game {g}: a copy and the original parted"));
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Frame;
    use crate::ids::Slot;
    use crate::turn::{offers_debt, score, About, Window};

    /// A purchase that leaves the buyer's Debt as it was, and a purchase by a player in Debt.
    #[test]
    fn the_debt_record_fails_a_purchase_that_gives_no_debt() {
        let mut g = kit::Game::new(&["City Quarter"]);
        g.buy_phase(Player::P0, &[id::GOLD]);
        let d = g.s.decision().expect("the Buy decision");
        let bought = Choice::Card(id::CITY_QUARTER);
        let unpaid = DebtRecord::of(&g.s).differs(&g.s, &g.s, d, bought, &[]);
        assert!(unpaid.is_some_and(|w| w.contains("by the purchases")));
        g.set_debt(Player::P0, 1);
        let indebted = DebtRecord::of(&g.s).differs(&g.s, &g.s, d, Choice::Card(id::COPPER), &[]);
        assert!(indebted.is_some_and(|w| w.contains("holds Debt")));
    }

    /// The Gold step's log doctored: without the reveal the record fails, and a cut fails a
    /// discard too many and a draw before the last discard.
    #[test]
    fn the_empires_record_fails_a_wrong_legionary() {
        let mut g = kit::Game::new(&["Legionary"]);
        g.arrange(Player::P0, &[id::LEGIONARY, id::GOLD], &[], &[], &[]);
        g.action_phase();
        g.play(id::LEGIONARY);
        let d = g.s.decision().expect("the ask for the Gold");
        let mut record = EmpiresRecord::of(&g.s).expect("Legionary is in the kingdom");
        let silent = record.differs(&g.s, &g.s, d, Choice::Card(id::GOLD), &[], 0, 0);
        assert!(silent.is_some_and(|w| w.contains("showed no Gold")));
        let victim = Player::P1;
        let mut cut = Cut { victim, due: 3, discarded: 0, draws: 1, drawn: 0, outer: 0 };
        assert!(cut.see(victim, Verb::DiscardTogether, 2).is_none());
        assert!(cut.see(victim, Verb::Draw, 1).is_some_and(|w| w.contains("drew after 2 of 3")));
        assert!(cut.see(victim.other(), Verb::Draw, 1).is_none());
        assert_eq!((cut.discarded, cut.drawn), (2, 0));
    }

    /// The last mode is paying off Debt and nothing else (`Choice::PAY_DEBT`, Q-0021). Games of
    /// both agents over every accepted card, every decision returned: at each decision, as it is
    /// and with the turn's player given one Debt and at least one coin, the payment is listed
    /// exactly when `offers_debt` allows it and the decision has an answer of its own, and once.
    /// A decision whose own answers used the last mode would list it twice, or once where no
    /// payment is offered.
    #[test]
    fn the_last_mode_means_paying_off_debt_at_every_decision_kind() {
        let mut kinds = std::collections::BTreeSet::new();
        for (agent, seed) in [(Agent::Uniform, 31), (Agent::Greedy, 32)] {
            for g in 0..400 {
                let mut rng = Rng::new(seed * 1000 + g);
                let kingdom = random_kingdom_of(&mut rng, &KINGDOM_CARDS);
                let mut chance = Capped::for_turns(rng.below(1 << 30) as u64, 40);
                let mut s = kingdom.start(Rules { auto_single: false }, &mut chance).expect("a kingdom");
                while let Some(d) = s.decision() {
                    if s.turn.number > 40 {
                        break;
                    }
                    let mut indebted = s;
                    indebted.tokens[s.turn.player.index()].debt = 1;
                    indebted.turn.coins = indebted.turn.coins.max(1);
                    for v in [s, indebted] {
                        let legal = v.legal();
                        let pays = legal.as_slice().iter().filter(|&&c| c == Choice::PAY_DEBT).count();
                        let offered = offers_debt(&v, d.subject) && legal.len() > pays;
                        assert_eq!(pays, usize::from(offered), "{}: {:?}", kind_name(d), legal.as_slice());
                    }
                    kinds.insert(kind_name(d));
                    let c = choose(agent, d, &s.legal(), &mut rng);
                    s.step(c, &mut chance).expect("a legal choice");
                }
            }
        }
        println!("decision kinds walked: {}: {kinds:?}", kinds.len());
        for k in ["Action/0", "Action/1", "Treasure/0", "Buy/0", "Sentry/0", "Sentry/1", "Overlord/0"] {
            assert!(kinds.contains(k), "{k} not reached");
        }
    }

    /// A game of the base piles and Village at its first decision, its census as the setup
    /// totals, and its bounds.
    fn fixture() -> (State, Counts, Bounds) {
        let k = Kingdom::from_names(&["Village"], &[]).expect("runs");
        let s = k.start(Rules::default(), &mut Capped::test(3)).expect("setup");
        (s, s.zones.census(), (k.stack_bound(), k.waiting_effects_bound(), k.pinned_bound()))
    }

    fn slot(s: &State, c: CardId) -> Slot {
        s.slot_of(c).expect("in the game")
    }

    fn failed(f: Option<(Failure, String)>, kind: Failure, says: &str) {
        let (k, e) = f.unwrap_or_else(|| panic!("no failure reported; expected one that says {says:?}"));
        assert_eq!(k, kind, "{e}");
        assert!(e.contains(says), "{e:?} does not say {says:?}");
    }

    /// A short run of each agent in a debug build, every step checked: no panic, no broken
    /// census or invariant, and the stack within its bound. The CI check runs the release
    /// example over thousands of games. `cargo test -- --nocapture selfcheck` prints the reports.
    #[test]
    fn selfcheck_runs_clean_for_both_agents() {
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 50, seed: 7, agent, turn_cap: 400, pool: &KINGDOM_CARDS });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            let m = r.maxima;
            assert!(m.stack > 0 && m.records > 0 && m.pinned > 0 && m.deck > 0, "the maxima are measured: {r}");
            assert!(m.stack <= m.stack_bound, "{r}");
            assert!(r.games > r.capped, "{r}");
        }
    }

    /// Games of pool 35, about half with Inheritance: every step checked as above, the
    /// purchases each player made compared with the tokens, the plays of Estates and of the
    /// cards under the tokens compared with the engine's, and each player's cards counted with
    /// the card under the token at the end.
    #[test]
    fn selfcheck_runs_clean_with_the_event() {
        let r = run(&Config { games: 300, seed: 35, agent: Agent::Greedy, turn_cap: 400, pool: &EVENT_POOL });
        println!("{r}");
        assert_eq!(r.failures(), 0, "{r}");
        let e = r.events;
        assert!(e.games > 100 && e.bought > 50 && e.estate_plays > 500, "{e:?}");
    }

    /// Games of pool 36, about half with a Trait: every step checked as above, the times the
    /// plays followed their instructions and the cards returned from play compared with the
    /// record of the choices at every game's end.
    #[test]
    fn selfcheck_runs_clean_with_the_traits() {
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 300, seed: 36, agent, turn_cap: 400, pool: &TRAIT_POOL });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            let t = r.traits;
            assert!(t.games > 100 && t.cheap > 60 && t.reckless > 60 && t.both > 30, "{t:?}");
            assert!(t.followed_again > 100 && t.returned > 100, "{t:?}");
        }
    }

    /// Games of pool 37, about half with Tomb and about half with Pooka: every step checked as
    /// above, the starting decks before the first, and the trash and the tokens compared with the
    /// record of the choices at every game's end. Only the random agent plays Cursed Gold: "play
    /// all" leaves it.
    #[test]
    fn selfcheck_runs_clean_with_tomb_and_pooka() {
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 300, seed: 37, agent, turn_cap: 400, pool: &TOMB_POOL });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            let (t, p) = (r.tombs, r.pookas);
            assert!(t.games > 100 && t.tokens > 1000 && t.victims > 0, "{t:?}");
            assert!(p.games > 100 && p.trashed > 100, "{p:?}");
            assert_eq!(p.cursed_golds > 100, agent == Agent::Uniform, "{p:?}");
        }
    }

    /// Games of pool 57: the points of each finished game compared with the record's own count.
    /// A kingdom has at most two Landmarks, Tomb among them.
    #[test]
    fn selfcheck_runs_clean_with_the_scoring_landmarks() {
        let mut rng = Rng::new(57);
        let mut seen = [0u32; 3];
        for _ in 0..2000 {
            let k = random_kingdom_of(&mut rng, &LANDMARK_POOL);
            let landmark = |c: &&CardId| info(**c).types.has(Types::LANDMARK);
            seen[k.landscapes.as_slice().iter().filter(landmark).count()] += 1;
        }
        assert!(seen.iter().all(|&n| n > 200), "{seen:?}");
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 300, seed: 57, agent, turn_cap: 400, pool: &LANDMARK_POOL });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            let l = r.landmarks;
            assert!(l.games.iter().chain(&l.scored).all(|&n| n > 0), "{l}");
        }
    }

    /// Games of pool 38, about half with Druid: the Boons, the Will-o'-Wisps and the draws of The
    /// River's Gift compared with the record of the choices and the public log after every step.
    /// Every Boon is received.
    #[test]
    fn selfcheck_runs_clean_with_druid() {
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 300, seed: 38, agent, turn_cap: 400, pool: &DRUID_POOL });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            let d = r.druids;
            assert!(d.shown_left > 5, "{d:?}");
            assert!(d.games > 100 && d.received.iter().all(|&n| n > 50), "{d:?}");
            assert!(
                d.wisps > 50
                    && d.river_draws
                        == d.received[BOONS.iter().position(|&b| b == id::THE_RIVERS_GIFT).expect("a Boon")],
                "{d:?}"
            );
        }
    }

    /// Games of pool 0, every card setup accepts: every kingdom card, Druid with the Seaside cards
    /// among them, is played. Random kingdoms miss some cards of a pool this large, so each card
    /// they missed is then played in kingdoms that hold it.
    #[test]
    fn selfcheck_runs_clean_with_every_card() {
        let mut plays = BTreeMap::new();
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 300, seed: 79, agent, turn_cap: 400, pool: &EVERY_CARD });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            assert!(r.druids.games > 100, "{:?}", r.druids);
            plays.extend(r.plays);
        }
        let actions = EVERY_CARD
            .iter()
            .filter_map(|n| CardId::by_name(n))
            .filter(|&c| info(c).class != crate::ids::Class::Landscape && info(c).types.has(Types::ACTION));
        for c in actions.filter(|c| !plays.contains_key(c)) {
            let held = [Agent::Uniform, Agent::Greedy].map(|agent| {
                let cfg = Config { games: 50, seed: 79, agent, turn_cap: 400, pool: &EVERY_CARD };
                let r = run_with(&cfg, Checks { holds: Some(c.name()), ..CHECKS }, par::threads());
                assert_eq!(r.failures(), 0, "{r}");
                r.plays.get(&c).copied().unwrap_or(0)
            });
            println!("{} plays in 50 games of each agent whose kingdoms hold it: {held:?}", c.name());
            assert!(held != [0, 0], "{} is never played", c.name());
        }
    }

    /// Games of pool 42: the mats, the cards Havens hold and the maps' trashes compared with the
    /// record of the choices and the public log after every step.
    #[test]
    fn selfcheck_runs_clean_with_the_mats() {
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 300, seed: 42, agent, turn_cap: 400, pool: &MAT_POOL });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            let m = r.mats;
            let all = [m.islands, m.put, m.hidden, m.taken, m.held, m.returned];
            assert!(m.games > 100 && all.iter().all(|&n| n > 50), "{m:?}");
            // Two maps are rarely in one hand; the long run of this pool has hundreds.
            assert!(m.pairs > 0 && m.golds > 0, "{m:?}");
        }
    }

    /// First Mate has no second Menagerie to play, so it draws up to six cards in the step of the
    /// first one: its draws are not the Menagerie's.
    #[test]
    fn a_first_mate_s_draw_is_not_the_menagerie_s() {
        let mut g = kit::Game::new(&["First Mate", "Menagerie"]);
        let hand = [id::FIRST_MATE, id::MENAGERIE, id::COPPER, id::COPPER];
        g.arrange(kit::P0, &hand, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        let (game, _) = checked(g, &[id::FIRST_MATE, id::MENAGERIE].map(Choice::Card), 1);
        assert_eq!(game.failure, None);
    }

    /// March plays the only Menagerie out of the discard pile, and two cards are left to draw.
    #[test]
    fn a_menagerie_played_from_the_discard_pile_is_no_card_to_draw() {
        let k = Kingdom::from_names(&["Menagerie"], &["March"]).expect("cards the loop runs");
        let mut g = fated(k, &[], &[], &[]);
        g.arrange(kit::P0, &[id::GOLD], &[id::COPPER; 2], &[], &[id::MENAGERIE]);
        g.action_phase();
        assert_eq!(said(g, &[id::MARCH, id::MENAGERIE], 1), None);
    }

    /// First Mate has no second copy to play, so it draws up to six in the step that ends the card:
    /// the cards it draws are not the Innkeeper's or the Marquis's.
    #[test]
    fn a_first_mate_s_draw_is_not_the_innkeeper_s() {
        for card in [id::INNKEEPER, id::MARQUIS] {
            let mut g = kit::Game::new(&["First Mate", "Innkeeper", "Marquis"]);
            let hand = [id::FIRST_MATE, card, id::COPPER, id::COPPER];
            g.arrange(kit::P0, &hand, &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            let mut script = vec![Choice::Card(id::FIRST_MATE), Choice::Card(card)];
            if card == id::INNKEEPER {
                script.push(Choice::Mode(0));
            }
            let (game, _) = checked(g, &script, 1);
            assert_eq!(game.failure, None, "{}", card.name());
        }
    }

    /// A Collection's window opens at each gain of a turn, so a Reckless Supplies asks after its
    /// first Horse, with the second still in the pile.
    #[test]
    fn a_horse_still_to_come_is_in_the_pile() {
        use crate::selfcheck::kit::*;
        let mut g = Game::traits(&["Supplies", "Collection"], &["Reckless"], &[("Reckless", "Supplies")]);
        let hand = [id::COLLECTION, id::SUPPLIES, id::COPPER];
        g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[]);
        g.ask_everything();
        g.action_phase();
        let (game, _) = checked(g, &[Choice::Stop, card(id::COLLECTION), card(id::SUPPLIES)], 3);
        assert_eq!(game.failure.map(|f| f.1), None);
    }

    /// A Throne Room under an Estate is not in play, so the Gear it plays again loses what the
    /// second play set aside, while the Gear stays in play for the first (Q-0020). Island is there for the record of
    /// the mats, which reads the cards no effect returns.
    #[test]
    fn a_gear_played_again_by_a_throne_room_out_of_play_loses_one_group() {
        use crate::selfcheck::kit::{self, card, id, Loc, P0};
        let mut g = kit::Game::traits(&["Throne Room", "Gear", "Island"], &["Inheritance"], &[]);
        let throne = g.slot(id::THRONE_ROOM);
        g.run_steps(&[crate::turn::Step::Inherit { player: P0, card: Some(throne) }]);
        let hand = [id::ESTATE, id::GEAR, id::SILVER, id::SILVER, id::GOLD, id::GOLD];
        g.arrange(P0, &hand, &[id::COPPER; 14], &[], &[]);
        g.action_phase();
        let script = [id::ESTATE, id::GEAR, id::SILVER, id::SILVER, id::GOLD, id::GOLD].map(card);
        let mut game = Game::of(&g.s, (usize::MAX, usize::MAX, usize::MAX), CHECKS);
        game.failure = None;
        for c in script {
            game.step(&mut g.s, c, &mut g.rng, &mut Steps::measuring());
            assert_eq!(game.failure.take().map(|f| f.1), None, "{c:?}");
        }
        assert_eq!((g.size(Loc::InPlay(P0)), g.s.pending.groups().len(), g.size(Loc::Stranded(P0))), (2, 1, 2));
    }

    /// Throne Room plays an Estate that is a Reckless Shop, and the Menagerie it plays is read up to
    /// the Estate's second play: the question of the Shop's second follow comes before that play and
    /// those after it do not.
    #[test]
    fn a_shop_s_later_questions_are_not_the_menagerie_s() {
        use crate::selfcheck::kit::*;
        let piles = ["Shop", "Menagerie", "Throne Room", "Village"];
        let mut g = Game::traits(&piles, &["Reckless", "Inheritance"], &[("Reckless", "Shop")]);
        let shop = g.slot(id::SHOP);
        g.run_steps(&[crate::turn::Step::Inherit { player: P0, card: Some(shop) }]);
        let hand = [id::THRONE_ROOM, id::ESTATE, id::SHOP, id::MENAGERIE, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        let script = [id::THRONE_ROOM, id::ESTATE, id::SHOP, id::MENAGERIE].map(card);
        let (game, _) = checked(g, &script, 1);
        assert_eq!(game.failure.map(|f| f.1), None);
    }

    /// A step that plays Menagerie is read to its end: an empty hand shows nothing on the first
    /// follow of a Reckless Menagerie, a Reckless Shop draws again after the card it played, and
    /// Clean-up draws a new hand once a deck that had run out is shuffled. A Curse bought in a
    /// possessed turn is not Soothsayer's.
    #[test]
    fn the_names_record_reads_a_step_to_its_end() {
        use crate::selfcheck::kit::{self, card, id, Loc, P0};
        const PILES: [&str; 4] = ["Menagerie", "Shop", "Soothsayer", "Vassal"];
        let ready = |on: &[(&str, &str)], hand: &[CardId], deck: &[CardId]| {
            let traits: Vec<&str> = on.iter().map(|&(t, _)| t).collect();
            let mut g = kit::Game::traits(&PILES, &traits, on);
            g.arrange(P0, hand, deck, &[], &[]);
            g.action_phase();
            g
        };
        let read = |g: &mut kit::Game, choices: &[CardId]| {
            let mut game = Game::of(&g.s, (usize::MAX, usize::MAX, usize::MAX), CHECKS);
            game.failure = None;
            for &c in choices {
                game.step(&mut g.s, card(c), &mut g.rng, &mut Steps::measuring());
                assert_eq!(game.failure.take().map(|f| f.1), None, "{}", c.name());
            }
        };

        let mut g = ready(&[("Reckless", "Menagerie")], &[id::MENAGERIE], &[id::COPPER; 8]);
        read(&mut g, &[id::MENAGERIE]);
        assert_eq!(g.size(Loc::Hand(P0)), 4);

        let hand = [id::SHOP, id::MENAGERIE, id::COPPER, id::COPPER];
        let mut g = ready(&[("Reckless", "Shop")], &hand, &[id::ESTATE; 8]);
        read(&mut g, &[id::SHOP, id::MENAGERIE]);
        assert_eq!(g.size(Loc::Hand(P0)), 2 + 1 + 1 + 1);

        let mut g = ready(&[], &[id::MENAGERIE, id::ESTATE, id::ESTATE], &[]);
        g.s.turn.buys = 0;
        read(&mut g, &[id::MENAGERIE]);
        assert_eq!((g.s.turn.number, g.size(Loc::Hand(P0))), (2, 3));

        // The Menagerie that Vassal plays leaves the discard pile, and one card is all there is.
        let mut g = ready(&[], &[id::VASSAL], &[id::MENAGERIE, id::GOLD]);
        read(&mut g, &[id::VASSAL, id::MENAGERIE]);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (1, 0));

        // The record reads an earlier step of the turn first: a new turn forgets the last play.
        let mut g = kit::possessed(&PILES, &[id::MENAGERIE, id::SOOTHSAYER], &[id::ESTATE; 6]);
        read(&mut g, &[id::MENAGERIE, id::SOOTHSAYER, id::CURSE]);
        assert_eq!(g.count(Loc::Discard(P0), id::CURSE), 2);
    }

    /// Games of pool 52: the Intrigue cards against the records of what was owed, a Swindler's
    /// trash and a Potion in a cost among them.
    #[test]
    fn selfcheck_runs_clean_with_the_intrigue_cards() {
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 600, seed: 52, agent, turn_cap: 400, pool: &INTRIGUE_POOL });
            assert_eq!(r.failures(), 0, "{r}");
            assert!(r.plays.get(&id::SWINDLER).is_some_and(|&n| n > 100), "{r}");
        }
    }

    /// Games of pool 55: the Allies cards against their record.
    #[test]
    fn selfcheck_runs_clean_with_the_allies_cards() {
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 600, seed: 55, agent, turn_cap: 400, pool: &ALLIES_POOL });
            assert_eq!(r.failures(), 0, "{r}");
            // Marquis costs six, so a run of this size plays it only a few times.
            for c in ALLIES.iter().filter_map(|n| CardId::by_name(n)) {
                assert!(r.plays.get(&c).is_some_and(|&n| n > 0), "{} is played: {r}", c.name());
            }
        }
    }

    /// Games of few piles with Reckless on the piles of two kinds: their cards go back in the
    /// order of play, by the record of the moves.
    #[test]
    fn selfcheck_runs_clean_with_reckless_on_the_columns() {
        // Few piles, so that Reckless often lies on one of the two and many of their cards are
        // played in a turn.
        const PILES: [&str; 6] = ["Settlers", "Patrician", "Festival", "Cheap", "Reckless", "Way of the Horse"];
        for agent in [Agent::Uniform, Agent::Greedy] {
            let cfg = Config { games: 300, seed: 65, agent, turn_cap: 200, pool: &PILES };
            for eager in [false, true] {
                let r = run_with(&cfg, Checks { eager, ..CHECKS }, par::threads());
                assert_eq!(r.failures(), 0, "{r}");
                assert!(r.traits.returned > 0, "{r}");
            }
        }
    }

    /// Games with the Ruins and the Knights in every kingdom, beside cards that gain, trash, send
    /// back and play cards, and with Traits on the piles.
    #[test]
    fn selfcheck_runs_clean_with_the_shuffled_piles() {
        const PILES: [&str; 13] = [
            "Cultist",
            "Dame Anna",
            "Village",
            "Workshop",
            "Remodel",
            "Chapel",
            "Moat",
            "Market Square",
            "Throne Room",
            "Festival",
            "Way of the Horse",
            "Cheap",
            "Reckless",
        ];
        const PLAIN: [&str; 10] = [
            "Cultist",
            "Dame Anna",
            "Village",
            "Workshop",
            "Remodel",
            "Chapel",
            "Band of Misfits",
            "Royal Carriage",
            "Watchtower",
            "Possession",
        ];
        for pool in [&PILES[..], &PLAIN[..]] {
            for agent in [Agent::Uniform, Agent::Greedy] {
                let cfg = Config { games: 150, seed: 71, agent, turn_cap: 200, pool };
                for eager in [false, true] {
                    let r = run_with(&cfg, Checks { eager, ..CHECKS }, par::threads());
                    assert_eq!(r.failures(), 0, "{r}");
                    for name in ["Cultist", "Survivors", "Ruined Library", "Dame Molly", "Sir Martin", "Sir Vander"] {
                        let c = CardId::by_name(name).expect("a card");
                        assert!(r.plays.get(&c).is_some_and(|&n| n > 0), "{name} is played: {r}");
                    }
                }
            }
        }
    }

    /// Games in which every kingdom has the three piles of several kinds, with cards that gain,
    /// trash and send cards back: the order of each pile and the tokens of its cards, after every
    /// step, by the record of the moves.
    #[test]
    fn selfcheck_runs_clean_with_the_columns() {
        const PILES: [&str; 11] = [
            "Settlers",
            "Patrician",
            "Humble Castle",
            "Village",
            "Workshop",
            "Remodel",
            "Haggler",
            "Salvager",
            "Throne Room",
            "Festival",
            "Way of the Horse",
        ];
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 300, seed: 65, agent, turn_cap: 400, pool: &PILES });
            assert_eq!(r.failures(), 0, "{r}");
            for name in ["Settlers", "Bustling Village", "Patrician", "Emporium", "Small Castle", "Opulent Castle"] {
                let c = CardId::by_name(name).expect("a card");
                assert!(r.plays.get(&c).is_some_and(|&n| n > 0), "{name} is played: {r}");
            }
        }
    }

    /// Games of pool 44: every own trigger, counted from the public log, was fired once by the
    /// engine for the same player, and each of the nine cards does what it is there for.
    #[test]
    fn selfcheck_runs_clean_with_the_triggers() {
        let (mut all, mut plays) = (Triggers::default(), BTreeMap::new());
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 600, seed: 44, agent, turn_cap: 400, pool: &TRIGGER_POOL });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            all.absorb(&r.triggers);
            plays.extend(r.plays);
        }
        for c in TRIGGERS.iter().filter_map(|n| CardId::by_name(n)) {
            assert!(plays.contains_key(&c), "{} is never played", c.name());
        }
        assert!(all.games > 600 && all.trashed[..4].iter().chain(&all.gained[..2]).all(|&n| n > 5), "{all:?}");
        assert!(all.together > 5 && all.plain_ports > 50, "{all:?}");
        assert!(all.reactions.iter().all(|&n| n > 20) && all.again.iter().sum::<u64>() > 0, "{all:?}");
        assert!(all.calls > 100 && all.calls_gone > 5, "{all:?}");
    }

    /// Ball is an Event: pool 59 lists it, and its kingdoms have it only when `EVENTS` does too.
    #[test]
    fn the_token_pool_draws_ball() {
        let tokens = pool(59).expect("the pool of the spent tokens");
        let mut rng = Rng::new(1);
        let has = |k: Kingdom| k.landscapes.as_slice().contains(&id::BALL);
        assert!((0..200).any(|_| has(random_kingdom_of(&mut rng, tokens))));
    }

    /// Games of pool 58: each time the turn's player gained a card, every effect made before it
    /// acted on it once, by the record that reads the log and the choices.
    #[test]
    fn selfcheck_runs_clean_with_the_listeners() {
        let (mut all, mut plays) = (Listeners::default(), BTreeMap::new());
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 600, seed: 58, agent, turn_cap: 400, pool: &LISTENER_POOL });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            all.absorb(&r.listeners);
            plays.extend(r.plays);
        }
        for c in LISTENING.iter().filter_map(|n| CardId::by_name(n)) {
            assert!(plays.contains_key(&c), "{} is never played", c.name());
        }
        assert!(all.acts.iter().all(|&n| n > 100) && all.together > 10 && all.most > 2, "{all:?}");
    }

    /// `MovedRecord` reports an effect that does not happen, one that happens twice, and one nobody
    /// chose: a Watchtower's trash and its card for the deck, a Tunnel's Gold and its question, a
    /// Den of Sin's own place. And a question that is due and does not come, or comes for a card
    /// that has gone.
    #[test]
    fn the_moved_record_reports_each_difference() {
        use kit::{card, Game, P0, P1};
        assert!(MovedRecord::of(&Game::new(&["Village"]).s).is_none());
        let mut g = Game::new(&["Watchtower", "Workshop", "Militia", "Tunnel", "Den of Sin"]);
        g.arrange(P0, &[id::WORKSHOP, id::WATCHTOWER], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::WORKSHOP);
        let picks = g.s;
        g.step(card(id::SILVER));
        let asks = g.s;
        g.step(card(id::WATCHTOWER));
        let (s, d) = (g.s, g.s.decision().expect("Watchtower asks where"));
        let decked = {
            g.step(Choice::Mode(1));
            g.s
        };
        let moved = |verb, c| Entry::Moved { player: P0, verb, count: 1, cards: vec![c], top: None };
        let gain = moved(Verb::Gain, id::SILVER);
        let says = |gained: &[Entry], mode, after: &State, log: &[Entry]| {
            let mut r = MovedRecord::of(&s).expect("a game with the cards");
            r.gained[0].extend(gained.iter().map(|_| (id::SILVER, true)));
            r.see(&s, d, Choice::Mode(mode));
            r.differs(&s, after, d, &[log.to_vec(), Vec::new()]).unwrap_or_default()
        };
        let (trash, deck) = (moved(Verb::Trash, id::SILVER), moved(Verb::TakeMoved, id::SILVER));
        let gained = std::slice::from_ref(&gain);
        assert_eq!(says(gained, 0, &s, &[trash.clone()]), "");
        for wrong in [&[][..], &[trash.clone(), trash.clone()], &[moved(Verb::Trash, id::COPPER)]] {
            assert!(says(gained, 0, &s, wrong).contains("not trashed once"), "{wrong:?}");
        }
        assert!(says(&[], 0, &s, &[trash.clone()]).contains("not just gained"));
        assert_eq!(says(gained, 1, &decked, &[deck.clone()]), "");
        for (after, wrong) in [(&s, &[][..]), (&s, &[deck.clone()])] {
            assert!(says(gained, 1, after, wrong).contains("not put on the deck"), "{wrong:?}");
        }
        let twice = says(gained, 1, &decked, &[deck.clone(), deck.clone()]);
        assert!(twice.contains("without an answer"), "{twice}");
        let mut r = MovedRecord::of(&s).expect("a game with the cards");
        let e = r.differs(&s, &s, d, &[vec![deck.clone()], Vec::new()]);
        assert!(e.expect("nobody chose").contains("without an answer"));

        let after_gain = |after: &State, more: &[Entry]| {
            let log = [std::slice::from_ref(&gain), more].concat();
            let mut r = MovedRecord::of(&s).expect("a game with the cards");
            r.differs(&picks, after, d, &[log, Vec::new()]).unwrap_or_default()
        };
        assert_eq!(after_gain(&asks, &[]), "");
        assert!(after_gain(&decked, &[]).contains("not asked"), "the window did not open");
        assert!(after_gain(&asks, &[gain.clone()]).contains("not asked"), "the first of two gains");
        let mut r = MovedRecord::of(&s).expect("a game with the cards");
        r.gained[0].push((id::SILVER, true));
        r.see(&s, d, Choice::Mode(0));
        let e = r.differs(&s, &asks, d, &[vec![trash], Vec::new()]);
        assert!(e.expect("offered again").contains("which has gone"));

        let shuffle = Entry::Moved { player: P0, verb: Verb::Shuffle, count: 1, cards: Vec::new(), top: None };
        for (piled, gone) in [(true, true), (false, false)] {
            let mut r = MovedRecord::of(&s).expect("a game with the cards");
            r.gained[0].push((id::SILVER, piled));
            let e = r.differs(&asks, &asks, d, &[vec![shuffle.clone()], Vec::new()]).unwrap_or_default();
            assert_eq!(e.contains("which has gone"), gone, "{e}");
        }

        let mut g = Game::new(&["Militia", "Tunnel"]);
        g.arrange(P0, &[id::MILITIA], &[], &[], &[]);
        g.arrange(P1, &[id::TUNNEL, id::COPPER, id::COPPER, id::COPPER], &[], &[], &[]);
        g.action_phase();
        let before = g.s;
        g.play(id::MILITIA);
        g.step(card(id::TUNNEL));
        let (s, d) = (g.s, g.s.decision().expect("the Tunnel asks"));
        g.step(card(id::TUNNEL));
        let over = g.s;
        let of = |verb, c| Entry::Moved { player: P1, verb, count: 1, cards: vec![c], top: None };
        let says = |discarded: &[Entry], asked: bool, c, log: &[Entry]| {
            let mut r = MovedRecord::of(&before).expect("a game with the cards");
            if let Some(e) = r.differs(&before, &s, d, &[Vec::new(), discarded.to_vec()]) {
                return e;
            }
            if asked {
                r.see(&s, d, c);
            }
            r.differs(&s, &over, d, &[Vec::new(), log.to_vec()]).unwrap_or_default()
        };
        let one = [of(Verb::Discard, id::TUNNEL)];
        let (show, gold) = (of(Verb::RevealDiscarded, id::TUNNEL), of(Verb::Gain, id::GOLD));
        let yes = card(id::TUNNEL);
        assert_eq!(says(&one, true, yes, &[show.clone(), gold.clone()]), "");
        assert_eq!(says(&one, true, Choice::Stop, &[]), "");
        assert!(says(&one, true, yes, &[show.clone()]).contains("no Gold"));
        assert!(says(&one, true, yes, &[]).contains("no Gold"));
        assert!(says(&one, true, yes, &[show.clone(), gold.clone(), show.clone()]).contains("without an answer"));
        assert!(says(&one, true, yes, &[show.clone(), gold.clone(), gold.clone()]).contains("no Gold"));
        assert!(says(&one, true, Choice::Stop, &[show, gold]).contains("without an answer"));
        assert!(says(&one, false, yes, &[]).contains("less the questions"), "never asked");
        assert!(says(&[], true, Choice::Stop, &[]).contains("not in the discard pile"), "asked for no Tunnel");
        let shuffled = [one[0].clone(), of(Verb::Shuffle, id::TUNNEL)];
        assert!(says(&shuffled, true, Choice::Stop, &[]).contains("not in the discard pile"), "shuffled away");
        assert!(says(&[one[0].clone(), one[0].clone()], true, Choice::Stop, &[]).contains("less the questions"));
    }

    /// The three cards of `MOVED` beside those that discard, gain, trash and listen.
    #[test]
    fn selfcheck_runs_clean_with_moved_cards() {
        const PILES: [&str; 25] = [
            "Watchtower",
            "Den of Sin",
            "Tunnel",
            "Workshop",
            "Artisan",
            "Cellar",
            "Militia",
            "Warehouse",
            "Vault",
            "Storeroom",
            "Oasis",
            "Haggler",
            "Hoard",
            "Collection",
            "Squire",
            "Port",
            "Market Square",
            "Beggar",
            "Possession",
            "Throne Room",
            "Remodel",
            "Witch",
            "Swindler",
            "Magpie",
            "Bureaucrat",
        ];
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 600, seed: 64, agent, turn_cap: 400, pool: &PILES });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            assert!(r.maxima.stack <= r.maxima.stack_bound, "{r}");
            let m = r.moved;
            for n in [m.trashed, m.decked, m.stayed, m.tunnels, m.shown, m.dens] {
                assert!(n > 0, "{m:?}");
            }
        }
    }

    /// Games of pool 66: the cubes and the Flag lie where the log says, and each Project and the Flag
    /// acts for its owner once each time, by the record that reads the log and the choices.
    #[test]
    fn selfcheck_runs_clean_with_the_owned_landscapes() {
        let (mut all, mut plays) = (Owned::default(), BTreeMap::new());
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 600, seed: 66, agent, turn_cap: 400, pool: &OWNED_POOL });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            all.absorb(&r.owned);
            plays.extend(r.plays);
        }
        assert!(plays.contains_key(&id::FLAG_BEARER));
        assert!(all.bought > 100 && all.second > 20 && all.flags > 100 && all.captured > 20, "{all:?}");
        assert!(all.hands > 100 && all.starts > 100 && all.heard > 100 && all.sewers > 50, "{all:?}");
    }

    /// Games of pool 72: the Favors each player holds are those its plays gave less those it paid,
    /// and each payment bought what the Ally says, once, by the record that reads the log and the
    /// choices.
    #[test]
    fn selfcheck_runs_clean_with_the_allies_and_favors() {
        let (mut all, mut plays) = (Favors::default(), BTreeMap::new());
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 600, seed: 72, agent, turn_cap: 400, pool: &FAVOR_POOL });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            all.absorb(&r.favors);
            plays.extend(r.plays);
        }
        assert!(plays.contains_key(&id::UNDERLING));
        assert!(all.games > 300 && all.caves > 50 && all.circles > 50 && all.lodges > 50 && all.kept > 50, "{all:?}");
    }

    /// Games of pool 79, some with an Ally beside the Prophecy: each Omen takes its Sun, the Prophecy
    /// acts from the last one on, once each time, by the record that reads the log and the choices, and
    /// what it adds is in no count of another card.
    #[test]
    fn selfcheck_runs_clean_with_the_omens() {
        let (mut all, mut plays) = (Prophecies::default(), BTreeMap::<CardId, u64>::new());
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 600, seed: 79, agent, turn_cap: 400, pool: &OMEN_POOL });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            all.absorb(&r.prophecies);
            r.plays.iter().for_each(|(&c, &n)| *plays.entry(c).or_default() += n);
        }
        assert!([id::POET, id::RUSTIC_VILLAGE].iter().all(|c| plays.get(c).is_some_and(|&n| n > 500)), "{plays:?}");
        assert!(all.games > 300 && all.came > 100 && all.late > 50, "{all:?}");
        assert!(all.grown > 100 && all.led > 500 && all.sent > 500, "{all:?}");
    }

    /// Games of pool 69: Watchtower and Sewers, in all but a few kingdoms both, act inside the
    /// gains and the trashes of each other and of the cards the records count.
    #[test]
    fn selfcheck_runs_clean_where_a_moved_card_moves_again() {
        let pool = &MOVED_AGAIN_POOL;
        let both = |seed: &u64| {
            let k = random_kingdom_of(&mut Rng::new(*seed), pool);
            let landscapes = k.landscapes.as_slice();
            k.piles().contains(&id::WATCHTOWER) && landscapes.contains(&id::SEWERS)
        };
        let with_both = (0..400).filter(both).count();
        assert!(with_both > 390, "{with_both}");
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 600, seed: 69, agent, turn_cap: 400, pool });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            assert!(r.moved.trashed > 500 && r.owned.sewers > 300, "{:?} {:?}", r.moved, r.owned);
        }
    }

    /// The listener record reports an effect that did not act on a gain, one that acted twice, one
    /// that acted on a gain made before it, a Haggler that gave a dearer card or none, and what a
    /// possessor's gain does not owe.
    #[test]
    fn the_listener_record_reports_each_difference() {
        use kit::{card, Game, P0, P1};
        assert!(ListenerRecord::of(&Game::new(&["Village"]).s).is_none());
        let mut g = Game::new(&["Haggler", "Collection", "Village"]);
        g.buy_phase(P0, &[id::GOLD]);
        let s = g.s;
        let buy = s.decision().expect("the Buy decision");
        let asked = |asker, step| Decision { kind: crate::decision::DecisionKind { asker, step }, ..buy };
        let window = asked(Asker::Turn(Phase::Buy), 1);
        let (haggler, collection) = (card(id::HAGGLER), card(id::COLLECTION));
        let played = |c| Entry::Played { player: P0, card: c, how: Play::Entered };
        let moved = |player, c, top| Entry::Moved { player, verb: Verb::Gain, count: 1, cards: vec![c], top };
        let gain = |player, c| moved(player, c, Some(c));
        // P0 buys a Village after `log`; then the windows are answered with `acts`, and Haggler's
        // effects with `picks`.
        let says = |log: &[Entry], acts: &[Choice], picks: &[CardId]| {
            let mut r = ListenerRecord::of(&s).expect("a game with the cards");
            r.see(&s, buy, card(id::VILLAGE), s.named(card(id::VILLAGE)));
            acts.iter().for_each(|&c| r.see(&s, window, c, s.named(c)));
            for &c in picks {
                r.see(&s, asked(Asker::Card(id::HAGGLER), 1), card(c), s.named(card(c)));
            }
            r.differs(&s, &s, (log, log), &Beside::default()).unwrap_or_default()
        };
        let buys = [played(id::HAGGLER), played(id::COLLECTION), gain(P0, id::VILLAGE)];
        let both = [&buys[..], &[gain(P0, id::COPPER)]].concat();
        assert_eq!(says(&both, &[haggler, collection], &[id::COPPER]), "");
        for wrong in [&[haggler][..], &[collection], &[haggler, collection, collection], &[]] {
            assert!(says(&both, wrong, &[id::COPPER]).contains("owed"), "{wrong:?}");
        }
        let r = ListenerRecord::of(&s).expect("a game with the cards");
        assert!(!r.made_in(&s, &[gain(P0, id::VILLAGE)]), "no effect made");
        assert!(r.made_in(&s, &both));
        let after = [gain(P0, id::VILLAGE), played(id::COLLECTION)];
        assert_eq!(says(&after, &[], &[]), "");
        assert!(says(&after, &[collection], &[]).contains("owed"));
        let possessor = [played(id::HAGGLER), played(id::COLLECTION), gain(P1, id::VILLAGE)];
        assert_eq!(says(&possessor, &[], &[]), "");
        assert!(says(&buys, &[haggler, collection], &[]).contains("gave 0 cards"));
        assert!(says(&both, &[haggler, collection], &[id::ESTATE]).contains("Haggler gave Estate"));
        assert!(says(&both, &[haggler, collection], &[id::SILVER]).contains("Haggler gave Silver"));
        // Haggler's card: not gained, twice, to the hand.
        let picks = |more: &[Entry]| says(&[&buys[..], more].concat(), &[haggler, collection], &[id::COPPER]);
        let copper = gain(P0, id::COPPER);
        for wrong in [&[][..], &[copper.clone(), copper], &[gain(P1, id::COPPER)]] {
            assert!(picks(wrong).contains("Copper gained"), "{wrong:?}");
        }
        assert!(picks(&[moved(P0, id::COPPER, None)]).contains("not onto the discard pile"));
        // Hoard's Gold, after a Duchy: none, two, a Silver, to the other player, onto the deck.
        let mut g = Game::new(&["Hoard", "Village"]);
        g.buy_phase(P0, &[id::GOLD]);
        let s = g.s;
        let (hoard, duchy) = (card(id::HOARD), card(id::DUCHY));
        let golds = |more: &[Entry]| {
            let mut r = ListenerRecord::of(&s).expect("a game with Hoard");
            r.see(&s, buy, duchy, s.named(duchy));
            r.see(&s, window, hoard, s.named(hoard));
            let log = [&[played(id::HOARD), gain(P0, id::DUCHY)][..], more].concat();
            r.differs(&s, &s, (&log, &log), &Beside::default()).unwrap_or_default()
        };
        let gold = gain(P0, id::GOLD);
        assert_eq!(golds(std::slice::from_ref(&gold)), "");
        for wrong in [&[][..], &[gold.clone(), gold], &[gain(P0, id::SILVER)], &[gain(P1, id::GOLD)]] {
            assert!(golds(wrong).contains("after buying Duchy"), "{wrong:?}: {}", golds(wrong));
        }
        assert!(golds(&[moved(P0, id::GOLD, None)]).contains("not onto the discard pile"));
        // A Ducat gained trashes a Copper, and a Market Square of its buyer's answers with a Gold,
        // which `Beside` reads out of the log before this record does.
        let mut g = Game::new(&["Hoard", "Ducat", "Market Square"]);
        g.buy_phase(P0, &[id::GOLD]);
        let s = g.s;
        let discard =
            |player| Entry::Moved { player, verb: Verb::Discard, count: 1, cards: vec![id::MARKET_SQUARE], top: None };
        let answered = |squares: &[Player], golds: usize| {
            let mut r = ListenerRecord::of(&s).expect("a game with Hoard");
            r.see(&s, buy, card(id::DUCAT), s.named(card(id::DUCAT)));
            let mut beside = Beside::default();
            let mut log = vec![gain(P0, id::DUCAT)];
            for &subject in squares {
                beside.see(&s, Decision { subject, ..window }, card(id::MARKET_SQUARE));
                log.push(discard(subject));
            }
            log.extend(vec![gain(P0, id::GOLD); golds]);
            let rest = beside.read(&s, &s, &log, log.len())?;
            let rest = rest.map_or_else(|| log.clone(), |(rest, _)| rest);
            r.differs(&s, &s, (&log, &rest), &beside).map_or(Ok(()), Err)
        };
        assert_eq!(answered(&[P0], 1), Ok(()));
        for (squares, golds) in [(&[][..], 1), (&[P1], 1), (&[P0, P0], 1), (&[P0], 2)] {
            assert!(answered(squares, golds).is_err(), "{squares:?} {golds}");
        }
    }

    /// The trigger record reports what differs from the moves of the log and the choices: a
    /// trigger fired for the other player, twice or not at all, a trashed card whose question did
    /// not come, an answer whose card stayed in hand or brought too little, and a Lost City that
    /// drew nobody a card.
    #[test]
    fn the_trigger_record_reports_each_difference() {
        use kit::{card, Game, P0, P1};
        let mut g = Game::new(&["Rats", "Hunting Grounds", "Market Square", "Beggar", "Lost City", "Port", "Village"]);
        g.arrange(P0, &[id::VILLAGE, id::COPPER], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        let s = g.s;
        let moved = |player, verb, c| Entry::Moved { player, verb, count: 1, cards: vec![c], top: None };
        let fired = |[t, g]: [[u64; 2]; 2]| Measure { own_fired: [t, g, [0; 2]], ..Measure::default() };
        let causes = |s: &State, log: &[Entry]| {
            let mut beside = Beside::default();
            beside.read(s, s, log, log.len()).expect("no move is missing");
            beside.causes
        };
        let says = |log: &[Entry], own| {
            let mut r = TriggerRecord::of(&s).expect("a game with the cards");
            r.differs(&s, &s, (log, &causes(&s, log)), &fired(own), false).unwrap_or_default()
        };
        assert!(TriggerRecord::of(&Game::new(&["Village"]).s).is_none());
        let rats = [moved(P1, Verb::Trash, id::RATS)];
        assert_eq!(says(&rats, [[0, 1], [0, 0]]), "");
        for wrong in [[[1, 0], [0, 0]], [[0, 2], [0, 0]], [[0, 0], [0, 0]]] {
            assert!(says(&rats, wrong).contains("own triggers fired"), "{wrong:?}: {}", says(&rats, wrong));
        }
        let grounds = [moved(P0, Verb::Trash, id::HUNTING_GROUNDS)];
        assert!(says(&grounds, [[1, 0], [0, 0]]).contains("not asked about"), "{}", says(&grounds, [[1, 0], [0, 0]]));
        let port = moved(P0, Verb::Gain, id::PORT);
        let two = [port.clone(), port.clone()];
        assert_eq!(says(&two, [[0, 0], [1, 0]]), "");
        assert!(says(&two, [[0, 0], [2, 0]]).contains("own triggers fired"));
        let city = moved(P0, Verb::Gain, id::LOST_CITY);
        assert_eq!(says(&[city.clone(), moved(P1, Verb::Draw, id::COPPER)], [[0, 0], [1, 0]]), "");
        let nobody = says(&[city, moved(P0, Verb::Draw, id::COPPER)], [[0, 0], [1, 0]]);
        assert!(nobody.contains("drew nothing for a Lost City"), "{nobody}");
        // The gainer may put a Haggler's effect before the draw, which comes all the same; with no
        // effect made this turn the draw is the next move.
        let mut haggling = Game::new(&["Lost City", "Haggler"]);
        haggling.arrange(P0, &[id::HAGGLER], &[id::COPPER; 6], &[], &[]);
        haggling.action_phase();
        let hs = haggling.s;
        let (gains, silver) = (moved(P0, Verb::Gain, id::LOST_CITY), moved(P0, Verb::Gain, id::SILVER));
        for (more, says) in [(Some(moved(P1, Verb::Draw, id::COPPER)), ""), (None, "drew nothing for a Lost City")] {
            let log: Vec<Entry> = [gains.clone(), silver.clone()].into_iter().chain(more).collect();
            let mut r = TriggerRecord::of(&hs).expect("a game with the cards");
            let e = r.differs(&hs, &hs, (&log, &causes(&hs, &log)), &fired([[0, 0], [1, 0]]), true).unwrap_or_default();
            assert!(if says.is_empty() { e.is_empty() } else { e.contains(says) }, "{e}");
            let mut r = TriggerRecord::of(&hs).expect("a game with the cards");
            let e =
                r.differs(&hs, &hs, (&log, &causes(&hs, &log)), &fired([[0, 0], [1, 0]]), false).unwrap_or_default();
            assert!(e.contains("drew nothing for a Lost City"), "{e}");
        }
        // Trappers' Lodge may put the Lost City itself onto the deck before the draw, and no other
        // card; without the Lodge nothing may.
        let lodge = |ally: &str, on_deck: CardId, draws: usize| {
            let g =
                Game::of(Kingdom::from_names(&["Lost City", "Underling"], &[ally]).expect("runs"), Rules::default(), 5);
            let mut log = vec![moved(P0, Verb::Gain, id::LOST_CITY), moved(P0, Verb::TakeMoved, on_deck)];
            log.extend(vec![moved(P1, Verb::Draw, id::COPPER); draws]);
            let mut r = TriggerRecord::of(&g.s).expect("a game with the cards");
            r.differs(&g.s, &g.s, (&log, &causes(&g.s, &log)), &fired([[0, 0], [1, 0]]), false).unwrap_or_default()
        };
        assert_eq!(lodge("Trappers' Lodge", id::LOST_CITY, 1), "");
        for wrong in [
            lodge("Trappers' Lodge", id::LOST_CITY, 0),
            lodge("Trappers' Lodge", id::SILVER, 1),
            lodge("Coastal Haven", id::LOST_CITY, 1),
        ] {
            assert!(wrong.contains("drew nothing for a Lost City"), "{wrong}");
        }

        let window = Decision {
            actor: P1,
            subject: P1,
            kind: crate::decision::DecisionKind { asker: Asker::Turn(Phase::Action), step: 1 },
        };
        let answers = |c, log: &[Entry]| {
            let mut r = TriggerRecord::of(&s).expect("a game with the cards");
            r.see(Some(&s), window, card(c));
            r.differs(&s, &s, (log, &causes(&s, log)), &Measure::default(), false).unwrap_or_default()
        };
        let (out, gold) = (moved(P1, Verb::Discard, id::MARKET_SQUARE), moved(P1, Verb::Gain, id::GOLD));
        assert_eq!(answers(id::MARKET_SQUARE, &[out.clone(), gold.clone()]), "");
        assert!(answers(id::MARKET_SQUARE, &[gold.clone()]).contains("answered with Market Square"));
        let twice = [out.clone(), gold.clone(), gold.clone()];
        assert!(answers(id::MARKET_SQUARE, &twice).contains("1 cards due"));
        assert!(answers(id::MARKET_SQUARE, &[out]).contains("1 cards due"));
        let log = [moved(P0, Verb::Discard, id::MARKET_SQUARE), moved(P0, Verb::Gain, id::GOLD)];
        let mut held = g;
        held.arrange(P0, &[id::MARKET_SQUARE; 2], &[id::COPPER; 6], &[], &[]);
        let mut left = g;
        left.arrange(P0, &[id::MARKET_SQUARE], &[id::COPPER; 6], &[], &[]);
        let after = |s: &State| {
            let mut r = TriggerRecord::of(&held.s).expect("a game with the cards");
            r.see(Some(&held.s), Decision { actor: P0, subject: P0, ..window }, card(id::MARKET_SQUARE));
            r.differs(&held.s, s, (&log, &causes(&held.s, &log)), &Measure::default(), false).unwrap_or_default()
        };
        let e = after(&left.s);
        assert!(e.contains("holds another Market Square"), "{e}");
        let (out, silver) = (moved(P1, Verb::Discard, id::BEGGAR), moved(P1, Verb::Gain, id::SILVER));
        assert_eq!(answers(id::BEGGAR, &[out.clone(), silver.clone(), silver.clone()]), "");
        assert!(answers(id::BEGGAR, &[out, silver]).contains("2 cards due"));

        // The Rats of a Sentry or Lookout draws from under the card looked at with it.
        let mut look = Game::new(&["Lookout", "Rats"]);
        look.arrange(P0, &[id::LOOKOUT], &[id::RATS, id::GOLD], &[], &[]);
        look.action_phase();
        look.play(id::LOOKOUT);
        let mut taken = look;
        taken.step(card(id::RATS));
        let after = |s: &State, more: Option<CardId>| {
            let mut log = vec![moved(P0, Verb::TrashFromDeck, id::RATS), moved(P0, Verb::Draw, id::COPPER)];
            log.extend(more.map(|c| moved(P0, Verb::DiscardFromDeck, c)));
            let mut r = TriggerRecord::of(&look.s).expect("a game with the cards");
            r.differs(&look.s, s, (&log, &causes(&look.s, &log)), &fired([[1, 0], [0, 0]]), false).unwrap_or_default()
        };
        assert_eq!(after(&taken.s, Some(id::GOLD)), "");
        // A second Lookout within the step looks at three Rats: the cards looked at before are others.
        let mut again = vec![moved(P0, Verb::DiscardFromDeck, id::GOLD)];
        again.push(Entry::Moved { player: P0, verb: Verb::Look, count: 3, cards: vec![id::RATS; 3], top: None });
        again.extend([Verb::TrashFromDeck, Verb::Draw, Verb::DiscardFromDeck].map(|v| moved(P0, v, id::RATS)));
        let mut r = TriggerRecord::of(&look.s).expect("a game with the cards");
        assert_eq!(
            r.differs(&look.s, &taken.s, (&again, &causes(&look.s, &again)), &fired([[1, 0], [0, 0]]), false),
            None
        );
        for (more, s) in [(Some(id::COPPER), &taken.s), (None, &taken.s)] {
            assert!(after(s, more).contains("which lie apart"), "{more:?}: {}", after(s, more));
        }
    }

    /// A Market Square discarded for a card a Watchtower trashed as it was bought: the bought
    /// card's gain window stays open under the trash window, which offers the second Market Square.
    #[test]
    fn a_second_market_square_is_due_over_an_open_gain_window() {
        use kit::*;
        let square = card(id::MARKET_SQUARE);
        let tower = card(id::WATCHTOWER);
        // The second Market Square is declined or taken for the bought card's trash, or spent on
        // the trash of the first one's Gold, which leaves none for the bought card's.
        for then in [&[Choice::Stop, Choice::Stop][..], &[Choice::Stop, square], &[tower, Choice::Mode(0), square]] {
            let mut g = Game::new(&["Watchtower", "Market Square"]);
            g.arrange(P0, &[id::WATCHTOWER, id::MARKET_SQUARE, id::MARKET_SQUARE], &[id::COPPER; 6], &[], &[]);
            g.action_phase();
            let most = usize::MAX;
            let mut game = super::Game { failure: None, ..super::Game::of(&g.s, (most, most, most), CHECKS) };
            let bought = [Choice::Stop, card(id::COPPER), tower, Choice::Mode(0), square];
            for &c in bought.iter().chain(then) {
                assert!(g.s.legal().contains(c), "{then:?} {c:?}: {:?} {:?}", g.s.decision(), g.legal());
                game.step(&mut g.s, c, &mut g.rng, &mut Steps::measuring());
                assert_eq!(game.failure.take().map(|f| f.1), None, "{then:?} {c:?}");
            }
            while g.s.turn.number == 1 {
                let c = if g.s.legal().contains(Choice::Stop) { Choice::Stop } else { g.legal()[0] };
                game.step(&mut g.s, c, &mut g.rng, &mut Steps::measuring());
                assert_eq!(game.failure.take().map(|f| f.1), None, "{then:?} {c:?}");
            }
        }
    }

    /// Each Market Square of a full pile answers the trash of the card the one before it gained,
    /// which a Watchtower trashes in that card's gain window: a level of windows for each, which
    /// setup's stack bound counts.
    #[test]
    fn a_chain_of_market_squares_and_a_watchtower_stays_within_the_stack_bound() {
        use crate::setup::Kingdom;
        use kit::*;
        let mut g = Game::new(&["Watchtower", "Market Square"]);
        let mut hand = vec![id::WATCHTOWER];
        hand.resize(11, id::MARKET_SQUARE);
        g.arrange(P0, &hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.step(Choice::Stop);
        g.step(card(id::COPPER));
        while g.s.turn.number == 1 {
            let legal = g.s.legal();
            let squares = [card(id::WATCHTOWER), Choice::Mode(0), card(id::MARKET_SQUARE), Choice::Stop];
            let c = squares.into_iter().find(|&c| legal.contains(c)).unwrap_or_else(|| g.legal()[0]);
            g.step(c);
        }
        assert_eq!(g.size(Loc::InPlay(P0)) + g.size(Loc::Hand(P0)), 5, "the next hand");
        assert!(g.s.count(Loc::Trash, g.slot(id::GOLD)) >= 10, "every Gold was trashed");
        let k = Kingdom::from_names(&["Watchtower", "Market Square"], &[]).expect("runs");
        let bound = k.stack_bound();
        assert!(g.max.stack <= bound, "{} frames, {bound} by setup", g.max.stack);
    }

    /// The same under Sewers, which trashes a Rats from the hand at each trash: the Rats' draw can
    /// bring back a Market Square that has answered, which answers again.
    #[test]
    fn market_squares_redrawn_through_sewers_and_rats_stay_within_the_stack_bound() {
        use crate::setup::Kingdom;
        use kit::*;
        let piles = ["Watchtower", "Market Square", "Rats"];
        let mut g = Game::traits(&piles, &["Sewers"], &[]);
        g.own(P0, id::SEWERS);
        let mut hand = vec![id::WATCHTOWER];
        hand.extend([id::MARKET_SQUARE; 10]);
        hand.extend([id::RATS; 10]);
        g.arrange(P0, &hand, &[], &[], &[]);
        g.action_phase();
        g.step(Choice::Stop);
        g.step(card(id::COPPER));
        let answers = [
            card(id::SEWERS),
            card(id::RATS),
            card(id::MARKET_SQUARE),
            card(id::WATCHTOWER),
            Choice::Mode(0),
            Choice::Stop,
        ];
        while g.s.turn.number == 1 {
            let legal = g.s.legal();
            let c = answers.into_iter().find(|&c| legal.contains(c)).unwrap_or_else(|| g.legal()[0]);
            g.step(c);
        }
        let k = Kingdom::from_names(&piles, &["Sewers"]).expect("runs");
        let bound = k.stack_bound();
        println!("Market Squares through Sewers and Rats: {} frames, {bound} by setup", g.max.stack);
        assert!(g.max.stack <= bound, "{} frames, {bound} by setup", g.max.stack);
    }

    /// The Druid record reports what differs from the choices and the log: a Boon that left
    /// Druid's three, one of the other nine out of its deck, a Will-o'-Wisp gained by nothing, a
    /// receipt the log leaves out, repeats or gives another Boon or player, a River's Gift not
    /// drawn, and a draw before the hand for the next turn.
    #[test]
    fn the_druid_record_reports_each_difference() {
        use kit::{card, Game, P0};
        let mut g = Game::with(&["Druid"], Rules { auto_single: false }, 17);
        g.deal_boons([id::THE_RIVERS_GIFT, id::THE_SEAS_GIFT, id::THE_SWAMPS_GIFT]);
        g.arrange(P0, &[id::DRUID, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        let trashes = TrashRecord::default();
        let record = DruidRecord::of(&g.s).expect("a game with Druid");
        let says = |record: DruidRecord, s: &State| -> String {
            let mut record = record;
            record.differs(s, s, &[], &trashes).unwrap_or_default()
        };
        assert_eq!(says(record, &g.s), "");
        let mut s = g.s;
        s.fate.druid.as_mut().expect("three")[1] = crate::ids::Boon::of(id::THE_WINDS_GIFT);
        assert!(says(record, &s).contains("Druid's Boons are"), "{}", says(record, &s));
        let mut s = g.s;
        s.fate.boons &= s.fate.boons - 1;
        assert!(says(record, &s).contains("the nine Boons"), "{}", says(record, &s));
        let mut wisp = g;
        wisp.drain(id::WILL_O_WISP, 1);
        assert!(says(record, &wisp.s).contains("0 Will-o'-Wisps gained and 11 left"), "{}", says(record, &wisp.s));

        let shown = |c| Entry::Moved { player: P0, verb: Verb::RevealInPlace, count: 1, cards: vec![c], top: None };
        let reads = |s: &State, cards: &[CardId]| {
            let mut record = record;
            let log: Vec<Entry> = cards.iter().map(|&c| shown(c)).collect();
            record.differs(s, s, &log, &trashes).unwrap_or_default()
        };
        assert!(reads(&g.s, &[id::COPPER]).contains("not known to the other player"), "{}", reads(&g.s, &[id::COPPER]));
        let mut left = g;
        left.show_top(P0, 1);
        assert_eq!(reads(&left.s, &[id::COPPER]), "");
        assert_eq!(reads(&left.s, &[id::SILVER, id::COPPER]), "", "the last card shown is the top");
        assert!(reads(&left.s, &[id::COPPER, id::SILVER]).contains("not known to the other player"));

        g.play(id::DRUID);
        let mut chosen = record;
        chosen.see(Some(&g.s), &trashes, g.s.decision().expect("Druid asks"), card(id::THE_RIVERS_GIFT));
        assert_eq!((chosen.counts.received.iter().sum::<u64>(), chosen.rivers), (1, [1, 0]));
        g.step(card(id::THE_RIVERS_GIFT));
        let receipt = |player, fate| Entry::Received { player, fate };
        let river = receipt(P0, id::THE_RIVERS_GIFT);
        let unlike = [
            vec![],
            vec![receipt(P0, id::THE_SEAS_GIFT)],
            vec![receipt(P0.other(), id::THE_RIVERS_GIFT)],
            vec![river.clone(), river.clone()],
        ];
        for log in unlike {
            let e = { chosen }.differs(&g.s, &g.s, &log, &trashes).unwrap_or_default();
            assert!(e.contains("the log shows the Boons"), "{log:?}: {e}");
        }
        assert!({ record }.differs(&g.s, &g.s, &[river.clone()], &trashes).is_some(), "received, not chosen");
        assert_eq!(chosen.differs(&g.s, &g.s, &[river], &trashes), None, "owed until the turn is over");
        let mut over = g.s;
        over.turn.number += 1;
        let mut undrawn = chosen;
        let e = undrawn.differs(&g.s, &over, &[], &trashes).unwrap_or_default();
        assert!(e.contains("drawn at the end of the turn"), "{e}");
        while g.asks().map(|a| a.2) != Some(1) {
            g.step(Choice::Stop);
        }
        let window = g.s.decision().expect("the end-of-turn window");
        let mut drew = chosen;
        drew.see(Some(&g.s), &trashes, window, card(id::THE_RIVERS_GIFT));
        assert_eq!((drew.drawn, drew.wrong), ([1, 0], None));
        let mut early = g;
        early.arrange(P0, &[id::COPPER; 3], &[id::COPPER; 9], &[], &[]);
        let mut drew = chosen;
        drew.see(Some(&early.s), &trashes, window, card(id::THE_RIVERS_GIFT));
        assert!(drew.wrong.is_some_and(|w| w.contains("before the hand for the next turn")), "{:?}", drew.wrong);
    }

    /// Both agents play Werewolf by day and at Night, and every Hex is turned over and received and
    /// every State taken by each.
    #[test]
    fn selfcheck_runs_clean_with_werewolf() {
        for agent in [Agent::Uniform, Agent::Greedy] {
            let r = run(&Config { games: 600, seed: 39, agent, turn_cap: 400, pool: &WEREWOLF_POOL });
            println!("{r}");
            assert_eq!(r.failures(), 0, "{r}");
            let w = r.werewolves;
            assert!(w.games > 200 && w.returned > 10 && w.trashed > 10, "{w:?}");
            assert!(w.turned.iter().zip(w.received).all(|(&t, n)| n > 5 && t >= n), "{w:?}");
            assert!(w.taken.iter().filter(|&&n| n > 5).count() >= 3, "{w:?}");
        }
    }

    /// The Hex record reports what differs from the log: a Hex turned over by nothing, a receipt
    /// and a State that no Hex gives, a State that stays or goes unsaid, a turn's rule that no
    /// State set, a Hex missing from both piles, a purchase at Night, a card put back in sight of
    /// the other player.
    #[test]
    fn the_hex_record_reports_each_difference() {
        use kit::{card, Game, P0, P1};
        let mut g = Game::new(&["Werewolf", "Village"]);
        g.arrange(P0, &[id::WEREWOLF; 3], &[id::COPPER; 9], &[], &[]);
        g.arrange(P1, &[id::ESTATE; 5], &[id::COPPER; 9], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Night);
        let record = HexRecord::of(&g.s).expect("a game with Werewolf");
        let says = |r: HexRecord, s: &State, log: &[Entry]| {
            let mut r = r;
            r.differs(s, s, (log, &vec![0; log.len()]), log).unwrap_or_default()
        };
        assert_eq!(says(record, &g.s, &[]), "");
        let turned = Entry::Fate { deck: FateDeck::Hexes, index: 0 };
        let plays = Entry::Played { player: P0, card: id::WEREWOLF, how: crate::view::Play::Entered };
        let state = |taken| Entry::State { player: P1, state: StateCard::Deluded, taken };
        let mut unasked = g.s;
        unasked.fate.hexes &= !1;
        let coin = Entry::Played { player: P0, card: id::COIN_OF_THE_REALM, how: crate::view::Play::Entered };
        let mut call = record;
        let kind = crate::decision::DecisionKind { asker: Asker::Turn(Phase::Night), step: 1 };
        call.see(&g.s, Decision { actor: P0, subject: P0, kind }, card(id::COIN_OF_THE_REALM));
        assert_eq!(says(call, &g.s, std::slice::from_ref(&coin)), "", "called after a Werewolf");
        assert!(says(call, &g.s, &[coin.clone(), coin.clone()]).contains("played at Night"), "one call, one entry");
        for (log, s, says_so) in [
            (vec![coin], &g.s, "Coin of the Realm played at Night"),
            (vec![turned.clone()], &unasked, "a Hex turned over in Night with 0 owed"),
            (vec![plays.clone()], &g.s, "1 Hexes not turned over"),
            (vec![plays.clone(), turned.clone(), turned.clone()], &unasked, "with 0 owed"),
            (vec![plays, turned], &unasked, "did not come"),
            (vec![Entry::Received { player: P1, fate: id::GREED }], &g.s, "was not turned over for them"),
            (vec![state(true)], &g.s, "which no Hex gave"),
            (vec![state(false)], &g.s, "which they did not hold"),
            (vec![], &unasked, "the Hex deck is"),
        ] {
            let e = says(record, s, &log);
            assert!(e.contains(says_so), "{log:?}: {e}");
        }
        let mut aside = g;
        aside.run_steps(&[crate::turn::Step::RevealTop { player: P1, n: 2 }]);
        assert!(says(record, &aside.s, &[]).contains("still set aside"));
        let mut held = g;
        held.hold(P1, StateCard::Miserable);
        assert!(says(record, &held.s, &[]).contains("holds the States"), "{}", says(record, &held.s, &[]));
        let mut kept = g;
        kept.hold(P0, StateCard::Deluded);
        let mut holder = record;
        holder.held[0].take(StateCard::Deluded);
        assert!(says(holder, &kept.s, &[]).contains("still held in the Night phase"));
        let mut ruled = g.s;
        ruled.turn.flags |= crate::turn::Flag::NoActionBuys.bit();
        assert!(says(record, &ruled, &[]).contains("the turn's rules are"));
        // A Fool takes the Lost in the Woods from the other player in the step that returns Deluded.
        let lost = |player, taken| Entry::State { player, state: StateCard::LostInTheWoods, taken };
        let deluded = Entry::State { player: P0, state: StateCard::Deluded, taken: false };
        assert_eq!(says(holder, &ruled, &[lost(P1, false), lost(P0, true), deluded]), "");
        let night = g.s.decision().expect("Night");
        let mut bought = record;
        bought.see(&g.s, night, card(id::VILLAGE));
        assert!(says(bought, &g.s, &[]).contains("no Night card"));
        let mut haunted = record;
        haunted.haunted = Some(P1);
        assert_eq!(says(haunted, &g.s, &[]), "");
        let mut shown = g;
        shown.show_top(P1, 1);
        assert!(says(haunted, &shown.s, &[]).contains("put back for Haunting"));
    }

    /// A Reckless Werewolf turns over Haunting and then Bad Omens, which puts two Coppers on the
    /// deck in sight of all (Dominion-Nocturne-Rules p.10). The attacker then pays off a Debt, a
    /// choice `play_one` keeps from the record: the known top of the deck is no longer the card put
    /// back for Haunting, and the record agrees with the engine after each step.
    #[test]
    fn the_card_put_back_for_haunting_is_checked_in_its_own_step_only() {
        use kit::{card, Game, P0, P1};
        let mut g = Game::traits(&["Werewolf"], &[], &[("Reckless", "Werewolf")]);
        g.arrange(P0, &[id::WEREWOLF], &[id::COPPER; 9], &[], &[]);
        let theirs = [id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P1, &theirs, &[], &[], &[id::COPPER; 2]);
        g.set_debt(P0, 2);
        g.set_hexes(&[id::HAUNTING]);
        g.action_phase();
        g.until(P0, Phase::Night);
        g.s.turn.coins = 2;
        g.play(id::WEREWOLF);
        g.set_hexes(&[id::BAD_OMENS]);
        let mut record = HexRecord::of(&g.s).expect("a game with Werewolf");
        (record.left, record.last, record.owed) = (g.s.fate.hexes, Some((P0, id::WEREWOLF)), 1);
        for (c, asker) in [(card(id::COPPER), Asker::Card(id::HAUNTING)), (Choice::PAY_DEBT, Asker::Turn(Phase::Night))]
        {
            let (before, d) = (g.s, g.s.decision().expect("a decision"));
            assert_eq!(d.kind.asker, asker);
            if c != Choice::PAY_DEBT {
                record.see(&before, d, c);
            }
            let mut watched = Watched { inner: g.rng, journal: Journal::default() };
            g.s.step_with(c, &mut watched, &mut Steps::new()).expect("a legal choice");
            let (log, latest) = (watched.journal.seen_by(P0), watched.journal.latest_turn_seen_by(P0));
            assert_eq!(record.differs(&before, &g.s, (&log, &vec![0; log.len()]), &latest), None, "{c:?}: {log:?}");
            assert_eq!(g.s.observe(P0).deck_position(P1, 0), Some(Position::Known(id::COPPER)));
        }
        assert_eq!((g.s.tokens[P0.index()].debt, g.asks()), (1, Some((P0, Asker::Turn(Phase::Night), 0))));
    }

    /// Deluded and Envious hold for the turn they are returned in (Dominion-Nocturne-Rules p.10),
    /// also when one step ends that turn and stops in a later one, as with Debt that leaves nothing
    /// to buy. P0 answers its last Action decision, and the step stops at the Treasure decision of
    /// the next turn (P1's, P0's Outpost turn, P1's possessed turn), or runs through all of a turn
    /// of P1 without cards, whose Clean-up moves none and so leaves no act in the log. The record
    /// agrees with the engine, and reports the rule left out of its turn or in force in the next.
    #[test]
    fn a_state_s_rule_ends_with_its_turn_also_inside_one_step() {
        use crate::turn::Flag;
        use kit::{Game, TurnKind::*, P0, P1};
        let coppers = [id::COPPER; 12];
        for (first, theirs, holder, stop, holds) in [
            (Choice::Stop, &[id::COPPER][..], P0, (P1, Normal, 2, Phase::Treasure), false),
            (Choice::Stop, &[id::COPPER], P1, (P1, Normal, 2, Phase::Treasure), true),
            (Choice::Card(id::OUTPOST), &[id::COPPER], P0, (P0, Outpost, 2, Phase::Treasure), false),
            (Choice::Card(id::POSSESSION), &[id::COPPER], P1, (P1, Possessed, 2, Phase::Treasure), true),
            (Choice::Card(id::POSSESSION), &[], P1, (P1, Normal, 3, Phase::Action), false),
            (Choice::Stop, &[], P1, (P0, Normal, 3, Phase::Action), false),
        ] {
            for (state, flag) in [(StateCard::Deluded, Flag::NoActionBuys), (StateCard::Envious, Flag::EnviousTreasure)]
            {
                let mut g = Game::new(&["Werewolf", "Outpost", "Possession"]);
                g.arrange(P0, &[id::OUTPOST, id::POSSESSION], &coppers, &[], &[]);
                g.arrange(P1, theirs, &coppers, &[], &[]);
                [P0, P1].into_iter().for_each(|p| g.set_debt(p, 5));
                g.hold(holder, state);
                g.action_phase();
                let mut record = HexRecord::of(&g.s).expect("a game with Werewolf");
                record.held[holder.index()].take(state);
                let before = g.s;
                let mut watched = Watched { inner: g.rng, journal: Journal::default() };
                g.s.step_with(first, &mut watched, &mut Steps::new()).expect("a legal choice");
                let (player, kind, number) = g.turn();
                assert_eq!((player, kind, number, g.s.turn.phase), stop, "{state:?}");
                assert_eq!((g.states(holder), g.s.turn.has(flag)), (vec![], holds), "{state:?} {stop:?}");

                let (log, latest) = (watched.journal.seen_by(P0), watched.journal.latest_turn_seen_by(P0));
                assert_eq!(
                    { record }.differs(&before, &g.s, (&log, &vec![0; log.len()]), &latest),
                    None,
                    "{state:?} {stop:?}"
                );
                g.s.turn.flags ^= flag.bit();
                let e = record.differs(&before, &g.s, (&log, &vec![0; log.len()]), &latest).unwrap_or_default();
                assert!(e.contains("the turn's rules are"), "{state:?} {stop:?}: {e}");
            }
        }
    }

    /// A card a Will-o'-Wisp shows and leaves on the deck (over two coins, Dominion-Nocturne-Rules
    /// p.9) is known to both players there; once its owner draws it, both know it is in that hand,
    /// and nothing of the other cards drawn. Drawn in the same step in two ways: in the next hand,
    /// when Debt leaves nothing to buy and the turn runs through Clean-up (with cards left in the
    /// deck, and with a shuffle beneath the card shown), and by the second play of Throne Room,
    /// which shows the next card. The Druid record agrees, and reports the other player
    /// forgetting the card in the hand.
    #[test]
    fn a_shown_card_drawn_in_the_same_step_is_known_in_the_hand() {
        use kit::{card, Game, P0, P1};
        let coppers = [id::COPPER; 12];
        let below = [&[id::ESTATE, id::DUCHY][..], &coppers].concat();
        let two = [&[id::ESTATE, id::DUCHY, id::GOLD][..], &coppers].concat();
        for (first, deck, discard, debt, top) in [
            (id::WILL_O_WISP, &below[..], &[][..], 5, Position::Unknown),
            (id::WILL_O_WISP, &[id::ESTATE, id::DUCHY][..], &coppers[..], 5, Position::Unknown),
            (id::THRONE_ROOM, &two[..], &[][..], 0, Position::Known(id::GOLD)),
        ] {
            let mut g = Game::new(&["Druid", "Throne Room"]);
            let hand = [first, id::WILL_O_WISP, id::ESTATE];
            g.arrange(P0, if debt > 0 { &hand[1..] } else { &hand }, deck, &[], discard);
            g.set_debt(P0, debt);
            g.action_phase();
            if debt == 0 {
                g.play(id::THRONE_ROOM);
            }
            let mut record = DruidRecord::of(&g.s).expect("a game with Druid");
            let mut watched = Watched { inner: g.rng, journal: Journal::default() };
            g.s.step_with(card(id::WILL_O_WISP), &mut watched, &mut Steps::new()).expect("a legal play");
            assert_eq!(g.turn().0, if debt > 0 { P1 } else { P0 });
            let hand = Loc::Hand(P0);
            assert_eq!((g.seen(P1, hand, id::DUCHY), g.known(P1, hand)), (1, 1), "{first:?}");
            assert_eq!(g.s.observe(P1).deck_position(P0, 0), Some(top), "{first:?}");

            let log = watched.journal.in_order_seen_by(P0);
            assert!(record.shown_stays_known(&g.s, &log), "{first:?}");
            g.s.zones.own[P0.index()].hand_seen = Counts::default();
            assert!(!record.shown_stays_known(&g.s, &log), "{first:?}: forgotten in the hand");
        }
    }

    /// Throne Room on Seer: the first play takes a Village and leaves two Golds, and the second
    /// play draws one of them. Which one the log does not say, so the Golds are no longer
    /// followed; the Village taken still is.
    #[test]
    fn a_card_taken_stays_followed_when_a_card_of_several_shown_is_drawn() {
        use kit::{card, Game, P0, P1};
        let mut g = Game::new(&["Druid", "Seer", "Throne Room", "Village"]);
        let top = [id::COPPER, id::VILLAGE, id::GOLD, id::GOLD, id::CURSE, id::DUCHY, id::CURSE];
        g.arrange(P0, &[id::THRONE_ROOM, id::SEER], &top, &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        let mut record = DruidRecord::of(&g.s).expect("a game with Druid");
        let mut watched = Watched { inner: g.rng, journal: Journal::default() };
        g.s.step_with(card(id::SEER), &mut watched, &mut Steps::new()).expect("a legal play");
        let log = watched.journal.in_order_seen_by(P0);
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::VILLAGE), 1);
        assert!(record.shown_stays_known(&g.s, &log));
        g.s.zones.own[P0.index()].hand_seen = Counts::default();
        assert!(!record.shown_stays_known(&g.s, &log), "forgotten in the hand");
    }

    /// The cards of two of the lists joined here, met for the first time: each pair played by hand,
    /// with the self-check's records over the same play.
    fn paired(g: kit::Game, script: &[Choice]) -> kit::Game {
        let (game, _) = checked(g, script, 1);
        assert_eq!(game.failure, None);
        let mut played = g;
        script.iter().for_each(|&c| played.step(c));
        played
    }

    #[test]
    fn barbarian_and_modify_with_what_answers_a_trash() {
        use kit::{Game, P0, P1};
        let piles = ["Barbarian", "Modify", "Rats", "Squire", "Village", "Militia"];
        let start = |hand: &[CardId], victim: &[CardId]| {
            let k = Kingdom::from_names(&piles, &["Tomb"]).expect("cards the loop runs");
            let mut g = Game::of(k, Rules::default(), 17);
            g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
            g.arrange(P1, &[id::ESTATE; 3], victim, &[], &[]);
            g.action_phase();
            g
        };
        // The victim trashes Rats: its owner draws and takes Tomb's token, in the order chosen, then
        // gains a cheaper Action. Under three coins, Squire brings an Attack and a Curse.
        let script = [id::BARBARIAN, id::RATS, id::VILLAGE].map(Choice::Card);
        let g = paired(start(&[id::BARBARIAN], &[id::RATS, id::COPPER, id::COPPER]), &script);
        assert_eq!((g.vp_tokens(), g.size(Loc::Hand(P1))), ([0, 1], 4));
        assert_eq!(g.count(Loc::Discard(P1), id::VILLAGE), 1);
        let script = [id::BARBARIAN, id::SQUIRE, id::MILITIA].map(Choice::Card);
        let g = paired(start(&[id::BARBARIAN], &[id::SQUIRE, id::COPPER]), &script);
        assert_eq!(g.vp_tokens(), [0, 1]);
        let gained = [id::MILITIA, id::CURSE].map(|c| g.count(Loc::Discard(P1), c));
        assert_eq!(gained, [1, 1]);
        // Modify trashes the same two from the hand, then takes its card and Action.
        let cards = [id::MODIFY, id::RATS, id::RATS].map(Choice::Card);
        let script = [&cards[..], &[Choice::Mode(0)]].concat();
        let g = paired(start(&[id::MODIFY, id::RATS, id::ESTATE], &[id::COPPER]), &script);
        assert_eq!((g.vp_tokens(), g.size(Loc::Hand(P0)), g.actions()), ([1, 0], 3, 1));
        let cards = [id::MODIFY, id::SQUIRE, id::SQUIRE, id::MILITIA].map(Choice::Card);
        let script = [&cards[..], &[Choice::Mode(0)]].concat();
        let g = paired(start(&[id::MODIFY, id::SQUIRE, id::ESTATE], &[id::COPPER]), &script);
        assert_eq!((g.vp_tokens(), g.count(Loc::Discard(P0), id::MILITIA)), ([1, 0], 1));
    }

    /// Reckless has Courier follow its instructions twice: two coins, two cards discarded from the
    /// deck and two plays from the pile. A Reckless card that Courier plays is followed twice too.
    #[test]
    fn courier_with_reckless() {
        use kit::{Game, P0};
        let start = |on: &str| {
            let mut g = Game::traits(&["Courier", "Village", "Smithy"], &["Reckless"], &[("Reckless", on)]);
            g.arrange(P0, &[id::COURIER], &[id::COPPER; 8], &[], &[id::VILLAGE, id::SMITHY]);
            g.action_phase();
            g
        };
        let script = [id::COURIER, id::VILLAGE, id::SMITHY].map(Choice::Card);
        let g = paired(start("Courier"), &script);
        assert_eq!((g.coins(), g.actions()), (2, 2));
        assert_eq!([id::VILLAGE, id::SMITHY].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
        let g = paired(start("Smithy"), &[id::COURIER, id::SMITHY].map(Choice::Card));
        assert_eq!((g.coins(), g.size(Loc::Hand(P0))), (1, 6));
    }

    /// A Lost City bought with Town's Buy draws for the other player, and an Innkeeper's draw and
    /// discard follow a Lost City.
    #[test]
    fn town_and_innkeeper_with_lost_city() {
        use kit::{card, Game, P0, P1};
        let mut g = Game::new(&["Town", "Innkeeper", "Lost City"]);
        g.arrange(P0, &[id::TOWN], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::ESTATE; 2], &[id::COPPER; 3], &[], &[]);
        g.action_phase();
        let script = [Choice::Card(id::TOWN), Choice::Mode(1)];
        let mut after = paired(g, &script);
        assert_eq!((after.coins(), after.buys()), (2, 2));
        after.add_coins(3);
        after.until(P0, Phase::Buy);
        after.step(card(id::LOST_CITY));
        assert_eq!(after.size(Loc::Hand(P1)), 3);
        let mut g = Game::new(&["Town", "Innkeeper", "Lost City"]);
        g.arrange(P0, &[id::LOST_CITY, id::INNKEEPER], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        let script = [Choice::Card(id::LOST_CITY), Choice::Card(id::INNKEEPER), Choice::Mode(2)];
        // The six Coppers discarded are the only choice.
        let g = paired(g, &script);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1, 2));
    }

    /// Modify's gain and Barbarian's are no purchases: with a Haggler and a Hoard in play (the
    /// Hoard played by Courier), neither brings a card with it.
    #[test]
    fn gains_that_are_no_purchase_wake_no_haggler_or_hoard() {
        use kit::{Game, P0, P1};
        let piles = ["Modify", "Barbarian", "Courier", "Haggler", "Hoard", "Village"];
        let mut g = Game::new(&piles);
        // Four Villages: three give the Actions, the fourth is Modify's card to trash.
        let hand = [&[id::VILLAGE; 4][..], &[id::HAGGLER, id::COURIER, id::MODIFY, id::BARBARIAN]].concat();
        g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[id::HOARD]);
        g.arrange(P1, &[id::ESTATE; 3], &[id::HAGGLER, id::COPPER], &[], &[]);
        g.action_phase();
        let before = [id::VILLAGE, id::VILLAGE, id::VILLAGE, id::HAGGLER, id::COURIER, id::HOARD];
        let modify = [id::MODIFY, id::VILLAGE].map(Choice::Card);
        let gains = [Choice::Mode(1), Choice::Card(id::DUCHY)];
        // The victim trashes a Haggler and takes a cheaper Action.
        let barbarian = [id::BARBARIAN, id::VILLAGE].map(Choice::Card);
        let script = [&before.map(Choice::Card)[..], &modify, &gains, &barbarian].concat();
        let g = paired(g, &script);
        assert_eq!([id::DUCHY, id::GOLD].map(|c| g.count(Loc::Discard(P0), c)), [1, 0]);
        assert_eq!(g.count(Loc::InPlay(P0), id::HOARD), 1);
        assert_eq!(g.count(Loc::Discard(P1), id::VILLAGE), 1);
    }

    /// First Mate plays both Hunters, then draws up to six.
    #[test]
    fn hunter_with_first_mate() {
        use kit::{Game, P0};
        let mut g = Game::new(&["Hunter", "First Mate", "Village"]);
        let top = [id::VILLAGE, id::COPPER, id::ESTATE, id::VILLAGE, id::COPPER, id::ESTATE, id::COPPER, id::COPPER];
        g.arrange(P0, &[id::FIRST_MATE, id::HUNTER, id::HUNTER], &top, &[], &[]);
        g.action_phase();
        let script = [id::FIRST_MATE, id::HUNTER, id::HUNTER].map(Choice::Card);
        let g = paired(g, &script);
        assert_eq!((g.count(Loc::InPlay(P0), id::HUNTER), g.size(Loc::Hand(P0)), g.actions()), (2, 6, 2));
    }

    /// Cards of one name that Wandering Minstrel shows lie on top in any order: they are
    /// followed, and a player who does not know them there is reported. Of two names, they are
    /// not followed.
    #[test]
    fn minstrel_s_cards_of_one_name_are_followed() {
        let mut g = kit::Game::new(&["Druid", "Wandering Minstrel", "Village", "Smithy"]);
        g.arrange(kit::P0, &[], &[id::COPPER; 4], &[], &[]);
        for (cards, followed) in [([id::VILLAGE, id::VILLAGE], true), ([id::VILLAGE, id::SMITHY], false)] {
            let play = Entry::Played { player: kit::P0, card: id::WANDERING_MINSTREL, how: Play::Entered };
            let shown =
                Entry::Moved { player: kit::P0, verb: Verb::RevealInPlace, count: 2, cards: cards.to_vec(), top: None };
            let mut record = DruidRecord::of(&g.s).expect("a game with Druid");
            assert_eq!(!record.shown_stays_known(&g.s, &[play, shown]), followed, "{cards:?}");
        }
    }

    /// The settling rule (`Zones::pinned`) on real games: a table this large never fills, so
    /// the same games are played again with every record the rule allows settled at every
    /// entry into play. Settling hides no card that a later step reads, so each game follows
    /// the same path: the digest of every game (`fold_step`: each step's decision, choice and
    /// public counts, then the game's result and last turn) is equal with the switch off and
    /// on, game by game, fewer records are live at once, and every line of the two reports but
    /// `maxima` is equal. A rule that pinned the hosts but not the cards that played them
    /// changes the paths: the review of pull request 33 planted it by hand,
    /// `check_mutations.sh` keeps it.
    #[test]
    fn settling_every_record_the_rule_allows_changes_no_trajectory() {
        for agent in [Agent::Uniform, Agent::Greedy] {
            let cfg = Config { games: 1000, seed: 20261216, agent, turn_cap: 400, pool: &KINGDOM_CARDS };
            let per_game = |checks: Checks| -> Vec<(u64, Option<String>, usize)> {
                let ranges = par::ranges(cfg.games, par::threads());
                par::map(&ranges, par::threads(), |range| {
                    range
                        .map(|g| {
                            let game = play_one(&cfg, g, checks, &mut |_, _, _| {});
                            (game.digest, game.failure.map(|(_, e)| format!("game {g}: {e}")), game.measure.records)
                        })
                        .collect::<Vec<_>>()
                })
                .concat()
            };
            let lazy = per_game(CHECKS);
            let eager = per_game(Checks { eager: true, ..CHECKS });
            assert_eq!((lazy.len(), eager.len()), (1000, 1000), "{agent:?}");
            let first = lazy.iter().zip(&eager).position(|(l, e)| l.0 != e.0);
            assert_eq!(first, None, "{agent:?}: the first game whose path differs with every record settled");
            let (lazy_report, eager_report) = (
                run_with(&cfg, CHECKS, par::threads()),
                run_with(&cfg, Checks { eager: true, ..CHECKS }, par::threads()),
            );
            let lines =
                |r: &Report| r.to_string().lines().filter(|l| !l.starts_with("maxima")).collect::<Vec<_>>().join("\n");
            assert_eq!(lines(&lazy_report), lines(&eager_report), "{agent:?}: every line of the report but maxima");
            let failed = eager.iter().chain(&lazy).find_map(|e| e.1.as_ref());
            assert_eq!(failed, None, "{agent:?}");
            let most = |v: &[(u64, Option<String>, usize)]| v.iter().map(|e| e.2).max().unwrap_or(0);
            assert!(most(&eager) < most(&lazy), "records settled: {} of {}", most(&eager), most(&lazy));
        }
    }

    /// The `extra_turns` line counts each extra turn under its own kind. P0 plays Outpost and
    /// Possession, then Outpost again in its Outpost turn: one Outpost turn and one possessed
    /// turn start, and one Outpost turn is left untaken as P0's third in a row. Over a kingdom
    /// of Outpost alone the report counts Outpost turns and no possessed turn.
    #[test]
    fn the_extra_turn_counters_count_each_kind_under_its_own_name() {
        use crate::selfcheck::kit::{Game, TurnKind, P0};
        let mut g = Game::new(&["Possession", "Outpost", "Village"]);
        let hand = [id::VILLAGE, id::OUTPOST, id::POSSESSION, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[id::COPPER, id::OUTPOST, id::COPPER, id::COPPER], &[id::COPPER; 10], &[]);
        g.action_phase();
        hand[..3].iter().for_each(|&c| g.play(c));
        g.next_turn();
        g.action_phase();
        g.play(id::OUTPOST);
        while g.turn() != (P0, TurnKind::Normal, 5) {
            g.next_turn();
        }
        assert_eq!((g.max.extra_turns, g.max.extra_turns_not_taken), ([1, 1], [1, 0]));
        let r = run(&Config { games: 5, seed: 11, agent: Agent::Greedy, turn_cap: 400, pool: &["Outpost"] });
        assert!(r.extra_turns[0] > 0 && r.extra_turns[1] == 0 && r.extra_turns_not_taken[1] == 0, "{r}");
    }

    /// The printed `extra_turns` line names each counter after the field it prints: in a report
    /// whose five numbers differ, and in the report of a game that takes both kinds of extra
    /// turn.
    #[test]
    fn the_printed_extra_turns_line_carries_each_counter_under_its_own_name() {
        fn printed(r: &Report) -> Vec<(String, u64)> {
            let shown = r.to_string();
            let line = shown.lines().find(|l| l.starts_with("extra_turns ")).expect("an extra_turns line");
            let pairs = line.split(' ').skip(1).map(|kv| kv.split_once('=').expect("name=number"));
            pairs.map(|(k, v)| (k.to_string(), v.parse().expect("a number"))).collect()
        }
        let named = |r: &Report| {
            [
                ("outpost", r.extra_turns[0]),
                ("possessed", r.extra_turns[1]),
                ("queue_max", r.maxima.extra_turn_queue as u64),
                ("outpost_not_taken", r.extra_turns_not_taken[0]),
                ("possessed_not_taken", r.extra_turns_not_taken[1]),
            ]
            .map(|(k, v)| (k.to_string(), v))
            .to_vec()
        };
        let by_hand = Report {
            extra_turns: [3, 5],
            extra_turns_not_taken: [7, 11],
            maxima: Maxima { extra_turn_queue: 2, ..Maxima::default() },
            ..Report::default()
        };
        assert_eq!(printed(&by_hand), named(&by_hand));
        let r = run(&Config {
            games: 6,
            seed: 11,
            agent: Agent::Greedy,
            turn_cap: 400,
            pool: &["Possession", "Outpost", "Village"],
        });
        assert!(r.extra_turns[0] > 0 && r.extra_turns[1] > 0, "both kinds are taken: {r}");
        assert_eq!(printed(&r), named(&r), "{r}");
    }

    /// The `reserve` line names each counter after the field it prints, and a report in which no
    /// Reserve card was played has no such line, so a run over a pool without one prints what it
    /// printed before Ratcatcher ran.
    #[test]
    fn the_printed_reserve_line_carries_each_counter_under_its_own_name() {
        fn printed(r: &Report) -> Option<Vec<(String, u64)>> {
            let shown = r.to_string();
            let line = shown.lines().find(|l| l.starts_with("reserve "))?;
            let pairs = line.split(' ').skip(1).map(|kv| kv.split_once('=').expect("name=number"));
            Some(pairs.map(|(k, v)| (k.to_string(), v.parse().expect("a number"))).collect())
        }
        let x = Reserve {
            played_games: 2,
            called_games: 3,
            calls: 5,
            turns_with_two_calls: 7,
            possessed_calls: 11,
            empty_hand_calls: 13,
            throne_room_plays: 17,
            ..Reserve::default()
        };
        let named = [
            ("played_games", 2),
            ("called_games", 3),
            ("calls", 5),
            ("turns_with_two_calls", 7),
            ("possessed_calls", 11),
            ("empty_hand_calls", 13),
            ("throne_room_plays", 17),
        ]
        .map(|(k, v)| (k.to_string(), v))
        .to_vec();
        assert_eq!(printed(&Report { reserve: x, ..Report::default() }), Some(named));
        assert_eq!(printed(&Report::default()), None);
        let pool = &["Ratcatcher", "Throne Room", "Village", "Smithy"];
        let r = run(&Config { games: 20, seed: 5, agent: Agent::Uniform, turn_cap: 400, pool });
        let c = r.reserve;
        assert!(c.played_games > 0 && c.called_games > 0 && c.calls >= c.called_games, "{r}");
        assert_eq!(r.failures(), 0, "{r}");
    }

    /// Each counter counts its own case, from the choices: P0 calls two Ratcatchers in one
    /// window and Throne Room plays one; in P1's possessed turn P0 calls P1's, from an empty
    /// hand.
    #[test]
    fn the_reserve_counters_count_each_case_from_the_choices() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let mut g = Game::new(&["Ratcatcher", "Throne Room", "Possession"]);
        let mut seen = Reserve::default();
        let mut step = |g: &mut Game, c: Choice| {
            seen.see(&g.s, g.s.decision().expect("a decision"), c, None);
            g.step(c);
        };
        g.to_mat(P0, id::RATCATCHER);
        g.to_mat(P0, id::RATCATCHER);
        g.to_mat(P1, id::RATCATCHER);
        g.arrange(
            P0,
            &[id::COPPER; 5],
            &[id::ESTATE, id::THRONE_ROOM, id::RATCATCHER, id::POSSESSION, id::COPPER],
            &[id::COPPER; 9],
            &[],
        );
        g.arrange(P1, &[], &[], &[], &[]);
        g.next_turn();
        g.next_turn();
        step(&mut g, card(id::RATCATCHER));
        step(&mut g, card(id::ESTATE));
        step(&mut g, card(id::RATCATCHER));
        step(&mut g, card(id::COPPER));
        step(&mut g, card(id::THRONE_ROOM));
        step(&mut g, card(id::RATCATCHER));
        while g.s.decision().is_some_and(|d| d.kind.asker == Asker::Turn(Phase::Action)) {
            let c = if g.legal().contains(&card(id::POSSESSION)) { card(id::POSSESSION) } else { Choice::Stop };
            step(&mut g, c);
        }
        g.next_turn();
        assert_eq!(g.turn().1, crate::turn::TurnKind::Possessed);
        step(&mut g, card(id::RATCATCHER));
        let mut x = Reserve::default();
        x.absorb(&seen, true);
        let counts = [x.played_games, x.called_games, x.calls, x.turns_with_two_calls, x.possessed_calls];
        assert_eq!((counts, x.empty_hand_calls, x.throne_room_plays), ([1, 1, 3, 1, 1], 1, 1));
    }

    /// Each Band of Misfits counter counts its own case from the choices, and the printed line
    /// names each after its field. P0's Band of Misfits plays the Supply Throne Room, which plays
    /// a second Band of Misfits from hand: the Supply Ratcatcher, then the Supply Throne Room
    /// again, which plays Caravan. In P1's possessed turn a Throne Room from hand plays Caravan
    /// (not a Supply one: not counted) and P0 chooses for P1's Band of Misfits.
    #[test]
    fn the_misfits_counters_count_each_case_from_the_choices() {
        use crate::selfcheck::kit::{card, Game, P0, P1};
        let mut g = Game::new(&["Band of Misfits", "Throne Room", "Ratcatcher", "Caravan", "Possession"]);
        let mut seen = Misfits::default();
        let mut step = |g: &mut Game, c: CardId| {
            seen.see(&g.s, g.s.decision().expect("a decision"), card(c));
            g.step(card(c));
        };
        let hand = [id::BAND_OF_MISFITS, id::BAND_OF_MISFITS, id::CARAVAN, id::POSSESSION, id::COPPER];
        g.arrange(P0, &hand, &[id::COPPER; 3], &[id::COPPER; 9], &[]);
        let theirs = [id::THRONE_ROOM, id::CARAVAN, id::BAND_OF_MISFITS, id::COPPER, id::COPPER];
        g.arrange(P1, &theirs, &[id::COPPER; 5], &[id::COPPER; 9], &[]);
        g.action_phase();
        for c in [id::BAND_OF_MISFITS, id::THRONE_ROOM, id::BAND_OF_MISFITS, id::RATCATCHER, id::THRONE_ROOM] {
            step(&mut g, c);
        }
        step(&mut g, id::CARAVAN);
        step(&mut g, id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P1, crate::turn::TurnKind::Possessed, 2));
        for c in [id::THRONE_ROOM, id::CARAVAN, id::BAND_OF_MISFITS, id::RATCATCHER] {
            step(&mut g, c);
        }
        let mut x = Misfits::default();
        x.absorb(&seen, true);
        let counts = [x.played_games, x.supply_throne_rooms, x.supply_ratcatchers, x.throne_room_plays];
        assert_eq!((counts, x.supply_throne_room_durations, x.possessed_choices), ([1, 2, 2, 1], 1, 1));
        let shown = Report { misfits: x, ..Report::default() }.to_string();
        let line = shown.lines().find(|l| l.starts_with("misfits ")).expect("the line");
        let expected = "misfits played_games=1 supply_throne_rooms=2 supply_ratcatchers=2 throne_room_plays=1 \
                        supply_throne_room_durations=1 possessed_choices=1";
        assert_eq!(line, expected);
        assert!(!Report::default().to_string().contains("misfits"), "no line when none was played");
    }

    /// With Village the only pile Band of Misfits may choose, the run loop makes the choice
    /// itself (it returns it only at the first decision of a turn after one that returned
    /// nothing); the plays are still counted from that choice,
    /// so the count of Village plays matches the engine's (the 100,000-game run at seed 20261216
    /// failed this before the run loop's own answers were counted).
    #[test]
    fn a_choice_the_run_loop_makes_itself_is_counted() {
        let pool = &["Band of Misfits", "Village", "Laboratory", "Market", "Festival"];
        let r = run(&Config { games: 20, seed: 3, agent: Agent::Greedy, turn_cap: 400, pool });
        assert_eq!(r.failures(), 0, "{r}");
        let returned = r.kinds.get("Band of Misfits/0").copied().unwrap_or(0);
        let played = r.plays.get(&id::BAND_OF_MISFITS).copied().unwrap_or(0);
        assert!(returned < played, "the run loop made some choices: {r}");
    }

    /// The Band of Misfits counters count the choices the run loop makes itself too. With Throne
    /// Room the only pile Band of Misfits may choose (the other Actions cost 5), the choice of it
    /// is forced; games with `auto_single` do not return it, and the counter still counts every
    /// choice, so it is more than the decisions returned and no more than the plays.
    #[test]
    fn the_misfits_counters_count_a_choice_the_run_loop_makes_itself() {
        let pool = &["Band of Misfits", "Throne Room", "Laboratory", "Market", "Festival"];
        let r = run(&Config { games: 20, seed: 3, agent: Agent::Greedy, turn_cap: 400, pool });
        assert_eq!(r.failures(), 0, "{r}");
        let returned = r.kinds.get("Band of Misfits/0").copied().unwrap_or(0);
        let played = r.plays.get(&id::BAND_OF_MISFITS).copied().unwrap_or(0);
        let counted = r.misfits.supply_throne_rooms;
        assert!(
            returned < counted && counted <= played,
            "returned {returned}, counted {counted}, played {played}: {r}"
        );
    }

    /// `run` checks the state setup left before the first step: with a check that fails on any
    /// state, every game fails before its first step.
    #[test]
    fn run_checks_the_first_state_before_any_step() {
        fn fails(_: &State, _: &Counts, _: Bounds) -> Found {
            Some((Failure::Invariant, "planted failure".to_string()))
        }
        let r = run_with(
            &Config { games: 3, seed: 5, agent: Agent::Uniform, turn_cap: 400, pool: &KINGDOM_CARDS },
            Checks { step: fails, ..CHECKS },
            2,
        );
        assert_eq!((r.steps, r.invariant_failures), (0, 3), "{r}");
    }

    /// A game still going at the turn cap is stopped and counted as capped, not as a failure.
    #[test]
    fn run_counts_the_games_stopped_at_the_turn_cap() {
        let r = run(&Config { games: 4, seed: 5, agent: Agent::Greedy, turn_cap: 2, pool: &KINGDOM_CARDS });
        assert_eq!((r.capped, r.failures()), (4, 0), "{r}");
        assert!(r.turns <= 4 * 3, "{r}");
    }

    #[test]
    fn replays_end_equal_and_copies_are_independent() {
        let r =
            replay_check(&Config { games: 50, seed: 11, agent: Agent::Uniform, turn_cap: 400, pool: &KINGDOM_CARDS });
        println!("{r}");
        assert_eq!((r.replays_equal, r.copies_independent), (r.games, r.games), "{r}");
    }

    /// The baseline of the tests below: a state as setup left it passes every check.
    #[test]
    fn the_checks_pass_a_state_as_setup_left_it() {
        let (s, totals, bounds) = fixture();
        assert_eq!(check(&s, &totals, bounds), None);
        assert_eq!(check_end(&s, &Measure::default(), bounds.2), None);
    }

    /// The census: a state whose zones hold the cards of another kingdom, ten Smithies more.
    #[test]
    fn the_check_reports_a_census_that_differs_from_the_setup_totals() {
        let (mut s, totals, bounds) = fixture();
        let other = Kingdom::from_names(&["Village", "Smithy"], &[]).expect("runs");
        s.zones = other.start(Rules::default(), &mut Capped::test(3)).expect("setup").zones;
        failed(check(&s, &totals, bounds), Failure::Census, "census");
    }

    #[test]
    fn the_check_reports_a_zone_invariant_broken() {
        let (mut s, totals, bounds) = fixture();
        let estate = slot(&s, id::ESTATE);
        s.zones.break_discard_top(Player::P1, estate);
        failed(check(&s, &totals, bounds), Failure::Invariant, "discard top");
    }

    /// The stack bound: at the bound passes, one frame past it fails. The same for pending
    /// entries.
    #[test]
    fn the_check_reports_a_stack_or_pending_table_past_its_bound() {
        let (mut s, totals, (_, _, pinned)) = fixture();
        let depth = s.stack.len();
        assert_eq!(check(&s, &totals, (depth, 0, pinned)), None);
        failed(check(&s, &totals, (depth - 1, 0, pinned)), Failure::Invariant, "past its bound");
        s.pending.add(Player::P0, When::StartOfTurn, crate::state::Policy::NEXT_START, None, None);
        assert_eq!(check(&s, &totals, (depth, 1, pinned)), None);
        failed(check(&s, &totals, (depth, 0, pinned)), Failure::Invariant, "pending entries past the bound");
    }

    #[test]
    fn the_check_reports_a_selection_left_over() {
        let (mut s, totals, bounds) = fixture();
        let copper = slot(&s, id::COPPER);
        s.zones.select(Loc::Hand(Player::P0), copper);
        failed(check(&s, &totals, bounds), Failure::Invariant, "selection");
    }

    /// A window with nothing in it asks with no legal choice; the run loop closes such a window,
    /// so a state paused at one is broken.
    #[test]
    fn the_check_reports_a_decision_with_no_legal_choice() {
        let (mut s, totals, bounds) = fixture();
        s.stack.push(Frame::Engine(EngineFrame::Window(Window::new(When::StartOfTurn, Player::P0, About::Nothing))));
        assert!(s.decision().is_some() && s.legal().is_empty());
        failed(check(&s, &totals, (s.stack.len(), bounds.1, bounds.2)), Failure::Invariant, "no legal choice");
    }

    /// The plays counted from the choices against the engine's own count: a Copper played and
    /// counted once passes; counted none or twice fails.
    #[test]
    fn the_play_count_check_reports_a_mismatch() {
        let (mut s, _, _) = fixture();
        let d = s.decision().expect("the first decision");
        assert_eq!(d.kind.asker, Asker::Turn(Phase::Treasure));
        let before = s;
        let c = Choice::Card(id::COPPER);
        let mut plays = BTreeMap::new();
        plays_of(&s, d, c, &mut plays);
        s.step(c, &mut Capped::test(4)).expect("a Copper is in the first hand");
        assert_eq!(plays_match(&s, &before, &plays), None);
        for wrong in [0, 2] {
            plays.insert(id::COPPER, wrong);
            failed(plays_match(&s, &before, &plays), Failure::Invariant, "Copper played 1 times");
        }
    }

    /// Hand-built: P0 played one Wharf, and its next turn starts. The record is silent when it owes
    /// one Wharf, and reports none, two, and a Wharf of P1's that is not in play.
    #[test]
    fn the_owed_record_reports_a_wrong_count_and_a_card_gone() {
        use crate::selfcheck::kit::*;
        let mut g = Game::new(&["Wharf"]);
        g.arrange(P0, &[id::WHARF], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::WHARF);
        g.next_turn();
        let mut steps = Steps::measuring();
        while g.turn().0 == P1 {
            let c = if g.legal().contains(&Choice::Stop) { Choice::Stop } else { g.legal()[0] };
            g.s.step_with(c, &mut g.rng, &mut steps).expect("a legal choice");
        }
        let started = steps.take_started();
        let report = |owed: [i64; 2]| {
            let by = owed.map(|n| BTreeMap::from([(id::WHARF, n)]));
            OwedRecord { by, ..OwedRecord::default() }.started(&g.s, &started[0])
        };
        assert_eq!((started.len(), report([1, 0])), (1, None));
        for wrong in [[0, 0], [2, 0], [1, 1]] {
            assert!(report(wrong).is_some(), "{wrong:?}");
        }
    }

    /// The self-check's own records and checks on a hand-built game: `choices` in order, then Stop
    /// or the first legal choice until `turns` turns have started. Also returns the effects P0's
    /// cards had waiting for a later turn after the last of `choices`.
    fn checked(g: kit::Game, choices: &[Choice], turns: u16) -> (Game, u16) {
        checked_owing(g, OwedRecord::default(), choices, turns)
    }

    /// As a turn starts, an Amulet trashes a card and Sewers the last one of the hand, without a decision of
    /// its own; the turn has nothing more to ask and ends in the same step. The record reads whose turn
    /// that was, not whose it is after the step.
    #[test]
    fn a_trash_the_run_loop_answers_belongs_to_the_turn_it_was_asked_in() {
        use crate::selfcheck::kit::{card, id, P0};
        let k = Kingdom::from_names(&["Amulet"], &["Sewers"]).expect("cards the loop runs");
        let mut g = kit::Game::of(k, Rules::default(), 17);
        g.own(P0, id::SEWERS);
        g.arrange(P0, &[id::AMULET], &[id::ESTATE, id::ESTATE], &[], &[]);
        // Nothing costs nothing, so a turn without coins asks for no purchase.
        for free in [id::COPPER, id::CURSE] {
            let n = g.count(Loc::Supply, free);
            g.drain(free, n);
        }
        g.action_phase();
        let script = [card(id::AMULET), Choice::Mode(0)];
        let most = usize::MAX;
        let mut game = Game::of(&g.s, (most, most, most), CHECKS);
        game.failure = None;
        let (mut left, mut ended) = (script.into_iter(), false);
        while g.s.turn.number < 4 {
            let legal = g.legal();
            let trashes = [Choice::Mode(1), card(id::ESTATE), card(id::SEWERS)];
            let start = g.s.turn.number == 3;
            let after = trashes.into_iter().find(|c| start && legal.contains(c));
            let after = after.unwrap_or(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
            let c = left.next().unwrap_or(after);
            game.step(&mut g.s, c, &mut g.rng, &mut Steps::measuring());
            ended |= start && c == card(id::SEWERS) && g.s.turn.number > 3;
            assert_eq!(game.failure.take().map(|f| f.1), None, "{c:?}");
        }
        assert!(ended, "the step that trashes the last card ends the turn");
    }

    /// The second play of a Craftsman under a Procession takes the last card that costs one more than it, and
    /// its Debt ends the turn in the same step: the Procession has nothing to gain. With one more
    /// left it asks for it, or takes it without a question.
    #[test]
    fn a_procession_gains_nothing_when_its_card_took_the_last_one() {
        use crate::selfcheck::kit::{card, id, Loc, P0};
        for left in [1, 2] {
            let mut g = kit::Game::new(&["Procession", "Craftsman", "Ironworks"]);
            g.arrange(P0, &[id::PROCESSION, id::CRAFTSMAN], &[id::COPPER; 9], &[], &[]);
            g.action_phase();
            g.drain(id::PROCESSION, g.count(Loc::Supply, id::PROCESSION));
            g.drain(id::IRONWORKS, g.count(Loc::Supply, id::IRONWORKS) - left);
            let turn = g.s.turn.number;
            let script = [id::PROCESSION, id::CRAFTSMAN, id::SILVER, id::IRONWORKS].map(card);
            let most = usize::MAX;
            let mut game = Game::of(&g.s, (most, most, most), CHECKS);
            game.failure = None;
            for c in script {
                game.step(&mut g.s, c, &mut g.rng, &mut Steps::measuring());
                assert_eq!(game.failure.take().map(|f| f.1), None, "{left} left, {c:?}");
            }
            assert!(g.s.turn.number > turn, "the last step ends the turn");
            assert_eq!(g.count(Loc::Supply, id::IRONWORKS), 0, "{left} left");
        }
    }

    /// The plays a trashed Throne Room or a King's Cache under a Crypt had repeated are lost, and each
    /// record of later effects says so when the engine keeps them: the start of a turn (Caravan,
    /// Lighthouse, Astrolabe), the Curses of Swamp Hag, the card of a Haven, the
    /// group of a Gear.
    #[test]
    fn the_records_judge_what_a_card_that_left_play_had_repeated() {
        use crate::selfcheck::kit::{card, id, P0};
        let throned = |c: CardId, more: &[CardId]| {
            let mut hand = vec![id::PROCESSION, id::THRONE_ROOM, c];
            hand.extend(more);
            let script: Vec<Choice> = hand.iter().map(|&c| card(c)).collect();
            (vec!["Procession", "Throne Room", c.name()], hand, script)
        };
        let cached = {
            // The second Crypt is there to be asked about, before the turn ends.
            let hand = vec![id::CRYPT, id::CRYPT, id::KINGS_CACHE, id::ASTROLABE];
            let script = [id::KINGS_CACHE, id::ASTROLABE, id::CRYPT, id::KINGS_CACHE];
            let script: Vec<Choice> = script.iter().map(|&c| card(c)).collect();
            (vec!["Crypt", "King's Cache", "Astrolabe"], hand, script)
        };
        let games = [
            (throned(id::CARAVAN, &[]), "started a turn with"),
            (throned(id::LIGHTHOUSE, &[]), "started a turn with"),
            (throned(id::HAVEN, &[id::GOLD, id::DUCHY]), "Haven"),
            (throned(id::GEAR, &[id::GOLD, id::GOLD, id::DUCHY, id::DUCHY]), "groups hold"),
            (throned(id::SWAMP_HAG, &[]), "last for the players"),
            (cached, "started a turn with"),
        ];
        for ((piles, hand, script), says) in games {
            for planted in [false, true] {
                let mut g = kit::Game::new(&piles);
                g.arrange(P0, &hand, &[id::COPPER; 30], &[], &[]);
                g.action_phase();
                let most = usize::MAX;
                let mut game = Game::of(&g.s, (most, most, most), CHECKS);
                game.failure = None;
                let lasts = CardId::by_name(piles[2]).and_then(|c| g.s.slot_of(c));
                let (mut left, mut kept, last) = (script.iter().copied().peekable(), 0, g.s.turn.number + 3);
                while game.failure.is_none() && g.s.turn.number < last {
                    let legal = g.legal();
                    let after = if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] };
                    let c = left.next_if(|c| legal.contains(c)).unwrap_or(after);
                    game.step(&mut g.s, c, &mut g.rng, &mut Steps::measuring());
                    if planted {
                        let zones = &g.s.zones;
                        let card =
                            |ix: &usize| zones.is_live(*ix) && zones.find(zones.handle(*ix)).map(|r| r.card()) == lasts;
                        if let Some(host) = (0..crate::zones::IN_PLAY_CAP).find(card) {
                            kept += g.s.pending.keep_the_lost(host);
                        }
                    }
                }
                let found = game.failure.map(|f| f.1);
                if planted {
                    assert!(kept > 0, "{piles:?}: nothing was lost");
                    assert!(found.as_ref().is_some_and(|e| e.contains(says)), "{piles:?}: {found:?}");
                } else {
                    assert_eq!(found, None, "{piles:?}");
                }
            }
        }
    }

    /// A card gained to the hand as the turn starts, which a Favor then puts onto the deck, is not in
    /// the hand the turn opens with; the second Port, gained to the discard pile, never was.
    #[test]
    fn a_card_gained_to_the_hand_at_the_start_goes_onto_the_deck_for_a_favor() {
        use kit::{card, P0};
        let lodge = card(id::TRAPPERS_LODGE);
        for lodged in [&[][..], &[lodge]] {
            let k = Kingdom::from_names(&["Cobbler", "Underling", "Port"], &["Trappers' Lodge"]).expect("runs");
            let mut g = kit::Game::of(k, Rules::default(), 17);
            g.arrange(P0, &[id::COBBLER], &[id::COPPER; 12], &[], &[]);
            g.until(P0, Phase::Night);
            // Cobbler, the other player's turn, and Cobbler's gain as P0's next turn starts.
            let (mut ahead, mut script) = (g, vec![card(id::COBBLER)]);
            ahead.step(script[0]);
            while ahead.asks().is_none_or(|a| a.1 != Asker::Card(id::COBBLER)) {
                let take = ahead.legal().contains(&card(id::COBBLER));
                script.push(if take { card(id::COBBLER) } else { Choice::Stop });
                ahead.step(script[script.len() - 1]);
            }
            script.push(card(id::PORT));
            script.extend(lodged);
            let (game, _) = checked(g, &script, 3);
            assert_eq!(game.failure, None, "{lodged:?}");
        }
    }

    /// The Earth's Gift finds no Treasure to discard, and Cave Dwellers then discards and draws: the
    /// card discarded is the Ally's, not the Boon's.
    #[test]
    fn cave_dwellers_after_a_boon_at_the_start_of_a_turn_has_its_own_discard() {
        use kit::{card, P0, P1};
        let k = Kingdom::from_names(&["Fool", "Underling"], &["Cave Dwellers"]).expect("runs");
        let mut g = kit::Game::of(k, Rules::default(), 17);
        // Each player starts with a Favor: P0's first turn asks at its start too.
        g.step(Choice::Stop);
        g.hold(P1, crate::ids::StateCard::LostInTheWoods);
        g.set_boons(&[id::THE_EARTHS_GIFT], &[]);
        g.arrange(P0, &[id::DUCHY], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::ESTATE, id::DUCHY, id::CURSE], &[id::COPPER; 12], &[], &[]);
        let script = [id::LOST_IN_THE_WOODS, id::ESTATE, id::CAVE_DWELLERS, id::DUCHY].map(card);
        scene(g, &script);
    }

    /// A Royal Carriage replays an Underling before Circle of Witches answers its first play: the
    /// Ally is offered for each play, one right after the other, and not a third time.
    #[test]
    fn circle_of_witches_is_offered_for_each_play_of_a_replayed_liaison() {
        use kit::{card, P0, P1};
        let k = Kingdom::from_names(&["Royal Carriage", "Underling"], &["Circle of Witches"]).expect("runs");
        let mut g = kit::Game::of(k, Rules::default(), 17);
        let (carriage, circle) = (card(id::ROYAL_CARRIAGE), card(id::CIRCLE_OF_WITCHES));
        let (liaison, no) = (card(id::UNDERLING), Choice::Stop);
        // The Favor of the start and one of each play: six once the last of the four is replayed.
        g.arrange(P0, &[&[id::ROYAL_CARRIAGE][..], &[id::UNDERLING; 4]].concat(), &[id::COPPER; 12], &[], &[]);
        let script = [carriage, liaison, no, liaison, no, liaison, no, liaison, carriage, circle, circle];
        let then = scene(g, &script);
        let curses = then.count(Loc::Discard(P1), then.slot_of(id::CURSE).expect("a pile"));
        assert_eq!((curses, then.tokens[0].favors), (2, 0));
    }

    /// Sewers acts in the windows between a Treasure Map's two trashes and its Golds. What it
    /// trashes there is not the map's copy, a Treasure Map included.
    #[test]
    fn a_card_sewers_trashes_during_a_treasure_map_is_not_part_of_it() {
        use kit::P0;
        let (map, copper, estate, sewers) = (id::TREASURE_MAP, id::COPPER, id::ESTATE, id::SEWERS);
        for (hand, script, golds) in [
            (&[map, map, copper, estate][..], &[map, sewers, copper, sewers][..], 4),
            (&[map, map, copper], &[map, sewers, map], 0),
            (&[map, map], &[map, sewers], 0),
        ] {
            let k = Kingdom::from_names(&["Treasure Map"], &["Sewers"]).expect("cards the loop runs");
            let mut g = kit::Game::of(k, Rules::default(), 17);
            g.own(P0, sewers);
            g.arrange(P0, hand, &[copper; 6], &[], &[]);
            g.action_phase();
            let script: Vec<Choice> = script.iter().map(|&c| Choice::Card(c)).collect();
            let (game, _) = checked(g, &script, 1);
            assert_eq!(game.failure, None, "{script:?}");
            assert_eq!(game.mats.expect("a map in the kingdom").counts.golds, golds, "{script:?}");
        }
    }

    /// The Key's coin takes a -1 coin token as its holder's turn starts, with no card played.
    #[test]
    fn the_key_s_coin_takes_the_coin_token() {
        use kit::P1;
        let mut g = kit::Game::new(&["Relic"]);
        g.give(P1, crate::ids::Artifact::Key);
        g.set_tokens(P1, 0, 0, crate::state::Tokens::MINUS_COIN);
        g.action_phase();
        let (game, _) = checked(g, &[], 3);
        assert_eq!(game.failure, None);
    }

    /// Games with the cards and Events whose numbers `looks` reads from the log.
    #[test]
    fn selfcheck_runs_clean_with_the_looks() {
        const PILES: [&str; 5] = ["Raze", "Throne Room", "Village", "Scouting Party", "Quest"];
        let r = run(&Config { games: 300, seed: 68, agent: Agent::Uniform, turn_cap: 400, pool: &PILES });
        println!("{r}");
        assert_eq!(r.failures(), 0, "{r}");
    }

    /// A possessed turn whose last purchase is a Quest that empties the hand with nothing in play:
    /// Clean-up moves only its draw, and then the Village that Advance trashed comes back to the
    /// discard pile, in the Quest's own step. P1 is at the Quest's price, holding one Curse.
    fn a_quest_that_ends_a_possessed_turn() -> kit::Game {
        use kit::{P0, P1};
        let k = Kingdom::from_names(&["Possession", "Village"], &["Advance", "Quest"]).expect("a kingdom");
        let mut g = kit::Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::VILLAGE, id::CURSE], &[id::COPPER; 6], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.until(P1, Phase::Buy);
        g.set_buys(2);
        g.step(kit::card(id::ADVANCE));
        while g.s.decision().is_some_and(|d| d.kind.asker == Asker::Card(id::ADVANCE)) {
            let village = g.legal().into_iter().find(|&c| c == kit::card(id::VILLAGE));
            g.step(village.expect("Advance takes and gains a Village"));
        }
        g.step(kit::card(id::QUEST));
        g
    }

    /// Possession's return is no discard of the Quest's, and a second discard before the draws is.
    #[test]
    fn a_quest_s_discards_end_at_the_draws_of_its_step() {
        let g = a_quest_that_ends_a_possessed_turn();
        assert_eq!(said_choosing(g, &[Choice::Mode(1)], 1), None);

        let mut g = a_quest_that_ends_a_possessed_turn();
        let mut record = looks::LooksRecord::default();
        let bought = g.s.decision().expect("the price");
        let (before, c) = (g.s, Choice::Mode(1));
        let mut watched = Watched { inner: g.rng, journal: Journal::default() };
        g.s.step_with(c, &mut watched, &mut Steps::new()).expect("a legal price");
        assert_ne!(g.s.turn.number, before.turn.number, "the step ended the turn");
        let mut log = watched.journal.in_order_seen_by(Player::P0);
        assert!(!log.iter().any(|e| matches!(e, Entry::Moved { verb: Verb::Cleanup, .. })), "{log:?}");
        let discards = log.iter().filter(|e| matches!(e, Entry::Moved { verb: Verb::Discard, .. })).count();
        assert_eq!(discards, 2, "the Curse and the returned Village: {log:?}");
        let mut once = record;
        assert_eq!(once.stepped(&before, &g.s, bought, c, &[], (&log, &vec![None; log.len()])), None);
        log.insert(0, log[0].clone());
        let wrong = record.stepped(&before, &g.s, bought, c, &[], (&log, &vec![None; log.len()]));
        assert!(wrong.as_deref().is_some_and(|w| w.ends_with("discarded 2, 1 by its text")), "{wrong:?}");
    }

    /// What the self-check says of `turns` turns from `g` in which each card of `wanted` is chosen,
    /// in order, at the first decision that offers it, and `Mode(0)`, `Stop` or the first choice at the others.
    fn said(g: kit::Game, wanted: &[CardId], turns: u16) -> Option<String> {
        let wanted: Vec<Choice> = wanted.iter().map(|&c| kit::card(c)).collect();
        said_choosing(g, &wanted, turns)
    }

    /// `said`, where a choice of `wanted` can be a mode too. A failure of the self-check is told also
    /// when the game it spoiled offered not all of them.
    fn said_choosing(g: kit::Game, wanted: &[Choice], turns: u16) -> Option<String> {
        let (mut ahead, mut left, mut choices) = (g, wanted.iter().peekable(), Vec::new());
        while ahead.s.result.is_none() && ahead.s.turn.number < g.s.turn.number + turns {
            let legal = ahead.legal();
            let next = left.next_if(|&c| legal.contains(c)).copied();
            let others = [Choice::Mode(0), Choice::Stop, legal[0]];
            let c = next.or_else(|| others.into_iter().find(|c| legal.contains(c))).expect("a legal choice");
            choices.push(c);
            ahead.step(c);
        }
        let (game, _) = checked(g, &choices, turns);
        let failure = game.failure.clone().map(|f| f.1).or_else(|| game.trash_differs(&ahead.s));
        if failure.is_none() {
            assert_eq!(left.next(), None, "{wanted:?}: every choice is offered");
        }
        failure
    }

    /// A Forum's Buy is read when its gain window reaches it, whenever that is: at the start of a
    /// turn, or a step after the gain. The other player's brings nobody one.
    #[test]
    fn a_forum_s_buy_is_counted_when_it_comes() {
        let k = |piles: &[&str]| Kingdom::from_names(piles, &[]).expect("cards the loop runs");
        let (transmogrify, smithy, forum, copper) = (id::TRANSMOGRIFY, id::SMITHY, id::FORUM, id::COPPER);
        let mut g = fated(k(&["Transmogrify", "Forum", "Smithy"]), &[transmogrify], &[], &[]);
        let deck = [&[smithy][..], &[copper; 11]].concat();
        g.arrange(kit::P0, &[transmogrify], &deck, &[], &[]);
        // With no money the other player buys nothing that P0 is to choose.
        g.arrange(kit::P1, &[id::ESTATE; 5], &[id::CURSE; 8], &[], &[]);
        assert_eq!(said(g, &[transmogrify, transmogrify, smithy, forum], 3), None, "gained as a turn starts");
        let hand = [id::HIGHWAY, id::GROOM];
        let mut g = fated(k(&["Highway", "Groom", "Forum"]), &hand, &[], &[]);
        g.ask_everything();
        assert_eq!(said(g, &[id::HIGHWAY, id::GROOM, forum], 1), None, "a window that asks");
        let mut g = fated(k(&["Swindler", "Forum"]), &[id::SWINDLER], &[], &[]);
        g.arrange(kit::P1, &[copper; 5], &[id::DUCHY; 6], &[], &[]);
        assert_eq!(said(g, &[id::SWINDLER, forum], 1), None, "the other player's");
    }

    /// The Engineer a Throne Room played trashes itself while the Room goes on: it is no play a
    /// Royal Carriage can call, so the Carriage called then plays the Throne Room.
    #[test]
    fn an_engineer_that_trashed_itself_is_no_play_to_call() {
        let k = Kingdom::from_names(&["Engineer", "Throne Room", "Royal Carriage", "Village"], &[]);
        let (engineer, village, throne) = (id::ENGINEER, id::VILLAGE, id::THRONE_ROOM);
        let mut g = kit::Game::of(k.expect("cards the loop runs"), Rules::default(), 17);
        g.arrange(kit::P0, &[village, engineer, engineer, throne], &[id::COPPER; 12], &[], &[]);
        g.to_mat(kit::P0, id::ROYAL_CARRIAGE);
        g.action_phase();
        let (silver, keep, trash) = (kit::card(id::SILVER), Choice::Mode(0), Choice::Mode(1));
        let first = [kit::card(village), Choice::Stop, kit::card(engineer), silver, keep, Choice::Stop];
        let second = [kit::card(throne), kit::card(engineer), silver, trash, silver, silver];
        let wanted = [&first[..], &second, &[kit::card(id::ROYAL_CARRIAGE)]].concat();
        assert_eq!(said_choosing(g, &wanted, 1), None);
    }

    /// An Engineer offers no card that costs more than four, or Debt, or a Potion, and a trash of
    /// itself brings a second gain, also inside a Throne Room.
    #[test]
    fn an_engineer_s_gains_are_judged() {
        let (engineer, throne) = (id::ENGINEER, id::THRONE_ROOM);
        let k = Kingdom::from_names(&["Engineer", "Throne Room", "Transmute"], &[]).expect("cards the loop runs");
        let (silver, trash) = (kit::card(id::SILVER), Choice::Mode(1));
        let alone = [kit::card(engineer), silver, trash, silver];
        let thrown = [kit::card(throne), kit::card(engineer), silver, trash, silver, silver];
        for (hand, wanted) in [(&[engineer][..], &alone[..]), (&[throne, engineer], &thrown)] {
            let g = fated(k, hand, &[], &[]);
            assert_eq!(said_choosing(g, wanted, 1), None, "{hand:?}");
        }
    }

    /// `P0` with these cards over Coppers, and the Boons and Hexes to come.
    fn fated(k: Kingdom, hand: &[CardId], boons: &[CardId], hexes: &[CardId]) -> kit::Game {
        let at_the_start = k.landscapes.as_slice().contains(&id::CAVE_DWELLERS);
        let mut g = kit::Game::of(k, Rules::default(), 17);
        // Each player starts with a Favor: the first turn asks for it at its start.
        if at_the_start {
            g.step(Choice::Stop);
        }
        g.arrange(kit::P0, hand, &[id::COPPER; 12], &[], &[]);
        g.arrange(kit::P1, &[id::COPPER; 5], &[id::SILVER; 8], &[], &[]);
        g.set_boons(boons, &[]);
        g.set_hexes(hexes);
        g.action_phase();
        g
    }

    /// A turn that asks nothing passes inside the step that ended the other player's. Its Astrolabe
    /// gave a coin all the same, which took the token Ball had left.
    #[test]
    fn a_coin_at_the_start_of_a_turn_passed_in_the_step_takes_the_token() {
        let k = Kingdom::from_names(&["Astrolabe"], &["Ball"]).expect("cards the loop runs");
        let mut g = kit::Game::of(k, Rules::default(), 17);
        let hand = [id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::ASTROLABE];
        g.arrange(kit::P0, &hand, &[id::ESTATE; 5], &[], &[]);
        g.arrange(kit::P1, &[id::COPPER; 5], &[id::COPPER; 12], &[], &[]);
        // With nothing at no cost to buy, a turn of Estates and no coins has no choice.
        for free in [id::COPPER, id::CURSE] {
            let left = g.s.slot_of(free).map_or(0, |k| g.s.count(Loc::Supply, k));
            g.drain(free, left);
        }
        g.action_phase();
        assert_eq!(said(g, &[id::BALL, id::SILVER, id::SILVER], 3), None);
    }

    /// Each Prophecy from the last Sun on, taken by an Omen played in each way there is, by every record.
    #[test]
    fn the_last_sun_is_taken_by_an_omen_played_in_any_way() {
        let (poet, village, silver, estate) = (id::POET, id::VILLAGE, id::SILVER, id::ESTATE);
        for (prophecy, after) in
            [("Great Leader", &[village][..]), ("Growth", &[silver, estate]), ("Kind Emperor", &[village, village])]
        {
            let game = |piles: &[&str], more: &[&str], suns: u8, hand: &[CardId]| {
                let piles = [&["Poet", "Village"], piles].concat();
                let k = Kingdom::from_names(&piles, &[&[prophecy], more].concat()).expect("cards the loop runs");
                let k = if more.contains(&"Reckless") { k.with_trait("Reckless", "Poet").expect("a pile") } else { k };
                let mut g = fated(k, &[hand, &[village, id::GOLD, id::GOLD]].concat(), &[], &[]);
                g.set_sun(suns);
                g
            };
            let run = |how: &str, g: kit::Game, wanted: &[CardId]| {
                assert_eq!(said(g, &[wanted, after].concat(), 4), None, "{prophecy}, {how}");
            };
            run("from the hand", game(&[], &[], 1, &[poet, poet]), &[poet]);
            run("Reckless", game(&[], &["Reckless"], 2, &[poet]), &[poet]);
            run("Reckless, the first of two", game(&[], &["Reckless"], 1, &[poet]), &[poet]);
            let ox = id::WAY_OF_THE_OX;
            run("after a Way", game(&[], &["Way of the Ox"], 1, &[poet, poet]), &[poet, ox, poet]);
            for suns in [1, 2] {
                let throne = game(&["Throne Room"], &[], suns, &[id::THRONE_ROOM, poet]);
                run("Throne Room", throne, &[id::THRONE_ROOM, poet]);
            }
            let mut carriage = game(&["Royal Carriage"], &[], 2, &[poet]);
            carriage.to_mat(kit::P0, id::ROYAL_CARRIAGE);
            run("Royal Carriage", carriage, &[poet, id::ROYAL_CARRIAGE]);
            for by in [id::BAND_OF_MISFITS, id::OVERLORD] {
                run(by.name(), game(&[by.name()], &[], 1, &[by]), &[by, poet]);
            }
            let mut heir = game(&[], &["Inheritance"], 1, &[]);
            heir.set_heir(kit::P0, poet);
            heir.to_hand(kit::P0, estate);
            run("Inheritance", heir, &[estate]);
            let mut possession = game(&["Possession"], &[], 1, &[id::POSSESSION]);
            possession.arrange(kit::P1, &[poet, village, silver, silver], &[silver; 8], &[], &[]);
            run("Possession", possession, &[id::POSSESSION, poet]);
        }
    }

    /// The cards that act on a gain, a trash or a start of turn beside each Prophecy, by every record.
    #[test]
    fn the_prophecies_beside_the_cards_that_meet_them() {
        let (poet, gold, silver, copper, estate) = (id::POET, id::GOLD, id::SILVER, id::COPPER, id::ESTATE);
        let game = |prophecy: &str, piles: &[&str], more: &[&str], hand: &[CardId], hexes: &[CardId]| {
            let k = Kingdom::from_names(&[&["Poet"], piles].concat(), &[&[prophecy], more].concat());
            let mut g = fated(k.expect("cards the loop runs"), &[&[poet], hand].concat(), &[], hexes);
            // To buy with: a Gold in the hand would be a choice of its own.
            g.add_coins(8);
            g.set_sun(1);
            g
        };
        let run = |what: &str, g: kit::Game, wanted: &[CardId], turns: u16| {
            assert_eq!(said(g, &[&[poet], wanted].concat(), turns), None, "{what}");
        };
        let (tower, square) = (id::WATCHTOWER, id::MARKET_SQUARE);
        for (piles, more, hand, wanted) in [
            (&["Skulk"][..], &[][..], &[][..], &[gold, id::SKULK, silver, estate][..]),
            (&["Skulk", "Watchtower"], &[], &[tower], &[gold, id::GROWTH, id::SKULK, id::SKULK, silver, estate]),
            (
                &["Watchtower", "Market Square"],
                &[],
                &[tower, square],
                &[gold, id::GROWTH, silver, tower, square, id::GROWTH, silver, tower],
            ),
            (&["Market Square", "Ducat"], &[], &[square, copper], &[silver, id::DUCAT, id::DUCAT, copper, square]),
            (&["Watchtower", "Squire", "Militia"], &[], &[tower], &[silver, id::GROWTH, id::SQUIRE, tower]),
            (&["Watchtower", "Rats"], &["Sewers"], &[tower], &[gold, id::GROWTH, id::RATS, tower]),
            (&["Border Village", "Idol"], &[], &[], &[id::BORDER_VILLAGE, id::IDOL, silver, estate]),
            (&["Catacombs", "Watchtower"], &[], &[tower], &[gold, id::GROWTH, id::CATACOMBS, tower, silver]),
            (&["Souk", "Catacombs"], &[], &[id::CATACOMBS], &[gold, id::SOUK, id::CATACOMBS, silver, estate]),
            (&["Inn"], &[], &[], &[gold, id::INN]),
            (&["Lost City"], &[], &[], &[gold, id::LOST_CITY]),
            (&["Port"], &[], &[], &[gold, id::PORT]),
            (&["Nomads"], &[], &[], &[gold, id::NOMADS]),
            (&["Experiment"], &[], &[], &[silver, estate]),
            (&["Hoard"], &[], &[id::HOARD], &[id::DUCHY, silver, estate]),
            (&["Haggler", "Idol"], &[], &[id::HAGGLER], &[id::HAGGLER, gold, id::HAGGLER, id::IDOL, silver, estate]),
            (&["Collection"], &[], &[id::COLLECTION], &[silver, id::COLLECTION]),
            (&["Bandit"], &[], &[id::BANDIT], &[id::BANDIT, silver, estate]),
            (&["Underling"], &["Trappers' Lodge"], &[], &[gold, id::TRAPPERS_LODGE, silver, estate]),
            (&["Highway"], &[], &[id::HIGHWAY], &[id::HIGHWAY, silver, estate]),
            // With no Copper and no Curse left only a Will-o'-Wisp, beside the Supply, costs less than two.
            (&["Idol", "Coin of the Realm"], &[], &[], &[silver, id::COIN_OF_THE_REALM]),
        ] {
            let mut g = game("Growth", piles, more, hand, &[]);
            if wanted.contains(&id::COIN_OF_THE_REALM) {
                for cheap in [copper, id::CURSE] {
                    let left = g.s.slot_of(cheap).map_or(0, |k| g.s.count(Loc::Supply, k));
                    g.drain(cheap, left);
                }
            }
            run(&format!("Growth beside {piles:?}"), g, wanted, 2);
        }
        for hex in [id::GREED, id::PLAGUE, id::LOCUSTS, id::WAR, id::POVERTY] {
            let g = game("Growth", &["Cursed Village", "Tunnel"], &[], &[id::TUNNEL], &[hex]);
            run(&format!("Growth beside {}", hex.name()), g, &[gold, id::CURSED_VILLAGE], 2);
        }
        let k = Kingdom::from_names(&["Rustic Village", "Tunnel"], &["Growth"]).expect("cards the loop runs");
        let mut g = fated(k, &[id::RUSTIC_VILLAGE, id::TUNNEL, copper], &[], &[]);
        g.set_sun(1);
        let wanted = [id::RUSTIC_VILLAGE, id::TUNNEL, copper, silver, estate];
        assert_eq!(said(g, &wanted, 2), None, "a Tunnel's Gold");

        for (piles, more, hand, wanted) in [
            (&["Skulk"][..], &[][..], &[][..], &[id::SKULK][..]),
            (&["Border Village"], &[], &[], &[id::BORDER_VILLAGE, silver]),
            (&["Den of Sin"], &[], &[], &[id::DEN_OF_SIN, id::DEN_OF_SIN]),
            (&["Experiment"], &[], &[], &[id::EXPERIMENT, id::EXPERIMENT]),
            (&["Inn"], &[], &[], &[id::INN, id::INN]),
            (&["Lost City"], &[], &[], &[id::LOST_CITY, id::LOST_CITY]),
            (&["Souk", "Market Square"], &[], &[square, copper], &[id::SOUK, copper, square]),
            (&["Watchtower", "Village"], &[], &[tower], &[id::VILLAGE, tower]),
            (&["Flag Bearer"], &[], &[], &[id::FLAG_BEARER, id::FLAG_BEARER]),
            (&["Caravan"], &[], &[id::CARAVAN], &[id::CARAVAN, id::CARAVAN, id::CARAVAN]),
            (&["Village"], &["Barracks"], &[], &[id::VILLAGE, id::BARRACKS, id::VILLAGE, id::VILLAGE]),
            (&["Underling"], &["Cave Dwellers"], &[], &[id::UNDERLING, id::UNDERLING, id::UNDERLING]),
            (&["Underling"], &["Trappers' Lodge"], &[], &[id::UNDERLING, id::TRAPPERS_LODGE]),
            (&["Outpost", "Village"], &[], &[id::OUTPOST], &[id::VILLAGE, id::OUTPOST, id::VILLAGE, id::VILLAGE]),
            (&["Village"], &["Sewers", "Inheritance"], &[], &[id::VILLAGE, id::VILLAGE]),
            (&["Engineer"], &[], &[], &[id::ENGINEER, id::ENGINEER]),
        ] {
            let mut g = game("Kind Emperor", piles, more, hand, &[]);
            if more.contains(&"Inheritance") {
                g.set_heir(kit::P0, id::VILLAGE);
            }
            run(&format!("Kind Emperor beside {piles:?} {more:?}"), g, wanted, 4);
        }
        for hex in [id::GREED, id::PLAGUE, id::LOCUSTS, id::WAR, id::POVERTY, id::DELUSION] {
            let g = game("Kind Emperor", &["Cursed Village"], &[], &[], &[hex, id::MISERY]);
            run(&format!("Kind Emperor beside {}", hex.name()), g, &[id::CURSED_VILLAGE, id::CURSED_VILLAGE], 3);
        }
        for (piles, hand, wanted) in [
            (&["Vassal", "Village"][..], &[id::VASSAL][..], &[id::VASSAL][..]),
            (&["Cursed Village"], &[id::CURSED_VILLAGE], &[id::CURSED_VILLAGE]),
            (&["Tactician"], &[id::TACTICIAN], &[id::TACTICIAN]),
            (&["Coin of the Realm", "Village"], &[id::VILLAGE], &[id::VILLAGE, id::COIN_OF_THE_REALM]),
            (&["Mining Village"], &[id::MINING_VILLAGE], &[id::MINING_VILLAGE]),
            (&["Merchant"], &[id::MERCHANT], &[id::MERCHANT]),
            (&["Pooka"], &[id::POOKA, copper], &[id::POOKA]),
        ] {
            let mut g = game("Great Leader", piles, &[], hand, &[]);
            if wanted.contains(&id::COIN_OF_THE_REALM) {
                g.to_mat(kit::P0, id::COIN_OF_THE_REALM);
            }
            run(&format!("Great Leader beside {piles:?}"), g, wanted, 2);
        }
    }

    /// Kind Emperor's Cursed Village brings a Famine in the middle of a Poet, which then shows the top
    /// card of the shuffled deck: a dear one stays there, known, and a cheap one goes to the hand.
    #[test]
    fn a_poet_shows_the_deck_that_famine_shuffled_before() {
        for deck in [id::GOLD, id::COPPER] {
            let k = Kingdom::from_names(&["Poet", "Cursed Village"], &["Kind Emperor"]).expect("runs");
            let mut g = fated(k, &[id::POET], &[], &[id::FAMINE]);
            g.arrange(kit::P0, &[id::POET], &[deck; 12], &[], &[]);
            g.set_sun(1);
            assert_eq!(said(g, &[id::POET, id::CURSED_VILLAGE], 1), None, "{}", deck.name());
        }
    }

    /// A Groom gains its own Silver in the step in which Growth's answer ends the chain of the Silver
    /// chosen: the one that comes after the answer is not the one it is for.
    #[test]
    fn a_treasure_gained_after_growth_s_answer_waits_for_its_own() {
        let k = Kingdom::from_names(&["Poet", "Groom", "Supplies"], &["Growth"]).expect("runs");
        let mut g = fated(k, &[id::POET, id::GROOM], &[], &[]);
        g.set_sun(1);
        let chain = [id::SUPPLIES, id::CURSE];
        assert_eq!(said(g, &[&[id::POET, id::GROOM, id::SILVER], &chain[..], &chain].concat(), 1), None);
    }

    /// A card can gain what Growth brings for its other gain: the Copper of a Groom before the Silver's
    /// Growth, that of a Treasure Trove after its Gold's, and a Soothsayer's Curse for the other player.
    #[test]
    fn growth_brings_what_the_card_it_follows_gains_too() {
        let dear = [id::ESTATE, id::CURSE];
        for (piles, hand, gone, wanted) in [
            (&["Groom"][..], id::GROOM, &dear[..], &[id::COPPER][..]),
            (&["Treasure Trove"], id::TREASURE_TROVE, &[], &[id::COPPER]),
            (&["Soothsayer"], id::SOOTHSAYER, &[], &[id::CURSE]),
            // The other player draws for the Lost City before the Curse comes.
            (&["Soothsayer", "Lost City"], id::SOOTHSAYER, &[], &[id::LOST_CITY]),
        ] {
            let k = Kingdom::from_names(&[&["Poet"], piles].concat(), &["Growth"]).expect("runs");
            let mut g = fated(k, &[id::POET, hand], &[], &[]);
            g.set_sun(1);
            for &c in gone {
                let left = g.s.slot_of(c).map_or(0, |k| g.s.count(Loc::Supply, k));
                g.drain(c, left);
            }
            assert_eq!(said(g, &[&[id::POET, hand], wanted].concat(), 1), None, "{piles:?}");
        }
    }

    /// Each Silver of a Beggar brings the one cheaper card that is left, by Growth and with no question,
    /// before the next.
    #[test]
    fn growth_acts_between_the_silvers_of_a_beggar() {
        let k = Kingdom::from_names(&["Poet", "Beggar", "Militia"], &["Growth"]).expect("runs");
        let mut g = fated(k, &[id::MILITIA], &[], &[]);
        g.arrange(kit::P1, &[&[id::BEGGAR][..], &[id::COPPER; 4]].concat(), &[id::SILVER; 8], &[], &[]);
        g.set_sun(1);
        g.run_steps(&[TurnStep::TakeSun { player: kit::P0 }]);
        for c in [id::COPPER, id::CURSE, id::ESTATE] {
            let left = g.s.slot_of(c).map_or(0, |k| g.s.count(Loc::Supply, k));
            g.drain(c, left);
        }
        assert_eq!(said(g, &[id::MILITIA, id::BEGGAR], 1), None);
    }

    /// The second of two Inns draws the cards the first discarded, where the deck was short at the first.
    #[test]
    fn a_second_inn_draws_what_the_first_discarded() {
        let k = Kingdom::from_names(&["Inn", "Throne Room"], &[]).expect("runs");
        let mut g = fated(k, &[id::INN], &[], &[]);
        g.arrange(kit::P0, &[id::THRONE_ROOM, id::INN, id::ESTATE, id::DUCHY], &[], &[], &[]);
        assert_eq!(said(g, &[id::THRONE_ROOM, id::INN], 1), None);
    }

    /// The last of eight Hunters finds no card to reveal, and the other player's turn starts with a question.
    #[test]
    fn a_hunter_that_reveals_nothing_is_done_when_the_turn_ends() {
        let k = Kingdom::from_names(&["Hunter", "Ratcatcher"], &[]).expect("runs");
        let mut g = fated(k, &[id::HUNTER], &[], &[]);
        g.arrange(kit::P0, &[id::HUNTER; 8], &[], &[], &[]);
        g.to_mat(kit::P1, id::RATCATCHER);
        for free in [id::COPPER, id::CURSE] {
            let left = g.s.slot_of(free).map_or(0, |k| g.s.count(Loc::Supply, k));
            g.drain(free, left);
        }
        assert_eq!(said(g, &[id::HUNTER; 8], 2), None);
    }

    /// What a Market Square or the Hex of a Cursed Village discards before Quest is done is not Quest's, nor
    /// is the Market Square's Gold.
    #[test]
    fn quest_discards_its_own_cards_alone() {
        let c = kit::card;
        let hand = [id::SKULK, id::WATCHTOWER, id::MARKET_SQUARE];
        let k = Kingdom::from_names(&["Skulk", "Watchtower", "Market Square"], &["Quest"]).expect("runs");
        let wanted = [c(id::QUEST), Choice::Mode(0), c(id::WATCHTOWER), Choice::Mode(0), c(id::MARKET_SQUARE)];
        assert_eq!(said_choosing(fated(k, &hand, &[], &[]), &wanted, 1), None);

        let hand = [&[id::SKULK; 2][..], &[id::ESTATE; 5]].concat();
        let k = Kingdom::from_names(&["Poet", "Skulk", "Cursed Village"], &["Growth", "Quest"]).expect("runs");
        let mut g = fated(k, &hand, &[], &[id::FEAR]);
        g.set_sun(1);
        g.run_steps(&[TurnStep::TakeSun { player: kit::P0 }]);
        let wanted = [c(id::QUEST), Choice::Mode(0), c(id::CURSED_VILLAGE)];
        assert_eq!(said_choosing(g, &wanted, 1), None);
    }

    /// The Duchy Growth brings for a Hoard's Gold comes before a Sprawling Castle asks for its own cards.
    #[test]
    fn growth_s_duchy_is_not_the_sprawling_castle_s() {
        let c = kit::card;
        for castle in [Choice::Mode(1), Choice::Mode(0)] {
            let k = Kingdom::from_names(&["Poet", "Hoard", "Humble Castle"], &["Growth"]).expect("runs");
            let mut g = fated(k, &[id::HOARD, id::GOLD, id::GOLD, id::GOLD], &[], &[]);
            g.set_sun(1);
            g.run_steps(&[TurnStep::TakeSun { player: kit::P0 }]);
            g.show_on_pile(id::SPRAWLING_CASTLE);
            let wanted = [c(id::SPRAWLING_CASTLE), c(id::HOARD), c(id::DUCHY), castle];
            assert_eq!(said_choosing(g, &wanted, 1), None, "{castle:?}");
        }
    }

    /// Conclave's Action comes in the step of the card it picked, whatever counts that card's.
    #[test]
    fn a_conclave_s_action_is_in_no_count_of_the_card_it_picks() {
        for (picked, more) in [("Town", None), ("Crossroads", Some("Throne Room"))] {
            let mut piles = vec!["Conclave", picked];
            piles.extend(more);
            let k = Kingdom::from_names(&piles, &[]).expect("cards the loop runs");
            let c = CardId::by_name(picked).expect("a card");
            let through = more.map(|n| CardId::by_name(n).expect("a card"));
            let hand: Vec<CardId> = [id::CONCLAVE, c].into_iter().chain(through).chain([id::ESTATE]).collect();
            let wanted: Vec<CardId> = [id::CONCLAVE].into_iter().chain(through).chain([c]).collect();
            assert_eq!(said(fated(k, &hand, &[], &[]), &wanted, 1), None, "{picked}");
        }
    }

    /// The Actions of a Reckless Hunting Lodge's second time come in the step that answers its first
    /// question, and are counted there, with a Conclave around it or alone.
    #[test]
    fn a_hunting_lodge_s_second_time_is_counted() {
        let k = Kingdom::from_names(&["Conclave", "Hunting Lodge"], &["Reckless"]).expect("cards the loop runs");
        let k = k.with_trait("Reckless", "Hunting Lodge").expect("a pile that takes the Trait");
        let lodge = [id::CONCLAVE, id::HUNTING_LODGE];
        for wanted in [&lodge[..], &lodge[1..]] {
            let g = fated(k, &lodge, &[], &[]);
            assert_eq!(said(g, wanted, 1), None, "{wanted:?}");
        }
        let mut g = fated(k, &lodge, &[], &[]);
        g.step(kit::card(id::HUNTING_LODGE));
        let first = g.actions();
        g.step(Choice::Mode(0));
        assert_eq!((first, g.actions()), (2, 4), "each time gives two");
    }

    /// A Reckless Chapel trashes the two Tunnels of a possessed player, whose turn then ends with
    /// nothing to discard in its Clean-up: their return to the discard pile asks about neither.
    #[test]
    fn the_tunnels_returned_after_a_possessed_turn_are_not_discarded() {
        let mut g = kit::Game::traits(&["Chapel", "Possession", "Tunnel"], &["Reckless"], &[("Reckless", "Chapel")]);
        g.arrange(kit::P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.arrange(kit::P1, &[id::CHAPEL, id::TUNNEL, id::TUNNEL], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        assert_eq!(said(g, &[id::POSSESSION, id::CHAPEL, id::TUNNEL, id::TUNNEL], 2), None);
    }

    /// What a Boon, a Hex, a gained Skulk and Conclave add to a step is in no other card's count
    /// (`docs/rules/cards/nocturne.md`): a purchase with a Haggler in play, an Event's pick, a
    /// Way's counters, the next hand, a turn's start, a Swindler's trash, a Tragic Hero's hand.
    #[test]
    fn what_comes_beside_a_counted_card_is_in_no_count_of_that_card() {
        let k = |piles: &[&str], more: &[&str]| Kingdom::from_names(piles, more).expect("cards the loop runs");
        let (gold, copper, estate) = (id::GOLD, id::COPPER, id::ESTATE);
        let haggler = || k(&["Haggler", "Skulk", "Cursed Village"], &[]);
        let run = |what: &str, g: kit::Game, wanted: &[CardId], turns: u16| {
            assert_eq!(said(g, wanted, turns), None, "{what}");
        };
        let rich = [id::HAGGLER, gold, gold];
        run("a bought Skulk's Gold", fated(haggler(), &rich, &[], &[]), &[id::HAGGLER, id::SKULK], 1);
        for hex in [id::GREED, id::PLAGUE, id::LOCUSTS] {
            run(hex.name(), fated(haggler(), &rich, &[], &[hex]), &[id::HAGGLER, id::CURSED_VILLAGE], 1);
        }
        let mut spent = fated(haggler(), &rich, &[], &[id::LOCUSTS]);
        spent.drain(id::CURSE, spent.count(Loc::Supply, id::CURSE));
        run("Locusts with no Curse to give", spent, &[id::HAGGLER, id::CURSED_VILLAGE, id::SILVER], 1);
        // Locusts that found nothing to give stay open: neither Port that Haggler's pick brings is
        // theirs.
        let hand = [id::HAGGLER, gold, gold];
        let mut ports = fated(k(&["Haggler", "Cursed Village", "Port"], &[]), &hand, &[], &[id::LOCUSTS]);
        ports.drain(id::CURSE, ports.count(Loc::Supply, id::CURSE));
        let wanted = [id::HAGGLER, id::CURSED_VILLAGE, id::CURSED_VILLAGE, id::PORT];
        run("Locusts with nothing to give before two Ports", ports, &wanted, 1);
        // A card that gains when Locusts trash it does so before the Hex gives its own.
        let mut catacombs = fated(k(&["Haggler", "Cursed Village", "Catacombs"], &[]), &rich, &[], &[id::LOCUSTS]);
        catacombs.arrange(kit::P0, &rich, &[id::CATACOMBS; 3], &[], &[]);
        run("a Catacombs that Locusts trash", catacombs, &[id::HAGGLER, id::CURSED_VILLAGE, copper], 1);
        let rat = k(&["Cursed Village", "Market Square"], &["Way of the Rat"]);
        let hand = [id::CURSED_VILLAGE, gold, id::MARKET_SQUARE];
        let mut rat = fated(rat, &hand, &[], &[id::LOCUSTS]);
        rat.arrange(kit::P0, &hand, &[id::MARKET_SQUARE; 3], &[], &[]);
        let wanted = [id::CURSED_VILLAGE, id::WAY_OF_THE_RAT, gold, id::MARKET_SQUARE];
        run("a Market Square that answers Locusts", rat, &wanted, 1);
        // The Gold is not one that the purchase brings. The run loop answers for Tomb after it.
        let hand = [gold, gold, id::MARKET_SQUARE];
        let mut war = fated(k(&["Hoard", "Cursed Village", "Market Square"], &["Tomb"]), &hand, &[], &[id::WAR]);
        war.arrange(kit::P0, &hand, &[id::MARKET_SQUARE; 3], &[], &[]);
        run("a Market Square that answers War", war, &[id::CURSED_VILLAGE, id::MARKET_SQUARE], 1);
        // A Hex moves the top of the deck after Demand put the Village there.
        for hex in [id::LOCUSTS, id::GREED] {
            let demand = k(&["Cursed Village"], &["Demand", "Cheap"]).with_trait("Cheap", "Cursed Village");
            let mut demand = fated(demand.expect("a pile that takes the Trait"), &[gold, gold], &[], &[hex]);
            demand.set_buys(2);
            run("a Village that Demand gains", demand, &[id::DEMAND, id::CURSED_VILLAGE], 1);
        }
        let banquet = fated(k(&["Cursed Village"], &["Banquet"]), &[gold], &[], &[id::GREED]);
        run("a Banquet's pick", banquet, &[id::BANQUET, id::CURSED_VILLAGE], 1);
        let ox = k(&["Conclave", "Village"], &["Way of the Ox"]);
        let ox = fated(ox, &[id::CONCLAVE, id::VILLAGE], &[], &[]);
        run("Conclave's Action after a Way", ox, &[id::CONCLAVE, id::VILLAGE, id::WAY_OF_THE_OX], 1);
        let scrap = fated(k(&["Conclave", "Scrap"], &[]), &[id::CONCLAVE, id::SCRAP, estate], &[], &[]);
        run("Conclave's Action after a Scrap", scrap, &[id::CONCLAVE, id::SCRAP, estate], 1);
        // Great Leader's Action comes after each play: of a card that counts its own, of a Way's, of the
        // card a Throne Room or a Conclave plays again, and beside the Ally's or a Royal Carriage's pick.
        let led = |prophecy: &str, piles: &[&str], more: &[&str], hand: &[CardId]| {
            let piles = [&["Poet"], piles].concat();
            let mut g = fated(k(&piles, &[&[prophecy], more].concat()), hand, &[], &[]);
            g.set_sun(1);
            g.run_steps(&[TurnStep::TakeSun { player: kit::P0 }]);
            g
        };
        for (piles, more, wanted) in [
            (&["Village"][..], &[][..], &[id::VILLAGE, id::VILLAGE][..]),
            (&["Village"], &["Way of the Ox"], &[id::VILLAGE, id::WAY_OF_THE_OX]),
            (&["Throne Room", "Village"], &[], &[id::THRONE_ROOM, id::VILLAGE]),
            (&["Conclave", "Village"], &[], &[id::CONCLAVE, id::VILLAGE]),
            (&["Scrap"], &[], &[id::SCRAP, estate]),
            (&["Crossroads"], &[], &[id::CROSSROADS, id::CROSSROADS]),
            (&["Royal Carriage", "Village"], &[], &[id::ROYAL_CARRIAGE, id::VILLAGE, id::ROYAL_CARRIAGE]),
        ] {
            let held = wanted.iter().copied().filter(|&c| !info(c).types.has(Types::WAY));
            let hand: Vec<CardId> = held.chain([estate, copper]).collect();
            run("Great Leader's Action", led("Great Leader", piles, more, &hand), wanted, 1);
        }
        // Growth's card is none that the purchase or a Haggler brings.
        let grown = led("Growth", &["Haggler"], &[], &rich);
        run("Growth's card after a purchase", grown, &[id::HAGGLER, id::SILVER, estate], 1);
        let grown = led("Growth", &["Port"], &["Alliance"], &[gold, gold, gold, gold]);
        run("Growth's cards after an Alliance", grown, &[id::ALLIANCE, id::SILVER, copper, estate], 1);
        // The last Copper goes to Growth, before the Alliance comes to it.
        let mut grown = led("Growth", &["Port"], &["Alliance"], &[gold, gold, gold, gold]);
        let coppers = grown.count(Loc::Supply, copper);
        grown.drain(copper, coppers - 1);
        run("Growth's Copper before an Alliance's", grown, &[id::ALLIANCE, id::SILVER, copper, estate], 1);
        let squirrel = k(&["Bard", "Village"], &["Way of the Squirrel"]);
        let squirrel = fated(squirrel, &[id::VILLAGE, id::BARD, id::VILLAGE], &[id::THE_RIVERS_GIFT], &[]);
        // The turn's end asks which draws first, once the next hand has taken Stampede's Horses. With the
        // Copper the first Village draws, five cards are in play.
        let stampede = k(&["Bard", "Village"], &["Way of the Squirrel", "Stampede"]);
        let hand = [id::VILLAGE, id::BARD, id::VILLAGE, gold];
        let stampede = fated(stampede, &hand, &[id::THE_RIVERS_GIFT], &[]);
        let wanted = [id::VILLAGE, id::BARD, id::VILLAGE, id::WAY_OF_THE_SQUIRREL, id::STAMPEDE];
        run("Stampede before The River's Gift", stampede, &wanted, 2);
        run("The River's Gift", squirrel, &[id::VILLAGE, id::BARD, id::VILLAGE, id::WAY_OF_THE_SQUIRREL], 2);
        let port = fated(k(&["Bard", "Port"], &[]), &[id::BARD, copper], &[id::THE_EARTHS_GIFT], &[]);
        run("a Port of The Earth's Gift", port, &[id::BARD, copper, id::PORT], 1);
        for hex in [id::PLAGUE, id::HAUNTING, id::FEAR, id::POVERTY] {
            let (transmogrify, laboratory) = (id::TRANSMOGRIFY, id::LABORATORY);
            let mut called =
                fated(k(&["Transmogrify", "Cursed Village", "Laboratory"], &[]), &[transmogrify], &[], &[hex]);
            called.arrange(kit::P0, &[transmogrify], &[&[laboratory][..], &[copper; 12]].concat(), &[], &[]);
            called.arrange(kit::P1, &[], &[id::SILVER; 8], &[], &[]);
            run(hex.name(), called, &[transmogrify, transmogrify, laboratory, id::CURSED_VILLAGE], 4);
        }
        // The Fool's three Boons, of which the Lost in the Woods brings one again.
        let (seas, winds, skys) = (id::THE_SEAS_GIFT, id::THE_WINDS_GIFT, id::THE_SKYS_GIFT);
        for boons in
            [[seas, winds, skys], [seas, id::THE_FLAMES_GIFT, id::THE_FIELDS_GIFT], [skys, winds, id::THE_FLAMES_GIFT]]
        {
            let mut fool = fated(k(&["Fool", "Fishing Village"], &[]), &[], &boons, &[]);
            // The Duchy is in the next hand, also when the Boons draw three.
            let deck = [&[copper; 3][..], &[id::DUCHY], &[copper; 8]].concat();
            let hand = [id::FISHING_VILLAGE, id::FOOL, estate];
            fool.arrange(kit::P0, &hand, &deck, &[], &[]);
            fool.action_phase();
            run("a Boon of Lost in the Woods", fool, &[id::FISHING_VILLAGE, id::FOOL, id::DUCHY], 4);
        }
        // The draw of the Sea's Gift that the -1 Card token took leaves the Caravan its own.
        let first = [id::THE_FIELDS_GIFT, id::THE_FORESTS_GIFT, id::THE_MOUNTAINS_GIFT, seas];
        let hand = [id::CARAVAN, id::FOOL, estate];
        let mut fool = fated(k(&["Fool", "Caravan", "Relic"], &[]), &hand, &first, &[]);
        fool.arrange(kit::P1, &[id::RELIC], &[id::SILVER; 8], &[], &[]);
        let wanted = [id::CARAVAN, id::FOOL, id::RELIC, id::LOST_IN_THE_WOODS, copper, id::CARAVAN];
        run("The Sea's Gift under the -1 Card token", fool, &wanted, 3);
        // March plays the Village in the Buy phase, and the turn ends in that step; the next one
        // opens with a question.
        let mut march = fated(k(&["Cursed Village", "Guide"], &["March"]), &[], &[], &[]);
        march.arrange(kit::P0, &[gold], &[copper; 12], &[], &[id::CURSED_VILLAGE]);
        march.to_mat(kit::P1, id::GUIDE);
        march.action_phase();
        run("a Cursed Village that March plays", march, &[id::MARCH, id::CURSED_VILLAGE], 2);
        let idol = fated(k(&["Idol", "King's Cache"], &[]), &[id::KINGS_CACHE, id::IDOL], &first[..3], &[]);
        run("an Idol played three times", idol, &[id::KINGS_CACHE, id::IDOL], 1);
        // No other card costs five, so the Swindler's trash and War's come in one step.
        let mut swindler = fated(k(&["Swindler", "Cursed Village"], &[]), &[id::SWINDLER], &[], &[id::WAR]);
        swindler.arrange(kit::P1, &[copper; 5], &[id::DUCHY, id::SILVER, copper], &[], &[]);
        swindler.drain(id::DUCHY, swindler.count(Loc::Supply, id::DUCHY));
        run("War beside a Swindler", swindler, &[id::SWINDLER], 1);
        let hand = [id::FIRST_MATE, id::SHEPHERD, estate];
        let mate = fated(k(&["First Mate", "Shepherd"], &[]), &hand, &[], &[]);
        run("a Shepherd under a First Mate", mate, &hand, 1);
        // Its second time asks in the step in which the first draws up to six.
        let reckless = k(&["First Mate", "Shepherd"], &["Reckless"]).with_trait("Reckless", "First Mate");
        let mut mate = fated(reckless.expect("a pile that takes the Trait"), &hand, &[], &[]);
        mate.arrange(kit::P0, &hand, &[id::SHEPHERD; 6], &[], &[]);
        run("a Shepherd under a Reckless First Mate", mate, &hand[..2], 1);
        let hand = [id::TRAGIC_HERO, id::MARKET_SQUARE, estate, estate, estate, estate];
        let hero = fated(k(&["Tragic Hero", "Market Square"], &[]), &hand, &[], &[]);
        run("a Market Square at a Tragic Hero's trash", hero, &[id::TRAGIC_HERO, id::MARKET_SQUARE, id::SILVER], 1);
    }

    /// What happens in a window between two gains of one effect is in no count of that effect: a
    /// Watchtower's trash, what the trashed card gains, a Market Square's Gold for it, a Tunnel's.
    #[test]
    fn what_a_window_between_two_gains_brings_is_not_the_effect_s() {
        let k = |piles: &[&str], more: &[&str]| Kingdom::from_names(piles, more).expect("cards the loop runs");
        let (gold, copper, tower, square) = (id::GOLD, id::COPPER, id::WATCHTOWER, id::MARKET_SQUARE);
        let piles = ["Watchtower", "Market Square", "Squire", "Militia", "Catacombs", "Hunting Grounds"];
        let hand = [gold, gold, gold, gold, gold, tower, square];
        let run = |events: &[&str], wanted: &[CardId]| {
            let mut g = fated(k(&piles, events), &hand, &[], &[]);
            g.set_buys(3);
            assert_eq!(said(g, wanted, 1), None, "{events:?} {wanted:?}");
        };
        run(&["Banquet"], &[id::BANQUET, tower, square]);
        run(&["Banquet"], &[id::BANQUET, tower, square, tower, id::CATACOMBS, tower, id::SQUIRE]);
        run(&["Banquet"], &[id::BANQUET, id::SQUIRE, tower, square, id::MILITIA]);
        for event in ["Alliance", "Wedding", "Dominate", "Delve"] {
            run(&[event], &[CardId::by_name(event).expect("an Event"), tower, square, tower]);
        }
        run(&["Advance"], &[id::HUNTING_GROUNDS, tower, square]);
        // The three Estates of a Hunting Grounds bought and trashed, with a window between them: the
        // Watchtower's answer to one is not the choice of the next.
        let [tower_, estates, trash] = [kit::card(tower), Choice::Mode(1), Choice::Mode(0)];
        let bought = [kit::card(id::HUNTING_GROUNDS), tower_, trash, estates];
        for answers in [&[tower_, trash][..], &[tower_, estates], &[tower_, trash, tower_, trash, tower_, trash]] {
            // A kingdom with a card that hears gains has the record of what a purchase brings.
            let g = fated(k(&[&piles[..], &["Hoard"]].concat(), &[]), &hand, &[], &[]);
            assert_eq!(said_choosing(g, &[&bought[..], answers].concat(), 1), None, "{answers:?}");
        }

        let haggler = k(&["Haggler", "Watchtower", "Market Square", "Catacombs", "Squire", "Militia"], &[]);
        let g = fated(haggler, &[id::HAGGLER, gold, gold, tower, square], &[], &[]);
        assert_eq!(said(g, &[id::HAGGLER, id::CATACOMBS, tower, square, id::SQUIRE, tower, id::MILITIA], 1), None);
        // Poverty discards the Tunnel in the window of the Cursed Village bought.
        let haggler = k(&["Haggler", "Cursed Village", "Tunnel"], &[]);
        let hand = [id::HAGGLER, gold, gold, id::TUNNEL, id::TUNNEL, copper];
        let mut g = fated(haggler, &hand, &[], &[id::POVERTY]);
        g.arrange(kit::P0, &[&hand[..], &[id::ESTATE; 3]].concat(), &[copper; 12], &[], &[]);
        let tunnel = id::TUNNEL;
        // The second is the one card left to pick with the first; then each asks.
        assert_eq!(said(g, &[id::HAGGLER, id::CURSED_VILLAGE, tunnel, tunnel, tunnel], 1), None);
    }

    /// A Reckless Shop plays the Tragic Hero from a hand that its three cards bring to seven, and
    /// draws the eighth in its second time: the Hero gained nothing, rightly.
    #[test]
    fn a_draw_after_a_tragic_hero_is_not_the_hero_s() {
        let k =
            Kingdom::from_names(&["Shop", "Tragic Hero"], &["Reckless"]).and_then(|k| k.with_trait("Reckless", "Shop"));
        let k = k.expect("cards the loop runs");
        let hand = [id::SHOP, id::TRAGIC_HERO, id::ESTATE, id::ESTATE, id::ESTATE];
        let g = fated(k, &hand, &[], &[]);
        assert_eq!(said(g, &[id::SHOP, id::TRAGIC_HERO], 1), None);
        let mut drawn = g;
        for c in [id::SHOP, id::TRAGIC_HERO] {
            drawn.play(c);
        }
        assert_eq!(drawn.size(Loc::Hand(kit::P0)), 8);
    }

    /// The cards of pool 63 where they meet the Nocturne cards: what a Boon, a Hex, a gained Skulk or
    /// Conclave adds to the step of one of them is counted once
    /// (`docs/rules/cards/hinterlands.md`, `docs/rules/cards/nocturne.md`).
    #[test]
    fn the_cards_of_pool_63_beside_the_nocturne_cards_are_counted_once() {
        let k = |piles: &[&str], more: &[&str]| Kingdom::from_names(piles, more).expect("cards the loop runs");
        let (gold, estate, village) = (id::GOLD, id::ESTATE, id::CURSED_VILLAGE);
        let (border, farmland, square) = (id::BORDER_VILLAGE, id::FARMLAND, id::MARKET_SQUARE);
        let run = |what: &str, g: kit::Game, wanted: &[CardId]| assert_eq!(said(g, wanted, 1), None, "{what}");
        let held = |k: Kingdom, hand: &[CardId], top: &[CardId], hex: CardId| {
            let mut g = fated(k, hand, &[], &[hex]);
            g.arrange(kit::P0, hand, top, &[id::COPPER; 8], &[]);
            g
        };
        // The Rat's Border Village brings a Cursed Village: its Hex discards, or trashes a card of
        // the deck that a Market Square answers, while the Way's own counts wait.
        for hex in [id::POVERTY, id::WAR, id::LOCUSTS] {
            let rat = k(&["Border Village", "Cursed Village", "Market Square"], &["Way of the Rat"]);
            let hand = [border, gold, square, estate, estate, estate];
            let answer = (hex != id::POVERTY).then_some(square);
            let wanted: Vec<CardId> = [border, id::WAY_OF_THE_RAT, gold, village].into_iter().chain(answer).collect();
            run(hex.name(), held(rat, &hand, &[square], hex), &wanted);
        }
        let rat = k(&["Souk", "Nomads", "Cursed Village"], &["Way of the Rat"]);
        let hand = [id::SOUK, gold, id::NOMADS, village];
        let wanted = [id::SOUK, id::WAY_OF_THE_RAT, gold, id::NOMADS, village];
        run("the Rat's Souk trashes Nomads and a Cursed Village", held(rat, &hand, &[], id::WAR), &wanted);
        // Nomads that War trashes from the deck give their coins to the card that brought the Hex.
        let banquet = k(&["Cursed Village", "Nomads"], &["Banquet"]);
        let wanted = [id::BANQUET, village];
        run("Banquet and Nomads", held(banquet, &[gold], &[id::NOMADS], id::WAR), &wanted);
        let groom = k(&["Highway", "Groom", "Cursed Village", "Nomads"], &[]);
        let hand = [id::HIGHWAY, id::GROOM];
        let wanted = [id::HIGHWAY, id::GROOM, village];
        // Highway draws the card above the one War finds.
        run("Groom and Nomads", held(groom, &hand, &[estate, id::NOMADS], id::WAR), &wanted);
        let goat = k(&["Pixie", "Nomads"], &[]);
        let hand = [id::GOAT, id::NOMADS, estate];
        run("Nomads that a Goat trashes", held(goat, &hand, &[], id::WAR), &[id::GOAT, id::NOMADS]);
        // Bought with a Haggler in play, so the gains of the purchase are counted.
        for hex in [id::GREED, id::WAR, id::LOCUSTS] {
            // Gardens: a card of 4 that Haggler's pick cannot take.
            let piles = ["Farmland", "Border Village", "Cursed Village", "Haggler", "Gardens"];
            let hand = [id::HAGGLER, gold, gold, id::GARDENS];
            let wanted = [id::HAGGLER, farmland, border, village];
            run("a Farmland's Border Village brings a Hex", held(k(&piles, &[]), &hand, &[], hex), &wanted);
        }
        // A Cursed Village trashed gives no Hex: 5 becomes 7. The one card in hand goes unasked.
        let kingdom = k(&["Farmland", "Cursed Village", "King's Court", "Bank", "Haggler"], &[]);
        let hand = [id::HAGGLER, gold, gold, village];
        let wanted = [id::HAGGLER, farmland, id::KINGS_COURT];
        run("a Farmland that trashes a Cursed Village", held(kingdom, &hand, &[], id::WAR), &wanted);
        let kingdom = k(&["Souk", "Cursed Village", "Haggler"], &[]);
        let hand = [id::HAGGLER, gold, gold, village];
        let wanted = [id::HAGGLER, id::SOUK, village];
        run("a Souk that trashes a Cursed Village", held(kingdom, &hand, &[], id::WAR), &wanted);
        let skulk = k(&["Border Village", "Skulk", "Haggler"], &[]);
        let hand = [id::HAGGLER, gold, gold];
        let wanted = [id::HAGGLER, border, id::SKULK];
        run("a Border Village that gains a Skulk", held(skulk, &hand, &[], id::WAR), &wanted);
        let inn = k(&["Cursed Village", "Border Village", "Inn", "Haggler"], &[]);
        let wanted = [id::HAGGLER, village, id::INN, village];
        run("an Inn that Locusts give", held(inn, &hand, &[border], id::LOCUSTS), &wanted);
        // Demand's card brings more, and one of them a Hex. Two Highways bring both cards to 4.
        for hex in [id::GREED, id::LOCUSTS] {
            let kingdom = k(&["Highway", "Border Village", "Cursed Village"], &["Demand"]);
            let way = id::HIGHWAY;
            let hand = [way, way, gold, gold, village];
            let wanted = [way, way, id::DEMAND, border, village];
            run("Demand and Border Village", held(kingdom, &hand, &[], hex), &wanted);
            let hand = [way, way, gold, gold, id::NOMADS];
            let kingdom = k(&["Highway", "Border Village", "Farmland", "Cursed Village", "Nomads"], &["Demand"]);
            let wanted = [way, way, id::DEMAND, farmland, border, village];
            run("Demand and Farmland", held(kingdom, &hand, &[], hex), &wanted);
        }
        run(
            "Conclave's Bridge",
            held(k(&["Conclave", "Bridge"], &[]), &[id::CONCLAVE, id::BRIDGE], &[], id::WAR),
            &[id::CONCLAVE, id::BRIDGE],
        );
        for mode in [0, 1] {
            let kingdom = k(&["Conclave", "Mining Village"], &[]);
            let g = held(kingdom, &[id::CONCLAVE, id::MINING_VILLAGE], &[], id::WAR);
            let choices = [kit::card(id::CONCLAVE), kit::card(id::MINING_VILLAGE), Choice::Mode(mode)];
            let (game, _) = checked(g, &choices, 1);
            assert_eq!(game.failure.map(|f| f.1), None, "Conclave's Mining Village, mode {mode}");
        }
    }

    /// Nomads gained or trashed at a turn's start: by Cobbler's gain, by The Earth's Gift that Lost
    /// in the Woods brings, by the choice of The Flame's Gift, and from the deck by War, whose Hex
    /// came of Transmogrify's gain. The Rats that War trashes there draw one card.
    #[test]
    fn a_turn_s_start_counts_nomads_and_rats_once() {
        let k = |piles: &[&str]| Kingdom::from_names(piles, &[]).expect("cards the loop runs");
        let (copper, nomads) = (id::COPPER, id::NOMADS);
        let quiet = |mut g: kit::Game, hand: &[CardId], top: &[CardId]| {
            g.arrange(kit::P0, hand, &[top, &[copper; 8][..]].concat(), &[], &[]);
            g.arrange(kit::P1, &[], &[id::SILVER; 8], &[], &[]);
            g.action_phase();
            g
        };
        let cobbler = quiet(fated(k(&["Cobbler", "Nomads"]), &[], &[], &[]), &[id::COBBLER], &[]);
        assert_eq!(said(cobbler, &[id::COBBLER, nomads], 3), None, "Cobbler");
        for piles in [["Poet", "Nomads"], ["Poet", "Port"]] {
            let gained = CardId::by_name(piles[1]).expect("a card");
            let emperor = Kingdom::from_names(&piles, &["Kind Emperor", "Fair"]).expect("cards the loop runs");
            let mut emperor = quiet(fated(emperor, &[], &[], &[]), &[id::POET], &[]);
            emperor.set_sun(1);
            assert_eq!(said(emperor, &[id::POET, gained, gained, gained], 3), None, "Kind Emperor's {}", piles[1]);
        }
        let boons = [id::THE_EARTHS_GIFT];
        // A Silver to the Woods, a Gold to the Gift: neither can be bought before that turn.
        let (silver, gold) = (id::SILVER, id::GOLD);
        let mut woods = quiet(fated(k(&["Fool", "Nomads"]), &[], &boons, &[]), &[], &[silver, gold]);
        woods.hold(kit::P0, StateCard::LostInTheWoods);
        let wanted = [id::LOST_IN_THE_WOODS, silver, gold, nomads];
        assert_eq!(said(woods, &wanted, 3), None, "The Earth's Gift");
        let flame = [id::THE_FLAMES_GIFT];
        let mut woods = quiet(fated(k(&["Fool", "Nomads"]), &[], &flame, &[]), &[], &[silver, nomads]);
        woods.hold(kit::P0, StateCard::LostInTheWoods);
        let wanted = [id::LOST_IN_THE_WOODS, silver, nomads];
        assert_eq!(said(woods, &wanted, 3), None, "The Flame's Gift");
        let (transmogrify, laboratory) = (id::TRANSMOGRIFY, id::LABORATORY);
        let war = fated(k(&["Transmogrify", "Cursed Village", "Laboratory", "Nomads"]), &[], &[], &[id::WAR]);
        let top = [laboratory, copper, copper, copper, copper, nomads];
        let war = quiet(war, &[transmogrify], &top);
        let wanted = [transmogrify, transmogrify, laboratory, id::CURSED_VILLAGE];
        assert_eq!(said(war, &wanted, 3), None, "War");
        let rats = fated(k(&["Transmogrify", "Cursed Village", "Laboratory", "Rats"]), &[], &[], &[id::WAR]);
        let top = [laboratory, copper, copper, copper, copper, id::RATS];
        let rats = quiet(rats, &[transmogrify], &top);
        assert_eq!(said(rats, &wanted, 3), None, "War and Rats");
    }

    /// Cursed Village draws to six and no further, and the one card of a Reckless Shop's second
    /// time hides no stop at five.
    #[test]
    fn a_cursed_village_is_judged_by_its_own_draws() {
        let plain = Kingdom::from_names(&["Cursed Village"], &[]);
        let shop = Kingdom::from_names(&["Shop", "Cursed Village"], &["Reckless"])
            .and_then(|k| k.with_trait("Reckless", "Shop"));
        let village = id::CURSED_VILLAGE;
        for (k, hand, draws) in [(plain, [village, id::ESTATE], 5), (shop, [id::SHOP, village], 6)] {
            let mut g = fated(k.expect("cards the loop runs"), &hand, &[], &[]);
            if hand[0] == id::SHOP {
                g.play(id::SHOP);
            }
            let (before, d) = (g.s, g.s.decision().expect("a pick"));
            g.play(village);
            let played = Entry::Played { player: kit::P0, card: village, how: Play::Entered };
            let drew =
                Entry::Moved { player: kit::P0, verb: Verb::Draw, count: 1, cards: Default::default(), top: None };
            let said = |n: usize| {
                let mut r = nocturne::NocturneRecord::of(&before).expect("a record");
                r.see(Some(&before), d, kit::card(village));
                r.differs(&before, &g.s, (&[vec![played.clone()], vec![drew.clone(); n]].concat(), None))
            };
            assert_eq!(said(draws), None, "{draws}");
            assert!(said(draws - 1).is_some() && said(draws + 1).is_some(), "{draws}");
        }
    }

    /// A Specialist plays a Cursed Village and gains a copy, whose Hex takes a card of the six from the
    /// hand: the Village drew all it had to. One that stopped at five is reported as the Specialist asks.
    #[test]
    fn a_cursed_village_is_judged_before_the_copy_a_specialist_gains() {
        let k =
            Kingdom::from_names(&["Specialist", "Cursed Village"], &["Way of the Ox"]).expect("cards the loop runs");
        let g = fated(k, &[id::SPECIALIST, id::CURSED_VILLAGE], &[], &[id::HAUNTING]);
        let (own, village) = (Choice::Stop, kit::card(id::CURSED_VILLAGE));
        let script = [kit::card(id::SPECIALIST), own, village, own, Choice::Mode(1), kit::card(id::COPPER)];
        let (game, _) = checked(g, &script, 1);
        assert_eq!(game.failure, None);
        let mut short = g;
        let mut r = nocturne::NocturneRecord::of(&g.s).expect("a record");
        let mut said = None;
        for (i, &c) in script[..4].iter().enumerate() {
            let before = short.s;
            let d = before.decision().expect("a decision");
            r.see(Some(&before), d, c);
            let mut watched = Watched { inner: short.rng, journal: Default::default() };
            short.s.step_with(c, &mut watched, &mut Steps::measuring()).expect("legal");
            if i == 3 {
                let (player, card, from) = (kit::P0, short.slot(id::COPPER), Loc::Hand(kit::P0));
                short.run_steps(&[crate::turn::Step::Discard { player, card, from }]);
            }
            assert_eq!(said, None);
            said = r.differs(&before, &short.s, (&watched.journal.seen_by(kit::P0), None));
        }
        assert_eq!(said.as_deref(), Some("5 cards in hand after Cursed Village"));
    }

    /// With Debt the step of Shepherd's discards can run through the next hand's draw and ask which
    /// of The River's Gift and Way of the Squirrel draws first: those cards are not Shepherd's.
    #[test]
    fn shepherd_s_draws_end_where_the_clean_up_begins() {
        let k = Kingdom::from_names(&["Pixie", "Village", "Shepherd"], &["Way of the Squirrel"]);
        let hand = [id::VILLAGE, id::VILLAGE, id::PIXIE, id::VILLAGE, id::SHEPHERD, id::ESTATE, id::ESTATE];
        let mut g = fated(k.expect("cards the loop runs"), &hand, &[id::THE_RIVERS_GIFT], &[]);
        g.arrange(kit::P0, &hand, &[id::DUCHY; 8], &[], &[]);
        g.set_debt(kit::P0, 3);
        let v = id::VILLAGE;
        let wanted =
            [v, v, id::PIXIE, id::THE_RIVERS_GIFT, v, id::WAY_OF_THE_SQUIRREL, id::SHEPHERD, id::ESTATE, id::ESTATE];
        assert_eq!(said(g, &wanted, 2), None);
    }

    /// A card below Shepherd that can add no draw without a new play adds none: a Throne Room. A
    /// Reckless Shop's second time adds one card.
    #[test]
    fn only_a_shop_or_a_first_mate_adds_to_shepherd_s_draws() {
        let shop =
            Kingdom::from_names(&["Shop", "Shepherd"], &["Reckless"]).and_then(|k| k.with_trait("Reckless", "Shop"));
        let throne = Kingdom::from_names(&["Throne Room", "Shepherd"], &[]);
        for (k, around, more) in [(shop, id::SHOP, 1), (throne, id::THRONE_ROOM, 0)] {
            let hand = [around, id::SHEPHERD, id::ESTATE, id::ESTATE, id::ESTATE];
            let mut g = fated(k.expect("cards the loop runs"), &hand, &[], &[]);
            g.play(around);
            g.play(id::SHEPHERD);
            let log = |count| {
                [Entry::Moved { player: kit::P0, verb: Verb::Draw, count, cards: Default::default(), top: None }]
            };
            let said = |count| nocturne::wrong_draws(&g.s, &g.s, kit::P0, 2, false, &log(count));
            assert_eq!((said(2), said(2 + more)), (None, None), "{}", around.name());
            assert!(said(3 + more).is_some(), "{}", around.name());
        }
    }

    /// The Hex of a Cursed Village shuffles it away before its gainer answers with a Watchtower: that
    /// card is offered no more.
    #[test]
    fn a_watchtower_is_not_offered_for_a_card_shuffled_away() {
        let k = Kingdom::from_names(&["Cursed Village", "Watchtower"], &[]).expect("cards the loop runs");
        let hand = [id::GOLD, id::GOLD, id::WATCHTOWER];
        let mut g = fated(k, &hand, &[], &[id::FAMINE]);
        g.arrange(kit::P0, &hand, &[], &[], &[]);
        assert_eq!(said(g, &[id::CURSED_VILLAGE, id::CURSED_VILLAGE], 1), None);
    }

    /// The windows of what Shepherd discards come before its draws, which are read once these have
    /// closed: with cards to spare, and with no card there but those discarded and what the windows
    /// brought.
    #[test]
    fn shepherd_s_draws_come_after_the_windows_of_its_discards() {
        let k = Kingdom::from_names(&["Shepherd", "Tunnel", "Watchtower", "Market Square"], &[]);
        let k = k.expect("cards the loop runs");
        let (tunnel, tower, square) = (id::TUNNEL, id::WATCHTOWER, id::MARKET_SQUARE);
        let answers: [&[CardId]; 3] = [&[], &[tunnel], &[tunnel, tower, square]];
        for (deck, answers) in [12, 1].into_iter().flat_map(|n| answers.map(|a| (n, a))) {
            // With no Watchtower to ask about it, the Gold comes in the step of the draws.
            let held = if answers.contains(&tower) { tower } else { id::COPPER };
            let hand = [id::SHEPHERD, tunnel, id::ESTATE, held, square];
            let mut g = fated(k.clone(), &hand, &[], &[]);
            g.arrange(kit::P0, &hand, &vec![id::COPPER; deck], &[], &[]);
            let wanted = [&[id::SHEPHERD, id::ESTATE, tunnel], answers].concat();
            assert_eq!(said(g, &wanted, 1), None, "{deck} cards in the deck, {answers:?}");
        }
    }

    /// Replace puts a Cursed Village on the deck after its Hex: that card is known there. The
    /// record still tells a card left in sight, or in another order, after Famine's shuffle, and
    /// the card put back for Haunting shown under it (Dominion-Nocturne-Rules p.10).
    #[test]
    fn a_card_put_on_the_deck_after_a_hex_hides_no_other() {
        use kit::{P0, P1};
        let cards = &["Replace", "Cursed Village"];
        for hex in [id::FAMINE, id::HAUNTING] {
            let k = Kingdom::from_names(cards, &[]).expect("cards the loop runs");
            let hand = [id::REPLACE, id::SILVER, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
            let g = fated(k, &hand, &[], &[hex]);
            assert_eq!(said(g, &[id::REPLACE, id::SILVER, id::CURSED_VILLAGE], 1), None, "{}", hex.name());
        }
        // The deck of P0: these on top, known to both, over three Coppers nobody knows the place of.
        let top = |cards: &[CardId]| {
            let mut g = kit::Game::new(&["Replace", "Cursed Village", "Village"]);
            g.arrange(P0, &[], &[], &[id::COPPER; 3], &[]);
            cards.iter().rev().for_each(|&c| g.onto_deck(P0, c));
            g.s
        };
        let (village, other) = (id::CURSED_VILLAGE, id::VILLAGE);
        let act =
            |verb, cards: &[CardId]| Entry::Moved { player: P0, verb, count: 1, cards: cards.to_vec(), top: None };
        let famine = [Entry::Received { player: P0, fate: id::FAMINE }, act(Verb::DiscardToDeckShown, &[village])];
        let says = |s: &State, log: &[Entry], haunted| HexRecord::hides(s, s, log, haunted).unwrap_or_default();
        assert_eq!(says(&top(&[village]), &famine, None), "");
        assert!(says(&top(&[village, other]), &famine, None).contains("Famine shuffled"), "one below it");
        assert!(says(&top(&[other]), &famine, None).contains("Famine shuffled"), "another in its place");
        assert!(says(&top(&[other, village]), &famine, None).contains("Famine shuffled"), "the wrong order");
        // Two cards placed: the first lies under the second.
        let both = [famine[0].clone(), famine[1].clone(), act(Verb::Gain, &[other])];
        assert_eq!(says(&top(&[other, village]), &both, None), "");
        assert!(says(&top(&[village, other]), &both, None).contains("Famine shuffled"), "placed in reverse");
        // A card gained to the hand is none of the deck's.
        let gained = [famine[0].clone(), act(Verb::Gain, &[village])];
        let before = top(&[village]);
        let mut held = kit::Game::new(&["Replace", "Cursed Village", "Village"]);
        held.arrange(P0, &[village], &[], &[id::COPPER; 3], &[]);
        held.onto_deck(P0, village);
        let hides = |s| HexRecord::hides(&before, s, &gained, None).unwrap_or_default();
        assert_eq!(hides(&before), "", "gained to the deck");
        assert!(hides(&held.s).contains("Famine shuffled"), "gained to the hand");
        let haunting = [act(Verb::Topdeck, &[]), act(Verb::DiscardToDeckShown, &[village])];
        assert_eq!(says(&top(&[village]), &haunting, Some(P0)), "");
        assert!(says(&top(&[village, other]), &haunting, Some(P0)).contains("Haunting"));
        assert_eq!(says(&top(&[village, other]), &haunting, Some(P1)), "", "the other player's deck");
    }

    /// The only card in hand is trashed without a decision, and the turn ends in the same step.
    #[test]
    fn a_ritual_after_a_highway_owes_the_lowered_cost() {
        let k = Kingdom::from_names(&["Highway"], &["Ritual"]).expect("cards the loop runs");
        let mut g = kit::Game::of(k, Rules::default(), 17);
        g.arrange(kit::P0, &[id::HIGHWAY, id::SILVER, id::ESTATE], &[id::GOLD], &[], &[]);
        g.action_phase();
        let script = [Choice::Card(id::HIGHWAY), Choice::Mode(0), Choice::Card(id::RITUAL)];
        let (game, _) = checked(g, &script, 1);
        assert_eq!(game.failure, None);
        assert_eq!(game.empires.expect("Ritual is in the kingdom").tokens, [1, 0]);
    }

    /// What a card's own trigger does in the step of the card that trashed or gained it.
    #[test]
    fn a_record_knows_what_a_trashed_or_gained_card_brings() {
        let play = Choice::Card;
        let games = [
            (
                "Crucible trashes a Nomads",
                kit::Game::new(&["Crucible", "Nomads"]),
                vec![id::CRUCIBLE, id::NOMADS, id::ESTATE],
                vec![Choice::Stop, play(id::CRUCIBLE), play(id::NOMADS)],
            ),
            (
                "Demand gains an Inn, which shuffles itself away",
                kit::Game::of(
                    Kingdom::from_names(&["Inn"], &["Demand"])
                        .and_then(|k| k.with_trait("Cheap", "Inn"))
                        .expect("runs"),
                    Rules { auto_single: true },
                    17,
                ),
                vec![],
                vec![play(id::DEMAND), play(id::INN)],
            ),
            (
                "Demand gains a Farmland, which gains a Nomads",
                kit::Game::of(
                    Kingdom::from_names(&["Farmland", "Highway", "Nomads"], &["Demand"]).expect("runs"),
                    Rules { auto_single: true },
                    17,
                ),
                vec![id::HIGHWAY, id::HIGHWAY, id::COPPER],
                vec![play(id::HIGHWAY), play(id::HIGHWAY), Choice::Stop, play(id::DEMAND), play(id::FARMLAND)],
            ),
            (
                "Groom gains a Border Village, which gains a Silver",
                kit::Game::new(&["Groom", "Highway", "Border Village"]),
                vec![id::HIGHWAY, id::HIGHWAY, id::GROOM],
                vec![play(id::HIGHWAY), play(id::HIGHWAY), play(id::GROOM), play(id::BORDER_VILLAGE), play(id::SILVER)],
            ),
            (
                "Groom gains a Souk, which trashes a Catacombs, which gains a Silver",
                kit::Game::new(&["Groom", "Highway", "Souk", "Catacombs"]),
                vec![id::HIGHWAY, id::GROOM, id::CATACOMBS],
                vec![play(id::HIGHWAY), play(id::GROOM), play(id::SOUK), play(id::CATACOMBS), play(id::SILVER)],
            ),
            (
                "a Reckless Mining Village asks in its first pass",
                kit::Game::traits(&["Mining Village"], &[], &[("Reckless", "Mining Village")]),
                vec![id::MINING_VILLAGE],
                vec![play(id::MINING_VILLAGE)],
            ),
        ];
        for (name, mut g, hand, script) in games {
            g.arrange(kit::P0, &hand, &[id::COPPER; 8], &[], &[]);
            g.action_phase();
            if hand.is_empty() {
                g.until(kit::P0, Phase::Buy);
            }
            if name.starts_with("Demand") {
                g.add_coins(6);
                g.set_buys(2);
            }
            let (game, _) = checked(g, &script, 1);
            assert_eq!(game.failure, None, "{name}");
        }
    }

    /// Transmogrify, called at the start of a possessed turn, gains a Lost City: it is the
    /// possessor's, so the player of the turn draws a card before the window closes.
    #[test]
    fn a_lost_city_gained_as_a_possessed_turn_starts_draws_for_its_player() {
        use kit::{P0, P1};
        let mut g = kit::Game::new(&["Transmogrify", "Possession", "Lost City", "Smithy"]);
        g.next_turn();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[id::TRANSMOGRIFY], &[id::SMITHY, id::COPPER, id::COPPER], &[id::COPPER; 6], &[]);
        g.action_phase();
        let called = [id::TRANSMOGRIFY, id::SMITHY, id::LOST_CITY].map(Choice::Card);
        let first = [Choice::Card(id::TRANSMOGRIFY), Choice::Stop, Choice::Card(id::POSSESSION), Choice::Stop];
        let script = [&first[..], &called].concat();
        let (game, _) = checked(g, &script, 3);
        assert_eq!(game.failure, None);
        assert_eq!(game.owed.acts, [], "every choice of the window was read");
        assert!(game.end.is_none());
    }

    /// Two Highways make a Copper and an Estate cost alike, and the race between them, the turn's
    /// last step, is a tie.
    #[test]
    fn a_race_under_highways_compares_the_lowered_costs() {
        let mut g = kit::Game::new(&["Highway", "Chariot Race"]);
        g.arrange(kit::P1, &[], &[id::COPPER], &[], &[]);
        g.arrange(kit::P0, &[id::HIGHWAY, id::HIGHWAY, id::CHARIOT_RACE], &[id::ESTATE; 3], &[], &[]);
        g.action_phase();
        g.set_debt(kit::P0, 1);
        let (game, _) = checked(g, &[id::HIGHWAY, id::HIGHWAY, id::CHARIOT_RACE].map(Choice::Card), 1);
        assert_eq!(game.failure, None);
        assert_eq!(game.empires.expect("Chariot Race is in the kingdom").tokens, [0, 0]);
    }

    /// Rats draw a card when trashed, which hides Sacrifice's draw from the count but neither its
    /// Actions nor the coins.
    #[test]
    fn sacrifice_s_actions_are_counted_over_a_card_that_draws_when_trashed() {
        use crate::selfcheck::kit::*;
        let mut g = Game::new(&["Sacrifice", "Rats", "Village"]);
        g.arrange(P0, &[id::SACRIFICE, id::RATS, id::VILLAGE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::SACRIFICE);
        let (before, c) = (g.s, card(id::RATS));
        let d = before.decision().expect("Sacrifice asks for a card");
        let mut watched = Watched { inner: g.rng, journal: Default::default() };
        g.s.step_with(c, &mut watched, &mut Steps::measuring()).expect("legal");
        let log = watched.journal.seen_by(P1);
        assert!(log.iter().any(acts_by_itself));
        let differs = |s: &State| {
            let mut record = EmpiresRecord::of(&before).expect("Sacrifice is in the kingdom");
            let rats = before.slot_of(id::RATS).expect("a card of the game");
            record.see(d, Some((before.types_of(rats), before.cost_of(rats))));
            record.differs(&before, s, d, c, &log, log.len(), 0)
        };
        assert_eq!(differs(&g.s), None);
        let mut wrong = g.s;
        wrong.turn.actions -= 2;
        assert!(differs(&wrong).is_some_and(|w| w.contains("Actions")));
    }

    /// `checked`, with what the record holds owed before the first choice.
    fn checked_owing(mut g: kit::Game, owed: OwedRecord, choices: &[Choice], turns: u16) -> (Game, u16) {
        let most = usize::MAX;
        let mut game = Game { owed, ..Game::of(&g.s, (most, most, most), CHECKS) };
        game.failure = None; // the arranged cards are not those a game starts with
        if let Some(r) = &mut game.hexes {
            r.left = g.s.fate.hexes;
        }
        if let Some(r) = &mut game.columns {
            r.begin_at(&g.s);
        }
        let (mut steps, mut left, mut waiting) = (Steps::measuring(), choices.iter(), 0);
        let last = g.s.turn.number + turns;
        while game.failure.is_none() && g.s.result.is_none() && g.s.turn.number < last {
            let scripted = left.next().copied();
            let legal = g.legal();
            let after = if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] };
            game.step(&mut g.s, scripted.unwrap_or(after), &mut g.rng, &mut steps);
            if scripted.is_some() {
                let later =
                    g.s.pending.entries().iter().filter(|e| e.player == kit::P0 && e.policy.life == Life::NextStart);
                waiting = later.filter(|e| e.frame.is_some()).map(|e| e.count).sum();
            }
        }
        game.measure = steps.measured().unwrap_or_default();
        if game.failure.is_none() {
            let gone = game.mats.as_ref().map_or(0, |r| r.reckless_gone)
                + game.groups.as_ref().map_or(0, |r| r.reckless_gone)
                + game.trashes.reckless_gone(&g.s)
                + game.tokens.reckless_gone
                + game.looks.reckless_gone;
            let e = game.traits.differs(&g.s, &game.measure, &game.plays, gone);
            game.failure = e.map(|e| (Failure::Invariant, e));
        }
        (game, waiting)
    }

    /// Guide's new hand stands between the start of the turn and what a trash after it does to the
    /// hand: a Market Square leaves it, and a trashed Rats draws into it.
    #[test]
    fn a_trash_after_a_guide_changes_the_new_hand() {
        for (drawn, trashed, left) in [(id::MARKET_SQUARE, id::ESTATE, 3), (id::RATS, id::RATS, 5)] {
            let mut g = kit::Game::new(&["Guide", "Ratcatcher", "Market Square", "Rats"]);
            g.to_mat(kit::P0, id::GUIDE);
            g.to_mat(kit::P0, id::RATCATCHER);
            let deck = [&[id::COPPER; 5][..], &[drawn, id::ESTATE], &[id::COPPER; 8]].concat();
            g.arrange(kit::P0, &[id::COPPER; 5], &deck, &[], &[]);
            g.arrange(kit::P1, &[id::COPPER; 5], &[id::COPPER; 9], &[], &[]);
            let most = usize::MAX;
            let mut game = Game { failure: None, ..Game::of(&g.s, (most, most, most), CHECKS) };
            let mut steps = Steps::measuring();
            let mut wanted =
                [id::GUIDE, id::RATCATCHER, trashed, id::MARKET_SQUARE].map(kit::card).into_iter().peekable();
            while g.s.turn.number < 3 || g.s.turn.phase == Phase::Start {
                let legal = g.legal();
                let started = g.s.turn.number == 3;
                let c = wanted.next_if(|c| started && legal.contains(c));
                let c = c.unwrap_or(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
                game.step(&mut g.s, c, &mut g.rng, &mut steps);
                assert_eq!(game.failure, None, "{}", drawn.name());
            }
            assert_eq!(g.size(Loc::Hand(kit::P0)), left, "{}", drawn.name());
        }
    }

    /// Way of the Rat on a Port gains two, and the second waits for the window of the first when no
    /// single choice is answered for the player.
    #[test]
    fn the_way_record_counts_both_ports_of_a_rat() {
        for auto_single in [true, false] {
            let k = Kingdom::from_names(&["Port"], &["Way of the Rat"]).expect("the kit");
            let mut g = kit::Game::of(k, Rules { auto_single }, 17);
            g.arrange(kit::P0, &[id::PORT, id::COPPER, id::ESTATE], &[id::COPPER; 10], &[], &[]);
            let ports = g.count(Loc::Supply, id::PORT);
            let script = [id::PORT, id::WAY_OF_THE_RAT, id::COPPER].map(Some);
            let (found, next_turn) = under_the_records(g, &script);
            assert_eq!((found, ports - next_turn.count(Loc::Supply, id::PORT)), (None, 2), "{auto_single}");
        }
    }

    /// A Scrap after a Highway gives one benefit less for the card trashed.
    #[test]
    fn a_scrap_after_a_highway_owes_one_pick_less() {
        let mut g = kit::Game::new(&["Highway", "Scrap"]);
        g.arrange(kit::P0, &[id::HIGHWAY, id::SCRAP, id::SILVER, id::ESTATE], &[id::COPPER; 10], &[], &[]);
        assert_eq!(under_the_records(g, &[id::HIGHWAY, id::SCRAP, id::SILVER].map(Some)).0, None);
        // Way of the Mouse's Scrap in place of the Highway trashes the one card left in the same step:
        // no cost is lowered.
        let mut g = kit::Game::mouse(&["Highway"], "Scrap", Rules::default(), 17);
        g.arrange(kit::P0, &[id::HIGHWAY, id::SILVER], &[id::COPPER; 10], &[], &[]);
        assert_eq!(under_the_records(g, &[id::HIGHWAY, id::WAY_OF_THE_MOUSE].map(Some)).0, None);
    }

    /// Trade's Silvers come after everything the trashed card triggers, whoever asks in between: the
    /// card itself, or its window when no single choice is answered for the player
    /// (`docs/rules/cards/adventures.md`, Trade). A Catacombs may take a Silver of its own first.
    #[test]
    fn trade_s_silvers_wait_for_what_the_trashed_card_asks() {
        let k = Kingdom::from_names(&["Squire", "Hunting Grounds", "Catacombs", "Militia", "Witch"], &["Trade"]);
        let k = k.expect("the kit");
        for auto_single in [true, false] {
            for (trashed, takes, silvers) in [
                (id::SQUIRE, id::MILITIA, 1),
                (id::HUNTING_GROUNDS, id::DUCHY, 1),
                (id::CATACOMBS, id::SILVER, 2),
                (id::CATACOMBS, id::ESTATE, 1),
            ] {
                let mut g = kit::Game::of(k, Rules { auto_single }, 17);
                g.arrange(kit::P0, &[trashed, id::GOLD, id::GOLD], &[id::COPPER; 10], &[], &[]);
                let before = g.count(Loc::Supply, id::SILVER);
                let mut script = vec![None, Some(id::GOLD), Some(id::GOLD), Some(id::TRADE), Some(trashed)];
                // Hunting Grounds asks by mode, and the first is the Duchy.
                script.extend((trashed != id::HUNTING_GROUNDS).then_some(Some(takes)));
                let (found, next_turn) = under_the_records(g, &script);
                let taken = before - next_turn.count(Loc::Supply, id::SILVER);
                assert_eq!((found, taken), (None, silvers), "{} {auto_single}", trashed.name());
            }
        }
    }

    /// Maroon trashes a Rats: its trasher draws one card for the trash and then two for its one
    /// type.
    #[test]
    fn the_hand_after_a_maroon_holds_the_card_a_trashed_rats_draws() {
        for auto_single in [true, false] {
            let k = Kingdom::from_names(&["Maroon", "Rats"], &[]).expect("the kit");
            let mut g = kit::Game::of(k, Rules { auto_single }, 17);
            g.arrange(kit::P0, &[id::MAROON, id::RATS, id::COPPER], &[id::COPPER; 10], &[], &[]);
            assert_eq!(under_the_records(g, &[Some(id::MAROON), Some(id::RATS)]).0, None, "{auto_single}");
        }
    }

    /// No other record of this kingdom reads the step's moves, so none are logged: the draw of
    /// the last cards is counted from the states alone.
    #[test]
    fn a_maroon_that_draws_the_last_cards_is_counted_without_the_moves() {
        let k = Kingdom::from_names(&["Maroon"], &[]).expect("the kit");
        let mut g = kit::Game::of(k, Rules { auto_single: true }, 17);
        g.arrange(kit::P0, &[id::MAROON, id::ESTATE, id::DUCHY], &[id::COPPER; 2], &[], &[]);
        assert_eq!(under_the_records(g, &[Some(id::MAROON), Some(id::ESTATE)]).0, None);
    }

    /// Maroon trashes a Squire with one card in deck and discard pile together: the Attack the
    /// Squire gains is there to be drawn too, so two cards are.
    #[test]
    fn a_maroon_can_draw_the_card_its_trashed_card_gained() {
        for auto_single in [true, false] {
            let k = Kingdom::from_names(&["Maroon", "Squire", "Militia"], &[]).expect("the kit");
            let mut g = kit::Game::of(k, Rules { auto_single }, 17);
            g.arrange(kit::P0, &[id::MAROON, id::SQUIRE, id::ESTATE], &[id::COPPER], &[], &[]);
            // The one Attack pile is an answer the run loop gives where it answers such.
            let mut script = vec![Some(id::MAROON), Some(id::SQUIRE)];
            script.extend((!auto_single).then_some(Some(id::MILITIA)));
            assert_eq!(under_the_records(g, &script).0, None, "{auto_single}");
        }
    }

    /// Reckless follows Shop a second time after the card it played, and draws in the step of
    /// that card's own last answer: no count of the card alone is made there.
    #[test]
    fn a_count_is_not_made_while_a_reckless_shop_has_its_second_time_left() {
        let k = Kingdom::from_names(&["Shop", "Maroon", "First Mate", "Throne Room", "Swamp Shacks", "Village"], &[]);
        let k = k.and_then(|k| k.with_trait("Reckless", "Shop")).expect("the kit");
        for (hand, script) in [
            ([id::SHOP, id::MAROON, id::ESTATE], [Some(id::SHOP), Some(id::MAROON), Some(id::ESTATE)]),
            ([id::SHOP, id::FIRST_MATE, id::VILLAGE], [Some(id::SHOP), Some(id::FIRST_MATE), None]),
            ([id::SHOP, id::THRONE_ROOM, id::SWAMP_SHACKS], [Some(id::SHOP), Some(id::THRONE_ROOM), None]),
        ] {
            let mut g = kit::Game::of(k.clone(), Rules::default(), 17);
            let mut hand = hand.to_vec();
            // A second Action beside Swamp Shacks, so that Throne Room asks.
            let mut script = script.to_vec();
            if hand.contains(&id::SWAMP_SHACKS) {
                hand.push(id::VILLAGE);
                script[2] = Some(id::SWAMP_SHACKS);
            }
            g.arrange(kit::P0, &hand, &[id::COPPER; 12], &[], &[]);
            under_the_records(g, &script);
        }
    }

    /// The same around a Throne Room that plays a Monument twice: the Shop's second pass gives a
    /// coin and draws a card in the step of that pick.
    #[test]
    fn a_monument_is_not_counted_while_a_reckless_shop_has_its_second_time_left() {
        let k = Kingdom::from_names(&["Shop", "Monument", "Throne Room", "Village"], &["Reckless"]);
        let k = k.and_then(|k| k.with_trait("Reckless", "Shop")).expect("the kit");
        let mut g = kit::Game::of(k, Rules::default(), 17);
        let hand = [id::SHOP, id::THRONE_ROOM, id::MONUMENT, id::VILLAGE];
        g.arrange(kit::P0, &hand, &[id::COPPER; 12], &[], &[]);
        let script = [Some(id::SHOP), Some(id::THRONE_ROOM), Some(id::MONUMENT)];
        assert_eq!(under_the_records(g, &script).0, None);
    }

    /// A Groom gains a Port, whose own gain is asked for when no single choice is answered for the
    /// player: the Horse comes after it.
    #[test]
    fn a_groom_s_horse_waits_for_the_window_of_the_card_it_gained() {
        for auto_single in [true, false] {
            let k = Kingdom::from_names(&["Groom", "Port"], &[]).expect("the kit");
            let mut g = kit::Game::of(k, Rules { auto_single }, 17);
            g.arrange(kit::P0, &[id::GROOM, id::COPPER], &[id::COPPER; 10], &[], &[]);
            let ports = g.count(Loc::Supply, id::PORT);
            let (found, next_turn) = under_the_records(g, &[Some(id::GROOM), Some(id::PORT)]);
            let left = (ports - next_turn.count(Loc::Supply, id::PORT), next_turn.count(Loc::Supply, id::HORSE));
            assert_eq!((found, left), (None, (2, 29)), "{auto_single}");
        }
    }

    /// A card a Way sends back to its pile has left play for no mat, and is no longer one of the
    /// Reckless cards out of their pile.
    #[test]
    fn the_records_follow_a_card_a_way_sends_back() {
        use kit::*;
        let cases: [(&str, CardId, &[(&str, &str)]); 3] = [
            ("Island", id::ISLAND, &[]),
            ("Island", id::ISLAND, &[("Reckless", "Island")]),
            ("Treasure Map", id::TREASURE_MAP, &[("Reckless", "Treasure Map")]),
        ];
        for (pile, sent, on) in cases {
            for way in [id::WAY_OF_THE_HORSE, id::WAY_OF_THE_BUTTERFLY] {
                let mut g = Game::traits(&[pile], &[way.name()], on);
                g.arrange(P0, &[sent, id::ESTATE], &[id::COPPER; 20], &[], &[]);
                let mut script = vec![card(sent), card(way)];
                script.extend((way == id::WAY_OF_THE_BUTTERFLY).then_some(Choice::Mode(0)));
                g.action_phase();
                let (game, _) = checked_owing(g, OwedRecord::default(), &script, 1);
                assert_eq!(game.failure, None, "{pile} {on:?} by {}", way.name());
            }
        }
    }

    /// A Way gives no Buy: one too many after it is reported at the turn's next question.
    #[test]
    fn the_way_record_reports_a_buy_too_many() {
        let mut g = kit::Game::traits(&["Smithy", "Village"], &["Way of the Ox"], &[]);
        g.arrange(kit::P0, &[id::SMITHY, id::VILLAGE], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::SMITHY);
        let d = g.s.decision().expect("the Way choice");
        let way = kit::card(id::WAY_OF_THE_OX);
        for (extra, wrong) in [(0, false), (1, true)] {
            let (mut g, mut record) = (g, WayRecord::default());
            record.see(&g.s, d, way);
            g.step(way);
            g.s.turn.buys += extra;
            let next = g.s.decision().expect("the Action phase goes on");
            record.see(&g.s, next, Choice::Stop);
            assert_eq!(record.wrong.is_some(), wrong, "{extra} more");
        }
    }

    /// A plain Way runs in place of the card's instructions: the record counts none of the
    /// Horses, Actions or coins they would give, and no Barge to come.
    #[test]
    fn menagerie_cards_by_a_plain_way_owe_the_record_nothing() {
        let mut g = kit::Game::traits(&["Paddock", "Hunting Lodge", "Barge"], &["Way of the Ox"], &[]);
        let cards = [id::PADDOCK, id::HUNTING_LODGE, id::BARGE];
        g.arrange(kit::P0, &cards, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        let way = kit::card(id::WAY_OF_THE_OX);
        let choices: Vec<Choice> = cards.iter().flat_map(|&c| [kit::card(c), way]).collect();
        let (game, _) = checked(g, &choices, 2);
        assert_eq!(game.failure.map(|f| f.1), None);
        assert_eq!(game.plays.get(&id::PADDOCK), Some(&1));
    }

    /// Supplies on the Reckless pile and Paddock are counted once for all the Horses they gain,
    /// and a gain's window (Collection's) asks while later ones are still in the pile. No card run
    /// here returns to the Action phase, so the test does, for a Paddock under a Collection.
    #[test]
    fn horses_still_to_gain_are_left_out_while_a_window_asks() {
        use crate::selfcheck::kit::*;
        let (supplies, paddock, collection) = (id::SUPPLIES, id::PADDOCK, id::COLLECTION);
        let run = |bearer: CardId, reckless: bool| {
            let on: &[(&str, &str)] = if reckless { &[("Reckless", bearer.name())] } else { &[] };
            let landscapes: &[&str] = if reckless { &["Reckless"] } else { &[] };
            let mut g = Game::traits(&["Supplies", "Paddock", "Collection"], landscapes, on);
            g.arrange(P0, &[collection, bearer], &[id::COPPER; 8], &[], &[]);
            // The window of a gain asks even where Collection is its one answer.
            g.ask_everything();
            g.action_phase();
            let mut game = super::Game::of(&g.s, (usize::MAX, usize::MAX, usize::MAX), CHECKS);
            game.failure = None; // the arranged cards are not those a game starts with
            let mut steps = Steps::measuring();
            let mut step = |g: &mut Game, c: Choice| {
                game.step(&mut g.s, c, &mut g.rng, &mut steps);
                assert_eq!(game.failure.as_ref().map(|f| &f.1), None, "{} {reckless}", bearer.name());
            };
            step(&mut g, Choice::Stop);
            step(&mut g, card(collection));
            if bearer == paddock {
                g.action_phase();
            }
            step(&mut g, card(bearer));
            let mut windows = 0;
            while g.asks().is_some_and(|(_, _, pause)| pause == 1) {
                let listener = g.legal()[0];
                step(&mut g, listener);
                windows += 1;
            }
            assert_eq!(windows, 2, "a window for each Horse of {}", bearer.name());
        };
        run(supplies, true);
        run(paddock, false);
    }

    /// The turn that begins in the step of a purchase acts in it too: what its Enlarge gains is
    /// not the Event's, here an Advance that found no Action to trash.
    #[test]
    fn a_gain_of_the_next_turn_is_not_the_events() {
        use crate::selfcheck::kit::*;
        let c = id::COPPER;
        let mut g = Game::traits(&["Enlarge"], &["Advance"], &[]);
        g.arrange(P0, &[id::ENLARGE, c], &[c; 8], &[], &[]);
        g.arrange(P1, &[], &[c; 8], &[], &[]);
        g.action_phase();
        // Copper is the one card Enlarge can gain for a Copper, so it gains without asking.
        g.drain(id::CURSE, 10);
        g.drain(id::ESTATE, 8);
        let (game, _) = checked(g, &[card(id::ENLARGE), Choice::Stop, card(id::ADVANCE)], 2);
        assert_eq!(game.failure.map(|f| f.1), None);
    }

    /// The last Port of its pile is bought, so no second one comes, and the Reckless Port in play
    /// goes back to the pile as the turn ends in the same step.
    #[test]
    fn a_port_back_in_the_pile_after_the_purchase_was_not_there_to_gain() {
        use crate::selfcheck::kit::*;
        let (port, s, c) = (id::PORT, id::SILVER, id::COPPER);
        let mut g = Game::traits(&["Port", "Haggler"], &["Reckless"], &[("Reckless", "Port")]);
        g.arrange(P0, &[port, s, s], &[c; 8], &[], &[]);
        g.action_phase();
        g.drain(port, 10);
        let script = [card(port), card(s), card(s), Choice::Stop, card(port)];
        let (game, _) = checked(g, &script, 1);
        assert_eq!(game.failure.map(|f| f.1), None);
    }

    /// With nothing below the two Rats it looks at, the one a Sentry trashes draws nothing. A
    /// Reckless Sentry then follows again and draws the one it kept, in the same step.
    #[test]
    fn a_reckless_sentry_draws_the_rats_it_kept_after_the_one_it_trashed() {
        use crate::selfcheck::kit::*;
        let r = id::RATS;
        let mut g = Game::traits(&["Sentry", "Rats"], &["Reckless"], &[("Reckless", "Sentry")]);
        g.arrange(P0, &[id::SENTRY], &[id::SILVER, r, r], &[], &[]);
        g.action_phase();
        let script = [card(id::SENTRY), Choice::Mode(0), Choice::Mode(2)];
        let (game, _) = checked(g, &script, 1);
        assert_eq!(game.failure.map(|f| f.1), None);
    }

    /// The turn that begins in the step of a Locusts trashes too: the card its Enlarge trashes is
    /// not the Hex's.
    #[test]
    fn a_trash_of_the_next_turn_is_not_the_hexes() {
        use crate::selfcheck::kit::*;
        let c = id::COPPER;
        let mut g = Game::new(&["Enlarge", "Werewolf"]);
        g.set_hexes(&[id::LOCUSTS]);
        g.arrange(P0, &[id::ENLARGE, c], &[c; 8], &[], &[]);
        g.arrange(P1, &[id::WEREWOLF], &[c; 8], &[], &[]);
        g.action_phase();
        let mut game = super::Game::of(&g.s, (usize::MAX, usize::MAX, usize::MAX), CHECKS);
        game.failure = None; // the arranged cards are not those a game starts with
        game.hexes.as_mut().expect("a Werewolf").left = 1 << crate::ids::Hex::of(id::LOCUSTS).0;
        let mut steps = Steps::measuring();
        let (stop, wolf) = (Choice::Stop, card(id::WEREWOLF));
        for c in [card(id::ENLARGE), card(c), stop, stop, stop, wolf] {
            game.step(&mut g.s, c, &mut g.rng, &mut steps);
            assert_eq!(game.failure.as_ref().map(|f| &f.1), None, "{c:?}");
        }
        assert_eq!(game.hexes.expect("a Werewolf").counts.trashed, 1);
    }

    /// A Worker's Village played as the game's last card: the turn ends the game in the same
    /// step and keeps its number, so the counters and the hand are not the play's any more.
    #[test]
    fn a_play_that_ends_the_game_is_not_counted_on_the_hand_after_it() {
        use crate::selfcheck::kit::*;
        let village = id::WORKERS_VILLAGE;
        let mut g = Game::new(&["Worker's Village"]);
        g.arrange(P0, &[village], &[id::PROVINCE], &[id::COPPER; 5], &[]);
        g.action_phase();
        g.drain(id::PROVINCE, 7);
        // With Debt and no coins nothing is left to ask.
        g.set_debt(P0, 1);
        let mut game = super::Game::of(&g.s, (usize::MAX, usize::MAX, usize::MAX), CHECKS);
        game.failure = None; // the arranged cards are not those a game starts with
        game.step(&mut g.s, card(village), &mut g.rng, &mut Steps::measuring());
        assert!(g.s.status().over().is_some(), "{:?}", g.asks());
        assert_eq!(game.failure.map(|f| f.1), None);
    }

    /// What comes after a Town or an Innkeeper in the step of its last answer is not theirs: a
    /// Reckless Shop's second pass, a Shop that a King's Court plays again, the hand after the
    /// game's last Clean-up.
    #[test]
    fn a_town_and_an_innkeeper_are_counted_alone() {
        use crate::selfcheck::kit::*;
        let (shop, town, inn) = (id::SHOP, id::TOWN, id::INNKEEPER);
        let piles = ["Shop", "Town", "Innkeeper", "King's Court"];
        for (card_, mode) in [(town, 1), (inn, 0)] {
            let mut g = Game::traits(&piles, &["Reckless"], &[("Reckless", "Shop")]);
            g.arrange(P0, &[shop, card_], &[id::COPPER; 8], &[], &[]);
            g.action_phase();
            let (game, _) = checked(g, &[card(shop), card(card_), Choice::Mode(mode)], 1);
            assert_eq!(game.failure.map(|f| f.1), None, "{} under a Reckless Shop", card_.name());
            let mut g = Game::new(&piles);
            g.arrange(P0, &[id::KINGS_COURT, shop, card_], &[id::COPPER; 8], &[], &[]);
            g.action_phase();
            let script = [card(id::KINGS_COURT), card(shop), card(card_), Choice::Mode(mode)];
            let (game, _) = checked(g, &script, 1);
            assert_eq!(game.failure.map(|f| f.1), None, "{} under a King's Court", card_.name());
        }
        let mut g = Game::new(&piles);
        g.arrange(P0, &[inn], &[id::PROVINCE], &[id::COPPER; 5], &[]);
        g.action_phase();
        g.drain(id::PROVINCE, 7);
        g.set_debt(P0, 1);
        let mut game = super::Game::of(&g.s, (usize::MAX, usize::MAX, usize::MAX), CHECKS);
        game.failure = None; // the arranged cards are not those a game starts with
        for c in [card(inn), Choice::Mode(0)] {
            game.step(&mut g.s, c, &mut g.rng, &mut Steps::measuring());
        }
        assert!(g.s.status().over().is_some(), "{:?}", g.asks());
        assert_eq!(game.failure.map(|f| f.1), None);
    }

    /// A Werewolf played at Night by Way of the Mouse is a Shop, which plays a Courier, which plays
    /// a Treasure from the discard pile.
    #[test]
    fn a_courier_plays_a_treasure_at_night() {
        use crate::selfcheck::kit::*;
        let mut g = Game::mouse(&["Werewolf", "Courier"], "Shop", Rules::default(), 17);
        g.arrange(P0, &[id::WEREWOLF, id::COURIER], &[id::COPPER, id::ESTATE], &[], &[id::SILVER]);
        g.until(P0, Phase::Night);
        let (mouse, courier) = (card(id::WAY_OF_THE_MOUSE), card(id::COURIER));
        let script = [card(id::WEREWOLF), mouse, courier, Choice::Stop, card(id::SILVER)];
        let (game, _) = checked(g, &script, 1);
        assert_eq!(game.failure.map(|f| f.1), None);
    }

    /// Two plays of a Courier each play a Horn of Plenty from the discard pile, with no decision
    /// of the turn between them: each trashes its own card.
    #[test]
    fn each_horn_of_plenty_a_courier_plays_is_counted() {
        use crate::selfcheck::kit::*;
        let (horn, estate) = (card(id::HORN_OF_PLENTY), card(id::ESTATE));
        let mut g = Game::new(&["Throne Room", "Courier", "Horn of Plenty"]);
        g.arrange(P0, &[id::THRONE_ROOM, id::COURIER], &[id::HORN_OF_PLENTY; 2], &[], &[]);
        g.action_phase();
        let mut record = super::TrashRecord { before: g.size(Loc::Trash).into(), ..Default::default() };
        for c in [card(id::THRONE_ROOM), card(id::COURIER), horn, estate, horn, estate] {
            record.see(g.s.turn.kind, g.s.decision().expect("a decision"), c);
            g.step(c);
        }
        assert_eq!(record.by, [2, 0]);
        assert_eq!(record.differs(&g.s, [0, 0]), None);
    }

    /// A Coin of the Realm is called between a Throne Room's two plays of a Hunting Lodge: the
    /// step that calls it runs the second play too, and both give their Actions.
    #[test]
    fn a_coin_of_the_realm_called_before_a_hunting_lodge_adds_its_actions() {
        use crate::selfcheck::kit::*;
        let (throne, lodge, coin) = (id::THRONE_ROOM, id::HUNTING_LODGE, id::COIN_OF_THE_REALM);
        let mut g = Game::new(&["Throne Room", "Hunting Lodge", "Coin of the Realm"]);
        g.arrange(P0, &[throne, lodge], &[id::COPPER; 8], &[], &[]);
        g.to_mat(P0, coin);
        g.action_phase();
        let script = [card(throne), card(lodge), Choice::Stop, card(coin)];
        let (game, _) = checked(g, &script, 1);
        assert_eq!(game.failure.map(|f| f.1), None);
    }

    /// With the Curses gone a Forge that trashed cards of no cost gains a Copper unasked, so
    /// under King's Court all three picks are answered in the step of the last card trashed.
    #[test]
    fn each_unasked_pick_of_a_forge_under_kings_court_is_matched_with_its_gain() {
        use crate::selfcheck::kit::*;
        let (court, forge, c) = (id::KINGS_COURT, id::FORGE, id::COPPER);
        let mut g = Game::new(&["King's Court", "Forge"]);
        g.arrange(P0, &[court, forge, c, c, c], &[c; 8], &[], &[]);
        g.action_phase();
        g.drain(id::CURSE, 10);
        let script = [card(court), card(forge), card(c), card(c), card(c)];
        let (game, _) = checked(g, &script, 1);
        assert_eq!(game.failure.map(|f| f.1), None);
    }

    /// Expand and Forge, whose gain is measured by costs, each in the last step of a turn with a Highway in play:
    /// the Debt left with no coins ends the turn there, and the next one has no Highway. (Bishop's coin
    /// can pay Debt, so its step never ends the turn.)
    #[test]
    fn a_highway_of_the_ended_turn_still_lowers_what_the_prosperity_record_reads() {
        use crate::selfcheck::kit::*;
        let (e, c) = (id::ESTATE, id::COPPER);
        let run = |hand: &[CardId], deck: &[CardId], script: &[CardId]| {
            let mut g = Game::new(&["Expand", "Forge", "Highway", "Monument", "Village"]);
            g.arrange(P0, &[&[id::HIGHWAY], hand].concat(), deck, &[], &[]);
            g.arrange(P1, &[], &[c; 8], &[], &[]);
            g.action_phase();
            g.set_debt(P0, 1);
            let script: Vec<_> = [&[id::HIGHWAY], script].concat().into_iter().map(card).collect();
            let (game, _) = checked(g, &script, 1);
            assert_eq!(game.failure, None, "{hand:?}");
        };
        // A Copper for a card up to three coins; two Estates of one coin each for a card of two; a
        // Gold and an Estate, five and one, for the Forge, now six, that alone costs their sum.
        run(&[id::EXPAND], &[c; 8], &[id::EXPAND, id::MONUMENT]);
        run(&[id::FORGE, e], &[e, c, c], &[id::FORGE, e, e, id::SILVER]);
        run(&[id::FORGE, id::GOLD], &[e, c, c], &[id::FORGE, id::GOLD, e]);
    }

    /// A Rats trashed at the start of a turn with no card to draw: put after the reply of a Market
    /// Square, its draw finds the Market Square and the Gold.
    #[test]
    fn a_rats_draws_after_the_market_square_put_before_it() {
        use crate::selfcheck::kit::*;
        for (first, second, hand) in [(id::MARKET_SQUARE, id::RATS, 2), (id::RATS, id::MARKET_SQUARE, 1)] {
            let mut g = Game::with(&["Rats", "Market Square", "Ratcatcher"], Rules { auto_single: false }, 17);
            g.arrange(P0, &[], &[id::COPPER; 5], &[], &[]);
            g.arrange(P1, &[id::RATS, id::MARKET_SQUARE, id::ESTATE], &[], &[], &[]);
            g.to_mat(P1, id::RATCATCHER);
            g.until(P0, Phase::Buy);
            let script = [Choice::Stop, card(id::RATCATCHER), card(id::RATS), card(first), card(second)];
            let mut ran = g;
            script.iter().for_each(|&c| ran.step(c));
            assert_eq!(ran.size(Loc::Hand(P1)), hand, "{first:?} first");
            assert_eq!(checked(g, &script, 2).0.failure, None, "{first:?} first");
        }
    }

    /// A Mining Village kept at its offer stays in play, so its end is a window a Royal Carriage
    /// can be called in; trashed, it has none.
    #[test]
    fn a_carriage_called_on_a_kept_mining_village_is_counted() {
        use crate::selfcheck::kit::*;
        for (mode, then) in [(0, card(id::ROYAL_CARRIAGE)), (1, Choice::Stop)] {
            let mut g = Game::new(&["Mining Village", "Royal Carriage"]);
            g.arrange(P0, &[id::MINING_VILLAGE], &[id::COPPER; 8], &[], &[]);
            g.to_mat(P0, id::ROYAL_CARRIAGE);
            g.action_phase();
            let script = [card(id::MINING_VILLAGE), Choice::Mode(mode), then, Choice::Mode(1)];
            let script = if mode == 0 { &script[..] } else { &script[..2] };
            let (game, _) = checked(g, script, 1);
            assert_eq!(game.failure, None);
            assert_eq!(game.reserve.calls, u64::from(mode == 0));
        }
    }

    /// The gains of Farmland, Border Village and Nomads in the last step of a turn with a Highway in
    /// play, 1 Debt and no coins. A Silver fits an Estate's trash only once the Highway is gone.
    #[test]
    fn a_highway_of_the_ended_turn_still_lowers_what_the_village_record_reads() {
        use crate::selfcheck::kit::*;
        let run = |gained: CardId, then: &[CardId], ends: bool| {
            let mut g = Game::new(&["Artisan", "Highway", "Farmland", "Border Village", "Nomads"]);
            let deck = [&[id::ESTATE; 3][..], &[id::COPPER; 5]].concat();
            g.arrange(P0, &[id::HIGHWAY, id::ARTISAN], &deck, &[], &[]);
            g.arrange(P1, &[], &[id::COPPER; 8], &[], &[]);
            g.action_phase();
            g.set_debt(P0, 1);
            g.drain(id::NOMADS, if gained == id::FARMLAND { 10 } else { 0 });
            let script: Vec<_> = [&[id::HIGHWAY, id::ARTISAN, gained], then].concat().into_iter().map(card).collect();
            let mut ran = g;
            script.iter().for_each(|&c| ran.step(c));
            assert_eq!(ran.turn().2 > g.turn().2, ends, "{gained:?}");
            assert_eq!(checked(g, &script, 1).0.failure, None, "{gained:?}");
        };
        run(id::FARMLAND, &[id::ESTATE], true);
        run(id::BORDER_VILLAGE, &[id::SILVER, id::ESTATE], true);
        run(id::NOMADS, &[id::ESTATE], false);
    }

    /// Way of the Butterfly sends back the turn's last Action with a Highway in play, 1 Debt and
    /// no coins: nothing costs one more and the turn ends in the step, after which a Gold would.
    #[test]
    fn a_highway_of_the_ended_turn_still_lowers_what_a_butterfly_owes() {
        for card in [id::ARTISAN, id::NOBLES] {
            let piles = ["Artisan", "Highway", "Nobles"];
            let mut g = kit::Game::traits(&piles, &["Way of the Butterfly"], &[]);
            g.arrange(kit::P0, &[id::HIGHWAY, card], &[id::ESTATE; 8], &[], &[]);
            g.set_debt(kit::P0, 1);
            let pile = g.count(Loc::Supply, card);
            let script = [Choice::Card(id::HIGHWAY), Choice::Card(card), Choice::Card(id::WAY_OF_THE_BUTTERFLY)];
            let script = [&script[..], &[Choice::Mode(0)]].concat();
            let (found, next_turn) = choices_under_the_records(g, &script);
            assert_eq!((found, next_turn.count(Loc::Supply, card)), (None, pile + 1), "{}", card.name());
        }
    }

    /// A Vault that discards nothing is done with: with no Debt and with some, under which the
    /// rest of its turn is answered by the engine, the two cards Tide Pools makes the other
    /// player discard at the next turn's start are not read as Vault's.
    #[test]
    fn a_vault_that_discards_nothing_is_not_read_into_the_next_turn() {
        for debt in [0, 1] {
            let e = id::ESTATE;
            let mut g = kit::Game::new(&["Vault", "Overlord", "Tide Pools"]);
            let (c, x) = (id::COPPER, id::CURSE);
            g.arrange(kit::P0, &[id::TIDE_POOLS], &[c, x, c, x, c, x, c, x, c, x, c, x], &[], &[]);
            g.arrange(kit::P1, &[id::VAULT, e, e], &[id::DUCHY; 6], &[], &[]);
            g.action_phase();
            g.play(id::TIDE_POOLS);
            g.next_turn();
            g.set_debt(kit::P1, debt);
            let owed =
                OwedRecord { by: [BTreeMap::from([(id::TIDE_POOLS, 1)]), BTreeMap::new()], ..OwedRecord::default() };
            let (game, _) = checked_owing(g, owed, &[kit::card(id::VAULT), Choice::Stop], 2);
            assert_eq!(game.failure.map(|f| f.1), None, "debt {debt}");
        }
    }

    /// With Debt and no coins the turn ends in the step of its last card: the record says nothing of
    /// the new hand, or of a Highway no longer in play. Rice Broker trashes the only card of the hand
    /// without a decision or picks one of two, and an Aristocrat is judged at its play.
    #[test]
    fn a_turn_that_ends_in_the_step_of_a_judged_card_is_not_misread() {
        let (broker, noble) = (kit::card(id::RICE_BROKER), kit::card(id::ARISTOCRAT));
        let cases: [(&[CardId], &[Choice]); 3] = [
            (&[id::RICE_BROKER], &[broker]),
            (&[id::RICE_BROKER, id::DUCHY], &[broker, kit::card(id::ESTATE)]),
            (&[id::ARISTOCRAT], &[noble]),
        ];
        for (held, then) in cases {
            let mut g = kit::Game::with(&["Rice Broker", "Aristocrat", "Highway"], Rules { auto_single: true }, 17);
            g.arrange(Player::P0, &[&[id::HIGHWAY], held].concat(), &[id::ESTATE], &[], &[]);
            g.action_phase();
            g.set_debt(Player::P0, 1);
            let (game, _) = checked(g, &[&[kit::card(id::HIGHWAY)], then].concat(), 1);
            assert_eq!(game.failure, None, "{held:?}");
        }
    }

    /// The cards a trashed Cultist draws come on top of the five of Rice Broker.
    #[test]
    fn a_cultist_trashed_by_rice_broker_is_not_misread() {
        let start = || {
            let mut g = kit::Game::with(&["Rice Broker", "Cultist"], Rules { auto_single: true }, 17);
            g.arrange(Player::P0, &[id::RICE_BROKER, id::CULTIST, id::DUCHY], &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            g
        };
        let script = [id::RICE_BROKER, id::CULTIST].map(kit::card);
        assert_eq!(checked(start(), &script, 1).0.failure, None);
        let mut g = start();
        for c in script {
            g.step(c);
        }
        assert_eq!(g.s.size(Loc::Hand(Player::P0)), 9);
    }

    /// Hideout, Scholar and Old Witch are followed through the log: under Throne Room, after a
    /// Debt was paid off, and where the turn ends in the step.
    #[test]
    fn hideout_scholar_and_old_witch_are_followed() {
        let [throne, hideout, scholar, witch, estate, copper, curse] =
            [id::THRONE_ROOM, id::HIDEOUT, id::SCHOLAR, id::OLD_WITCH, id::ESTATE, id::COPPER, id::CURSE];
        let piles = ["Hideout", "Scholar", "Old Witch", "Throne Room", "Highway"];
        let cases: [(&[CardId], &[CardId]); 3] = [
            (&[throne, hideout, estate, copper], &[throne, hideout, estate, copper]),
            (&[throne, scholar, copper], &[throne, scholar]),
            (&[throne, witch], &[throne, witch, curse, curse]),
        ];
        for (held, then) in cases {
            let mut g = kit::Game::with(&piles, Rules { auto_single: true }, 17);
            g.arrange(Player::P0, held, &[copper; 12], &[], &[]);
            g.arrange(Player::P1, &[curse, curse], &[copper; 5], &[], &[]);
            g.action_phase();
            let (game, _) = checked(g, &then.iter().map(|&c| kit::card(c)).collect::<Vec<_>>(), 1);
            assert_eq!(game.failure, None, "{held:?}");
        }
        // A Reckless Shop around them draws once more in the step that ends them.
        for (card, then) in [(scholar, vec![]), (witch, vec![curse])] {
            let piles = ["Shop", "Scholar", "Old Witch"];
            let mut g = kit::Game::traits(&piles, &["Reckless"], &[("Reckless", "Shop")]);
            g.arrange(Player::P0, &[id::SHOP, card], &[copper; 12], &[], &[]);
            g.arrange(Player::P1, &[curse], &[copper; 5], &[], &[]);
            g.action_phase();
            g.drain(curse, g.count(Loc::Supply, curse));
            let script = [&[id::SHOP, card][..], &then].concat();
            let (game, _) = checked(g, &script.into_iter().map(kit::card).collect::<Vec<_>>(), 1);
            assert_eq!(game.failure, None, "{}", card.name());
        }
        // A First Mate that played an Old Witch, with no Curse left to give, draws up to six when it
        // leaves.
        let mut g = kit::Game::new(&["First Mate", "Old Witch"]);
        g.arrange(Player::P0, &[id::FIRST_MATE, witch, witch], &[copper; 12], &[], &[]);
        g.arrange(Player::P1, &[curse], &[copper; 5], &[], &[]);
        g.action_phase();
        g.drain(curse, g.count(Loc::Supply, curse));
        let script = [kit::card(id::FIRST_MATE), kit::card(witch), Choice::Stop, Choice::Stop];
        assert_eq!(checked(g, &script, 1).0.failure, None);
        // A Debt paid off with a Copper, between the Scholar and the Buy.
        let mut g = kit::Game::with(&piles, Rules::default(), 17);
        g.arrange(Player::P0, &[scholar], &[copper; 12], &[], &[]);
        g.action_phase();
        g.set_debt(Player::P0, 1);
        let paid = [kit::card(scholar), kit::card(copper), Choice::PAY_DEBT];
        assert_eq!(checked(g, &paid, 1).0.failure, None);
        // With Debt and no coins the Scholar's turn ends in its step: the hand after it is new.
        let mut g = kit::Game::with(&piles, Rules { auto_single: true }, 17);
        g.arrange(Player::P0, &[id::HIGHWAY, scholar], &[estate; 8], &[], &[]);
        g.action_phase();
        g.set_debt(Player::P0, 1);
        let turn = g.s.turn.number;
        let script = [kit::card(id::HIGHWAY), kit::card(scholar)];
        let mut ran = g;
        script.iter().for_each(|&c| ran.step(c));
        assert!(ran.s.turn.number > turn, "the turn ends in the Scholar's step");
        assert_eq!(checked(g, &script, 1).0.failure, None);
    }

    /// With Debt to pay off, Tomb's trigger is a choice, so a decision comes between the two
    /// trashes of a Treasure Map. The record still reads the two as one play.
    #[test]
    fn two_maps_trashed_around_a_decision_are_read_as_a_pair() {
        let mut g = kit::Game::traits(&["Treasure Map", "Fishing Village"], &["Tomb"], &[]);
        let map = id::TREASURE_MAP;
        g.arrange(kit::P0, &[id::FISHING_VILLAGE, map, map], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.set_debt(kit::P0, 1);
        let (game, _) = checked(g, &[kit::card(id::FISHING_VILLAGE), kit::card(map), Choice::PAY_DEBT], 2);
        assert_eq!(game.failure.map(|f| f.1), None);
        assert_eq!(game.mats.expect("a map in the kingdom").counts.golds, 4);
    }

    /// Count trashes the hand at once, and with Debt to pay off Tomb's trigger is a choice after
    /// it: a Treasure Map of the hand is Count's trash, and no map played.
    #[test]
    fn a_map_that_count_trashes_with_the_hand_is_counted_once() {
        let mut g = kit::Game::traits(&["Treasure Map", "Count", "Fishing Village"], &["Tomb"], &[]);
        let hand = [id::FISHING_VILLAGE, id::COUNT, id::COPPER, id::TREASURE_MAP];
        g.arrange(kit::P0, &hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.set_debt(kit::P0, 1);
        let [village, count] = [id::FISHING_VILLAGE, id::COUNT].map(kit::card);
        let choices = [village, count, Choice::Mode(2), Choice::Mode(1), Choice::PAY_DEBT];
        let (game, _) = checked(g, &choices, 1);
        assert_eq!(game.failure.map(|f| f.1), None);
        assert_eq!(game.trashes.by, [2, 0]);
        assert_eq!(game.mats.expect("a map in the kingdom").counts.alone, 0);
    }

    /// War trashes a Treasure Map it turned up: one card trashed, by the Hex, and no map played.
    #[test]
    fn a_map_that_war_trashes_is_counted_once() {
        // The record starts from the whole Hex deck, so the seed picks the Hex.
        let turns_war_over = (0..200).find_map(|seed| {
            let mut g = kit::Game::with(&["Werewolf", "Treasure Map"], Rules::default(), seed);
            g.arrange(kit::P0, &[id::WEREWOLF], &[id::COPPER; 6], &[], &[]);
            g.arrange(kit::P1, &[], &[id::COPPER, id::TREASURE_MAP, id::COPPER], &[], &[]);
            g.action_phase();
            g.until(kit::P0, Phase::Night);
            let start = g;
            g.play(id::WEREWOLF);
            (g.hex_discard() == [id::WAR]).then_some(start)
        });
        let (game, _) = checked(turns_war_over.expect("a seed with War"), &[kit::card(id::WEREWOLF)], 1);
        assert_eq!(game.failure, None);
        assert_eq!(game.trashes.by, [0, 1]);
        assert_eq!(game.mats.expect("a map in the kingdom").counts.alone, 0);
    }

    /// A Throne Room stays for a Barge only for a play of it that was put off: both taken at
    /// once, it is discarded like any other card.
    #[test]
    fn a_throne_room_stays_for_a_barge_only_when_it_is_put_off() {
        for modes in [[0, 0], [0, 1], [1, 0], [1, 1]] {
            let mut g = kit::Game::new(&["Throne Room", "Barge"]);
            g.arrange(kit::P0, &[id::THRONE_ROOM, id::BARGE], &[id::COPPER; 20], &[], &[]);
            g.action_phase();
            let picks = [kit::card(id::THRONE_ROOM), kit::card(id::BARGE)];
            let choices = [picks[0], picks[1], Choice::Mode(modes[0]), Choice::Mode(modes[1])];
            let (game, _) = checked(g, &choices, 3);
            assert_eq!(game.failure.map(|f| f.1), None, "{modes:?}");
        }
    }

    /// First Mate draws up to six in the step that leaves it no copy to play, here the step of a
    /// Hunting Lodge's new hand: the hand then holds six cards and not the Lodge's five.
    #[test]
    fn a_first_mate_draws_up_after_a_hunting_lodge_s_new_hand() {
        let mut g = kit::Game::new(&["First Mate", "Hunting Lodge"]);
        g.arrange(kit::P0, &[id::FIRST_MATE, id::HUNTING_LODGE], &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        let choices = [kit::card(id::FIRST_MATE), kit::card(id::HUNTING_LODGE), Choice::Mode(0)];
        let (game, _) = checked(g, &choices, 1);
        assert_eq!(game.failure.map(|f| f.1), None);
    }

    /// Way of the Rat gains a Souk, whose trash a Market Square answers: both cards leave the hand.
    #[test]
    fn a_market_square_answers_a_trash_of_the_souk_the_rat_gained() {
        let mut g = kit::Game::traits(&["Souk", "Market Square"], &["Way of the Rat"], &[]);
        g.arrange(kit::P0, &[id::SOUK, id::COPPER, id::COPPER, id::MARKET_SQUARE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        let script = [id::SOUK, id::WAY_OF_THE_RAT, id::COPPER, id::COPPER].map(kit::card);
        let answered = [Choice::Stop, kit::card(id::MARKET_SQUARE)];
        let (game, _) = checked(g, &[&script[..], &answered].concat(), 1);
        assert_eq!(game.failure.map(|f| f.1), None);
    }

    /// Royal Carriage is called on First Mate after First Mate played two cards: the replay is
    /// First Mate's and not the earlier card's, which the later pick has ended. The earlier card
    /// is a Royal Carriage that Way of the Rat left in play, then a Throne Room.
    #[test]
    fn a_carriage_called_on_a_first_mate_replays_it_and_not_a_card_it_played_earlier() {
        let [mate, carriage, throne, village, rat] =
            [id::FIRST_MATE, id::ROYAL_CARRIAGE, id::THRONE_ROOM, id::VILLAGE, id::WAY_OF_THE_RAT].map(kit::card);
        let by_the_rat = kit::Game::traits(&["First Mate", "Royal Carriage"], &["Way of the Rat"], &[]);
        let thrones = kit::Game::new(&["First Mate", "Royal Carriage", "Throne Room", "Village"]);
        let cases: [(_, &[CardId], &[Choice]); 2] = [
            (
                by_the_rat,
                &[id::FIRST_MATE, id::ROYAL_CARRIAGE, id::ROYAL_CARRIAGE],
                &[mate, Choice::Stop, carriage, rat, carriage, Choice::Stop, carriage],
            ),
            (
                thrones,
                &[id::FIRST_MATE, id::THRONE_ROOM, id::THRONE_ROOM, id::VILLAGE, id::ROYAL_CARRIAGE],
                &[mate, throne, village, throne, carriage, Choice::Stop, carriage],
            ),
        ];
        for (mut g, hand, choices) in cases {
            g.arrange(kit::P0, hand, &[id::COPPER; 20], &[], &[]);
            g.action_phase();
            let (game, _) = checked(g, choices, 1);
            assert_eq!(game.failure.map(|f| f.1), None);
            assert_eq!(game.plays.get(&id::FIRST_MATE), Some(&2), "played and replayed");
        }
    }

    /// Amulet and Trade trash a Treasure Map by itself: the record of what was trashed counts it
    /// once, from the choice and not again as a Treasure Map's own trash.
    #[test]
    fn a_map_trashed_by_another_card_is_counted_once() {
        let (map, amulet) = (id::TREASURE_MAP, id::AMULET);
        let cases: [(CardId, &[Choice]); 2] = [
            (amulet, &[kit::card(amulet), Choice::Mode(1), kit::card(map)]),
            (
                id::TRADE,
                &[Choice::Stop, kit::card(id::GOLD), kit::card(id::GOLD), kit::card(id::TRADE), kit::card(map)],
            ),
        ];
        for (by, choices) in cases {
            let mut g = match by {
                id::TRADE => kit::Game::traits(&["Treasure Map"], &["Trade"], &[]),
                _ => kit::Game::new(&["Treasure Map", "Amulet"]),
            };
            let held = if by == amulet { amulet } else { id::GOLD };
            g.arrange(kit::P0, &[held, map, id::CURSE, id::GOLD], &[id::COPPER; 9], &[], &[]);
            g.action_phase();
            let (game, _) = checked(g, choices, 1);
            assert_eq!(game.failure.map(|f| f.1), None, "{}", by.name());
        }
    }

    /// Sir Michael attacks twice, and Sewers answers the first trash with a card of the hand: the
    /// second attack finds two cards there, in the step of that answer.
    #[test]
    fn a_card_sewers_trashes_between_two_attacks_of_sir_michael_is_no_card_too_many() {
        use kit::*;
        let mut g = Game::traits(&["Dame Anna", "Throne Room"], &["Sewers"], &[]);
        g.own(P1, id::SEWERS);
        let (c, e) = (id::COPPER, id::ESTATE);
        g.arrange(P0, &[id::THRONE_ROOM, id::SIR_MICHAEL, c], &[c; 8], &[], &[]);
        g.arrange(P1, &[e, c, c], &[id::SILVER, c, c, c, c, c, c, c, c, c], &[], &[]);
        let trash = g.count(Loc::Trash, e);
        let s = scene(g, &[id::THRONE_ROOM, id::SIR_MICHAEL, id::SEWERS, e].map(card));
        assert_eq!(held(&s, Loc::Trash, e), trash + 1);
    }

    /// Sir Michael played again is answered with a Beggar out of a hand of three: two are left for the
    /// attack. Of a hand of five the attack takes one card after the Beggar.
    #[test]
    fn a_beggar_discarded_at_sir_michael_is_no_card_too_many() {
        use kit::*;
        let (c, beggar) = (id::COPPER, id::BEGGAR);
        for n in [2, 4] {
            let mut g = Game::new(&["Dame Anna", "Beggar"]);
            g.arrange(P0, &[id::SIR_MICHAEL, c], &[c; 8], &[], &[]);
            g.arrange(P1, &[&[beggar][..], &vec![c; n]].concat(), &[c; 12], &[], &[]);
            let s = scene(g, &[id::SIR_MICHAEL, beggar].map(card));
            assert_eq!(held(&s, Loc::Supply, id::SILVER), g.count(Loc::Supply, id::SILVER) - 2);
        }
    }

    /// A Market Square answers the trash of a Sir Vander, whose own Gold comes in the same step.
    #[test]
    fn a_market_square_and_the_sir_vander_it_answers_bring_a_gold_each() {
        use kit::*;
        let mut g = Game::new(&["Dame Anna", "Junk Dealer", "Market Square"]);
        let hand = [id::JUNK_DEALER, id::SIR_VANDER, id::MARKET_SQUARE];
        g.arrange(P0, &hand, &[id::COPPER; 8], &[], &[]);
        let golds = g.count(Loc::Supply, id::GOLD);
        let s = scene(g, &hand.map(card));
        assert_eq!(held(&s, Loc::Supply, id::GOLD), golds - 2);
    }

    /// Way of the Butterfly sends a Sir Martin back onto a Knight that costs one more. With no Duchy
    /// left nothing on offer does, and nothing is asked.
    #[test]
    fn a_knight_sent_back_covers_the_one_a_butterfly_would_gain() {
        use kit::*;
        let mut g = Game::traits(&["Dame Anna", "Village"], &["Way of the Butterfly"], &[]);
        g.arrange(P0, &[id::SIR_MARTIN, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.show_on_pile(id::SIR_DESTRY);
        g.drain(id::DUCHY, g.count(Loc::Supply, id::DUCHY));
        let s = scene(g, &[card(id::SIR_MARTIN), card(id::WAY_OF_THE_BUTTERFLY), Choice::Mode(0)]);
        assert_eq!([id::SIR_MARTIN, id::SIR_DESTRY].map(|c| held(&s, Loc::Supply, c)), [1, 1]);
    }

    /// A Knight's victim trashes a Treasure Map off the deck, and Dame Anna one from her player's
    /// hand: each is the Knight's trash, and no map played.
    #[test]
    fn a_map_that_a_knight_trashes_is_counted_once() {
        let (map, anna) = (id::TREASURE_MAP, id::DAME_ANNA);
        let cases = [
            (
                id::SIR_MARTIN,
                [id::COPPER; 1],
                [map, id::SILVER],
                vec![kit::card(id::SIR_MARTIN), kit::card(map)],
                [0, 1],
            ),
            (anna, [map], [id::COPPER; 2], vec![kit::card(anna), kit::card(map), Choice::Stop], [1, 0]),
        ];
        for (knight, held, deck, choices, trashed) in cases {
            let mut g = kit::Game::new(&["Dame Anna", "Treasure Map"]);
            g.arrange(kit::P0, &[knight, held[0]], &[id::COPPER; 5], &[], &[]);
            g.arrange(kit::P1, &[], &deck, &[], &[]);
            g.action_phase();
            let (game, _) = checked(g, &choices, 1);
            assert_eq!(game.failure.map(|f| f.1), None, "{}", knight.name());
            assert_eq!(game.trashes.by, trashed, "{}", knight.name());
        }
    }

    /// A Vassal under the Estate token, on the Reckless pile, offers a card while the Vassal that
    /// played the Estate has an offer left: the record cannot tell whose window comes next. The
    /// Carriage called there replays the Estate, which plays the Vassal, twice through its
    /// instructions: three more instructions followed, one of them again, all counted from the log
    /// (pool 40, seed 970001, game 49297).
    #[test]
    fn a_replay_the_record_cannot_tell_is_read_from_the_log() {
        let k = Kingdom::from_names(&["Vassal", "Royal Carriage", "Village"], &["Inheritance"]);
        let k = k.and_then(|k| k.with_trait("Reckless", "Vassal")).expect("the kit");
        let mut g = kit::Game::of(k, Rules { auto_single: false }, 17);
        inherit(&mut g, Player::P0, Some(id::VASSAL));
        g.to_mat(Player::P0, id::ROYAL_CARRIAGE);
        g.arrange(Player::P0, &[id::VASSAL], &[id::ESTATE, id::VILLAGE], &[id::COPPER; 12], &[]);
        g.action_phase();
        let (game, _) = checked(g, &[Choice::Card(id::VASSAL), Choice::Card(id::ESTATE), Choice::Stop, RC], 1);
        assert_eq!(game.failure, None);
        assert_eq!(game.reserve.calls_unseen, 1);
        let plays = [id::VASSAL, id::ESTATE].map(|c| game.plays.get(&c).copied());
        assert_eq!((plays, game.measure.followed, game.measure.followed_again), ([Some(3), Some(2)], 8, 3));
    }

    /// The first copy uses the Way, so it stays in play; Vassal turns up a second copy, which
    /// follows its own instructions and leaves play. The window after that is Vassal's: the
    /// record must not give it to the copy that left (pool 53, seed 20261222, game 56756 on
    /// `m2/prosperity-a`).
    #[test]
    fn a_copy_that_left_play_gets_no_window_while_another_copy_stays() {
        for card in [id::ISLAND, id::TREASURE_MAP] {
            let piles = ["Vassal", "Royal Carriage", "Island", "Treasure Map"];
            let k = Kingdom::from_names(&piles, &["Way of the Mouse"]);
            let k = k.and_then(|k| k.with_mouse("Village")).expect("the kit");
            let mut g = kit::Game::of(k, Rules { auto_single: false }, 17);
            g.to_mat(Player::P0, id::ROYAL_CARRIAGE);
            let top = [id::COPPER, card, id::COPPER];
            g.arrange(Player::P0, &[card, id::VASSAL, id::COPPER], &top, &[id::SILVER; 8], &[]);
            g.action_phase();
            let (copy, way, own) = (Choice::Card(card), Choice::Card(id::WAY_OF_THE_MOUSE), Choice::Stop);
            let mut choices = vec![copy, way, Choice::Stop, Choice::Card(id::VASSAL), own, copy, own];
            if card == id::ISLAND {
                choices.push(Choice::Card(id::COPPER));
            }
            choices.extend([RC, own]);
            let (game, _) = checked(g, &choices, 1);
            assert_eq!(game.failure, None, "{card:?}");
            let plays = [card, id::VASSAL].map(|c| game.plays.get(&c).copied());
            assert_eq!((plays, game.reserve.calls, game.reserve.calls_unseen), ([Some(2), Some(2)], 1, 0), "{card:?}");
        }
    }

    /// Tide Pools answered by its own instructions at the Way choice, the last decision of a turn
    /// an Outpost turn follows: the play is of an earlier step than the one that starts the turn
    /// (pool 40, seed 970002, game 47414). Answered with the Way it owes nothing. A step reports a
    /// record that holds one effect more.
    #[test]
    fn a_play_followed_in_the_step_that_starts_the_next_turn_is_owed() {
        let mut g = kit::Game::mouse(&["Tide Pools", "Outpost"], "Village", Rules::default(), 17);
        let deck = [id::ESTATE, id::DUCHY, id::CURSE, id::ESTATE, id::DUCHY, id::CURSE];
        g.arrange(Player::P0, &[id::OUTPOST, id::TIDE_POOLS], &deck, &[], &[]);
        g.set_debt(Player::P0, 5);
        g.set_actions(2);
        g.action_phase();
        let choices = [id::OUTPOST, id::TIDE_POOLS].map(|c| [Choice::Card(c), Choice::Stop]).concat();
        let by_the_way = [&choices[..3], &[Choice::Card(id::WAY_OF_THE_MOUSE)]].concat();
        for choices in [&choices, &by_the_way] {
            let (game, _) = checked(g, choices, 1);
            assert_eq!((game.failure, game.measure.extra_turns), (None, [1, 0]), "{choices:?}");
            let one =
                OwedRecord { by: [BTreeMap::from([(id::TIDE_POOLS, 1)]), BTreeMap::new()], ..OwedRecord::default() };
            let (game, _) = checked_owing(g, one, choices, 1);
            assert!(game.failure.is_some_and(|(_, e)| e.contains("owed by its plays")), "{choices:?}");
        }
    }

    /// What a Throne Room that is not in play owes (the one under the Estate token, or in the
    /// Supply): the second play it gives a Duration loses its later effect (Q-0020), the first and
    /// a Royal Carriage's replay keep theirs, and so do both plays a Throne Room in play gives when
    /// a Carriage replays it inside such a Throne Room's window (pool 40, seed 970001, game 45173).
    /// A play by the Way owes nothing, whichever it is: Tactician's first or second, or Caravan's
    /// first or second around a replay.
    #[test]
    fn a_second_play_by_a_throne_room_out_of_play_owes_nothing() {
        let (card, stop) = (Choice::Card, Choice::Stop);
        let (e, tr, ca) = (id::ESTATE, id::THRONE_ROOM, id::CARAVAN);
        let scripts: [(&[Choice], u16); 4] = [
            (&[card(e), card(ca), stop, stop], 1),
            (&[card(e), card(ca), RC, stop, stop], 2),
            (&[card(e), card(tr), stop, RC, card(ca)], 2),
            (&[card(tr), card(ca), stop, stop], 2),
        ];
        for (choices, owed) in scripts {
            let k = Kingdom::from_names(&["Throne Room", "Caravan", "Royal Carriage"], &["Inheritance"]);
            let mut g = kit::Game::of(k.expect("the kit"), Rules { auto_single: false }, 17);
            inherit(&mut g, Player::P0, Some(tr));
            g.to_mat(Player::P0, id::ROYAL_CARRIAGE);
            g.arrange(Player::P0, &[e, tr, ca], &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            let (game, waiting) = checked(g, choices, 2);
            assert_eq!((game.failure, waiting), (None, owed), "{choices:?}");
        }
        let (way, ta, copper) = (card(id::WAY_OF_THE_MOUSE), id::TACTICIAN, card(id::COPPER));
        let scripts: [(CardId, &[Choice], u16); 4] = [
            (ta, &[stop, copper, way], 1),
            (ta, &[way, stop, copper, copper, copper], 0),
            (ca, &[stop, RC, stop, way], 2),
            (ca, &[way, RC, stop, stop], 1),
        ];
        for (picked, answers, owed) in scripts {
            let piles = ["Band of Misfits", "Throne Room", "Tactician", "Caravan", "Royal Carriage"];
            let mut g = kit::Game::mouse(&piles, "Moat", Rules { auto_single: false }, 17);
            if picked == ca {
                g.to_mat(Player::P0, id::ROYAL_CARRIAGE);
            }
            g.arrange(Player::P0, &[id::BAND_OF_MISFITS, picked, id::COPPER], &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            let host = [card(id::BAND_OF_MISFITS), stop, card(tr), stop, card(picked)];
            let (game, waiting) = checked(g, &[&host[..], answers].concat(), 2);
            assert_eq!((game.failure, waiting), (None, owed), "{picked:?} {answers:?}");
        }
    }

    /// Every turn a step starts is compared: a Caravan of P0 waits through P1's turn, which
    /// passes with no choice, and the step that ends P0's turn starts P0's next one.
    #[test]
    fn a_turn_that_passes_within_a_step_is_compared() {
        let mut g = kit::Game::with(&["Caravan"], Rules::default(), 17);
        g.arrange(Player::P0, &[id::CARAVAN], &[id::CURSE, id::CURSE], &[id::CURSE; 4], &[]);
        g.arrange(Player::P1, &[], &[], &[], &[]);
        g.set_debt(Player::P0, 5);
        g.set_debt(Player::P1, 5);
        g.action_phase();
        let mut record = OwedRecord::default();
        let mut watched = Watched { inner: g.rng, journal: Journal::of_plays() };
        let mut steps = Steps::measuring();
        g.s.step_with(Choice::Card(id::CARAVAN), &mut watched, &mut steps).expect("a legal play");
        record.read(&g.s, false, &watched.journal.in_order_seen_by(Player::P0), None);
        let started = steps.take_started();
        assert_eq!(started.iter().map(|t| t.player).collect::<Vec<_>>(), [Player::P1, Player::P0]);
        let mut forgot = OwedRecord::default();
        assert_eq!(started.iter().map(|t| record.started(&g.s, t)).collect::<Vec<_>>(), [None, None]);
        assert!(forgot.started(&g.s, &started[1]).is_some_and(|e| e.contains("to come")));
    }

    /// Each count of the Adventures record, taken from choices and compared with a state that
    /// does not hold what they say: a step that gained nothing, a gain of the wrong cost, a
    /// Copper that never reached the mat.
    #[test]
    fn the_adventure_record_reports_a_wrong_count() {
        use kit::Game as Kit;
        let g = Kit::new(&["Treasure Trove", "Artificer", "Transmogrify", "Miser", "Amulet"]);
        let at = |asker, step| Decision {
            actor: Player::P0,
            subject: Player::P0,
            kind: crate::decision::DecisionKind { asker: Asker::Card(asker), step },
        };
        let trove = BTreeMap::from([(id::TREASURE_TROVE, 1)]);
        let none = BTreeMap::new();
        let step =
            |d, c, plays: &BTreeMap<CardId, u64>| AdventureRecord::default().step(&g.s, &g.s, d, c, plays, false);
        let stop = Choice::Stop;
        assert!(step(at(id::MISER, 0), stop, &none).is_none());
        assert!(step(at(id::MISER, 0), stop, &trove).is_some_and(|e| e.contains("Gold Supply")));
        assert!(step(at(id::AMULET, 0), Choice::Mode(2), &none).is_some_and(|e| e.contains("Silver Supply")));
        let mut saved = AdventureRecord { saved: [1, 0], ..AdventureRecord::default() };
        assert!(saved.step(&g.s, &g.s, at(id::MISER, 0), stop, &none, false).is_some_and(|e| e.contains("mats")));

        let see = |choices: &[(CardId, u8, CardId)]| {
            let mut record = AdventureRecord::default();
            choices.iter().find_map(|&(by, k, c)| record.see(at(by, k), Choice::Card(c), g.s.named(Choice::Card(c))))
        };
        let (a, t) = (id::ARTIFICER, id::TRANSMOGRIFY);
        assert!(see(&[(a, 0, id::COPPER), (a, 0, id::COPPER), (a, 1, id::ESTATE)]).is_none());
        assert!(see(&[(a, 0, id::COPPER), (a, 1, id::ESTATE)]).is_some());
        assert!(see(&[(t, 0, id::ESTATE), (t, 1, id::SILVER)]).is_none());
        assert!(see(&[(t, 0, id::ESTATE), (t, 1, id::DUCHY)]).is_some());
    }

    /// Hand-built: a Stone played over seven cards of deck and discard pile. The record is
    /// silent on the step as it was, and reports one that gave other coins.
    #[test]
    fn the_stone_record_reports_a_wrong_count() {
        use crate::selfcheck::kit::*;
        let mut g = Game::new(&["Philosopher's Stone"]);
        g.arrange(P0, &[id::PHILOSOPHERS_STONE], &[id::COPPER; 4], &[], &[id::ESTATE; 3]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        let before = g.s;
        let d = before.decision().expect("a decision");
        let c = card(id::PHILOSOPHERS_STONE);
        g.step(c);
        assert_eq!(stone_coins(&before, &g.s, d, c), None);
        for coins in [0, 2] {
            let mut wrong = g.s;
            wrong.turn.coins = before.turn.coins + coins;
            assert!(stone_coins(&before, &wrong, d, c).is_some(), "{coins}");
        }
    }

    #[test]
    fn a_potion_cost_among_the_choices_up_to_coins_is_reported() {
        use crate::selfcheck::kit::*;
        let mut g = Game::new(&["University", "Village", "Familiar"]);
        g.arrange(P0, &[id::UNIVERSITY], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::UNIVERSITY);
        let d = g.s.decision().expect("a decision");
        let mut legal = g.s.legal();
        assert_eq!(potion_offered(d, &legal, false), None);
        legal.push(card(id::FAMILIAR));
        assert!(potion_offered(d, &legal, false).is_some());
    }

    /// Hand-built: Remodel's gain after an Estate and after a Familiar, with a Familiar among
    /// the choices.
    #[test]
    fn a_potion_cost_after_a_trash_is_reported_only_without_a_potion_trashed() {
        use crate::selfcheck::kit::*;
        for (trashed, silent) in [(id::ESTATE, false), (id::FAMILIAR, true)] {
            let mut g = Game::new(&["Remodel", "Familiar"]);
            g.ask_everything();
            g.arrange(P0, &[id::REMODEL, trashed], &[id::COPPER; 8], &[], &[]);
            g.action_phase();
            g.play(id::REMODEL);
            let mut seen = false;
            see_trash_to_gain(g.s.decision().expect("a decision"), card(trashed), &mut seen);
            g.step(card(trashed));
            let d = g.s.decision().expect("a decision");
            let mut legal = g.s.legal();
            if !silent {
                legal.push(card(id::FAMILIAR));
            }
            assert!(legal.as_slice().contains(&card(id::FAMILIAR)));
            assert_eq!(potion_offered(d, &legal, seen).is_none(), silent, "{}", trashed.name());
        }
    }

    /// Hand-built: a Potion played and a Familiar bought with it. The record is silent on both
    /// steps as they were, and reports a Potion not added or not spent.
    #[test]
    fn the_potion_money_record_reports_a_wrong_count() {
        use crate::selfcheck::kit::*;
        let mut g = Game::new(&["Familiar"]);
        g.ask_everything();
        g.arrange(P0, &[id::POTION, id::GOLD], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(card(id::GOLD));
        for (choice, wrong) in [(id::POTION, 0), (id::FAMILIAR, 1)] {
            if choice == id::FAMILIAR {
                g.until(P0, Phase::Buy);
            }
            let before = g.s;
            let d = before.decision().expect("a decision");
            g.step(card(choice));
            assert_eq!(potion_money(&before, &g.s, d, card(choice)), None);
            let mut s = g.s;
            s.turn.potions = wrong;
            assert!(potion_money(&before, &s, d, card(choice)).is_some(), "{}", choice.name());
        }
    }

    /// Wandering Minstrel's last card placed ends the turn, and the hand drawn at Clean-up brings an
    /// Armory's gain, which both players saw, to the top of the deck.
    #[test]
    fn the_placed_card_is_looked_for_in_its_own_turn_only() {
        use crate::selfcheck::kit::*;
        let mut g = Game::new(&["Armory", "Wandering Minstrel", "Village", "Smithy", "Overlord"]);
        g.arrange(P0, &[[id::ARMORY; 8].as_slice(), &[id::WANDERING_MINSTREL]].concat(), &[id::COPPER; 3], &[], &[]);
        g.action_phase();
        g.set_actions(20);
        g.action_phase();
        g.set_debt(P0, 5);
        for c in [id::SILVER, id::SILVER, id::SILVER, id::SILVER, id::ESTATE, id::SMITHY, id::VILLAGE, id::ESTATE] {
            g.play(id::ARMORY);
            g.step(card(c));
        }
        g.play(id::WANDERING_MINSTREL);
        let (before, c) = (g.s, card(id::VILLAGE));
        let d = before.decision().expect("Minstrel asks for the order");
        let mut watched = Watched { inner: g.rng, journal: Default::default() };
        g.s.step_with(c, &mut watched, &mut Steps::measuring()).expect("legal");
        assert_ne!(g.s.turn.number, before.turn.number, "the step ended the turn");
        assert!(matches!(g.s.observe(P1).deck_position(P0, 0), Some(Position::Known(_))));
        assert_eq!(dark_ages_differs(&before, &g.s, d, c, &watched.journal.seen_by(P0)), None);
    }

    /// Storeroom's four cards discarded for coins, and a Poor House over a hand with one Treasure:
    /// the record is silent on each step as it was, and reports one that gave other coins.
    #[test]
    fn the_counted_coins_record_reports_a_wrong_count() {
        use crate::selfcheck::kit::*;
        let mut g = Game::new(&["Storeroom", "Poor House", "Fishing Village"]);
        g.ask_everything();
        let hand = [id::FISHING_VILLAGE, id::STOREROOM, id::POOR_HOUSE, id::ESTATE, id::ESTATE, id::ESTATE, id::CURSE];
        g.arrange(P0, &hand, &[id::GOLD], &[], &[]);
        g.action_phase();
        let estate = card(id::ESTATE);
        let discards = [card(id::CURSE), Choice::Stop, estate, estate, estate, Choice::Stop];
        let plays = [card(id::FISHING_VILLAGE), card(id::STOREROOM)].into_iter().chain(discards);
        let mut counted = Vec::new();
        for c in plays.chain([card(id::POOR_HOUSE)]) {
            let before = g.s;
            let d = before.decision().expect("a decision");
            let mut watched = Watched { inner: g.rng, journal: Default::default() };
            before.clone().step_with(c, &mut watched, &mut Steps::measuring()).expect("legal");
            let log = watched.journal.seen_by(P1);
            g.step(c);
            assert_eq!(counted_coins_differ(&before, &g.s, d, c, &log), None, "{c:?}");
            let mut wrong = g.s;
            wrong.turn.coins += 1;
            if counted_coins_differ(&before, &wrong, d, c, &log).is_some() {
                counted.push(g.coins() - before.turn.coins);
            }
        }
        // The picks and the close of Storeroom's second discard, then Poor House.
        assert_eq!(counted, [0, 0, 0, 3, 3]);
        g = Game::new(&["Poor House"]);
        g.ask_everything();
        g.arrange(P0, &[id::POOR_HOUSE, id::GOLD, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.set_debt(P0, 2);
        for (c, coins, reported) in
            [(card(id::POOR_HOUSE), 4, true), (Choice::PAY_DEBT, 3, false), (Choice::Stop, 1, true)]
        {
            let before = g.s;
            let d = before.decision().expect("a decision");
            let mut watched = Watched { inner: g.rng, journal: Default::default() };
            before.clone().step_with(c, &mut watched, &mut Steps::measuring()).expect("legal");
            let log = watched.journal.seen_by(P1);
            g.step(c);
            assert_eq!((g.coins(), counted_coins_differ(&before, &g.s, d, c, &log)), (coins, None), "{c:?}");
            let mut wrong = g.s;
            wrong.turn.coins += 1;
            assert_eq!(counted_coins_differ(&before, &wrong, d, c, &log).is_some(), reported, "{c:?}");
            if c == card(id::POOR_HOUSE) {
                let mut unasked = g.s;
                // The place, the loss, and what follows the play.
                for _ in 0..3 {
                    unasked.stack.pop();
                }
                assert!(counted_coins_differ(&before, &unasked, d, c, &log).is_some(), "the loss did not wait");
            }
        }
    }

    /// The effects of every Duration and Project that owes one are in what the player has when the
    /// start-of-turn window closes: Tide Pools discards two cards, a Ratcatcher called there
    /// trashes one, and coins pay Debt. What a wrong turn has is reported, but not a hand that an
    /// order of the effects can run out of.
    #[test]
    fn what_a_turn_opens_with_is_compared_with_what_it_owed() {
        let at = Counters {
            actions: 1,
            buys: 1,
            coins: 0,
            debt: 3,
            minus_card: false,
            minus_coin: false,
            hand: 5,
            to_draw: 9,
            tavern: 2,
        };
        let opened = |owed: &[(CardId, i64)], calls: &[CardId], at: Counters, now: Counters| {
            let due = BTreeMap::from([(7, (owed.iter().copied().collect(), at))]);
            let taken = owed.iter().flat_map(|&(c, n)| (0..n).map(move |_| c)).chain(calls.iter().copied());
            let acts = taken.map(|c| (7, Act::Took(c))).collect();
            OwedRecord { due, acts, ..OwedRecord::default() }.opened(7, &now, &[], 0)
        };
        let called = [id::RATCATCHER];
        let all = OWING.map(|(c, _)| (c, 1));
        let full = Counters { hand: 8, ..at };
        // Two coins of the eleven pay Debt, and one Ratcatcher is called: 8 + 23 - 6 - 1 cards.
        let now = Counters {
            actions: 5,
            buys: 6,
            coins: 9,
            debt: 1,
            minus_card: false,
            minus_coin: false,
            hand: 24,
            to_draw: 2,
            tavern: 1,
        };
        assert_eq!(opened(&all, &called, Counters { to_draw: 22, ..full }, now), None);
        let wrong = [
            Counters { actions: 3, ..now },
            Counters { buys: 5, ..now },
            Counters { coins: 11, ..now },
            Counters { hand: 25, ..now },
            Counters { tavern: 2, ..now },
        ];
        for now in wrong {
            assert!(opened(&all, &called, Counters { to_draw: 22, ..full }, now).is_some(), "{now:?}");
        }
        let pools = [(id::TIDE_POOLS, 2)];
        assert_eq!(opened(&pools, &[], at, Counters { hand: 1, ..at }), None);
        assert!(opened(&pools, &[], at, at).is_some_and(|e| e.contains("cards in hand, 1 by")));
        let three = Counters { hand: 3, ..at };
        assert_eq!(opened(&pools, &[], three, Counters { hand: 0, ..at }), None, "as far as there are cards");
        // Guide after the discard draws five of the deck and discard pile, the discarded included.
        let guide = [id::GUIDE];
        let five = Counters { hand: 5, tavern: 1, ..at };
        assert_eq!(opened(&pools, &guide, at, five), None);
        assert!(opened(&pools, &guide, at, Counters { hand: 4, ..five }).is_some());
        // A trash of the window, as Rope's and Enlarge's, takes a card of the hand.
        let trashed = BTreeMap::from([(7, (BTreeMap::new(), at))]);
        let mut record = OwedRecord { due: trashed, acts: vec![(7, Act::Trash)], ..OwedRecord::default() };
        assert_eq!(record.opened(7, &Counters { hand: 4, ..at }, &[], 0), None);
        // A choice of the next turn's window is left for that window.
        let due = BTreeMap::from([(7, (BTreeMap::new(), at))]);
        let mut early = OwedRecord { due, acts: vec![(8, Act::Took(id::GUIDE))], ..OwedRecord::default() };
        assert_eq!((early.opened(7, &at, &[], 0), early.acts.len()), (None, 1));
        assert!(OwedRecord::default().opened(7, &at, &[], 0).is_some_and(|e| e.contains("did not start")));
    }

    /// The self-check's step compares what a turn opens with: silent when Tide Pools' owner has
    /// discarded, and a report when the record holds a Wharf the turn did not run.
    #[test]
    fn the_step_that_closes_the_start_of_turn_window_is_compared() {
        for wrong in [false, true] {
            let mut g = kit::Game::with(&["Tide Pools", "Wharf"], Rules { auto_single: false }, 17);
            g.arrange(Player::P0, &[id::TIDE_POOLS], &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            let most = usize::MAX;
            let mut game = Game { failure: None, ..Game::of(&g.s, (most, most, most), CHECKS) };
            let mut steps = Steps::measuring();
            let mut choices = vec![];
            while game.failure.is_none() && (g.s.turn.number < 3 || g.s.turn.phase == Phase::Start) {
                let play = Choice::Card(id::TIDE_POOLS);
                let legal = g.legal();
                let c = [play, Choice::Stop].into_iter().find(|c| choices.is_empty() && legal.contains(c));
                let c = c.unwrap_or(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
                choices.push(c);
                game.step(&mut g.s, c, &mut g.rng, &mut steps);
                if let (true, Some((owed, _))) = (wrong, game.owed.due.values_mut().next()) {
                    *owed = BTreeMap::from([(id::WHARF, 1)]);
                }
            }
            match game.failure {
                None => assert!(!wrong, "a Wharf the turn did not run was not reported"),
                Some((_, e)) => assert!(wrong && e.contains("opened with"), "{e}"),
            }
        }
    }

    /// King's Cache that played a Rope is in play while the Rope owes its draw: the self-check's
    /// record of the pick is silent through the next turn's start.
    #[test]
    fn a_king_s_cache_that_played_a_duration_stays_with_it() {
        use kit::*;
        let mut g = Game::with(&["King's Cache", "Rope"], Rules { auto_single: false }, 17);
        g.arrange(Player::P0, &[id::KINGS_CACHE, id::ROPE], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        let most = usize::MAX;
        let mut game = super::Game { failure: None, ..super::Game::of(&g.s, (most, most, most), CHECKS) };
        let mut steps = Steps::measuring();
        let mut picked = 0;
        while game.failure.is_none() && (g.s.turn.number < 3 || g.s.turn.phase == Phase::Start) {
            let next = [id::KINGS_CACHE, id::ROPE].get(picked).map(|&c| Choice::Card(c));
            let legal = g.legal();
            let c = next.filter(|c| legal.contains(c));
            picked += usize::from(c.is_some());
            let c = c.unwrap_or(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
            game.step(&mut g.s, c, &mut g.rng, &mut steps);
        }
        assert_eq!(picked, 2);
        assert_eq!(game.failure.map(|f| f.1), None);
    }

    /// Plays `script` in the action phase of `g` under the records until turn 3, then `Stop`
    /// where it is legal and the first legal choice elsewhere. `None` in the script is `Stop`.
    /// Returns what the trash record, which a game compares at its end, finds then, and the game as turn 2 started.
    fn under_the_records(g: kit::Game, script: &[Option<CardId>]) -> (Option<String>, kit::Game) {
        let script: Vec<Choice> = script.iter().map(|c| c.map_or(Choice::Stop, Choice::Card)).collect();
        choices_under_the_records(g, &script)
    }

    pub(super) fn choices_under_the_records(g: kit::Game, script: &[Choice]) -> (Option<String>, kit::Game) {
        let (found, next_turn, _) = records_until(g, script, 3);
        (found, next_turn)
    }

    /// Every record of the self-check, from the arranged game `g` on.
    pub(super) fn records_of(g: &kit::Game) -> super::Game {
        use kit::*;
        let most = usize::MAX;
        let mut game = super::Game { failure: None, ..super::Game::of(&g.s, (most, most, most), CHECKS) };
        game.columns.iter_mut().for_each(|c| c.begin_at(&g.s));
        game.menagerie.begin_at(&g.s);
        // The arranged game has Hexes left and cubes that no line of a log gave the records.
        if let Some(r) = &mut game.hexes {
            r.left = g.s.fate.hexes;
        }
        for p in [P0, P1] {
            let owing = |c: &CardId| super::OWING.iter().any(|o| o.0 == *c);
            game.owed.projects[p.index()] = g.s.observe(p.other()).projects(p).filter(owing).collect();
        }
        game
    }

    /// `choices_under_the_records`, until turn `end` starts: also the game as it then stands.
    fn records_until(mut g: kit::Game, script: &[Choice], end: u16) -> (Option<String>, kit::Game, kit::Game) {
        use kit::*;
        g.action_phase();
        let mut game = records_of(&g);
        let mut steps = Steps::measuring();
        let (mut script, mut next_turn) = (script.iter().peekable(), g);
        let mut choices = 0;
        while game.failure.is_none() && g.s.turn.number < end {
            choices += 1;
            assert!(choices <= 1_000, "turn {end} is not reached: an effect is offered without end");
            let legal = g.legal();
            let c = script.next_if(|&c| legal.contains(c)).copied();
            let c = c.unwrap_or(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
            let turn = g.s.turn.number;
            game.step(&mut g.s, c, &mut g.rng, &mut steps);
            if turn == 1 && g.s.turn.number == 2 {
                next_turn = g;
            }
        }
        assert_eq!((script.next(), &game.failure), (None, &None), "the whole script was played");
        (game.trash_differs(&g.s), next_turn, g)
    }

    /// Lackeys that Transmogrify gains as a turn starts gives its Villagers inside the start-of-turn
    /// window, where the turn's Actions are compared.
    #[test]
    fn tokens_given_as_a_turn_starts_are_not_read_as_spent() {
        use kit::*;
        let mut g = Game::new(&["Transmogrify", "Lackeys"]);
        g.arrange(P0, &[id::TRANSMOGRIFY], &[id::ESTATE; 6], &[], &[]);
        let script = [id::TRANSMOGRIFY, id::TRANSMOGRIFY, id::LACKEYS].map(card);
        let (found, _, at) = records_until(g, &script, 4);
        assert_eq!(found, None);
        assert_eq!(at.count(Loc::Supply, id::LACKEYS), 9);
    }

    /// Priest's coins for a later trash can be picked in the window of that trash, whose answer
    /// gives no coins otherwise.
    #[test]
    fn priests_coins_picked_in_a_window_are_not_a_failure() {
        use kit::*;
        let k = Kingdom::from_names(&["Priest", "Chapel", "Village", "Farmland"], &["Tomb"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::VILLAGE, id::PRIEST, id::CHAPEL, id::ESTATE, id::COPPER], &[], &[], &[]);
        let script = [id::VILLAGE, id::PRIEST, id::ESTATE, id::CHAPEL, id::COPPER, id::PRIEST].map(card);
        let (found, _, _) = records_until(g, &script, 2);
        assert_eq!(found, None);
    }

    /// Two plays of Priest wait as one entry: both pay, in the window that Tomb shares and beside
    /// Crucible's own coins.
    #[test]
    fn a_throne_roomed_priest_pays_twice_for_a_later_trash() {
        use kit::*;
        for (trasher, event) in [(id::CHAPEL, Some(id::TOMB)), (id::CRUCIBLE, None)] {
            // Farmland brings in the record that counts the coins of a window.
            let piles = ["Priest", "Throne Room", "Village", "Farmland", trasher.name()];
            let events: Vec<&str> = event.map(CardId::name).into_iter().collect();
            let k = Kingdom::from_names(&piles, &events).expect("a kingdom");
            let mut g = Game::of(k, Rules::default(), 17);
            let hand =
                [id::VILLAGE, id::THRONE_ROOM, id::PRIEST, trasher, id::ESTATE, id::ESTATE, id::COPPER, id::CURSE];
            g.arrange(P0, &hand, &[], &[], &[]);
            let mut script = [id::VILLAGE, id::THRONE_ROOM, id::PRIEST, id::ESTATE, id::ESTATE, trasher, id::COPPER]
                .map(card)
                .to_vec();
            script.extend(event.map(card));
            let (found, _, _) = records_until(g, &script, 2);
            assert_eq!(found, None, "{}", trasher.name());
        }
    }

    #[test]
    fn a_priest_that_waits_pays_for_sacrifices_trash() {
        use kit::*;
        let k = Kingdom::from_names(&["Priest", "Sacrifice", "Village"], &[]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::VILLAGE, id::PRIEST, id::SACRIFICE, id::ESTATE, id::CURSE], &[], &[], &[]);
        let script = [id::VILLAGE, id::PRIEST, id::ESTATE, id::SACRIFICE, id::CURSE].map(card);
        let (found, _, _) = records_until(g, &script, 2);
        assert_eq!(found, None);
    }

    #[test]
    fn crucibles_coins_count_priests_for_the_same_trash() {
        use kit::*;
        let k = Kingdom::from_names(&["Priest", "Crucible", "Village"], &[]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::VILLAGE, id::PRIEST, id::CRUCIBLE, id::ESTATE, id::COPPER], &[id::ESTATE], &[], &[]);
        let script = [id::VILLAGE, id::PRIEST, id::ESTATE, id::CRUCIBLE, id::ESTATE].map(card);
        let (found, _, _) = records_until(g, &script, 2);
        assert_eq!(found, None);
    }

    /// Both kinds of the Reckless pile in play in one turn, which random games seldom reach as the
    /// Settlers go back on top each turn: the record compares the order in which they go back. In
    /// the last case a Vassal under Throne Room plays the Village, then leaves play by the Way, and
    /// the Settlers played next takes its record, before that of the Village.
    #[test]
    fn the_columns_record_follows_the_order_of_play() {
        use kit::*;
        let (s, b, vassal, throne) = (id::SETTLERS, id::BUSTLING_VILLAGE, id::VASSAL, id::THRONE_ROOM);
        let (stop, way) = (Choice::Stop, card(id::WAY_OF_THE_HORSE));
        for script in [
            vec![card(s), stop, card(b), stop],
            vec![card(b), stop, card(s), stop],
            vec![card(b), stop, card(s), way, card(b), stop, card(s), stop],
            vec![card(throne), stop, card(vassal), stop, card(b), stop, way, card(s), stop],
        ] {
            let k = Kingdom::from_names(&["Settlers", "Throne Room", "Vassal"], &["Way of the Horse"]);
            let k = k.and_then(|k| k.with_trait("Reckless", "Settlers")).expect("a kingdom");
            let mut g = Game::of(k, Rules::default(), 17);
            let played = |c: &CardId| script.iter().filter(|&&x| x == card(*c)).count();
            let hand: Vec<CardId> = match script[0] == card(throne) {
                true => vec![throne, vassal, s],
                false => [s, b].iter().flat_map(|c| vec![*c; played(c)]).collect(),
            };
            g.arrange(P0, &hand, &[&[b][..], &[id::SILVER; 14]].concat(), &[], &[]);
            assert_eq!(choices_under_the_records(g, &script).0, None);
        }
    }

    /// A Paddock or a Groom played by Toil after a Collection: the window of a Horse, or of the
    /// card gained, asks while Horses, Actions or a Reckless Paddock's second coins are still to
    /// come. Village is empty, so a Paddock owes an Action.
    #[test]
    fn the_menagerie_record_counts_what_a_gain_window_holds_back() {
        use kit::*;
        let (paddock, groom) = (id::PADDOCK, id::GROOM);
        let cases = [
            (paddock, false, vec![]),
            (paddock, true, vec![]),
            (groom, false, vec![id::VILLAGE]),
            (groom, false, vec![id::MILL]),
        ];
        for (played, reckless, gains) in cases {
            let on: &[(&str, &str)] = if reckless { &[("Reckless", "Paddock")] } else { &[] };
            let landscapes: &[&str] = if reckless { &["Toil", "Reckless"] } else { &["Toil"] };
            let mut g = Game::traits(&["Paddock", "Groom", "Village", "Mill", "Collection"], landscapes, on);
            g.ask_everything();
            g.drain(id::VILLAGE, if gains == [id::VILLAGE] { 0 } else { 10 });
            g.arrange(P0, &[id::GOLD, id::COLLECTION, played], &[id::COPPER; 8], &[], &[]);
            let script = [vec![id::GOLD, id::COLLECTION, id::TOIL, played], gains].concat();
            let script: Vec<Choice> = script.into_iter().map(card).collect();
            choices_under_the_records(g, &script);
        }
    }

    /// A Coffers spent under the -1 coin token with no coins gives none. The gained Port's window
    /// is asked only because of the Coffers, so spending it lets Groom's Action come in that step,
    /// which the Menagerie record compares.
    #[test]
    fn the_menagerie_record_counts_a_spent_coffers_that_gives_no_coin() {
        use kit::*;
        let mut g = Game::new(&["Groom", "Port", "Baker"]);
        g.arrange(P0, &[id::GROOM, id::ESTATE], &[id::COPPER; 8], &[], &[]);
        g.set_tokens(P0, 1, 0, crate::state::Tokens::MINUS_COIN);
        g.set_tokens(P1, 1, 0, 0);
        let script = [card(id::GROOM), card(id::PORT), Choice::SPEND_COFFERS];
        assert_eq!(choices_under_the_records(g, &script).0, None);
    }

    /// Every card of the later lists, played with Coffers to spend and with each set of the two
    /// one-less tokens, with no pile empty and with one: the records agree when a Coffers is spent
    /// before the answer to each question of a card and when none is, on the first answer and on
    /// the last. Each of the Ways plays a
    /// Festival, which draws nothing of its own.
    #[test]
    fn the_later_records_allow_for_the_spent_tokens() {
        use crate::state::Tokens;
        use kit::*;
        let play = |g: Game, first: &[Choice], spends: bool, last: bool| {
            let most = usize::MAX;
            let mut game = super::Game { failure: None, ..super::Game::of(&g.s, (most, most, most), CHECKS) };
            game.tokens.hold(P0, 9);
            game.columns.iter_mut().for_each(|c| c.begin_at(&g.s));
            let (mut g, mut steps, mut first) = (g, Steps::measuring(), first.iter().copied().peekable());
            let mut spent = false;
            while game.failure.is_none() && g.s.turn.number < 2 {
                let (d, legal) = (g.s.decision().expect("a decision"), g.legal());
                let moves: Vec<Choice> = legal.iter().copied().filter(|c| !c.is_token_move(d.kind)).collect();
                let spend = spends && !spent && first.peek().is_none() && legal.contains(&Choice::SPEND_COFFERS);
                let c = match first.next_if(|c| legal.contains(c)) {
                    Some(c) => c,
                    None if matches!(d.kind.asker, Asker::Card(_)) && spend => Choice::SPEND_COFFERS,
                    None if matches!(d.kind.asker, Asker::Turn(_)) && moves.contains(&Choice::Stop) => Choice::Stop,
                    None if last => moves[moves.len() - 1],
                    None => moves[0],
                };
                spent = c == Choice::SPEND_COFFERS;
                game.step(&mut g.s, c, &mut g.rng, &mut steps);
            }
            assert_eq!(first.next(), None, "played: {:?}", game.failure);
            game.failure
        };
        let both = Tokens::MINUS_COIN | Tokens::MINUS_CARD;
        // Tunnel is never played. The seven of pool 63 are bought too: most of them act on their gain.
        let in_columns = super::columns::COLUMNS.iter().flat_map(|p| p.iter().map(|&(c, _)| c.name()));
        let earlier =
            ALLIES.iter().chain(&RENAISSANCE_RISING).chain(&WAYS_B).chain(&NOCTURNE_B).chain(&OWNED).chain(&MOVED[..2]);
        let earlier = earlier.copied().chain(in_columns).map(|name| (name, false));
        let played = VILLAGES.iter().copied().filter(|&name| name != "Farmland").map(|name| (name, false));
        for (name, village) in earlier.chain(played).chain(VILLAGES.iter().map(|&name| (name, true))) {
            let c = CardId::by_name(name).expect("a card");
            let types = info(c).types;
            // A Project is bought as an Event is, but Sewers lies under the player's cube
            // already, and Chapel trashes the cards it hears of.
            let sewers = c == id::SEWERS;
            let event = types.has(Types::EVENT) || (PROJECTS.contains(&name) && !sewers);
            let column = super::columns::COLUMNS.iter().find(|p| p.iter().any(|&(k, _)| k == c));
            // A card no play can be made of is bought instead, as an Event is.
            let unplayed = column.is_some() && !types.has(Types::ACTION) && !types.has(Types::TREASURE);
            let bought = village || event || unplayed;
            let (piles, lands): (Vec<&str>, Vec<&str>) = if village {
                (vec!["Baker", "Festival", "Smithy", name], vec![])
            } else if sewers {
                (vec!["Baker", "Chapel", "Smithy"], vec![name])
            } else if types.has(Types::WAY) || event {
                (vec!["Baker", "Festival", "Smithy"], vec![name])
            } else if let Some(column) = column {
                (vec!["Baker", "Festival", "Village", "Smithy", column[0].0.name()], vec![])
            } else {
                (vec!["Baker", "Village", "Smithy", name], vec![])
            };
            for n in 0..32 {
                let marks = [0, Tokens::MINUS_COIN, Tokens::MINUS_CARD, both][n / 8];
                let (spends, last, drained) = (n & 1 != 0, n & 2 != 0, n & 4 != 0);
                let mut g = Game::of(Kingdom::from_names(&piles, &lands).expect("a kingdom"), Rules::default(), 17);
                let own = match () {
                    () if sewers => id::CHAPEL,
                    () if bought || types.has(Types::WAY) => id::FESTIVAL,
                    () => c,
                };
                let more = if bought { id::GOLD } else { id::SILVER };
                let hand = [own, more, id::GOLD, id::GOLD, id::ESTATE];
                if drained {
                    g.drain(id::BAKER, 10);
                }
                g.arrange(P0, &hand, &[id::SMITHY, id::COPPER, id::SILVER, id::ESTATE], &[id::COPPER; 6], &[id::GOLD]);
                g.arrange(P1, &[id::CURSE, id::ESTATE], &[id::DUCHY; 7], &[], &[]);
                g.set_tokens(P0, 9, 0, marks);
                g.set_tokens(P1, 1, 0, 0);
                if sewers {
                    g.own(P0, c);
                }
                if c == id::FLAG_BEARER && last {
                    g.give(P0, crate::ids::Artifact::Flag);
                }
                if bought {
                    for &(above, n) in column.into_iter().flat_map(|p| p.iter().take_while(|&&(k, _)| k != c)) {
                        g.drain(above, n);
                    }
                }
                g.action_phase();
                let first = if bought {
                    vec![card(own), card(id::GOLD), card(id::GOLD), card(id::GOLD), Choice::Stop, card(c)]
                } else if types.has(Types::WAY) {
                    vec![card(own), card(c)]
                } else if types.has(Types::ACTION) || sewers {
                    vec![card(own)]
                } else {
                    vec![Choice::Stop, card(own)]
                };
                assert_eq!(play(g, &first, spends, last), None, "{name}, tokens {marks}, {spends}, {last}, {drained}");
            }
        }
    }

    /// Scrap's sixth answer is the number that spends a Villager at the Action phase's own
    /// decision; at Scrap's question it is a pick, also for a player who holds Villagers.
    #[test]
    fn scrap_keeps_its_sixth_pick_from_a_player_with_villagers() {
        use kit::*;
        let mut g = Game::new(&["Scrap", "Acting Troupe", "Baker"]);
        g.arrange(P0, &[id::ACTING_TROUPE, id::SCRAP, id::DUCHY], &[id::COPPER; 8], &[], &[]);
        g.set_tokens(P0, 1, 0, 0);
        g.set_tokens(P1, 1, 0, 0);
        let picks = [0, 1, 2, 3, 5].map(Choice::Mode);
        let troupe = [card(id::ACTING_TROUPE), Choice::SPEND_VILLAGER];
        let script = [troupe.to_vec(), vec![card(id::SCRAP), card(id::DUCHY)], picks.to_vec()].concat();
        let (found, next_turn) = choices_under_the_records(g, &script);
        assert_eq!((found, next_turn.s.villagers(P0)), (None, 3));
    }

    /// The step that calls a Coin of the Realm between a Throne Room's two plays runs the second
    /// Paddock too, and a Reckless Scrap can trash two Provinces in the step of its play.
    #[test]
    fn the_menagerie_record_counts_two_effects_of_one_step() {
        use kit::*;
        let mut g = Game::new(&["Throne Room", "Paddock", "Coin of the Realm"]);
        g.arrange(P0, &[id::THRONE_ROOM, id::PADDOCK], &[id::COPPER; 8], &[], &[]);
        g.to_mat(P0, id::COIN_OF_THE_REALM);
        choices_under_the_records(g, &[id::THRONE_ROOM, id::PADDOCK, id::COIN_OF_THE_REALM].map(card));
        let mut g = Game::traits(&["Scrap"], &["Reckless"], &[("Reckless", "Scrap")]);
        // The card benefit draws the second Province, so neither trash is asked.
        g.arrange(P0, &[id::SCRAP, id::PROVINCE], &[id::PROVINCE], &[], &[]);
        choices_under_the_records(g, &[card(id::SCRAP)]);
    }

    /// A War from Skulk trashes a card of the other player's deck in the step of the play: the Flag
    /// Bearer's Flag, the Crumbling Castle's token and Silver, and the card Sewers trashes more
    /// are each counted once.
    #[test]
    fn a_hex_s_trash_of_a_flag_bearer_or_a_castle_is_counted_once() {
        use kit::*;
        let hexed = |piles: &[&str], top: CardId| {
            let mut g = Game::traits(piles, &["Sewers", "Tomb"], &[]);
            g.own(P1, id::SEWERS);
            g.set_hexes(&[id::WAR]);
            g.arrange(P0, &[id::SKULK], &[id::COPPER; 12], &[], &[]);
            g.arrange(P1, &[id::ESTATE, id::COPPER], &[top, id::COPPER, id::COPPER], &[id::COPPER; 6], &[]);
            let script = [card(id::SKULK), card(id::SEWERS), card(id::ESTATE)];
            choices_under_the_records(g, &script).1.s
        };
        let s = hexed(&["Skulk", "Flag Bearer"], id::FLAG_BEARER);
        assert_eq!((s.holder(crate::ids::Artifact::Flag), s.observe(P0).vp_tokens(P1)), (Some(P1), 2));
        let s = hexed(&["Skulk", "Humble Castle"], id::CRUMBLING_CASTLE);
        assert_eq!(s.observe(P0).vp_tokens(P1), 3, "the Castle's one and Tomb's two");
        assert_eq!(s.count(Loc::Discard(P1), s.slot_of(id::SILVER).expect("in the game")), 1);
    }

    /// The premise of `setup`'s bound on Sewers beside Cursed Village: the Hex that trashes is in
    /// neither pile while the trash's window is open, so no gain inside it can receive it again.
    #[test]
    fn a_hex_is_in_neither_pile_while_its_trash_is_answered() {
        use kit::*;
        for hex in [id::WAR, id::LOCUSTS] {
            let mut g = Game::traits(&["Cursed Village"], &["Sewers"], &[]);
            g.own(P0, id::SEWERS);
            g.set_hexes(&[hex]);
            g.arrange(P0, &[id::GOLD, id::GOLD, id::ESTATE], &[id::SILVER, id::COPPER], &[id::COPPER; 6], &[]);
            g.action_phase();
            for c in [card(id::GOLD), card(id::GOLD), card(id::CURSED_VILLAGE)] {
                if g.legal().contains(&c) {
                    g.step(c);
                }
            }
            let asked = g.legal().contains(&card(id::SEWERS)) || g.asks().map(|a| a.1) == Some(Asker::Card(id::SEWERS));
            assert!(asked, "{}: {:?}", hex.name(), g.legal());
            let bit = crate::ids::Hex::of(hex).bit();
            assert_eq!((g.s.fate.hexes & bit, g.s.fate.hexes_discard & bit), (0, 0), "{}", hex.name());
        }
    }

    /// Pixie's Goat trashes a card of a pile of two kinds, a Castle or a Flag Bearer, and Sewers
    /// trashes one more.
    #[test]
    fn a_goat_s_trash_of_a_split_pile_card_or_an_owned_card_is_counted_once() {
        use kit::*;
        for (pile, trashed, tokens) in [
            ("Patrician", id::EMPORIUM, 0),
            ("Settlers", id::BUSTLING_VILLAGE, 0),
            ("Humble Castle", id::CRUMBLING_CASTLE, 1),
            ("Humble Castle", id::SMALL_CASTLE, 0),
            ("Flag Bearer", id::FLAG_BEARER, 0),
        ] {
            let mut g = Game::traits(&["Pixie", pile], &["Sewers"], &[]);
            g.own(P0, id::SEWERS);
            g.arrange(P0, &[id::GOAT, trashed, id::ESTATE, id::DUCHY], &[id::COPPER; 12], &[], &[]);
            let script = [card(id::GOAT), card(trashed), card(id::SEWERS), card(id::ESTATE)];
            let s = choices_under_the_records(g, &script).1.s;
            assert_eq!(s.observe(P1).vp_tokens(P0), tokens, "{}", trashed.name());
            let flag = (trashed == id::FLAG_BEARER).then_some(P0);
            assert_eq!(s.holder(crate::ids::Artifact::Flag), flag, "{}", trashed.name());
        }
    }

    /// Cobbler's gain at the start of a turn, beside Fair's Buy, brings a Flag Bearer and so the
    /// Flag.
    #[test]
    fn a_flag_bearer_gained_by_cobbler_beside_a_project_is_counted_once() {
        use kit::*;
        let mut g = Game::traits(&["Cobbler", "Flag Bearer"], &["Fair"], &[]);
        g.own(P0, id::FAIR);
        g.arrange(P0, &[id::COBBLER], &[id::COPPER; 12], &[], &[]);
        let script = [card(id::COBBLER), card(id::FLAG_BEARER)];
        let (_, _, last) = records_until(g, &script, 4);
        assert_eq!(last.s.holder(crate::ids::Artifact::Flag), Some(P0));
    }

    /// At one start of turn: the Boon of Lost in the Woods, Fair's Buy and Barracks' Action.
    #[test]
    fn a_boon_beside_two_projects_at_the_start_of_a_turn_is_counted_once() {
        use kit::*;
        let mut g = Game::traits(&["Fool"], &["Fair", "Barracks"], &[]);
        g.own(P1, id::FAIR);
        g.own(P1, id::BARRACKS);
        g.hold(P1, crate::ids::StateCard::LostInTheWoods);
        g.deal_boons([id::THE_SEAS_GIFT, id::THE_MOUNTAINS_GIFT, id::THE_SUNS_GIFT]);
        g.arrange(P0, &[id::DUCHY], &[id::COPPER; 12], &[], &[]);
        // Two cards, or the discard is not asked.
        g.arrange(P1, &[id::ESTATE, id::DUCHY], &[id::COPPER; 12], &[], &[]);
        let script = [card(id::LOST_IN_THE_WOODS), card(id::ESTATE)];
        choices_under_the_records(g, &script);
    }

    /// The Key and Lost in the Woods act at one start of turn, in either order: each is marked used
    /// apart from the other.
    #[test]
    fn the_key_and_lost_in_the_woods_both_act_at_one_start_of_turn() {
        use kit::*;
        let key = card(id::KEY);
        let woods = [card(id::LOST_IN_THE_WOODS), card(id::ESTATE)];
        // With the State first, the Key is the one source left and is not asked for.
        for script in [vec![key, woods[0], woods[1]], woods.to_vec()] {
            let mut g = Game::new(&["Fool"]);
            g.give(P1, crate::ids::Artifact::Key);
            g.hold(P1, crate::ids::StateCard::LostInTheWoods);
            g.deal_boons([id::THE_SEAS_GIFT, id::THE_MOUNTAINS_GIFT, id::THE_SUNS_GIFT]);
            g.arrange(P0, &[id::DUCHY], &[id::COPPER; 12], &[], &[]);
            g.arrange(P1, &[id::ESTATE], &[id::COPPER; 12], &[], &[]);
            choices_under_the_records(g, &script);
        }
    }

    /// `script` under every record of the self-check: nothing differs, and the game as it then stands.
    pub(super) fn scene(g: kit::Game, script: &[Choice]) -> crate::state::State {
        let (found, then) = choices_under_the_records(g, script);
        assert_eq!(found, None, "{script:?}");
        then.s
    }

    /// `scene`, as turn `end` starts.
    pub(super) fn scene_until(g: kit::Game, script: &[Choice], end: u16) -> crate::state::State {
        let (found, _, then) = records_until(g, script, end);
        assert_eq!(found, None, "{script:?}");
        then.s
    }

    pub(super) fn held(s: &crate::state::State, at: Loc, c: CardId) -> u8 {
        s.slot_of(c).map_or(0, |k| s.count(at, k))
    }

    /// Two gains of one name in one purchase, the second in the window of the first (Port) or after it
    /// (Banquet), under one or two effects that offer a gained card to the deck: over every order and
    /// answer the records differ in nothing, and with no yes each effect asks about each gain once.
    #[test]
    fn two_gains_of_one_name_are_asked_about_apart() {
        use kit::*;
        let effects = [id::WAY_OF_THE_SEAL, id::TRACKER, id::TIARA, id::TRAVELLING_FAIR];
        let pairs = effects.iter().enumerate().flat_map(|(i, &a)| effects[i..].iter().map(move |&b| vec![a, b]));
        for on in effects.map(|a| vec![a]).into_iter().chain(pairs) {
            for (bought, gains) in [(id::PORT, 2), (id::BANQUET, 3)] {
                every_order_and_answer(&on, bought, gains, false);
            }
        }
        // Beside Trappers' Lodge, which moves a card for a Favor.
        for by in effects {
            every_order_and_answer(&[by], id::PORT, 2, true);
        }
    }

    /// `lodge`: Trappers' Lodge is in the game, and each player has the Favor of the start.
    fn every_order_and_answer(on: &[CardId], bought: CardId, gains: usize, lodge: bool) {
        use kit::*;
        let lands = ["Way of the Seal", "Travelling Fair", "Banquet", "Trappers' Lodge"];
        let piles = ["Village", "Tracker", "Tiara", "Port", "Underling"];
        let more = usize::from(lodge);
        let mut start = Game::traits(&piles[..4 + more], &lands[..3 + more], &[]);
        let (mut hand, mut script) = (vec![id::GOLD; 4], vec![]);
        for &by in on {
            match by {
                id::WAY_OF_THE_SEAL => (hand.push(id::VILLAGE), script.extend([card(id::VILLAGE), card(by)])),
                id::TRAVELLING_FAIR => ((), ()),
                _ => (hand.push(by), script.extend([card(by), Choice::Stop])),
            };
        }
        script.extend([card(id::GOLD); 4]);
        script.extend(on.iter().filter(|&&by| by == id::TRAVELLING_FAIR).map(|&by| card(by)));
        script.push(card(bought));
        start.arrange(P0, &hand, &[id::COPPER; 6], &[], &[]);
        start.set_boons(&[id::THE_FIELDS_GIFT, id::THE_FORESTS_GIFT], &[]);
        start.action_phase();
        start.set_actions(2);
        // The choices of one path, each with the number there were: the next path takes the next of the
        // last that has one left.
        let mut path: Vec<(usize, usize)> = vec![];
        loop {
            let (mut g, mut game, mut steps) = (start, records_of(&start), Steps::measuring());
            let (mut script, mut at, mut asked, mut moved) = (script.iter().peekable(), 0, 0, false);
            loop {
                let legal = g.legal();
                let (_, asker, step) = g.asks().expect("the turn is not over");
                let c = if script.peek().is_some() {
                    let next = script.next_if(|c| legal.contains(c)).copied();
                    next.unwrap_or(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] })
                } else if matches!(asker, Asker::Turn(_)) && step == 0 {
                    break;
                } else if asker == Asker::Card(id::BANQUET) {
                    card(id::VILLAGE)
                } else {
                    if at == path.len() {
                        path.push((0, legal.len()));
                    }
                    at += 1;
                    legal[path[at - 1].0]
                };
                if matches!(asker, Asker::Card(by) if on.contains(&by)) && script.peek().is_none() {
                    asked += 1;
                    moved |= c == Choice::Mode(1);
                }
                moved |= c == card(id::TRAPPERS_LODGE);
                game.step(&mut g.s, c, &mut g.rng, &mut steps);
                assert_eq!(game.failure, None, "{on:?}, {bought:?}: {path:?}");
            }
            assert!(moved || asked == gains * on.len(), "{on:?}, {bought:?}: {asked} questions, {path:?}");
            while path.pop_if(|(i, n)| *i + 1 == *n).is_some() {}
            let Some(last) = path.last_mut() else { return };
            last.0 += 1;
        }
    }

    /// Watchtower trashes a gained Crumbling Castle, which gains a Silver and a token for the gain
    /// and again for the trash, and a Market Square answers the trash with a Gold.
    #[test]
    fn a_watchtower_trashes_a_castle_and_a_market_square_answers() {
        use kit::*;
        let mut g = Game::new(&["Watchtower", "Workshop", "Market Square", "Humble Castle"]);
        g.drain(id::HUMBLE_CASTLE, 1);
        g.arrange(P0, &[id::WORKSHOP, id::WATCHTOWER, id::MARKET_SQUARE], &[id::COPPER; 8], &[], &[]);
        let script = [
            card(id::WORKSHOP),
            card(id::CRUMBLING_CASTLE),
            card(id::WATCHTOWER),
            Choice::Mode(0),
            card(id::MARKET_SQUARE),
        ];
        let s = scene(g, &script);
        assert_eq!(held(&s, Loc::Trash, id::CRUMBLING_CASTLE), 1);
        assert_eq!(s.observe(P1).vp_tokens(P0), 2, "one for the gain, one for the trash");
        assert_eq!([id::SILVER, id::GOLD].map(|c| held(&s, Loc::Discard(P0), c)), [2, 1]);
    }

    /// A Reckless Scrap trashes a Potion, and its last pick takes a Silver and a Horse; in the same
    /// step the second pass trashes one of two Golds, all the hand holds, without asking, and the
    /// window of that trash asks. The Horse of the step's picks is not one of the six that Gold
    /// still owes.
    #[test]
    fn a_horse_of_a_scrap_s_picks_is_not_that_of_the_six_still_to_come() {
        use kit::*;
        let traits = [("Reckless", "Scrap")];
        let mut g = Game::traits(&["Scrap", "Familiar"], &["Sewers", "Tomb", "Reckless"], &traits);
        g.own(P0, id::SEWERS);
        g.arrange(P0, &[id::SCRAP, id::POTION, id::GOLD, id::GOLD], &[id::COPPER; 8], &[], &[]);
        // Tomb first and no Sewers for the Potion, so that the Golds are still held; the Horse,
        // the one benefit left for the last pick, is taken without asking.
        let picks = [1, 2, 4].map(Choice::Mode);
        let script = [&[card(id::SCRAP), card(id::POTION), card(id::TOMB), Choice::Stop][..], &picks].concat();
        let s = scene(g, &script);
        assert_eq!([id::SILVER, id::HORSE].map(|c| held(&s, Loc::Discard(P0), c)), [2, 2]);
    }

    /// Haggler gains the one card left to it, a Copper, in the step in which a Watchtower trashes
    /// the Squire bought. With no Attack to gain the Squire brings nothing, and the Copper is
    /// Haggler's.
    #[test]
    fn the_copper_after_a_squire_a_watchtower_trashes_is_haggler_s() {
        use kit::*;
        let mut g = Game::new(&["Haggler", "Squire", "Watchtower"]);
        g.drain(id::CURSE, 10);
        g.arrange(P0, &[id::HAGGLER, id::WATCHTOWER], &[id::COPPER; 8], &[], &[]);
        let script = [card(id::HAGGLER), card(id::SQUIRE), card(id::WATCHTOWER), Choice::Mode(0)];
        scene(g, &script);
    }

    /// A Watchtower trashes the Copper bought, and a Market Square answers. It trashes the Gold
    /// too, under whose window Sewers trashes the second Market Square: the Copper's window has
    /// none left to offer.
    #[test]
    fn a_market_square_sewers_trashed_is_not_offered_again() {
        use kit::*;
        let mut g = Game::traits(&["Watchtower", "Market Square"], &["Sewers"], &[]);
        g.own(P0, id::SEWERS);
        let hand = [id::WATCHTOWER, id::MARKET_SQUARE, id::MARKET_SQUARE];
        g.arrange(P0, &hand, &[id::COPPER; 8], &[], &[]);
        let trashed = [card(id::WATCHTOWER), Choice::Mode(0)];
        let square = card(id::MARKET_SQUARE);
        let script = [&[card(id::COPPER)][..], &trashed, &[square], &trashed, &[card(id::SEWERS), square]].concat();
        let s = scene(g, &script);
        assert_eq!([id::GOLD, id::MARKET_SQUARE].map(|c| held(&s, Loc::Trash, c)), [1, 1]);
    }

    /// A Watchtower trashes the Crumbling Castle a Groom gains, and Sewers, answered first, trashes
    /// the Watchtower: the Castle's Silver comes in that later step, with what the Groom gives. The
    /// step of the Castle's trash owes nothing else, and the Silver is still not the Groom's.
    #[test]
    fn the_silver_of_a_castle_trashed_comes_after_sewers() {
        use kit::*;
        let mut g = Game::traits(&["Groom", "Humble Castle", "Watchtower"], &["Sewers"], &[]);
        g.own(P0, id::SEWERS);
        g.drain(id::HUMBLE_CASTLE, 1);
        g.arrange(P0, &[id::GROOM, id::WATCHTOWER, id::COPPER, id::COPPER], &[id::ESTATE; 8], &[], &[]);
        let castle = card(id::CRUMBLING_CASTLE);
        let script = [
            card(id::GROOM),
            castle,
            castle,
            Choice::Stop,
            card(id::WATCHTOWER),
            Choice::Mode(0),
            card(id::SEWERS),
            card(id::WATCHTOWER),
        ];
        let s = scene(g, &script);
        assert_eq!([id::CRUMBLING_CASTLE, id::WATCHTOWER].map(|c| held(&s, Loc::Trash, c)), [1, 1]);
    }

    /// A Watchtower trashes the Crumbling Castle a Groom gains: the Silver of the trash comes while
    /// that of the gain still waits, and the pile lost one of the two.
    #[test]
    fn a_watchtower_trashes_the_castle_a_groom_gains() {
        use kit::*;
        let mut g = Game::new(&["Watchtower", "Groom", "Market Square", "Humble Castle"]);
        g.drain(id::HUMBLE_CASTLE, 1);
        g.arrange(P0, &[id::GROOM, id::WATCHTOWER], &[id::COPPER; 8], &[], &[]);
        let script = [card(id::GROOM), card(id::CRUMBLING_CASTLE), card(id::WATCHTOWER), Choice::Mode(0)];
        let s = scene(g, &script);
        assert_eq!(held(&s, Loc::Trash, id::CRUMBLING_CASTLE), 1);
        assert_eq!(held(&s, Loc::Discard(P0), id::SILVER), 2);
    }

    /// Locusts trashes a Cursed Village, and Sewers a Crumbling Castle under it. The Castle's Silver
    /// comes before what the Hex gives.
    #[test]
    fn the_silver_of_a_castle_sewers_trash_is_not_the_hex_s() {
        let names = ["Hoard", "Cursed Village", "Humble Castle", "Village", "Workshop"];
        let k = Kingdom::from_names(&names, &["Sewers"]).expect("cards the loop runs");
        let (village, castle) = (id::CURSED_VILLAGE, id::CRUMBLING_CASTLE);
        let hand = [id::GOLD, id::GOLD, castle, id::ESTATE];
        let mut g = fated(k, &hand, &[], &[id::LOCUSTS]);
        g.own(kit::P0, id::SEWERS);
        g.arrange(kit::P0, &hand, &[village; 8], &[], &[]);
        let script = [id::GOLD, id::GOLD, village, id::SEWERS, castle, id::VILLAGE];
        let s = scene(g, &script.map(kit::card));
        assert_eq!([id::SILVER, id::VILLAGE].map(|c| held(&s, Loc::Discard(kit::P0), c)), [1, 1]);
    }

    /// Locusts finds nothing cheaper than the Curse it trashes, and the Curse that Haggler then gives
    /// is Haggler's.
    #[test]
    fn a_curse_haggler_gives_is_not_the_hex_s() {
        let k = Kingdom::from_names(&["Haggler", "Cursed Village"], &[]).expect("cards the loop runs");
        let hand = [id::HAGGLER, id::GOLD, id::GOLD];
        let mut g = fated(k, &hand, &[], &[id::LOCUSTS]);
        g.arrange(kit::P0, &hand, &[id::CURSE; 4], &[], &[]);
        let village = id::CURSED_VILLAGE;
        let s = scene(g, &[id::HAGGLER, id::GOLD, id::GOLD, village, village, id::CURSE].map(kit::card));
        assert_eq!(held(&s, Loc::Trash, id::CURSE), 1);
    }

    /// The Silver a Haven returns as the next turn starts, in the step in which Trade gains one, is no
    /// answer that named Trade's.
    #[test]
    fn a_card_the_next_turn_returns_names_no_gain_of_this_one() {
        use kit::*;
        let mut g = Game::traits(&["Haven"], &["Trade"], &[]);
        g.arrange(P0, &[id::HAVEN, id::SILVER], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::GOLD, id::GOLD, id::ESTATE], &[id::COPPER; 12], &[], &[]);
        let left = g.count(Loc::Supply, id::SILVER);
        let s = scene_until(g, &[id::HAVEN, id::SILVER, id::GOLD, id::GOLD, id::TRADE, id::ESTATE].map(card), 3);
        assert_eq!(left - held(&s, Loc::Supply, id::SILVER), 1);
    }

    /// Under a Highway nothing costs two more than the Market a Farmland trashes. The next turn starts
    /// in its window, without the Highway, and a Gold would cost that then.
    #[test]
    fn a_farmland_s_gain_is_judged_at_the_costs_of_its_own_turn() {
        use kit::*;
        let mut g = Game::new(&["Haven", "Cobbler", "Highway", "Farmland", "Market"]);
        let bought = [id::HIGHWAY, id::GOLD, id::GOLD, id::MARKET, id::CURSE];
        g.arrange(P0, &[id::CURSE; 5], &[&bought[..], &[id::CURSE]].concat(), &[], &[]);
        g.arrange(P1, &[id::HAVEN, id::COBBLER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        let script = [id::HAVEN, id::COPPER, id::COBBLER, id::HIGHWAY, id::GOLD, id::GOLD, id::FARMLAND, id::MARKET];
        let s = scene_until(g, &script.map(card), 5);
        assert_eq!(held(&s, Loc::Trash, id::MARKET), 1);
    }

    /// The same Farmland while the next turn starts at a Rope's question, and the turn's own comes a step
    /// later: at Lost City, trashed under an Inventor, too.
    #[test]
    fn a_farmland_s_gain_is_judged_when_its_turn_ends_at_a_card_s_question() {
        use kit::*;
        for (cut, trashed) in [(id::HIGHWAY, id::MARKET), (id::INVENTOR, id::LOST_CITY)] {
            let mut g = Game::new(&["Rope", "Highway", "Inventor", "Farmland", "Market", "Lost City"]);
            let bought = [cut, id::GOLD, id::GOLD, trashed, id::CURSE, id::CURSE];
            g.arrange(P0, &[id::CURSE; 5], &bought, &[], &[]);
            g.arrange(P1, &[id::ROPE, id::COPPER], &[id::COPPER; 12], &[], &[]);
            let script = [id::ROPE, cut, id::GOLD, id::GOLD, id::FARMLAND, trashed, id::COPPER];
            let s = scene_until(g, &script.map(card), 5);
            assert_eq!(held(&s, Loc::Trash, trashed), 1, "{trashed:?}");
        }
    }

    /// The only card at two more than the Estate a Farmland trashes is a Reckless Smithy in play, which
    /// the Clean-up puts back on its empty pile before the next turn starts at a Rope's question.
    #[test]
    fn a_farmland_is_judged_before_the_clean_up_fills_an_empty_pile() {
        use kit::*;
        let mut g = Game::traits(&["Rope", "Smithy", "Farmland"], &["Reckless"], &[("Reckless", "Smithy")]);
        let bought = [id::SMITHY, id::GOLD, id::GOLD, id::ESTATE, id::CURSE];
        g.arrange(P0, &[id::CURSE; 5], &bought, &[], &[]);
        g.arrange(P1, &[id::ROPE, id::COPPER], &[id::COPPER; 12], &[], &[]);
        for c in [id::ROPE, id::SMITHY] {
            g.drain(c, g.count(Loc::Supply, c));
        }
        let script = [id::ROPE, id::SMITHY, id::GOLD, id::GOLD, id::FARMLAND, id::ESTATE, id::COPPER];
        let s = scene_until(g, &script.map(card), 5);
        assert_eq!(held(&s, Loc::Supply, id::SMITHY), 1);
    }

    /// A Cheap Raze that trashes itself looks at one card and takes it. With nothing to discard between,
    /// the draws of the First Mate that played it, up to six cards, follow at once.
    #[test]
    fn a_first_mate_s_draws_are_not_cards_a_raze_took() {
        use kit::*;
        let mut g = Game::traits(&["First Mate", "Raze"], &["Cheap"], &[("Cheap", "Raze")]);
        g.arrange(P0, &[id::FIRST_MATE, id::RAZE, id::ESTATE], &[id::COPPER; 12], &[], &[]);
        let g = stepped(g, &[card(id::FIRST_MATE), card(id::RAZE), Choice::Mode(0)]);
        assert_eq!(g.size(Loc::Hand(P0)), 6);
    }

    /// The window of a gained Nomads asks because of a Coffers. Once that is spent the two coins of the
    /// Nomads come in the same step, and the next window, at the end of the play, asks at the same height.
    #[test]
    fn the_coins_after_a_coffers_in_the_window_of_a_nomads_are_the_nomads() {
        use kit::*;
        let mut g = Game::new(&["Workshop", "Nomads", "Royal Carriage", "Baker"]);
        g.arrange(P0, &[id::WORKSHOP, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.set_tokens(P0, 1, 0, 0);
        let g = stepped(g, &[card(id::WORKSHOP), card(id::NOMADS), Choice::SPEND_COFFERS]);
        assert_eq!(g.coins(), 3);
    }

    /// Hideout trashes a Copper, Sewers answers with a Catacombs, and the Curse that gains is not the
    /// Hideout's.
    #[test]
    fn a_curse_a_catacombs_gains_under_a_hideout_is_not_the_hideout_s() {
        use kit::*;
        let mut g = Game::traits(&["Hideout", "Catacombs"], &["Sewers"], &[]);
        g.own(P0, id::SEWERS);
        g.arrange(P0, &[id::HIDEOUT, id::CATACOMBS, id::ESTATE], &[id::COPPER; 8], &[], &[]);
        let s = scene(g, &[id::HIDEOUT, id::COPPER, id::SEWERS, id::CATACOMBS, id::CURSE].map(card));
        assert_eq!(held(&s, Loc::Trash, id::CATACOMBS), 1);
    }

    /// A Soothsayer that Gamble plays in the Buy phase still owes its draw when a later question of
    /// that phase, a window of the Curse's trash, comes between.
    #[test]
    fn a_question_of_the_buy_phase_that_buys_nothing_keeps_the_soothsayer() {
        use kit::*;
        let mut g = Game::traits(&["Soothsayer", "Watchtower", "Market Square"], &["Gamble"], &[]);
        g.arrange(P0, &[id::GOLD], &[id::SOOTHSAYER, id::COPPER, id::COPPER], &[], &[]);
        g.arrange(P1, &[id::WATCHTOWER, id::MARKET_SQUARE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        let wanted = [id::GOLD, id::GAMBLE, id::SOOTHSAYER, id::WATCHTOWER, id::MARKET_SQUARE];
        assert_eq!(said(g, &wanted, 1), None);
    }

    /// The Gold of a Tunnel that a Hunting Lodge discards is there to be shuffled and drawn.
    #[test]
    fn a_hunting_lodge_s_new_hand_draws_the_gold_of_its_tunnel() {
        use kit::*;
        let mut g = Game::new(&["Hunting Lodge", "Tunnel"]);
        g.arrange(P0, &[id::HUNTING_LODGE, id::TUNNEL], &[id::COPPER], &[], &[]);
        g.action_phase();
        assert_eq!(said(g, &[id::HUNTING_LODGE, id::TUNNEL], 1), None);
    }

    /// A Raze that looked at one card takes it: a discard before the draw is told, whatever is drawn
    /// after it.
    #[test]
    fn a_raze_discards_nothing_before_its_take() {
        use kit::*;
        let mut g = Game::new(&["Raze"]);
        g.action_phase();
        let kind = crate::decision::DecisionKind { asker: Asker::Card(id::RAZE), step: 3 };
        let d = Decision { actor: P0, subject: P0, kind };
        let moved = |verb| Entry::Moved { player: P0, verb, count: 1, cards: vec![], top: None };
        for (log, told) in [
            (vec![moved(Verb::Look), moved(Verb::Draw)], false),
            (vec![moved(Verb::Look), moved(Verb::Discard), moved(Verb::Draw)], true),
        ] {
            let mut record = looks::LooksRecord::taking(1);
            let wrong = record.stepped(&g.s, &g.s, d, card(id::COPPER), &[], (&log, &vec![None; log.len()]));
            assert_eq!(wrong.is_some(), told, "{wrong:?}");
        }
    }

    /// Under a Highway a Farmland's trash of an Estate asks for a card of 3, which is there.
    #[test]
    fn a_farmland_under_a_highway_still_owes_its_gain() {
        use kit::*;
        let mut g = Game::new(&["Highway", "Farmland", "Smithy"]);
        g.arrange(P0, &[id::HIGHWAY, id::GOLD, id::GOLD, id::ESTATE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        let [highway, gold, farmland, estate] = [id::HIGHWAY, id::GOLD, id::FARMLAND, id::ESTATE].map(card);
        scene(g, &[highway, gold, gold, farmland, estate]);
    }

    /// A Catacombs that a Hideout trashes is no Victory card: no Curse comes with its gain.
    #[test]
    fn a_hideout_that_trashes_a_catacombs_gains_no_curse() {
        use kit::*;
        let mut g = Game::new(&["Hideout", "Catacombs"]);
        g.arrange(P0, &[id::HIDEOUT, id::CATACOMBS], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        let s = scene(g, &[id::HIDEOUT, id::CATACOMBS, id::SILVER].map(card));
        assert_eq!((held(&s, Loc::Trash, id::CATACOMBS), held(&s, Loc::Discard(P0), id::CURSE)), (1, 0));
    }

    /// Rice Broker trashes after a Priest was played: the Priest's coins come with its step.
    #[test]
    fn priest_pays_for_the_trash_of_a_rice_broker() {
        use kit::*;
        let mut g = Game::new(&["Priest", "Village", "Rice Broker"]);
        let hand = [id::VILLAGE, id::PRIEST, id::ESTATE, id::RICE_BROKER, id::COPPER, id::SILVER];
        g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[]);
        scene(g, &[id::VILLAGE, id::PRIEST, id::ESTATE, id::RICE_BROKER, id::COPPER].map(card));
    }

    /// A Sir Vander trashed as a turn starts brings its Gold to the discard pile, which the next Rope
    /// draws from an empty deck (dark_ages.md, Sir Vander).
    #[test]
    fn a_sir_vander_trashed_as_a_turn_starts_leaves_a_gold_to_draw() {
        use kit::*;
        let vander = card(id::SIR_VANDER);
        let rope = vec![card(id::ROPE), card(id::ROPE), vander];
        let [coin, trash] = [0, 1].map(Choice::Mode);
        let amulet = vec![card(id::AMULET), coin, card(id::ROPE), card(id::AMULET), trash, vander];
        for (first, script) in [(id::ROPE, rope), (id::AMULET, amulet)] {
            for more in [&[][..], &["Tomb"]] {
                let k = Kingdom::from_names(&["Rope", "Amulet", "Dame Anna"], more).expect("a kingdom");
                let mut g = Game::of(k, Rules { auto_single: false }, 17);
                g.arrange(P0, &[first, id::ROPE, id::SIR_VANDER], &[], &[], &[]);
                let golds = g.count(Loc::Supply, id::GOLD);
                let s = scene_until(g, &script, 4);
                assert_eq!(golds - held(&s, Loc::Supply, id::GOLD), 1, "{first:?} {more:?}");
            }
        }
    }

    /// Under six Highways nothing is cheaper than a Border Village. The turn ends in the step that buys
    /// it, and at the costs after that a Copper would be.
    #[test]
    fn a_border_village_that_costs_nothing_brings_no_card() {
        use kit::*;
        let mut g = Game::new(&["Highway", "Border Village"]);
        g.arrange(P0, &[id::HIGHWAY; 6], &[id::COPPER; 12], &[], &[]);
        let script = [&[card(id::HIGHWAY); 6][..], &[card(id::BORDER_VILLAGE)]].concat();
        let s = scene_until(g, &script, 2);
        assert_eq!(held(&s, Loc::Supply, id::BORDER_VILLAGE), 9);
    }

    /// The second Experiment comes a step after the one Amass gains, in a game whose log no other record
    /// reads.
    #[test]
    fn the_experiment_after_the_one_of_an_amass_is_read() {
        use kit::*;
        let k = Kingdom::from_names(&["Experiment"], &["Amass"]).expect("cards the loop runs");
        let mut g = Game::of(k, Rules { auto_single: false }, 17);
        g.arrange(P0, &[id::GOLD], &[id::COPPER; 8], &[], &[]);
        let s = scene(g, &[id::GOLD, id::AMASS, id::EXPERIMENT, id::EXPERIMENT].map(card));
        assert_eq!(held(&s, Loc::Discard(P0), id::EXPERIMENT), 2);
    }

    /// Locusts trashes a Province for a Haunted Castle, whose Gold is not one the purchase brings.
    #[test]
    fn the_gold_of_a_haunted_castle_of_locusts_is_not_the_purchase_s() {
        let k = Kingdom::from_names(&["Hoard", "Cursed Village", "Humble Castle"], &[]).expect("cards the loop runs");
        let hand = [id::GOLD, id::GOLD];
        let mut g = fated(k, &hand, &[], &[id::LOCUSTS]);
        for upper in [id::HUMBLE_CASTLE, id::CRUMBLING_CASTLE, id::SMALL_CASTLE] {
            g.drain(upper, 1);
        }
        let deck = [&[id::PROVINCE][..], &[id::COPPER; 6], &[id::PROVINCE]].concat();
        g.arrange(kit::P0, &hand, &deck, &[], &[]);
        let s = scene(g, &[id::GOLD, id::GOLD, id::CURSED_VILLAGE, id::HAUNTED_CASTLE].map(kit::card));
        assert_eq!(held(&s, Loc::Discard(kit::P0), id::GOLD), 3);
    }

    /// A Crumbling Castle trashed while a Scrap or a Groom waits brings its Silver before theirs: by
    /// Sewers at the trash of a Gold, which gives all six, and by the Souk a Groom gains.
    #[test]
    fn the_silver_of_a_castle_trashed_under_a_scrap_or_a_groom_is_not_theirs() {
        use kit::*;
        let castle = card(id::CRUMBLING_CASTLE);
        let mut g = Game::traits(&["Scrap", "Humble Castle"], &["Sewers", "Tomb"], &[]);
        g.own(P0, id::SEWERS);
        g.arrange(P0, &[id::SCRAP, id::GOLD, id::CRUMBLING_CASTLE, id::ESTATE], &[id::COPPER; 8], &[], &[]);
        let s = scene(g, &[card(id::SCRAP), card(id::GOLD), card(id::SEWERS), castle, card(id::TOMB)]);
        assert_eq!([id::SILVER, id::HORSE].map(|c| held(&s, Loc::Discard(P0), c)), [2, 1]);

        let mut g = Game::traits(&["Groom", "Souk", "Humble Castle"], &["Cheap"], &[("Cheap", "Souk")]);
        g.arrange(P0, &[id::GROOM, id::CRUMBLING_CASTLE, id::ESTATE], &[id::COPPER; 8], &[], &[]);
        let s = scene(g, &[card(id::GROOM), card(id::SOUK), castle]);
        assert_eq!([id::SILVER, id::HORSE].map(|c| held(&s, Loc::Discard(P0), c)), [1, 1]);
    }

    /// Way of the Rat gains a second Rats, which a Watchtower trashes: it draws. Sewers trash a
    /// Catacombs there, which gains one more of the pile that the Way copies.
    #[test]
    fn what_a_watchtower_s_trash_brings_is_not_the_way_s() {
        use kit::*;
        let hand = [id::RATS, id::WATCHTOWER, id::CATACOMBS, id::COPPER, id::COPPER, id::COPPER];
        let start = [card(id::RATS), card(id::WAY_OF_THE_RAT), card(id::COPPER), card(id::WATCHTOWER), Choice::Mode(0)];
        let sewers = [card(id::SEWERS), card(id::CATACOMBS), card(id::RATS)];
        for (more, rats) in [(&[][..], 1), (&sewers, 2)] {
            let mut g = Game::traits(&["Rats", "Watchtower", "Catacombs"], &["Way of the Rat", "Sewers"], &[]);
            g.own(P0, id::SEWERS);
            g.arrange(P0, &hand, &[id::ESTATE; 8], &[], &[]);
            let left = g.count(Loc::Supply, id::RATS);
            let s = scene(g, &[&start[..], more].concat());
            assert_eq!(left - held(&s, Loc::Supply, id::RATS), rats, "{more:?}");
        }
    }

    /// The Border Village that Way of the Rat copies brings a card that is gained to the hand.
    #[test]
    fn a_card_a_copy_brings_comes_to_the_hand_of_the_way() {
        use kit::*;
        for to_hand in super::GAINED_TO_HAND {
            let mut g = Game::traits(&["Border Village", to_hand.name()], &["Way of the Rat"], &[]);
            g.arrange(P0, &[id::BORDER_VILLAGE, id::COPPER], &[id::COPPER; 8], &[], &[]);
            let copy = [id::BORDER_VILLAGE, id::WAY_OF_THE_RAT, id::COPPER, to_hand];
            let s = scene(g, &copy.map(card));
            assert_eq!(held(&s, Loc::Supply, to_hand), 9, "{}", to_hand.name());
        }
    }

    /// The same Ghost Town under a Tracker, which puts it from the hand onto the deck, and one that
    /// a Catacombs trashed by Sewers gains: the hand the Way must leave follows both.
    #[test]
    fn a_ghost_town_in_a_way_s_windows_is_counted_where_it_goes() {
        use kit::*;
        let [village, rat, town] = [id::BORDER_VILLAGE, id::WAY_OF_THE_RAT, id::GHOST_TOWN].map(card);
        for (onto, at) in [(Choice::Mode(0), Loc::Hand(P0)), (Choice::Mode(1), Loc::Deck(P0))] {
            let mut g = Game::traits(&["Border Village", "Ghost Town", "Tracker"], &["Way of the Rat"], &[]);
            g.set_boons(&[id::THE_FIELDS_GIFT], &[]);
            // The second Border Village keeps the turn from ending.
            let hand = [id::TRACKER, id::BORDER_VILLAGE, id::BORDER_VILLAGE, id::COPPER];
            g.arrange(P0, &hand, &[id::COPPER; 8], &[], &[]);
            g.set_actions(2);
            let script = [card(id::TRACKER), Choice::Stop, village, rat, card(id::COPPER), village, town, onto];
            let g = stepped(g, &script);
            assert_eq!(g.count(at, id::GHOST_TOWN), 1, "{onto:?}");
        }
        let mut g =
            Game::traits(&["Rats", "Watchtower", "Catacombs", "Ghost Town"], &["Way of the Rat", "Sewers"], &[]);
        g.own(P0, id::SEWERS);
        let hand = [id::RATS, id::WATCHTOWER, id::CATACOMBS, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[id::ESTATE; 8], &[], &[]);
        let trashed = [card(id::RATS), rat, card(id::COPPER), card(id::WATCHTOWER), Choice::Mode(0)];
        let s = scene(g, &[&trashed[..], &[id::SEWERS, id::CATACOMBS, id::GHOST_TOWN].map(card)].concat());
        assert_eq!(held(&s, Loc::Supply, id::GHOST_TOWN), 9);
    }

    /// A Gold that Way of the Rat discards is not the pick of the Gold the Skulk it gains brings.
    #[test]
    fn a_card_discarded_names_no_gain_after_it() {
        use kit::*;
        let mut g = Game::traits(&["Skulk"], &["Way of the Rat"], &[]);
        g.arrange(P0, &[id::SKULK, id::GOLD, id::COPPER], &[id::COPPER; 8], &[], &[]);
        let left = g.count(Loc::Supply, id::GOLD);
        let s = scene(g, &[id::SKULK, id::WAY_OF_THE_RAT, id::GOLD].map(card));
        assert_eq!(left - held(&s, Loc::Supply, id::GOLD), 1);
    }

    /// The last Port is gained, and the Reckless Ports in play go back to the pile as the turn ends:
    /// there was no second one to gain.
    #[test]
    fn a_card_back_in_its_pile_as_the_turn_ends_was_not_there_to_gain() {
        use kit::*;
        let mut g = Game::traits(&["Port"], &["Reckless"], &[("Reckless", "Port")]);
        g.arrange(P0, &[id::PORT, id::GOLD, id::GOLD], &[id::COPPER; 8], &[], &[]);
        g.drain(id::PORT, g.count(Loc::Supply, id::PORT) - 1);
        let s = scene(g, &[id::PORT, id::GOLD, id::GOLD, id::PORT].map(card));
        assert_eq!(held(&s, Loc::Supply, id::PORT), 1);
    }

    /// The Curse an Old Witch gives is trashed by a Watchtower, and the one in the hand by Sewers:
    /// there is none left to ask about. With no Sewers the player is asked.
    #[test]
    fn an_old_witch_asks_once_the_gain_s_windows_have_closed() {
        use kit::*;
        let start = [card(id::OLD_WITCH), card(id::WATCHTOWER), Choice::Mode(0)];
        for more in [&[card(id::SEWERS), card(id::CURSE)][..], &[Choice::Stop, card(id::CURSE)]] {
            let mut g = Game::traits(&["Old Witch", "Watchtower"], &["Sewers"], &[]);
            g.own(P1, id::SEWERS);
            g.arrange(P0, &[id::OLD_WITCH], &[id::COPPER; 12], &[], &[]);
            g.arrange(P1, &[id::WATCHTOWER, id::CURSE, id::COPPER], &[id::COPPER; 12], &[], &[]);
            let s = scene(g, &[&start[..], more].concat());
            assert_eq!(held(&s, Loc::Trash, id::CURSE), 2);
        }
    }

    /// Cobbler gains a Nomads or a Rats at the start of the turn, and a Watchtower trashes it: the
    /// trash brings two coins more, or a card.
    #[test]
    fn a_card_trashed_as_a_turn_starts_brings_what_its_trash_does() {
        for gained in [id::NOMADS, id::RATS] {
            let k = Kingdom::from_names(&["Cobbler", "Nomads", "Rats", "Watchtower"], &["Tomb"]);
            let mut g = fated(k.expect("cards the loop runs"), &[id::COBBLER], &[], &[]);
            g.arrange(kit::P0, &[id::COBBLER], &[&[id::WATCHTOWER][..], &[id::COPPER; 11]].concat(), &[], &[]);
            let cards = [id::COBBLER, id::COBBLER, gained, id::WATCHTOWER].map(kit::card);
            let wanted = [&cards[..], &[Choice::Mode(0)]].concat();
            assert_eq!(said_choosing(g, &wanted, 3), None, "{}", gained.name());
        }
    }

    /// Cobbler's gain as a possessed turn starts is the possessor's, and the Ducat then trashes from
    /// the possessor's hand: the hand the turn opened with is as large as before.
    #[test]
    fn what_the_possessor_gains_as_the_turn_starts_leaves_its_player_s_hand() {
        let k = Kingdom::from_names(&["Cobbler", "Possession", "Ducat"], &[]).expect("cards the loop runs");
        let mut g = fated(k, &[id::COPPER], &[], &[]);
        g.arrange(
            kit::P0,
            &[id::CURSE; 5],
            &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
            &[],
            &[],
        );
        g.arrange(kit::P1, &[id::COBBLER, id::CURSE], &[id::SILVER; 12], &[], &[]);
        assert_eq!(said(g, &[id::COBBLER, id::POSSESSION, id::DUCAT, id::DUCAT, id::COPPER], 4), None);
    }

    /// The Moon's Gift puts a Silver on the deck out of sight, and the Bard again brings the Silver
    /// of the Mountain's: the first is no pick of the second.
    #[test]
    fn a_card_put_away_out_of_sight_names_no_gain_after_it() {
        let k = Kingdom::from_names(&["Bard", "Throne Room"], &[]).expect("cards the loop runs");
        for hidden in [false, true] {
            let mut g = fated(k, &[id::THRONE_ROOM, id::BARD], &[id::THE_MOONS_GIFT, id::THE_MOUNTAINS_GIFT], &[]);
            let turns = if hidden { 2 } else { 1 };
            let hand = [id::THRONE_ROOM, id::BARD];
            let (p, other) = if hidden { (kit::P1, kit::P0) } else { (kit::P0, kit::P1) };
            g.arrange(p, &hand, &[id::COPPER; 12], &[id::SILVER, id::ESTATE], &[]);
            g.arrange(other, &[id::ESTATE; 5], &[id::COPPER; 12], &[], &[]);
            assert_eq!(said(g, &[id::THRONE_ROOM, id::BARD, id::SILVER], turns), None, "{hidden}");
        }
    }

    /// Vault's coins come after the window of the Tunnel it discards, in which a Coffers gives one
    /// more.
    #[test]
    fn a_coffers_spent_in_the_window_of_a_discard_is_no_coin_of_the_vault() {
        use kit::*;
        let mut g = Game::new(&["Vault", "Tunnel", "Baker"]);
        g.arrange(P0, &[id::VAULT, id::TUNNEL], &[id::COPPER; 8], &[], &[]);
        g.set_tokens(P0, 1, 0, 0);
        scene(g, &[card(id::VAULT), card(id::TUNNEL), Choice::SPEND_COFFERS]);
    }

    /// Sewers trashes a Catacombs before a gained Port has brought another, and the Catacombs gains
    /// the last Port: it is no second one.
    #[test]
    fn a_port_gained_before_another_brought_its_second_is_a_first() {
        use kit::*;
        let mut g =
            Game::traits(&["Workshop", "Port", "Watchtower", "Catacombs"], &["Cheap", "Sewers"], &[("Cheap", "Port")]);
        g.own(P0, id::SEWERS);
        g.arrange(P0, &[id::WORKSHOP, id::WATCHTOWER, id::CATACOMBS, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.drain(id::PORT, g.count(Loc::Supply, id::PORT) - 2);
        let tower = [card(id::WORKSHOP), card(id::PORT), card(id::WATCHTOWER), Choice::Mode(0)];
        let s = scene(g, &[&tower[..], &[id::SEWERS, id::CATACOMBS, id::PORT].map(card)].concat());
        assert_eq!([Loc::Supply, Loc::Discard(P0)].map(|at| held(&s, at, id::PORT)), [0, 1]);
    }

    /// The last Hex of the deck is the Locusts that gains a second Cursed Village: the Hexes shuffled
    /// for the next one are the other eleven.
    #[test]
    fn a_hex_still_followed_is_not_shuffled_back() {
        use kit::*;
        let names = ["Border Village", "Cursed Village"];
        let mut g = Game::of(Kingdom::from_names(&names, &[]).expect("cards the loop runs"), Rules::default(), 17);
        g.arrange(P0, &[id::GOLD, id::GOLD], &[id::BORDER_VILLAGE; 4], &[], &[]);
        g.set_hexes(&[id::LOCUSTS]);
        let s = scene(g, &[id::GOLD, id::GOLD, id::CURSED_VILLAGE].map(card));
        assert_eq!(s.fate.hexes.count_ones(), 10);
    }

    /// Two Treasure Maps gain four Golds in four windows: a Watchtower trashes the first, Sewers
    /// answers with a Crumbling Castle, and the next is trashed too.
    #[test]
    fn the_golds_of_two_maps_are_counted_over_the_steps_of_their_windows() {
        use kit::*;
        let mut g = Game::traits(&["Treasure Map", "Watchtower", "Humble Castle"], &["Sewers"], &[]);
        g.own(P0, id::SEWERS);
        let hand = [id::TREASURE_MAP, id::TREASURE_MAP, id::WATCHTOWER, id::CRUMBLING_CASTLE, id::ESTATE];
        g.arrange(P0, &hand, &[id::COPPER; 8], &[], &[]);
        let left = g.count(Loc::Supply, id::GOLD);
        let tower = [card(id::WATCHTOWER), Choice::Mode(0)];
        let castle = card(id::CRUMBLING_CASTLE);
        let script = [
            &[card(id::TREASURE_MAP)][..],
            &tower,
            &[card(id::SEWERS), castle, Choice::Stop],
            &tower,
            &[card(id::SEWERS), card(id::ESTATE)],
        ]
        .concat();
        let s = scene(g, &script);
        assert_eq!(left - held(&s, Loc::Supply, id::GOLD), 4);
        assert_eq!(held(&s, Loc::Trash, id::GOLD), 2);
    }

    /// Locusts trashes a Squire, a Market Square answers that with a Gold, and a Watchtower puts
    /// the Gold on the deck: the one Attack the Squire gains comes unasked in the step of that
    /// answer. A Watchtower's answer gains nothing, so the Attack is the Squire's.
    #[test]
    fn a_squire_s_attack_comes_with_a_watchtower_s_answer() {
        // A kingdom with a card that hears gains has the record of what a purchase brings.
        let names = ["Watchtower", "Cursed Village", "Market Square", "Squire", "Militia", "Hoard"];
        let k = Kingdom::from_names(&names, &[]).expect("cards the loop runs");
        let (gold, tower, square) = (id::GOLD, id::WATCHTOWER, id::MARKET_SQUARE);
        let hand = [gold, gold, tower, square];
        let mut g = fated(k, &hand, &[], &[id::LOCUSTS]);
        g.arrange(kit::P0, &hand, &[&[id::SQUIRE][..], &[id::COPPER; 11]].concat(), &[], &[]);
        let wanted = [kit::card(id::CURSED_VILLAGE), kit::card(square), kit::card(tower), Choice::Mode(1)];
        assert_eq!(said_choosing(g, &wanted, 1), None);
    }

    /// Sewers answers a Watchtower's trash, the Catacombs it trashes gains a card under the same
    /// Watchtower, and Sewers answers that trash too. A Market Square answers the Sewers' trash.
    #[test]
    fn a_watchtower_and_sewers_trash_one_after_the_other() {
        use kit::*;
        let mut g = Game::traits(&["Watchtower", "Workshop", "Catacombs", "Market Square"], &["Sewers"], &[]);
        g.own(P0, id::SEWERS);
        let hand = [id::WORKSHOP, id::WATCHTOWER, id::CATACOMBS, id::MARKET_SQUARE, id::ESTATE];
        g.arrange(P0, &hand, &[id::COPPER; 8], &[], &[]);
        let estates = g.count(Loc::Trash, id::ESTATE);
        let tower = [card(id::WATCHTOWER), Choice::Mode(0)];
        let script = [
            &[card(id::WORKSHOP), card(id::SILVER)][..],
            &tower,
            &[card(id::SEWERS), card(id::CATACOMBS), card(id::MARKET_SQUARE), card(id::SILVER)],
            &tower,
            &[card(id::SEWERS), card(id::ESTATE)],
        ]
        .concat();
        let s = scene(g, &script);
        assert_eq!([id::CATACOMBS, id::ESTATE].map(|c| held(&s, Loc::Trash, c)), [1, estates + 1]);
        assert!(held(&s, Loc::Trash, id::SILVER) >= 2, "both Silvers: {}", held(&s, Loc::Trash, id::SILVER));
        assert_eq!(held(&s, Loc::Discard(P0), id::MARKET_SQUARE), 1);
    }

    /// Opulent Castle discards a Tunnel with an Estate: the Tunnel shows itself for a Gold, which a
    /// Watchtower trashes.
    #[test]
    fn a_tunnel_an_opulent_castle_discards_brings_its_gold() {
        use kit::*;
        let mut g = Game::new(&["Watchtower", "Tunnel", "Humble Castle"]);
        g.arrange(P0, &[id::OPULENT_CASTLE, id::TUNNEL, id::ESTATE, id::WATCHTOWER], &[id::COPPER; 8], &[], &[]);
        let script = [
            card(id::OPULENT_CASTLE),
            card(id::ESTATE),
            card(id::TUNNEL),
            card(id::TUNNEL),
            card(id::WATCHTOWER),
            Choice::Mode(0),
        ];
        let s = scene(g, &script);
        assert_eq!(held(&s, Loc::Trash, id::GOLD), 1);
    }

    /// Both orders of a gained Border Village's own ability and a Watchtower's trash of it.
    #[test]
    fn a_watchtower_beside_a_border_village() {
        use kit::*;
        let tower = [card(id::WATCHTOWER), Choice::Mode(0)];
        let village = card(id::BORDER_VILLAGE);
        let buy = [card(id::GOLD), card(id::GOLD), village];
        let gains = [village, card(id::SILVER)];
        for script in
            [[&buy[..], &tower, &[card(id::SILVER)]].concat(), [&buy[..], &gains, &[Choice::Stop], &tower].concat()]
        {
            let mut g = Game::new(&["Watchtower", "Border Village"]);
            g.arrange(P0, &[id::GOLD, id::GOLD, id::WATCHTOWER], &[id::COPPER; 8], &[], &[]);
            let s = scene(g, &script);
            assert_eq!(held(&s, Loc::Trash, id::BORDER_VILLAGE), 1, "{script:?}");
            assert_eq!(held(&s, Loc::Discard(P0), id::SILVER), 1, "{script:?}");
        }
    }

    /// Watchtower trashes a gained Flag Bearer: the Flag stays with the player who gained it, and
    /// Sewers answers the trash.
    #[test]
    fn a_watchtower_trashes_a_flag_bearer_under_sewers() {
        use kit::*;
        let mut g = Game::traits(&["Watchtower", "Workshop", "Flag Bearer"], &["Sewers"], &[]);
        g.own(P0, id::SEWERS);
        g.arrange(P0, &[id::WORKSHOP, id::WATCHTOWER, id::ESTATE], &[id::COPPER; 8], &[], &[]);
        let estates = g.count(Loc::Trash, id::ESTATE);
        let script = [
            card(id::WORKSHOP),
            card(id::FLAG_BEARER),
            card(id::WATCHTOWER),
            Choice::Mode(0),
            card(id::SEWERS),
            card(id::ESTATE),
        ];
        let s = scene(g, &script);
        assert_eq!([id::FLAG_BEARER, id::ESTATE].map(|c| held(&s, Loc::Trash, c)), [1, estates + 1]);
        assert_eq!(s.holder(crate::ids::Artifact::Flag), Some(P0));
    }

    /// `script` with no difference under the records, and the game it leads to, stepped exactly.
    pub(super) fn stepped(g: kit::Game, script: &[Choice]) -> kit::Game {
        scene(g, script);
        let mut then = g;
        then.action_phase();
        script.iter().for_each(|&c| then.step(c));
        then
    }

    /// A Watchtower trashes a gained Forum, or puts it onto the deck: the Buy comes all the same,
    /// before the Watchtower's answer or after it.
    #[test]
    fn a_watchtower_takes_a_gained_forum() {
        use kit::*;
        let (tower, forum) = (card(id::WATCHTOWER), card(id::FORUM));
        for (mode, at) in [(Choice::Mode(0), Loc::Trash), (Choice::Mode(1), Loc::Deck(P0))] {
            for answers in [&[tower, mode][..], &[forum, tower, mode]] {
                let mut g = Game::new(&["Watchtower", "Forum", "Craftsman"]);
                g.arrange(P0, &[id::CRAFTSMAN, id::WATCHTOWER, id::COPPER], &[id::COPPER; 8], &[], &[]);
                let g = stepped(g, &[&[card(id::CRAFTSMAN), forum][..], answers].concat());
                let got = (g.count(at, id::FORUM), g.buys(), g.s.tokens[0].debt);
                assert_eq!(got, (1, 2, 2), "{answers:?}");
            }
        }
    }

    /// A Watchtower takes a bought Engineer, and the cards an Engineer gains before and after its
    /// own trash.
    #[test]
    fn a_watchtower_takes_an_engineer_and_what_it_gains() {
        use kit::*;
        let (tower, engineer, silver) = (card(id::WATCHTOWER), card(id::ENGINEER), card(id::SILVER));
        for (mode, at) in [(Choice::Mode(0), Loc::Trash), (Choice::Mode(1), Loc::Hand(P0))] {
            let mut g = Game::new(&["Watchtower", "Engineer"]);
            g.arrange(P0, &[id::WATCHTOWER], &[id::COPPER; 8], &[], &[]);
            // Put on the deck, it is drawn in the Clean-up.
            let g = stepped(g, &[Choice::Stop, engineer, tower, mode]);
            assert_eq!((g.count(at, id::ENGINEER), g.s.tokens[0].debt), (1, 4), "{mode:?}");
        }
        let mut g = Game::new(&["Watchtower", "Engineer"]);
        g.arrange(P0, &[id::ENGINEER, id::WATCHTOWER], &[id::COPPER; 8], &[], &[]);
        let (trash, deck) = (Choice::Mode(0), Choice::Mode(1));
        let (first, second) = ([silver, tower, trash], [silver, tower, deck]);
        let g = stepped(g, &[&[engineer][..], &first, &[Choice::Mode(1)], &second].concat());
        assert_eq!([id::SILVER, id::ENGINEER].map(|c| g.count(Loc::Trash, c)), [1, 1]);
        assert_eq!(g.count(Loc::Deck(P0), id::SILVER), 1);
    }

    /// Sewers answers an Engineer's trash of itself, and the second gain still comes.
    #[test]
    fn sewers_answers_an_engineer_s_own_trash() {
        use kit::*;
        let mut g = Game::traits(&["Engineer"], &["Sewers"], &[]);
        g.own(P0, id::SEWERS);
        g.arrange(P0, &[id::ENGINEER, id::ESTATE], &[id::COPPER; 8], &[], &[]);
        let estates = g.count(Loc::Trash, id::ESTATE);
        let silver = card(id::SILVER);
        // The Estate is all the hand holds, so Sewers trashes it without asking.
        let g = stepped(g, &[card(id::ENGINEER), silver, Choice::Mode(1), card(id::SEWERS), silver]);
        assert_eq!([id::ENGINEER, id::ESTATE].map(|c| g.count(Loc::Trash, c)), [1, estates + 1]);
        assert_eq!(g.count(Loc::Discard(P0), id::SILVER), 2);
    }

    /// The card a Craftsman gains goes elsewhere than the discard pile: a Den of Sin to the hand,
    /// and from there a Watchtower trashes it or puts it onto the deck.
    #[test]
    fn a_craftsman_s_den_of_sin_is_moved() {
        use kit::*;
        let (tower, den) = (card(id::WATCHTOWER), card(id::DEN_OF_SIN));
        let cases = [
            (&[][..], Loc::Hand(P0)),
            (&[tower, Choice::Mode(0)], Loc::Trash),
            (&[tower, Choice::Mode(1)], Loc::Deck(P0)),
        ];
        for (answers, at) in cases {
            let mut g = Game::new(&["Watchtower", "Den of Sin", "Craftsman"]);
            // With a Copper to play the turn waits, and the Clean-up has not drawn the card again.
            let watch = if answers.is_empty() { id::COPPER } else { id::WATCHTOWER };
            g.arrange(P0, &[id::CRAFTSMAN, id::COPPER, watch], &[id::COPPER; 8], &[], &[]);
            let g = stepped(g, &[&[card(id::CRAFTSMAN), den][..], answers].concat());
            assert_eq!((g.count(at, id::DEN_OF_SIN), g.s.tokens[0].debt), (1, 2), "{answers:?}");
        }
    }

    /// A Tracker puts a gained Lost City on the deck before the other player draws for it.
    #[test]
    fn a_tracker_moves_a_lost_city_before_its_draw() {
        use kit::*;
        for (onto, at) in [(Choice::Mode(0), Loc::Discard(P0)), (Choice::Mode(1), Loc::Deck(P0))] {
            let mut g = Game::new(&["Tracker", "Lost City"]);
            g.set_boons(&[id::THE_FIELDS_GIFT], &[]);
            g.arrange(P0, &[id::TRACKER, id::GOLD, id::GOLD], &[id::COPPER; 8], &[], &[]);
            g.set_buys(2);
            let held = g.size(Loc::Hand(P1));
            let bought = [id::TRACKER, id::GOLD, id::GOLD, id::LOST_CITY, id::TRACKER].map(card);
            let g = stepped(g, &[&bought[..], &[onto]].concat());
            assert_eq!((g.count(at, id::LOST_CITY), g.size(Loc::Hand(P1))), (1, held + 1), "{onto:?}");
        }
    }

    /// A Horse that Supplies gain onto the deck stays there at a yes, so the second Tracker's effect
    /// still finds it, and so does a Watchtower, which trashes it (Q-0541).
    #[test]
    fn a_yes_for_a_card_gained_to_the_deck_leaves_it_there() {
        use kit::*;
        let (yes, tracker) = (Choice::Mode(1), card(id::TRACKER));
        let towers = [tracker, yes, tracker, yes, card(id::WATCHTOWER), Choice::Mode(0)];
        for (kept, answers, at) in [(id::ESTATE, &[yes, yes][..], Loc::Deck(P0)), (id::WATCHTOWER, &towers, Loc::Trash)]
        {
            let mut g = Game::new(&["Tracker", "Throne Room", "Supplies", "Watchtower"]);
            g.set_boons(&[id::THE_FIELDS_GIFT, id::THE_FORESTS_GIFT], &[]);
            let hand = [id::THRONE_ROOM, id::TRACKER, id::SUPPLIES, id::COPPER, kept];
            g.arrange(P0, &hand, &[id::COPPER; 8], &[], &[]);
            let mut script = [id::THRONE_ROOM, id::TRACKER].map(card).to_vec();
            // The Field's Gift leaves an Action, and the Watchtower could take it.
            script.extend((kept == id::WATCHTOWER).then_some(Choice::Stop));
            script.push(card(id::SUPPLIES));
            script.extend(answers);
            assert_eq!(stepped(g, &script).count(at, id::HORSE), 1, "{at:?}");
        }
    }

    /// Travelling Fair puts the card of the next purchase on the deck.
    #[test]
    fn a_travelling_fair_takes_the_next_purchase() {
        use kit::*;
        let mut g = Game::traits(&["Lost City"], &["Travelling Fair"], &[]);
        g.arrange(P0, &[id::GOLD, id::GOLD, id::GOLD, id::GOLD], &[id::COPPER; 8], &[], &[]);
        let bought = [id::TRAVELLING_FAIR, id::LOST_CITY, id::TRAVELLING_FAIR].map(card);
        let g = stepped(g, &[&[Choice::Mode(0)][..], &bought, &[Choice::Mode(1)]].concat());
        assert_eq!((g.count(Loc::Deck(P0), id::LOST_CITY), g.buys(), g.coins()), (1, 1, 5));
    }

    /// The Earth's Gift of Lost in the Woods gains a card to the hand the turn opens with.
    #[test]
    fn a_boon_gains_a_card_to_the_hand_as_the_turn_starts() {
        use kit::*;
        for to_hand in [id::GHOST_TOWN, id::NIGHT_WATCHMAN] {
            let mut g = Game::new(&["Fool", to_hand.name()]);
            g.hold(P1, crate::ids::StateCard::LostInTheWoods);
            g.set_boons(&[id::THE_EARTHS_GIFT], &[]);
            g.arrange(P0, &[id::DUCHY], &[id::COPPER; 12], &[], &[]);
            g.arrange(P1, &[id::ESTATE, id::DUCHY, id::COPPER], &[id::COPPER; 12], &[], &[]);
            let script = [id::LOST_IN_THE_WOODS, id::ESTATE, id::COPPER, to_hand].map(card);
            let s = scene_until(g, &script, 3);
            assert_eq!(held(&s, Loc::Supply, to_hand), 9, "{}", to_hand.name());
        }
    }

    /// Gold Mine's Debt comes after the window of its Gold, in which a Watchtower takes the Gold.
    #[test]
    fn a_watchtower_takes_a_gold_mine_s_gold_before_the_debt() {
        use kit::*;
        for (mode, at) in [(Choice::Mode(0), Loc::Trash), (Choice::Mode(1), Loc::Deck(P0))] {
            let mut g = Game::new(&["Watchtower", "Gold Mine"]);
            g.arrange(P0, &[id::GOLD_MINE, id::WATCHTOWER], &[id::COPPER; 8], &[], &[]);
            let script = [card(id::GOLD_MINE), Choice::Mode(1), card(id::WATCHTOWER), mode];
            let g = stepped(g, &script);
            assert_eq!((g.count(at, id::GOLD), g.s.tokens[0].debt), (1, 4), "{mode:?}");
        }
    }

    /// A Forum discards a Tunnel, which shows itself for a Gold that a Watchtower trashes.
    #[test]
    fn a_forum_discards_a_tunnel() {
        use kit::*;
        let tunnel = card(id::TUNNEL);
        let mut g = Game::new(&["Watchtower", "Tunnel", "Forum"]);
        g.arrange(P0, &[id::FORUM, id::TUNNEL, id::ESTATE, id::WATCHTOWER], &[id::COPPER; 8], &[], &[]);
        let script = [card(id::FORUM), card(id::ESTATE), tunnel, tunnel, card(id::WATCHTOWER), Choice::Mode(0)];
        let g = stepped(g, &script);
        assert_eq!((g.count(Loc::Trash, id::GOLD), g.count(Loc::Discard(P0), id::TUNNEL)), (1, 1));
    }

    /// A card of a pile of two kinds is lost to a Watchtower when another card covers it on the
    /// deck or the discard pile is shuffled with it, as any card is, and the pile it came from
    /// shows the same order after as before. Under a card in the discard pile it is still found.
    #[test]
    fn a_covered_or_shuffled_card_of_a_split_pile_is_lost() {
        use crate::turn::{Drawing, GainTo, Step};
        use kit::*;
        let mut g = Game::new(&["Watchtower", "Settlers"]);
        g.arrange(P0, &[id::WATCHTOWER], &[id::COPPER; 6], &[id::COPPER; 2], &[]);
        g.action_phase();
        g.drain(id::SETTLERS, 4);
        let gain = |g: &Game, c, to| Step::Gain { player: P0, card: g.slot(c), to, own: true, bought: false };
        let tower = card(id::WATCHTOWER);
        let trashed = g.count(Loc::Trash, id::SETTLERS);
        for (to, lost) in [
            (
                GainTo::DeckTop,
                Some(Step::Gain {
                    player: P0,
                    card: g.slot(id::COPPER),
                    to: GainTo::DeckTop,
                    own: true,
                    bought: false,
                }),
            ),
            (GainTo::Discard, Some(Step::Draw { player: P0, left: 9, kind: Drawing::UpTo })),
            (GainTo::Discard, None),
        ] {
            let mut g = g;
            g.run_steps(&[gain(&g, id::SETTLERS, to)]);
            let pile = g.s.observe(P1).pile(id::SETTLERS);
            match lost {
                Some(st) => g.run_steps(&[st]),
                None => g.run_steps(&[gain(&g, id::COPPER, GainTo::Discard)]),
            }
            // The window of a covering card asks first.
            if g.asks().is_some_and(|a| a.2 == 1) && to == GainTo::DeckTop || lost.is_none() {
                g.step(Choice::Stop);
            }
            let asked = g.asks().is_some_and(|a| a.2 == 1) && g.legal().contains(&tower);
            assert_eq!(asked, lost.is_none(), "{to:?}: {:?}", g.legal());
            if lost.is_none() {
                g.step(tower);
                g.step(Choice::Mode(0));
                assert_eq!(g.count(Loc::Trash, id::SETTLERS), trashed + 1);
            }
            assert_eq!(g.s.observe(P1).pile(id::SETTLERS), pile, "the pile is as the gain left it");
        }
    }

    /// The Earth's Gift of a Bard gains a Crumbling Castle: its Silver comes beside the Boon's
    /// gain.
    #[test]
    fn a_castle_a_boon_gains_brings_one_silver() {
        use kit::*;
        let mut g = Game::new(&["Bard", "Humble Castle"]);
        g.drain(id::HUMBLE_CASTLE, 1);
        g.deal_boons([id::THE_EARTHS_GIFT, id::THE_SEAS_GIFT, id::THE_SUNS_GIFT]);
        g.arrange(P0, &[id::BARD, id::COPPER], &[id::COPPER; 12], &[], &[]);
        let script = [card(id::BARD), card(id::COPPER), card(id::CRUMBLING_CASTLE)];
        let s = choices_under_the_records(g, &script).1.s;
        assert_eq!(s.observe(P1).vp_tokens(P0), 1);
    }

    /// Toil plays a Highway in the Buy phase, where the Way of the Ox is asked before the Highway's
    /// instructions: the costs are lowered only once the Way is refused.
    #[test]
    fn the_highway_record_waits_for_a_way_asked_in_the_buy_phase() {
        use kit::*;
        for way in [card(id::WAY_OF_THE_OX), Choice::Stop] {
            let mut g = Game::traits(&["Highway"], &["Toil", "Way of the Ox"], &[]);
            g.arrange(P0, &[id::GOLD, id::HIGHWAY], &[id::COPPER; 8], &[], &[]);
            // The Action phase is stopped first: the Highway stays in hand for Toil.
            let script = [Choice::Stop, card(id::GOLD), card(id::TOIL), card(id::HIGHWAY), way];
            choices_under_the_records(g, &script);
        }
    }

    /// Desperation is bought once a turn, and the turn Outpost gives is another one.
    #[test]
    fn desperation_is_on_offer_again_in_an_outpost_turn() {
        use kit::*;
        let mut g = Game::traits(&["Outpost"], &["Desperation"], &[]);
        g.arrange(P0, &[id::OUTPOST], &[id::COPPER; 8], &[], &[]);
        let buy = [id::DESPERATION, id::CURSE];
        let script = [vec![id::OUTPOST], buy.to_vec(), buy.to_vec()].concat();
        let script: Vec<Choice> = script.into_iter().map(card).collect();
        choices_under_the_records(g, &script);
    }

    /// Each Menagerie Event bought under the records: they find nothing, and the Horses and Curses
    /// that left the Supply are those its text gains.
    #[test]
    fn the_records_agree_with_each_menagerie_event() {
        use kit::*;
        let gold = |n: usize| vec![id::GOLD; n];
        for (event, more, script, horses) in [
            (id::RIDE, vec![], vec![], 1),
            (id::STAMPEDE, vec![], vec![], 5),
            (id::BARGAIN, vec![], vec![id::SILVER], 1),
            // The Port's own gain is asked for before the other player's Horse.
            (id::BARGAIN, vec![], vec![id::PORT], 1),
            (id::ALLIANCE, vec![], vec![], 0),
            (id::TOIL, vec![id::SMITHY], vec![id::SMITHY], 0),
            (id::DEMAND, vec![], vec![id::SILVER], 1),
            (id::GAMBLE, vec![], vec![id::VILLAGE], 0),
            (id::DESPERATION, vec![], vec![id::CURSE], 0),
            (id::MARCH, vec![], vec![id::SMITHY], 0),
            (id::ENHANCE, vec![id::COPPER], vec![id::COPPER, id::MOAT], 0),
            // The last pile is the only answer left, taken without a decision.
            (id::POPULATE, vec![], vec![id::SMITHY, id::VILLAGE], 0),
        ] {
            let golds = usize::from(crate::ids::info(event).cost.map_or(0, |c| c.coins)).div_ceil(3);
            let third = if script.contains(&id::PORT) { "Port" } else { "Moat" };
            let mut g = Game::traits(&["Smithy", "Village", third], &[event.name()], &[]);
            let hand = [gold(golds), more].concat();
            g.arrange(P0, &hand, &[id::VILLAGE, id::COPPER, id::COPPER, id::COPPER], &[], &[id::SMITHY]);
            // With no Action in hand the game starts in the Buy phase.
            let stop = hand.contains(&id::SMITHY).then_some(Choice::Stop);
            let chosen = [gold(golds), vec![event], script].concat().into_iter().map(card);
            let script: Vec<Choice> = stop.into_iter().chain(chosen).collect();
            let had = g.s.slot_of(id::HORSE).map_or(0, |k| g.s.count(Loc::Supply, k));
            let (found, next_turn) = choices_under_the_records(g, &script);
            let left = next_turn.s.slot_of(id::HORSE).map_or(0, |k| next_turn.s.count(Loc::Supply, k));
            assert_eq!((found, had - left), (None, horses), "{}", event.name());
        }
    }

    /// A Horse whose play Enchantress replaces stays in play, with no Way in the game, and goes
    /// back when a Royal Carriage plays it again.
    #[test]
    fn a_horse_an_enchantress_kept_in_play_goes_back_when_played_again() {
        use kit::*;
        let k = Kingdom::from_names(&["Supplies", "Enchantress", "Royal Carriage"], &[]).expect("cards the loop runs");
        let mut g = kit::Game::of(k, Rules { auto_single: false }, 17);
        g.arrange(P1, &[id::HORSE], &[id::COPPER; 6], &[], &[]);
        g.to_mat(P1, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::ENCHANTRESS], &[id::COPPER; 6], &[], &[]);
        let had = g.count(Loc::Supply, id::HORSE);
        let script = [id::ENCHANTRESS, id::HORSE, id::ENCHANTRESS, id::ROYAL_CARRIAGE].map(card);
        let (found, _, end) = records_until(g, &script, 3);
        assert_eq!((found, end.count(Loc::Supply, id::HORSE) - had), (None, 1));
    }

    /// Desperation's two coins under the -1 coin token, and a Coffers spent at its question, with
    /// the token and without it: the records find nothing.
    #[test]
    fn the_records_count_the_coins_at_desperations_question() {
        use kit::*;
        let spend = Choice::SPEND_COFFERS;
        let (event, curse) = (card(id::DESPERATION), card(id::CURSE));
        for (marks, script) in [
            (crate::state::Tokens::MINUS_COIN, vec![event, curse]),
            (crate::state::Tokens::MINUS_COIN, vec![event, spend, curse]),
            (0, vec![event, spend, curse]),
        ] {
            let mut g = Game::traits(&["Smithy", "Village", "Moat", "Baker"], &["Desperation"], &[]);
            g.arrange(P0, &[id::ESTATE], &[id::COPPER; 6], &[], &[]);
            g.set_tokens(P0, 1, 0, marks);
            g.set_tokens(P1, 1, 0, 0);
            assert_eq!(choices_under_the_records(g, &script).0, None, "{marks} {script:?}");
        }
    }

    /// The same with the Coffers spent while a Watchtower asks about the Curse, before the two coins
    /// come: a -1 coin token takes one coin of the three.
    #[test]
    fn a_coffers_spent_in_the_window_of_desperations_curse_is_counted() {
        use kit::*;
        let tower = card(id::WATCHTOWER);
        for marks in [0, crate::state::Tokens::MINUS_COIN] {
            let mut g = Game::traits(&["Watchtower", "Baker"], &["Desperation"], &[]);
            g.arrange(P0, &[id::WATCHTOWER], &[id::COPPER; 6], &[], &[]);
            g.set_tokens(P0, 1, 0, marks);
            g.set_tokens(P1, 1, 0, 0);
            let script = [card(id::DESPERATION), card(id::CURSE), Choice::SPEND_COFFERS, tower, Choice::Mode(0)];
            assert_eq!(choices_under_the_records(g, &script).0, None, "{marks}");
        }
    }

    /// Vault's coins with a Coffers spent in the window of its Tunnel, under the -1 coin token.
    #[test]
    fn a_coffers_spent_before_the_coins_of_a_vault_takes_the_coin_token() {
        use kit::*;
        let mut g = Game::new(&["Vault", "Tunnel", "Baker"]);
        g.arrange(P0, &[id::VAULT, id::TUNNEL], &[id::COPPER; 8], &[], &[]);
        g.set_tokens(P0, 1, 0, crate::state::Tokens::MINUS_COIN);
        scene(g, &[card(id::VAULT), card(id::TUNNEL), Choice::SPEND_COFFERS]);
    }

    /// The last discard of a Storeroom asks for its Tunnel; in the step after the answer a Reckless Shop
    /// that played the Storeroom follows its instructions again, and gives its coin before it asks.
    #[test]
    fn a_shop_s_second_coin_is_not_one_of_the_storeroom_s_it_played() {
        use kit::*;
        let piles = ["Shop", "Storeroom", "Tunnel", "Village"];
        let mut g = Game::traits(&piles, &["Reckless"], &[("Reckless", "Shop")]);
        let hand = [id::SHOP, id::STOREROOM, id::ESTATE, id::TUNNEL, id::VILLAGE];
        g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[]);
        let script = [card(id::SHOP), card(id::STOREROOM), Choice::Stop, card(id::TUNNEL), Choice::Stop, Choice::Stop];
        let g = stepped(g, &script);
        assert_eq!((g.asks().map(|a| a.1), g.coins()), (Some(Asker::Card(id::SHOP)), 3));
    }

    /// A Border Village called for at the start of a turn brings a Den of Sin or a Ghost Town, which go
    /// to the hand, or a Village, which goes to the discard pile.
    #[test]
    fn a_card_a_border_village_brings_as_a_turn_starts_goes_where_its_text_puts_it() {
        use kit::*;
        for gained in [id::DEN_OF_SIN, id::GHOST_TOWN, id::VILLAGE] {
            let mut g = Game::new(&["Transmogrify", "Border Village", "Den of Sin", "Ghost Town", "Village", "Market"]);
            g.arrange(P1, &[id::MARKET, id::COPPER], &[id::COPPER; 6], &[], &[]);
            g.to_mat(P1, id::TRANSMOGRIFY);
            let script = [id::TRANSMOGRIFY, id::MARKET, id::BORDER_VILLAGE, gained].map(card);
            let left = held(&g.s, Loc::Supply, gained);
            assert_eq!(left - held(&scene_until(g, &script, 3), Loc::Supply, gained), 1, "{gained:?}");
        }
    }

    /// A Crumbling Castle that a Rope or an Amulet trashes as a turn starts brings a Silver to the
    /// discard pile, which the next Rope draws from an empty deck, whether or not a Tomb answers the
    /// trash too.
    #[test]
    fn a_castle_trashed_as_a_turn_starts_leaves_a_silver_to_draw() {
        use kit::*;
        let castle = card(id::CRUMBLING_CASTLE);
        let rope = vec![card(id::ROPE), card(id::ROPE), castle];
        let [coin, trash] = [0, 1].map(Choice::Mode);
        let amulet = vec![card(id::AMULET), coin, card(id::ROPE), card(id::AMULET), trash, castle];
        for (first, script) in [(id::ROPE, rope), (id::AMULET, amulet)] {
            for more in [&[][..], &["Tomb"]] {
                let k = Kingdom::from_names(&["Rope", "Amulet", "Humble Castle"], more).expect("a kingdom");
                let mut g = Game::of(k, Rules { auto_single: false }, 17);
                g.drain(id::HUMBLE_CASTLE, 1);
                g.arrange(P0, &[first, id::ROPE, id::CRUMBLING_CASTLE], &[], &[], &[]);
                let silvers = g.count(Loc::Supply, id::SILVER);
                let s = scene_until(g, &script, 4);
                assert_eq!(silvers - held(&s, Loc::Supply, id::SILVER), 1, "{first:?} {more:?}");
            }
        }
    }

    /// Rope draws and trashes a Curse as the turn starts, and Sewers the last card of the hand, which
    /// the run loop picks; with nothing to play or buy the turn ends in the same step.
    #[test]
    fn a_turn_that_ends_as_its_start_window_closes_counts_the_last_trash() {
        use kit::*;
        let k = Kingdom::from_names(&["Rope"], &["Sewers"]).expect("cards the loop runs");
        let mut g = Game::of(k, Rules { auto_single: true }, 17);
        g.own(P0, id::SEWERS);
        g.arrange(P0, &[id::ROPE], &[id::CURSE, id::ESTATE], &[], &[]);
        g.arrange(P1, &[id::COPPER], &[id::COPPER; 8], &[], &[]);
        let left = [id::COPPER, id::CURSE].map(|c| g.count(Loc::Supply, c));
        [id::COPPER, id::CURSE].into_iter().zip(left).for_each(|(c, n)| g.drain(c, n));
        let trash = held(&g.s, Loc::Trash, id::ESTATE);
        let script = [id::ROPE, id::CURSE, id::SEWERS].map(card);
        let s = scene_until(g, &script, 4);
        assert_eq!((held(&s, Loc::Trash, id::ESTATE) - trash, s.turn.number), (1, 4));
    }

    /// A possessed player's trashed Curse comes back to the discard pile as the turn ends, and the
    /// Caravan of that turn draws in the same step, after a shuffle that takes the Curse along.
    #[test]
    fn a_possessed_player_s_card_may_be_shuffled_in_the_step_that_returns_it() {
        use kit::*;
        let mut g = Game::new(&["Possession", "Caravan", "Chapel"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::CHAPEL, id::CARAVAN, id::CURSE], &[id::COPPER, id::ESTATE], &[], &[]);
        g.set_actions(1);
        let script = [id::POSSESSION, id::CARAVAN, id::CHAPEL, id::CURSE].map(card);
        let s = scene_until(g, &script, 3);
        assert_eq!(s.turn.number, 3);
    }

    /// A Farmland trashes a card that gains another when trashed, for its owner and as many as its text
    /// says; then Farmland gains one card, at two more. The records judge each of them.
    #[test]
    fn what_a_card_trashed_by_a_farmland_gains_is_judged() {
        use kit::*;
        let piles = ["Farmland", "Squire", "Catacombs", "Hunting Grounds", "Militia", "Witch", "Forge"];
        for (trashed, answer) in [
            (id::SQUIRE, card(id::MILITIA)),
            (id::CATACOMBS, card(id::SILVER)),
            (id::HUNTING_GROUNDS, Choice::Mode(0)),
            (id::HUNTING_GROUNDS, Choice::Mode(1)),
        ] {
            let mut g = Game::new(&piles);
            g.arrange(P0, &[id::GOLD, id::GOLD, trashed, id::ESTATE], &[id::COPPER; 8], &[], &[]);
            let gold = card(id::GOLD);
            scene(g, &[Choice::Stop, gold, gold, card(id::FARMLAND), card(trashed), answer]);
        }
    }

    /// A Haunted Castle a possessor gains brings no Gold: the turn is the other player's.
    #[test]
    fn a_haunted_castle_of_a_possessor_brings_no_gold() {
        use kit::*;
        let mut g = Game::new(&["Possession", "Humble Castle"]);
        [id::HUMBLE_CASTLE, id::CRUMBLING_CASTLE, id::SMALL_CASTLE].into_iter().for_each(|c| g.drain(c, 1));
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::GOLD, id::GOLD], &[id::COPPER; 8], &[], &[]);
        scene_until(g, &[id::POSSESSION, id::GOLD, id::GOLD, id::HAUNTED_CASTLE].map(card), 3);
    }

    /// Scrap trashes a Crumbling Castle, which brings one Silver, and picks others of its benefits.
    #[test]
    fn a_castle_scrap_trashes_brings_one_silver() {
        use kit::*;
        for more in [&[][..], &["Tomb"]] {
            let mut g = Game::traits(&["Scrap", "Humble Castle"], more, &[]);
            g.drain(id::HUMBLE_CASTLE, 1);
            g.arrange(P0, &[id::SCRAP, id::CRUMBLING_CASTLE, id::ESTATE], &[id::COPPER; 8], &[], &[]);
            let picks = [0, 1, 2, 3].map(Choice::Mode);
            scene(g, &[&[card(id::SCRAP), card(id::CRUMBLING_CASTLE)][..], &picks].concat());
        }
    }

    /// The War of a Cursed Village a Remake gains turns up no card to trash, or one; the Duchy the
    /// Remake trashes next, unasked, is its own in both.
    #[test]
    fn a_card_trashed_after_a_war_that_found_none_is_not_the_war_s() {
        use kit::*;
        for (deck, trashed) in [(id::COPPER, 2), (id::SILVER, 3)] {
            let mut g = Game::with(&["Remake", "Militia", "Cursed Village"], Rules { auto_single: true }, 17);
            g.set_hexes(&[id::WAR]);
            g.arrange(P0, &[id::REMAKE, id::MILITIA, id::DUCHY], &[deck; 4], &[], &[]);
            let had = g.size(Loc::Trash);
            let s = scene(g, &[id::REMAKE, id::MILITIA, id::CURSED_VILLAGE].map(card));
            assert_eq!(s.size(Loc::Trash) - had, trashed, "{deck:?}");
        }
    }

    /// The Locusts of a Cursed Village ask for a card while they are followed: the Hex is in neither pile.
    #[test]
    fn a_hex_that_asks_is_not_put_back_yet() {
        use kit::*;
        let mut g = Game::new(&["Cursed Village"]);
        g.set_hexes(&[id::LOCUSTS]);
        g.arrange(P0, &[id::GOLD, id::GOLD], &[id::GOLD; 8], &[], &[]);
        scene(g, &[id::GOLD, id::GOLD, id::CURSED_VILLAGE, id::COPPER].map(card));
    }

    /// Way of the Mole found fewer cards than it draws. What its discard brought can come on top; a hand
    /// smaller than what there was is wrong, also with nothing left to draw.
    #[test]
    fn a_hand_smaller_than_the_cards_there_were_is_no_way_of_the_mole() {
        use kit::*;
        let says = |n: u16, held: usize| {
            let mut g = Game::new(&[]);
            g.arrange(P0, &vec![id::COPPER; held], &[], &[], &[]);
            let d = g.s.decision().expect("a decision");
            let mut has = super::WayRecord::now(&g.s, P0, None);
            has[2] = n;
            let (way, turn) = (id::WAY_OF_THE_MOLE, g.s.turn.number);
            let due = super::WayDue { way, player: P0, turn, has, mate: false, short: Some(3), outer: [0; 2] };
            let mut r = super::WayRecord { due: Some(due), ..Default::default() };
            r.see(&g.s, d, Choice::Stop);
            r.wrong.is_some()
        };
        assert_eq!(
            [(1, 1), (1, 2), (1, 3), (2, 1), (2, 0)].map(|(n, held)| says(n, held)),
            [false, false, false, true, true]
        );
    }

    /// A gained Inn that a Watchtower puts on the deck is shuffled into it: the deck has one card more.
    #[test]
    fn an_inn_that_never_reached_the_deck_is_not_taken_for_a_shuffled_one() {
        use kit::*;
        let mut g = Game::new(&["Watchtower", "Inn", "Craftsman"]);
        // The Copper keeps the turn open.
        g.arrange(P0, &[id::CRAFTSMAN, id::WATCHTOWER, id::COPPER], &[], &[id::COPPER; 6], &[]);
        g.action_phase();
        [id::CRAFTSMAN, id::INN, id::WATCHTOWER].into_iter().for_each(|c| g.step(card(c)));
        let (asks, d) = (g.s, g.s.decision().expect("Watchtower asks where"));
        g.step(Choice::Mode(1));
        let put = Entry::Moved { player: P0, verb: Verb::TakeMoved, count: 1, cards: vec![id::INN], top: None };
        let says = |after: &State| {
            let mut r = MovedRecord::of(&asks).expect("a game with the cards");
            r.gained[0].push((id::INN, true));
            r.see(&asks, d, Choice::Mode(1));
            r.differs(&asks, after, d, &[vec![put.clone()], Vec::new()])
        };
        assert_eq!(says(&g.s), None);
        assert!(says(&asks).expect("the Inn stayed").contains("not put on the deck"));
    }

    /// Under two Highways a Farmland gained by an Inventor trashes a Duchy: no card costs exactly 5. The
    /// Inventor's own cut, after that, brings the Province there.
    #[test]
    fn a_farmland_is_judged_before_the_cut_of_the_inventor_that_gained_it() {
        use kit::*;
        let mut g = Game::new(&["Highway", "Inventor", "Farmland"]);
        g.arrange(P0, &[id::HIGHWAY, id::HIGHWAY, id::INVENTOR, id::DUCHY], &[id::COPPER; 8], &[], &[]);
        let s = scene(g, &[id::HIGHWAY, id::HIGHWAY, id::INVENTOR, id::FARMLAND, id::DUCHY].map(card));
        assert_eq!(held(&s, Loc::Supply, id::PROVINCE), 8);
    }

    /// Cards of two units in one step, each game played by hand first: the records find nothing, and
    /// the Supply lost and the trash took what the rules say.
    #[test]
    fn the_records_agree_where_the_cards_of_two_units_meet() {
        use kit::*;
        struct Meets {
            piles: &'static [&'static str],
            landscapes: &'static [&'static str],
            hand: &'static [CardId],
            script: Vec<Choice>,
            /// What left the Supply, and how many cards were trashed.
            gone: &'static [(CardId, u8)],
            trashed: u16,
            tokens: i16,
        }
        let cards = |c: &[CardId]| c.iter().copied().map(card).collect::<Vec<_>>();
        let buys = |c: &[CardId]| [vec![Choice::Stop], cards(c)].concat();
        let games = [
            // Altar's trash fires a Squire, then its gain fires a Port.
            Meets {
                piles: &["Altar", "Squire", "Militia", "Witch", "Port"],
                landscapes: &[],
                hand: &[id::ALTAR, id::SQUIRE, id::ESTATE],
                script: cards(&[id::ALTAR, id::SQUIRE, id::MILITIA, id::PORT]),
                gone: &[(id::MILITIA, 1), (id::PORT, 2)],
                trashed: 1,
                tokens: 0,
            },
            // A Highway takes a Gold to five, as much as Altar gives.
            Meets {
                piles: &["Altar", "Highway"],
                landscapes: &[],
                hand: &[id::HIGHWAY, id::ALTAR, id::ESTATE, id::ESTATE],
                script: cards(&[id::HIGHWAY, id::ALTAR, id::ESTATE, id::GOLD]),
                gone: &[(id::GOLD, 1)],
                trashed: 1,
                tokens: 0,
            },
            // Groom's Horse for an Action comes after the Port's own gain.
            Meets {
                piles: &["Groom", "Port"],
                landscapes: &[],
                hand: &[id::GROOM, id::ESTATE],
                script: cards(&[id::GROOM, id::PORT]),
                gone: &[(id::PORT, 2), (id::HORSE, 1)],
                trashed: 0,
                tokens: 0,
            },
            // Sacrifice's token for a Victory card beside Tomb's, and one of Tomb's for a Squire.
            Meets {
                piles: &["Sacrifice", "Squire", "Militia", "Witch", "Village"],
                landscapes: &["Tomb"],
                hand: &[id::VILLAGE, id::SACRIFICE, id::SACRIFICE, id::SQUIRE, id::ESTATE],
                script: cards(&[id::VILLAGE, id::SACRIFICE, id::SQUIRE, id::MILITIA, id::SACRIFICE, id::ESTATE]),
                gone: &[(id::MILITIA, 1)],
                trashed: 2,
                tokens: 4,
            },
            // Trade trashes a Rats and a Squire, and its Silvers follow both.
            Meets {
                piles: &["Rats", "Squire", "Militia", "Witch"],
                landscapes: &["Trade", "Tomb"],
                hand: &[id::GOLD, id::GOLD, id::RATS, id::SQUIRE],
                script: buys(&[id::GOLD, id::GOLD, id::TRADE, id::RATS, id::SQUIRE, id::MILITIA]),
                gone: &[(id::MILITIA, 1), (id::SILVER, 2)],
                trashed: 2,
                tokens: 2,
            },
            // Ritual's tokens for the cost of a Catacombs, which gains a cheaper card, and Tomb's.
            Meets {
                piles: &["Catacombs"],
                landscapes: &["Ritual", "Tomb"],
                hand: &[id::GOLD, id::GOLD, id::CATACOMBS],
                script: buys(&[id::GOLD, id::GOLD, id::RITUAL, id::CATACOMBS, id::SILVER]),
                gone: &[(id::CURSE, 1), (id::SILVER, 1)],
                trashed: 1,
                tokens: 6,
            },
            // Advance trashes a Squire and gains a Port.
            Meets {
                piles: &["Squire", "Militia", "Witch", "Port"],
                landscapes: &["Advance"],
                hand: &[id::SQUIRE, id::ESTATE],
                script: buys(&[id::ADVANCE, id::SQUIRE, id::MILITIA, id::PORT]),
                gone: &[(id::MILITIA, 1), (id::PORT, 2)],
                trashed: 1,
                tokens: 0,
            },
            Meets {
                piles: &["Port"],
                landscapes: &["Banquet"],
                hand: &[id::SILVER, id::SILVER],
                script: cards(&[id::SILVER, id::SILVER, id::BANQUET, id::PORT]),
                gone: &[(id::COPPER, 2), (id::PORT, 2)],
                trashed: 0,
                tokens: 0,
            },
            // Count's whole hand is in the trash before the Squire and the Rats of it act.
            Meets {
                piles: &["Count", "Squire", "Militia", "Witch", "Rats"],
                landscapes: &["Tomb"],
                hand: &[id::COUNT, id::SQUIRE, id::RATS, id::ESTATE, id::ESTATE],
                script: vec![card(id::COUNT), Choice::Mode(2), Choice::Mode(1), card(id::MILITIA)],
                gone: &[(id::COPPER, 1), (id::MILITIA, 1)],
                trashed: 4,
                tokens: 4,
            },
            // First Mate plays both Foragers: one Treasure in the trash, then two.
            Meets {
                piles: &["First Mate", "Forager"],
                landscapes: &[],
                hand: &[id::FIRST_MATE, id::FORAGER, id::FORAGER, id::COPPER, id::SILVER],
                script: cards(&[id::FIRST_MATE, id::FORAGER, id::COPPER, id::FORAGER, id::SILVER]),
                gone: &[],
                trashed: 2,
                tokens: 0,
            },
            // A Market Square answers Forager's trash; Crucible then trashes a Rats.
            Meets {
                piles: &["Forager", "Market Square", "Crucible", "Rats"],
                landscapes: &[],
                hand: &[id::FORAGER, id::ESTATE, id::MARKET_SQUARE, id::CRUCIBLE, id::RATS],
                script: vec![
                    card(id::FORAGER),
                    card(id::ESTATE),
                    card(id::MARKET_SQUARE),
                    Choice::Stop,
                    card(id::CRUCIBLE),
                    card(id::RATS),
                ],
                gone: &[(id::GOLD, 1)],
                trashed: 2,
                tokens: 0,
            },
            // Five cards that show the top of a deck: Magpie finds a Victory card there and gains one,
            // and Chariot Race shows the Estate under it against a Copper.
            Meets {
                piles: &["Magpie", "Chariot Race", "Ironmonger", "Vagrant", "Wandering Minstrel"],
                landscapes: &[],
                hand: &[id::MAGPIE, id::CHARIOT_RACE, id::IRONMONGER, id::VAGRANT, id::WANDERING_MINSTREL],
                script: cards(&[id::MAGPIE, id::CHARIOT_RACE, id::IRONMONGER, id::VAGRANT, id::WANDERING_MINSTREL]),
                gone: &[(id::MAGPIE, 1)],
                trashed: 0,
                tokens: 1,
            },
            // Forge's set is in the trash before the Squire and the Rats of it act, and the Gold costs
            // their sum.
            Meets {
                piles: &["Forge", "Squire", "Militia", "Witch", "Rats"],
                landscapes: &["Tomb"],
                hand: &[id::FORGE, id::SQUIRE, id::RATS, id::ESTATE],
                script: cards(&[id::FORGE, id::SQUIRE, id::RATS, id::MILITIA, id::GOLD]),
                gone: &[(id::MILITIA, 1), (id::GOLD, 1)],
                trashed: 2,
                tokens: 2,
            },
            // Three plays of a Forager by King's Court.
            Meets {
                piles: &["King's Court", "Forager"],
                landscapes: &[],
                hand: &[id::KINGS_COURT, id::FORAGER, id::COPPER, id::SILVER, id::ESTATE],
                script: cards(&[id::KINGS_COURT, id::FORAGER, id::COPPER, id::SILVER, id::ESTATE]),
                gone: &[],
                trashed: 3,
                tokens: 0,
            },
            // Bishop's tokens for its play and for half the cost of a Catacombs, and Tomb's.
            Meets {
                piles: &["Bishop", "Catacombs"],
                landscapes: &["Tomb"],
                hand: &[id::BISHOP, id::CATACOMBS, id::ESTATE],
                script: cards(&[id::BISHOP, id::CATACOMBS, id::SILVER]),
                gone: &[(id::SILVER, 1)],
                trashed: 1,
                tokens: 4,
            },
            // Expand gains a Port for a Squire.
            Meets {
                piles: &["Expand", "Squire", "Militia", "Witch", "Port"],
                landscapes: &[],
                hand: &[id::EXPAND, id::SQUIRE, id::ESTATE],
                script: cards(&[id::EXPAND, id::SQUIRE, id::MILITIA, id::PORT]),
                gone: &[(id::MILITIA, 1), (id::PORT, 2)],
                trashed: 1,
                tokens: 0,
            },
            // Anvil gains a Port in the Treasure phase.
            Meets {
                piles: &["Anvil", "Port"],
                landscapes: &[],
                hand: &[id::ANVIL, id::COPPER, id::ESTATE],
                script: buys(&[id::ANVIL, id::COPPER, id::PORT]),
                gone: &[(id::PORT, 2)],
                trashed: 0,
                tokens: 0,
            },
            // Three Grooms, each with a Port, the Port's own gain and a Horse.
            Meets {
                piles: &["King's Court", "Groom", "Port"],
                landscapes: &[],
                hand: &[id::KINGS_COURT, id::GROOM, id::ESTATE],
                script: cards(&[
                    id::KINGS_COURT,
                    id::GROOM,
                    id::PORT,
                    id::PORT,
                    id::PORT,
                    id::PORT,
                    id::PORT,
                    id::PORT,
                ]),
                gone: &[(id::PORT, 6), (id::HORSE, 3)],
                trashed: 0,
                tokens: 0,
            },
            // King's Cache plays a Bank three times.
            Meets {
                piles: &["King's Cache", "Bank"],
                landscapes: &[],
                hand: &[id::KINGS_CACHE, id::BANK, id::COPPER],
                script: buys(&[id::KINGS_CACHE, id::BANK]),
                gone: &[],
                trashed: 0,
                tokens: 0,
            },
            // First Mate plays two Monuments.
            Meets {
                piles: &["First Mate", "Monument"],
                landscapes: &[],
                hand: &[id::FIRST_MATE, id::MONUMENT, id::MONUMENT, id::ESTATE],
                script: cards(&[id::FIRST_MATE, id::MONUMENT, id::MONUMENT]),
                gone: &[],
                trashed: 0,
                tokens: 2,
            },
            // Three plays of a Sacrifice, each with a Victory card.
            Meets {
                piles: &["King's Court", "Sacrifice"],
                landscapes: &[],
                hand: &[id::KINGS_COURT, id::SACRIFICE, id::ESTATE, id::ESTATE, id::ESTATE],
                script: cards(&[id::KINGS_COURT, id::SACRIFICE, id::ESTATE, id::ESTATE, id::ESTATE]),
                gone: &[],
                trashed: 3,
                tokens: 6,
            },
            // City Quarter counts the Actions held at each of its three plays.
            Meets {
                piles: &["King's Court", "City Quarter", "Village"],
                landscapes: &[],
                hand: &[id::KINGS_COURT, id::CITY_QUARTER, id::VILLAGE, id::ESTATE],
                script: cards(&[id::KINGS_COURT, id::CITY_QUARTER]),
                gone: &[],
                trashed: 0,
                tokens: 0,
            },
            // Three plays of a Highway take a Gold to three coins, as much as Expand gives for nothing.
            Meets {
                piles: &["King's Court", "Highway", "Expand"],
                landscapes: &[],
                hand: &[id::KINGS_COURT, id::HIGHWAY, id::EXPAND, id::ESTATE],
                script: cards(&[id::KINGS_COURT, id::HIGHWAY, id::EXPAND, id::ESTATE, id::GOLD]),
                gone: &[(id::GOLD, 1)],
                trashed: 1,
                tokens: 0,
            },
            // King's Cache plays a second Horn of Plenty, which trashes itself once in its three plays.
            Meets {
                piles: &["King's Cache", "Horn of Plenty"],
                landscapes: &["Tomb"],
                hand: &[id::COPPER, id::HORN_OF_PLENTY, id::KINGS_CACHE, id::HORN_OF_PLENTY],
                script: buys(&[
                    id::COPPER,
                    id::HORN_OF_PLENTY,
                    id::ESTATE,
                    id::KINGS_CACHE,
                    id::HORN_OF_PLENTY,
                    id::ESTATE,
                    id::COPPER,
                    id::COPPER,
                ]),
                gone: &[(id::ESTATE, 2), (id::COPPER, 2)],
                trashed: 2,
                tokens: 2,
            },
            // Remake gains a Port for a Silver, then a card for a Squire that gained one itself.
            Meets {
                piles: &["Remake", "Port", "Squire", "Militia", "Witch"],
                landscapes: &[],
                hand: &[id::REMAKE, id::SILVER, id::SQUIRE, id::ESTATE],
                script: cards(&[id::REMAKE, id::SILVER, id::PORT, id::PORT, id::SQUIRE, id::MILITIA, id::SILVER]),
                gone: &[(id::PORT, 2), (id::MILITIA, 1), (id::SILVER, 1)],
                trashed: 2,
                tokens: 0,
            },
            // Shop plays a King's Court, which plays a Menagerie three times.
            Meets {
                piles: &["Shop", "King's Court", "Menagerie"],
                landscapes: &[],
                hand: &[id::SHOP, id::KINGS_COURT, id::MENAGERIE, id::COPPER],
                script: cards(&[id::SHOP, id::KINGS_COURT, id::MENAGERIE]),
                gone: &[],
                trashed: 0,
                tokens: 0,
            },
            // First Mate plays a Menagerie and then draws up to six cards.
            Meets {
                piles: &["First Mate", "Menagerie"],
                landscapes: &[],
                hand: &[id::FIRST_MATE, id::MENAGERIE, id::COPPER, id::COPPER],
                script: cards(&[id::FIRST_MATE, id::MENAGERIE]),
                gone: &[],
                trashed: 0,
                tokens: 0,
            },
            // Three plays of a Soothsayer.
            Meets {
                piles: &["King's Court", "Soothsayer"],
                landscapes: &[],
                hand: &[id::KINGS_COURT, id::SOOTHSAYER, id::ESTATE],
                script: cards(&[id::KINGS_COURT, id::SOOTHSAYER]),
                gone: &[(id::GOLD, 3), (id::CURSE, 3)],
                trashed: 0,
                tokens: 0,
            },
        ];
        for m in games {
            let k = Kingdom::from_names(m.piles, m.landscapes).expect("a kingdom setup accepts");
            let mut g = Game::of(k, Rules { auto_single: false }, 17);
            g.arrange(P0, m.hand, &[id::ESTATE, id::ESTATE], &[id::COPPER; 12], &[]);
            let start = g;
            let (found, after) = choices_under_the_records(g, &m.script);
            assert_eq!(found, None, "{:?} {:?}", m.piles, m.landscapes);
            let left = |g: &Game, at: Loc| -> Vec<(CardId, i32)> {
                g.s.kinds.slots().map(|k| (g.s.id(k), i32::from(g.s.count(at, k)))).collect()
            };
            let mut gone: Vec<(CardId, u8)> = left(&start, Loc::Supply)
                .iter()
                .zip(left(&after, Loc::Supply))
                .filter(|(a, b)| a.1 != b.1)
                .map(|(a, b)| (a.0, (a.1 - b.1) as u8))
                .collect();
            let mut want = m.gone.to_vec();
            gone.sort();
            want.sort();
            assert_eq!(gone, want, "{:?} {:?}", m.piles, m.landscapes);
            let trashed = after.size(Loc::Trash) - start.size(Loc::Trash);
            assert_eq!((trashed, after.s.tokens[0].vp), (m.trashed, m.tokens), "{:?} {:?}", m.piles, m.landscapes);
        }
    }

    /// Every Action of the Empires, Dark Ages, Prosperity, Cornucopia and Guilds units played by each plain Way, alone and by a
    /// Throne Room, and those that Way of the Mouse can hold played in the place of a Highway.
    #[test]
    fn the_records_agree_on_the_newer_cards_played_by_a_way() {
        use kit::*;
        for name in super::EMPIRES.iter().chain(&super::DARK_AGES).chain(&super::PROSPERITY).chain(&super::CORNUCOPIA) {
            let c = CardId::by_name(name).expect("a card");
            if !info(c).types.has(Types::ACTION) {
                continue;
            }
            by_each_plain_way(name, false);
            by_each_plain_way(name, true);
            if matches!(info(c).cost.map(|x| x.coins), Some(2 | 3)) {
                let mut g = Game::mouse(&["Highway", "Village"], name, Rules::default(), 17);
                g.arrange(P0, &[id::HIGHWAY, id::ESTATE, id::SILVER, id::VILLAGE], &[id::COPPER; 12], &[], &[]);
                assert_eq!(under_the_records(g, &[id::HIGHWAY, id::WAY_OF_THE_MOUSE].map(Some)).0, None, "{name}");
            }
        }
    }

    /// The Throne Rooms and Enlarges in play as turn 2 started, after a Throne Room played an
    /// Enlarge by Way of the Mouse, whose Vassal found a second one.
    fn throned_enlarge_by_the_mouse(script: &[Option<CardId>]) -> (Option<String>, [u8; 2]) {
        use kit::*;
        let rules = Rules { auto_single: false };
        let mut g = Game::mouse(&["Throne Room", "Enlarge"], "Vassal", rules, 17);
        let top = [id::ENLARGE, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P0, &[id::THRONE_ROOM, id::ENLARGE, id::ESTATE, id::ESTATE], &top, &[], &[]);
        let (found, g) = under_the_records(g, script);
        (found, [id::THRONE_ROOM, id::ENLARGE].map(|c| g.count(Loc::InPlay(P0), c)))
    }

    /// A Throne Room plays an Enlarge by Way of the Mouse both times, and the Mouse's Vassal
    /// plays a second Enlarge: that play is not the Throne Room's, which is discarded (PL p.3).
    /// Followed the second time, the Throne Room's Enlarge owes an effect and keeps it.
    #[test]
    fn the_owed_record_keeps_a_throne_room_only_for_its_own_plays() {
        let [tr, e, m] = [id::THRONE_ROOM, id::ENLARGE, id::WAY_OF_THE_MOUSE].map(Some);
        let both = [tr, e, m, e, None, m];
        assert_eq!(throned_enlarge_by_the_mouse(&both), (None, [0, 1]));
        let first = [tr, e, m, e, None, None];
        assert_eq!(throned_enlarge_by_the_mouse(&first), (None, [1, 2]));
    }

    /// `card` played by each plain Way in turn, by a Throne Room when `throned`: the records find
    /// nothing, and at the start of turn 2 neither card is in play or on the Tavern mat, for a
    /// play by a Way does nothing of its own (MN p.12).
    fn by_each_plain_way(name: &str, throned: bool) {
        use kit::*;
        let c = CardId::by_name(name).expect("a card");
        for way in super::PLAIN_WAYS {
            let w = CardId::by_name(way).expect("a Way");
            let piles = [name, "Throne Room"];
            let piles = if throned { &piles[..] } else { &piles[..1] };
            let k = match Kingdom::from_names(piles, &[way]) {
                // Refused beside a Duration card that a Throne Room can play again.
                Err(crate::setup::SetupError::Way { .. })
                    if throned && ["Way of the Butterfly", "Way of the Horse"].contains(&way) =>
                {
                    continue
                }
                k => k.expect("a kingdom with the Way"),
            };
            let mut g = Game::of(k, Rules { auto_single: false }, 17);
            let hand = [if throned { id::THRONE_ROOM } else { id::ESTATE }, c, id::ESTATE, id::SILVER];
            g.arrange(P0, &hand, &[id::COPPER; 20], &[], &[]);
            let (c, w) = (Some(c), Some(w));
            let script = [Some(id::THRONE_ROOM), c, w, w];
            let (found, g) = under_the_records(g, if throned { &script } else { &script[1..3] });
            assert_eq!(found, None, "{name} by {way}");
            let held = |at: Loc| {
                let throne = if throned { g.count(at, id::THRONE_ROOM) } else { 0 };
                g.count(at, c.expect("a card")) + throne
            };
            assert_eq!((held(Loc::InPlay(P0)), held(Loc::Tavern(P0))), (0, 0), "{name} by {way}");
        }
    }

    /// First Mate draws up to six in the step of the last play it makes, which the Way's count
    /// does not see; the Way itself is still counted.
    #[test]
    fn the_way_record_allows_the_cards_first_mate_draws_up_to() {
        use kit::*;
        for way in ["Way of the Squirrel", "Way of the Mole"] {
            let w = CardId::by_name(way).expect("a Way");
            let k = Kingdom::from_names(&["First Mate", "Village"], &[way]).expect("a kingdom with the Way");
            let mut g = Game::of(k, Rules::default(), 17);
            let hand = [id::FIRST_MATE, id::VILLAGE, id::ESTATE, id::SILVER];
            g.arrange(P0, &hand, &[id::COPPER; 20], &[], &[]);
            let script = [Some(id::FIRST_MATE), None, Some(id::VILLAGE), Some(w)];
            assert_eq!(under_the_records(g, &script).0, None, "{way}");
        }
    }

    /// Way of the Mole finds nothing to draw but the Tunnel it discards and the Gold that brings,
    /// and draws both.
    #[test]
    fn the_way_record_allows_what_the_mole_s_discard_brings_to_draw() {
        use kit::*;
        let k = Kingdom::from_names(&["Village", "Tunnel"], &["Way of the Mole"]).expect("a kingdom with the Way");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::VILLAGE, id::TUNNEL], &[], &[], &[]);
        let script = [Some(id::VILLAGE), Some(id::WAY_OF_THE_MOLE), Some(id::TUNNEL)];
        let (found, then) = under_the_records(g, &script);
        assert_eq!((found, held(&then.s, Loc::Hand(P0), id::GOLD)), (None, 1));
    }

    /// A Watchtower puts a gained Inn onto the deck, and the Inn then shuffles the deck with
    /// nothing of the discard pile to show (Q-0193): no player knows the top card after that step.
    #[test]
    fn an_inn_put_on_the_deck_is_shuffled_in_the_same_step() {
        use kit::*;
        let mut g = Game::new(&["Watchtower", "Inn", "Craftsman"]);
        // The Copper keeps the turn open: the step of the Watchtower's answer ends with the Inn's.
        g.arrange(P0, &[id::CRAFTSMAN, id::WATCHTOWER, id::COPPER], &[id::COPPER; 8], &[], &[]);
        let script = [card(id::CRAFTSMAN), card(id::INN), card(id::WATCHTOWER), Choice::Mode(1)];
        let s = scene(g, &script);
        assert_eq!(held(&s, Loc::Discard(P0), id::INN), 0);
    }

    /// A Way's gift read at Clean-up's choice: the next hand has replaced the one the Way left,
    /// so only the hand may differ.
    #[test]
    fn the_way_record_reads_no_hand_after_clean_up() {
        use kit::*;
        let g = Game::new(&[]);
        let d = g.s.decision().expect("a decision");
        let has = super::WayRecord::now(&g.s, P0, None);
        let wrong = |phase, part: usize| {
            let mut s = g.s;
            s.turn.phase = phase;
            let (way, turn, mut left) = (id::WAY_OF_THE_SQUIRREL, s.turn.number, has);
            left[part] += 1;
            let due = super::WayDue { way, player: P0, turn, has: left, mate: false, short: None, outer: [0; 2] };
            let mut r = super::WayRecord { due: Some(due), ..Default::default() };
            r.see(&s, d, Choice::Stop);
            r.wrong.is_some()
        };
        let caught = |phase| [0, 1, 2, 3, 4].map(|part| wrong(phase, part));
        assert_eq!(caught(Phase::Night), [true; 5]);
        assert_eq!(caught(Phase::Cleanup), [true, true, false, true, true]);
    }

    #[test]
    fn the_records_expect_nothing_of_a_plunder_duration_played_by_a_plain_way() {
        by_each_plain_way("Enlarge", false);
        by_each_plain_way("Longship", false);
    }

    #[test]
    fn the_records_expect_nothing_of_an_adventures_duration_played_by_a_plain_way() {
        by_each_plain_way("Dungeon", false);
        by_each_plain_way("Amulet", false);
    }

    #[test]
    fn the_turn_s_costs_are_not_lowered_by_a_highway_played_by_a_plain_way() {
        by_each_plain_way("Highway", false);
        by_each_plain_way("Highway", true);
    }

    #[test]
    fn a_throne_room_is_not_kept_for_a_duration_played_by_a_plain_way() {
        by_each_plain_way("Enlarge", true);
        by_each_plain_way("Dungeon", true);
    }

    /// The Reserves, which move to the Tavern mat when followed, and the cards whose counts the
    /// records recompute.
    #[test]
    fn the_records_expect_nothing_of_a_reserve_or_a_counted_card_played_by_a_plain_way() {
        for card in ["Distant Lands", "Guide", "Transmogrify", "First Mate", "Swamp Shacks", "Maroon", "Miser"] {
            by_each_plain_way(card, false);
        }
    }

    /// The same game with the pick noted under a Throne Room, which is not in play: the start of
    /// the next turn reports the missing host.
    #[test]
    fn the_owed_record_reports_a_host_gone_from_play() {
        use kit::*;
        let mut g = Game::with(&["King's Cache", "Rope"], Rules { auto_single: false }, 17);
        g.arrange(Player::P0, &[id::KINGS_CACHE, id::ROPE], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        let most = usize::MAX;
        let mut game = super::Game { failure: None, ..super::Game::of(&g.s, (most, most, most), CHECKS) };
        let mut steps = Steps::measuring();
        let mut picked = 0;
        while game.failure.is_none() && g.s.turn.number < 3 {
            let next = [id::KINGS_CACHE, id::ROPE].get(picked).map(|&c| Choice::Card(c));
            let legal = g.legal();
            let c = next.filter(|c| legal.contains(c));
            picked += usize::from(c.is_some());
            let c = c.unwrap_or(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
            game.step(&mut g.s, c, &mut g.rng, &mut steps);
            game.owed.kept.iter_mut().for_each(|k| k.by = id::THRONE_ROOM);
        }
        let found = game.failure.map(|f| f.1).unwrap_or_default();
        assert!(found.contains("0 Throne Room in play, 1 keeping a Rope"), "{found:?}");
    }

    /// The counts and the allowed gains of `CountRecord`, each against a step that is right and
    /// against one that is wrong: a coin too many, and a gain the card may not make.
    #[test]
    fn the_count_record_reports_a_wrong_count_and_a_wrong_gain() {
        use kit::*;
        let differs = |before: &State, after: &State, g: &Game, c: CardId| {
            let d = g.s.decision().expect("a decision");
            CountRecord::default().differs(before, after, d, Choice::Card(c), &[], 0)
        };
        let mut g = Game::new(&["Crucible", "Silver Mine"]);
        g.arrange(P0, &[id::CRUCIBLE, id::DUCHY, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.until(P0, Phase::Treasure);
        g.play(id::CRUCIBLE);
        let asked = g;
        let mut done = g;
        done.step(Choice::Card(id::DUCHY));
        assert_eq!(differs(&asked.s, &done.s, &asked, id::DUCHY), None);
        done.s.turn.coins += 1;
        let found = differs(&asked.s, &done.s, &asked, id::DUCHY);
        assert_eq!(found.as_deref(), Some("Crucible's coins: 6, 5 by the count"));

        let mut g = Game::new(&["Crucible", "Silver Mine"]);
        g.arrange(P0, &[id::SILVER_MINE], &[id::COPPER; 12], &[], &[]);
        g.until(P0, Phase::Treasure);
        g.play(id::SILVER_MINE);
        assert_eq!(differs(&g.s, &g.s, &g, id::SILVER), None);
        let found = differs(&g.s, &g.s, &g, id::GOLD);
        assert_eq!(found.as_deref(), Some("Silver Mine gained Gold, which it may not"));
    }

    /// Game 52196 of `selfcheck 100000 2000 440101 1000 44`, reduced: a Market Square answers the
    /// trash of a Ratcatcher called at the turn's start, and the rest of the turn has no question (no
    /// Treasure, and Debt), so the next turn starts in the same step. The opening hand is compared with
    /// that Market Square gone.
    #[test]
    fn a_market_square_in_the_start_of_turn_window_leaves_the_opening_hand() {
        use kit::{card, P0, P1};
        let mut g = kit::Game::new(&["Ratcatcher", "Market Square"]);
        g.to_mat(P1, id::RATCATCHER);
        g.arrange(P0, &[id::COPPER; 5], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[id::COPPER, id::MARKET_SQUARE, id::ESTATE, id::ESTATE], &[id::COPPER; 9], &[], &[]);
        g.set_debt(P1, 3);
        let most = usize::MAX;
        let mut game = Game { failure: None, ..Game::of(&g.s, (most, most, most), CHECKS) };
        let mut steps = Steps::measuring();
        let mut turns = vec![];
        for _ in 0..12 {
            let legal = g.legal();
            let wanted = [id::RATCATCHER, id::COPPER, id::MARKET_SQUARE].map(card);
            let start = g.s.turn.phase == Phase::Start;
            let c = wanted.into_iter().find(|c| start && legal.contains(c));
            let c = c.unwrap_or(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
            let square = c == wanted[2];
            game.step(&mut g.s, c, &mut g.rng, &mut steps);
            assert_eq!(game.failure, None);
            if square {
                turns.push(g.s.turn.number);
                break;
            }
        }
        assert_eq!(turns, [3], "the answer ended P1's turn");
        assert_eq!(g.count(Loc::Discard(P1), id::GOLD), 1);
    }

    /// The record of trashed cards against the end of a game: a token missing, one too many, one
    /// with the other player, one without Tomb, and a card missing from the trash each differ.
    #[test]
    fn the_trash_record_reports_a_wrong_token_and_a_wrong_trash() {
        use kit::*;
        let hand = [id::CHAPEL, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE];
        for tomb in [true, false] {
            let mut g = Game::traits(&["Chapel"], if tomb { &["Tomb"] } else { &[] }, &[]);
            assert_eq!(check_start(&g.s), None);
            g.arrange(P0, &hand, &[], &[], &[]);
            // `arrange` puts the cards it takes away in the trash; the record starts at none.
            for k in g.s.kinds.slots() {
                while g.s.count(Loc::Trash, k) > 0 {
                    g.s.zones.trash_to_supply(k);
                }
            }
            let mut record = TrashRecord::default();
            g.action_phase();
            g.play(id::CHAPEL);
            for c in [card(id::COPPER), card(id::ESTATE), Choice::Stop] {
                record.see(g.turn().1, g.s.decision().expect("Chapel asks"), c);
                g.step(c);
            }
            assert_eq!((record.by, record.differs(&g.s, [0; 2])), ([2, 0], None), "Tomb {tomb}");
            let owed = i16::from(tomb) * 2;
            for wrong in [[owed - 1, 0], [owed + 1, 0], [owed - 1, 1], [owed, 1]] {
                let mut s = g.s;
                (s.tokens[0].vp, s.tokens[1].vp) = (wrong[0], wrong[1]);
                assert!(record.differs(&s, [0; 2]).is_some_and(|m| m.contains("victory tokens")), "{wrong:?}");
            }
            let given_back = TrashRecord { possessed: 1, ..record };
            assert!(given_back.differs(&g.s, [0; 2]).is_some_and(|m| m.contains("the trash holds")));
        }
    }

    /// A Ducat gained in a possessed turn is the possessor's, who trashes a Copper of their own
    /// hand: the start of turn owes that card to nobody's hand but the gainer's.
    #[test]
    fn a_possessors_ducat_takes_no_card_from_the_player_of_the_turn() {
        use kit::*;
        let g = Game::new(&["Ducat", "Possession"]);
        let turn = g.s.turn.player;
        let kind = crate::decision::DecisionKind { asker: Asker::Card(id::DUCAT), step: 0 };
        for (gainer, takes) in [(turn, true), (turn.other(), false)] {
            let mut record = OwedRecord::default();
            let d = Decision { actor: turn.other(), subject: gainer, kind };
            record.see(&g.s, (TurnKind::Possessed, 7, g.s.turn.player), None, d, card(id::COPPER));
            assert_eq!(record.acts.contains(&(7, Act::Trash)), takes, "{gainer:?}");
        }
    }

    /// The first check of a game: a card too many with a player, an Heirloom in the Supply, or a
    /// Copper pile without the Coppers the Heirlooms replaced, fails.
    #[test]
    fn the_start_check_reports_a_wrong_deck_and_an_heirloom_in_the_supply() {
        use kit::*;
        let g = Game::new(&["Pooka"]);
        assert_eq!(check_start(&g.s), None);
        let mut deck = g;
        deck.to_mat(P1, id::COPPER);
        failed(check_start(&deck.s), Failure::Census, "Copper");
        let mut estate = g;
        estate.to_mat(P1, id::ESTATE);
        failed(check_start(&estate.s), Failure::Census, "Estate");
        let mut supply = g;
        supply.s.zones.set_supply(g.slot(id::CURSED_GOLD), 1);
        failed(check_start(&supply.s), Failure::Census, "Cursed Gold");
        let mut pile = g;
        pile.s.zones.set_supply(g.slot(id::COPPER), 46);
        failed(check_start(&pile.s), Failure::Census, "Copper");
    }

    /// The end checks: a result whose points differ from the recount fails, and so do pinned
    /// records past their bound.
    #[test]
    fn the_end_check_reports_a_wrong_score_and_pinned_records_past_the_bound() {
        let (mut s, _, (_, _, pinned)) = fixture();
        let mut r = score(&s);
        s.result = Some(r);
        assert_eq!(check_end(&s, &Measure::default(), pinned), None);
        r.vp[1] += 1;
        s.result = Some(r);
        failed(check_end(&s, &Measure::default(), pinned), Failure::Invariant, "recount");
        s.result = Some(score(&s));
        let measure = Measure { pinned: pinned + 1, ..Measure::default() };
        failed(check_end(&s, &measure, pinned), Failure::Invariant, "pinned records past the bound");
    }

    /// A set pick that closed below its effective minimum, as `Steps::closed_set` counts it,
    /// fails the end check.
    #[test]
    fn the_end_check_reports_a_set_pick_closed_below_its_minimum() {
        let (mut s, _, (_, _, pinned)) = fixture();
        s.result = Some(score(&s));
        assert_eq!(check_end(&s, &Measure::default(), pinned), None);
        let measure = Measure { short_sets: 1, ..Measure::default() };
        failed(check_end(&s, &measure, pinned), Failure::Invariant, "set picks closed below their minimum");
    }

    /// A card that the census counts and no player, the Supply or the trash holds fails the end
    /// check, though the census still equals the setup totals: a Silver of the Supply moved into
    /// a kept-aside record with no owner, as a zone left out of `Zones::owned` would read.
    #[test]
    fn the_end_check_reports_a_card_only_the_census_counts() {
        let (mut s, totals, (_, _, pinned)) = fixture();
        assert_eq!(check_end(&s, &Measure::default(), pinned), None);
        let silver = slot(&s, id::SILVER);
        s.zones.keep_aside_unowned(silver);
        assert_eq!(s.zones.census(), totals, "moved, not made");
        failed(check_end(&s, &Measure::default(), pinned), Failure::Invariant, "the players own");
    }

    fn census_fails_after_the_first_turn(s: &State, _: &Counts, _: Bounds) -> Found {
        (s.turn.number >= 2).then(|| (Failure::Census, "planted census failure".to_string()))
    }

    fn plays_fail(_: &State, _: &State, _: &BTreeMap<CardId, u64>) -> Found {
        Some((Failure::Invariant, "planted play-count failure".to_string()))
    }

    fn end_fails(_: &State, _: &Measure, _: usize) -> Found {
        Some((Failure::Invariant, "planted end failure".to_string()))
    }

    /// `run` calls each check after the steps of every game and counts what it reports: a
    /// planted failure in the per-step check (only once a game has left its first turn), in the
    /// play count, and in the end check is counted once per game under its kind and named in
    /// `first_failure` (the second review of pull request 16, S3).
    #[test]
    fn run_reports_each_check_that_fails() {
        let cfg = Config { games: 3, seed: 5, agent: Agent::Uniform, turn_cap: 400, pool: &KINGDOM_CARDS };
        let r = run_with(&cfg, Checks { step: census_fails_after_the_first_turn, ..CHECKS }, 3);
        assert_eq!((r.census_failures, r.invariant_failures, r.failures()), (3, 0, 3), "{r}");
        assert!(r.first_failure.as_deref().is_some_and(|e| e.contains("planted census")), "{r}");
        let r = run_with(&cfg, Checks { plays: plays_fail, ..CHECKS }, 3);
        assert_eq!((r.census_failures, r.invariant_failures), (0, 3), "{r}");
        assert!(r.first_failure.as_deref().is_some_and(|e| e.contains("planted play-count")), "{r}");
        let r = run_with(&cfg, Checks { end: end_fails, ..CHECKS }, 3);
        assert_eq!((r.census_failures, r.invariant_failures), (0, 3), "{r}");
        assert!(r.first_failure.as_deref().is_some_and(|e| e.contains("planted end")), "{r}");
        assert_eq!(run_with(&cfg, CHECKS, 3).failures(), 0);
    }

    /// A report names the first game of each distinct failure, whatever the numbers and card ids
    /// in its message, at most twenty, across the parts its threads played.
    #[test]
    fn a_report_names_the_first_game_of_each_distinct_failure() {
        let part = |games: &[(u64, &str)]| {
            let mut r = Report::default();
            games.iter().for_each(|&(g, message)| r.failed(g, message.to_string()));
            r
        };
        let mut r = part(&[(3, "CardId(7) gained 1 times"), (4, "Port left"), (5, "CardId(12) gained 2 times")]);
        r.absorb(part(&[(9, "Port left"), (10, "Forge gained nothing")]));
        let text = r.to_string();
        let named: Vec<&str> = text.lines().filter(|l| l.contains("failure game")).collect();
        assert_eq!(
            named,
            [
                "first_failure game 3: CardId(7) gained 1 times",
                "failure game 3: CardId(7) gained 1 times",
                "failure game 4: Port left",
                "failure game 10: Forge gained nothing",
            ]
        );
        (1..30).for_each(|n| r.failed(10 + n, "x".repeat(n as usize)));
        assert_eq!(r.distinct.len(), 20);
    }

    /// Fails some games and not others: of the 23 games of the test below, 11 fail with more than
    /// ten cards trashed and 12 do not. A smaller number fails nearly all of them (22 at more than
    /// one card), and a report merged wrongly then hides behind the one game that passes.
    fn fails_once_eleven_cards_are_trashed(s: &State, _: &Counts, _: Bounds) -> Found {
        (s.size(Loc::Trash) > 10).then(|| (Failure::Invariant, "planted trash".to_string()))
    }

    /// The report of games on several threads is the report one thread builds, with the first
    /// failure of the lowest game, whatever the thread count and whether or not it divides the
    /// games (`par`); so is the replay check's.
    #[test]
    fn games_on_several_threads_report_what_one_thread_reports() {
        let cfg = Config { games: 23, seed: 9, agent: Agent::Greedy, turn_cap: 400, pool: &KINGDOM_CARDS };
        for checks in [CHECKS, Checks { step: fails_once_eleven_cards_are_trashed, ..CHECKS }] {
            let one = run_range(&cfg, checks, 0..cfg.games);
            for threads in [1, 2, 3, 7] {
                let r = run_with(&cfg, checks, threads);
                assert_eq!(format!("{r}\n{r:?}"), format!("{one}\n{one:?}"), "{threads} threads");
            }
        }
        let failing = run_range(&cfg, Checks { step: fails_once_eleven_cards_are_trashed, ..CHECKS }, 0..cfg.games);
        let fails = failing.failures();
        assert!((5..=cfg.games - 5).contains(&fails), "{fails} of {} games fail: {failing}", cfg.games);
        for fault in [Fault::None, Fault::Replay, Fault::Step] {
            let one = replay_range(&cfg, fault, 0..cfg.games);
            for threads in [1, 2, 3, 7] {
                let r = replay_check_with(&cfg, fault, threads);
                assert_eq!(format!("{r}\n{r:?}"), format!("{one}\n{one:?}"), "{fault:?} {threads} threads");
            }
        }
    }

    /// Every Band of Misfits counter is a sum over the games, so the threads' reports merge to the
    /// one thread's: a counter left out of `Report::absorb` (or maxed, not summed) fails here, in a
    /// kingdom pool where each of them is nonzero.
    #[test]
    fn the_misfits_counters_on_several_threads_are_the_one_thread_s() {
        let pool = &["Band of Misfits", "Throne Room", "Ratcatcher", "Caravan", "Possession", "Village", "Market"];
        let cfg = Config { games: 60, seed: 4, agent: Agent::Greedy, turn_cap: 400, pool };
        let one = run_range(&cfg, CHECKS, 0..cfg.games);
        let m = one.misfits;
        let counters = [
            m.played_games,
            m.supply_throne_rooms,
            m.supply_ratcatchers,
            m.throne_room_plays,
            m.supply_throne_room_durations,
            m.possessed_choices,
        ];
        assert!(counters.iter().all(|&n| n >= 2), "a counter too small to tell a sum from a maximum: {m:?}");
        for threads in [2, 3, 7] {
            assert_eq!(run_with(&cfg, CHECKS, threads).misfits, m, "{threads} threads");
        }
    }

    /// The maxima merge keeps the larger value of every field. Each field of the first tally is
    /// the larger, so a field merged as the later tally's value (or as a sum) reads smaller here.
    /// Both tallies are built with every field named, so a field added to `Maxima` does not
    /// compile until this test gives it a value.
    #[test]
    fn the_maxima_merge_keeps_the_larger_value_of_every_field() {
        let larger = Maxima {
            stack: 20,
            stack_bound: 21,
            records: 22,
            pinned: 23,
            pinned_bound: 24,
            pending: 25,
            pending_bound: 26,
            deck: 27,
            cards: 28,
            extra_turn_queue: 29,
        };
        let smaller = Maxima {
            stack: 1,
            stack_bound: 2,
            records: 3,
            pinned: 4,
            pinned_bound: 5,
            pending: 6,
            pending_bound: 7,
            deck: 8,
            cards: 9,
            extra_turn_queue: 10,
        };
        let mut merged = larger;
        merged.absorb(smaller);
        assert_eq!(merged, larger, "the larger tally first, the smaller merged after it");
        let mut merged = smaller;
        merged.absorb(larger);
        assert_eq!(merged, larger, "the smaller tally first, the larger merged after it");
    }

    /// `clone_from` gives the state, whatever the target held: at each decision into a state of
    /// some decisions before, with a deeper stack and with a shallower one.
    #[test]
    fn clone_from_makes_the_target_equal_whatever_it_held() {
        let (mut deeper, mut shallower) = (0, 0);
        for seed in 0..20 {
            let (mut rng, mut agent) = (Capped::test(seed), Rng::new(seed));
            let mut s = random_kingdom(&mut agent).start(Rules::default(), &mut rng).expect("runs");
            let mut held = s;
            for n in 0.. {
                let Some(d) = s.decision() else { break };
                if n % 3 == 0 {
                    deeper += (held.stack.len() > s.stack.len()) as u32;
                    shallower += (held.stack.len() < s.stack.len()) as u32;
                    held.clone_from(&s);
                    assert!(held == s, "seed {seed}, decision {n}");
                }
                let c = choose(Agent::Uniform, d, &s.legal(), &mut agent);
                s.step(c, &mut rng).expect("legal");
            }
        }
        println!("targets with a deeper stack {deeper}, with a shallower one {shallower}");
        assert!(deeper > 0 && shallower > 0);
    }

    /// `replay_check` reports a replay that ends in another state, and a copy whose step parts
    /// from the original's (the second review of pull request 16, S4).
    #[test]
    fn replay_check_reports_an_unequal_replay_and_an_unequal_step() {
        let cfg = Config { games: 6, seed: 11, agent: Agent::Uniform, turn_cap: 400, pool: &KINGDOM_CARDS };
        let r = replay_check_with(&cfg, Fault::Replay, 3);
        assert_eq!((r.replays_equal, r.copies_independent), (0, 6), "{r}");
        assert!(r.first_failure.as_deref().is_some_and(|e| e.contains("replay ended in another state")), "{r}");
        let r = replay_check_with(&cfg, Fault::Step, 2);
        assert_eq!((r.replays_equal, r.copies_independent), (6, 0), "{r}");
        assert!(r.first_failure.as_deref().is_some_and(|e| e.contains("a copy and the original parted")), "{r}");
    }

    /// The step cap of the tests: a game in which no one ever buys does not end, and it fails
    /// at the draw cap with a message instead of running on.
    #[test]
    #[should_panic(expected = "a game that does not end")]
    fn a_game_that_never_ends_stops_at_the_draw_cap() {
        let mut chance = Capped::new(5, 1_000);
        let mut s = Kingdom::from_names(&[], &[]).expect("runs").start(Rules::default(), &mut chance).expect("setup");
        for _ in 0..10_000 {
            s.step(Choice::Stop, &mut chance).expect("Stop is always legal here");
        }
    }

    const RC: Choice = Choice::Card(id::ROYAL_CARRIAGE);
    const KIT: [CardId; 8] = [
        id::THRONE_ROOM,
        id::VASSAL,
        id::BAND_OF_MISFITS,
        id::CARAVAN,
        id::OUTPOST,
        id::ROYAL_CARRIAGE,
        id::VILLAGE,
        id::COPPER,
    ];

    /// A kit game of P0's first turn: `hand`, the deck `top` over Silvers, `mat` on P0's Tavern
    /// mat. P0 answers with `next` from the first Action decision to the end of the turn. Each
    /// choice after the first `withheld` goes to `Resolving`, and every step's plays are compared
    /// with the engine's as the self-check compares them, except at a call the record cannot
    /// tell. Returns the calls and the Action phase's choices and those of Throne Room, Vassal
    /// and Band of Misfits, as words.
    fn carriage_turn(
        hand: &[CardId],
        top: &[CardId],
        mat: &[CardId],
        withheld: usize,
        next: impl FnMut(&State, Decision) -> Choice,
    ) -> (Vec<Call>, Vec<String>) {
        let piles = ["Throne Room", "Vassal", "Band of Misfits", "Caravan", "Outpost", "Village", "Royal Carriage"];
        let mut g = kit::Game::with(&piles, Rules { auto_single: false }, 17);
        for &c in mat {
            g.to_mat(Player::P0, c);
        }
        g.arrange(Player::P0, hand, top, &[id::SILVER; 8], &[]);
        g.action_phase();
        carriage_turn_of(g, withheld, next)
    }

    /// `carriage_turn` from a game already arranged, at P0's first Action decision.
    fn carriage_turn_of(
        mut g: kit::Game,
        withheld: usize,
        mut next: impl FnMut(&State, Decision) -> Choice,
    ) -> (Vec<Call>, Vec<String>) {
        let (mut record, mut calls, mut words) = (Resolving::default(), Vec::new(), Vec::new());
        let named = |c: Choice| match c {
            Choice::Card(id) => id.name().to_string(),
            c => format!("{c:?}"),
        };
        for n in 0.. {
            let Some(d) = g.s.decision().filter(|_| g.s.turn.number == 1) else { break };
            assert!(n < 200, "a kit turn of 200 decisions");
            let c = next(&g.s, d);
            let mut plays = BTreeMap::new();
            plays_of(&g.s, d, c, &mut plays);
            let call = if n < withheld { None } else { record.see(Some(&g.s), d, c) };
            if let Some(Call::Replays(o)) = call {
                *plays.entry(o.card).or_default() += 1;
            }
            calls.extend(call);
            match d.kind.asker {
                Asker::Turn(Phase::Action) => {
                    words.push(format!("{}{}", ["", "window "][d.kind.step.min(1) as usize], named(c)))
                }
                Asker::Card(by) if [id::THRONE_ROOM, id::VASSAL, id::BAND_OF_MISFITS].contains(&by) => {
                    words.push(format!("{}>{}", by.name(), named(c)))
                }
                _ => {}
            }
            let before = g.s;
            g.step(c);
            if call != Some(Call::Unknown) {
                if let Some((_, e)) = plays_match(&g.s, &before, &plays) {
                    panic!("{e} after {words:?}");
                }
            }
        }
        (calls, words)
    }

    /// Answers with `choices` in order, then Stop where it is legal, else the first choice.
    fn scripted(choices: &[Choice]) -> impl FnMut(&State, Decision) -> Choice + '_ {
        let mut rest = choices.iter().copied();
        move |s, _| {
            let legal = s.legal();
            let after = if legal.contains(Choice::Stop) { Choice::Stop } else { legal.as_slice()[0] };
            rest.next().unwrap_or(after)
        }
    }

    /// Throne Room plays a card that puts itself on the mat while another copy of it is in play.
    /// Neither play leaves a window of its own: the call after them replays the Throne Room.
    #[test]
    fn a_play_of_a_card_that_put_itself_on_the_mat_ends_in_no_window() {
        for card in [id::GUIDE, id::TRANSMOGRIFY, id::DISTANT_LANDS] {
            let piles = ["Throne Room", "Royal Carriage", "Guide", "Transmogrify", "Distant Lands"];
            let mut g = kit::Game::with(&piles, Rules { auto_single: false }, 17);
            g.to_mat(Player::P0, id::ROYAL_CARRIAGE);
            g.arrange(Player::P0, &[id::THRONE_ROOM, card, id::COPPER], &[id::SILVER; 4], &[], &[]);
            g.to_play(Player::P0, card);
            g.action_phase();
            let choices = [Choice::Card(id::THRONE_ROOM), Choice::Card(card), RC];
            let (calls, _) = carriage_turn_of(g, 0, scripted(&choices));
            assert_eq!(calls, [Call::Replays(Open { card: id::THRONE_ROOM, nth: 0 })], "{}", card.name());
        }
    }

    const TR_VASSAL: [CardId; 5] = [id::THRONE_ROOM, id::VASSAL, id::COPPER, id::COPPER, id::COPPER];

    /// The game of the review of pull request 32, reduced to five decisions: Throne Room plays
    /// Vassal; its first play turns up a Copper and ends unseen, no Carriage on the mat; its
    /// second turns up a Carriage and plays it; the window after it is declined, and the next
    /// one called. The engine replays the Throne Room. From the choices and the public zones the
    /// next window may as well be the Vassal's (had the first play played the Carriage and the
    /// second turned up a card that is not an Action), so the record says it cannot tell; the
    /// old record named the Vassal. When the first play offers a card too, the second offer
    /// shows that the first play is over, and the record names the Throne Room.
    #[test]
    fn a_window_after_a_play_that_may_have_ended_unseen_is_a_call_the_record_cannot_tell() {
        let (tr, vassal) = (Choice::Card(id::THRONE_ROOM), Choice::Card(id::VASSAL));
        let (calls, _) = carriage_turn(
            &TR_VASSAL,
            &[id::COPPER, id::ROYAL_CARRIAGE],
            &[],
            0,
            scripted(&[tr, vassal, RC, Choice::Stop, RC]),
        );
        assert_eq!(calls, [Call::Unknown]);
        let choices = [tr, vassal, Choice::Stop, RC, Choice::Stop, RC];
        let (calls, _) = carriage_turn(&TR_VASSAL, &[id::VILLAGE, id::ROYAL_CARRIAGE], &[], 0, scripted(&choices));
        assert_eq!(calls, [Call::Replays(Open { card: id::THRONE_ROOM, nth: 0 })]);
    }

    /// Throne Room plays Vassal A, whose first play plays Vassal B from the deck; B turns up a
    /// Copper. The offer of A's second play could be B's (the record saw no end of B), so the
    /// record is lost, and even the call right after it, the Vassal's own window, is unknown.
    #[test]
    fn an_offer_two_vassals_could_make_leaves_the_record_lost_until_the_next_play_from_hand() {
        let (tr, vassal) = (Choice::Card(id::THRONE_ROOM), Choice::Card(id::VASSAL));
        let top = [id::VASSAL, id::COPPER, id::ROYAL_CARRIAGE];
        let (calls, _) = carriage_turn(&TR_VASSAL, &top, &[], 0, scripted(&[tr, vassal, vassal, RC, RC]));
        assert_eq!(calls, [Call::Unknown]);
    }

    /// A pick the record cannot place (here the record missed the play of the Throne Room, as
    /// it would a forced answer the run loop does not return) leaves it lost: the call after
    /// the Village the Throne Room plays is unknown; after the next play from hand it knows
    /// again.
    #[test]
    fn a_pick_the_record_cannot_place_leaves_it_lost_until_the_next_play_from_hand() {
        let hand = [id::THRONE_ROOM, id::VILLAGE, id::CARAVAN, id::COPPER, id::COPPER];
        let stop = Choice::Stop;
        let choices = [
            Choice::Card(id::THRONE_ROOM),
            Choice::Card(id::VILLAGE),
            RC,
            stop,
            stop,
            stop,
            Choice::Card(id::CARAVAN),
            RC,
        ];
        let (calls, _) = carriage_turn(&hand, &[], &[id::ROYAL_CARRIAGE; 2], 1, scripted(&choices));
        assert_eq!(calls, [Call::Unknown, Call::Replays(Open { card: id::CARAVAN, nth: 0 })]);
    }

    fn kit_cards(rng: &mut Rng, n: usize) -> Vec<CardId> {
        (0..n).map(|_| KIT[rng.below(KIT.len() as u32) as usize]).collect()
    }

    /// The search past 100,000 games, at constant cost: random first turns of the kit (five
    /// cards in hand and six on the deck drawn from Throne Room, Vassal, Band of Misfits,
    /// Caravan, Outpost, Royal Carriage, Village and Copper, and none to two Carriages on the
    /// mat), answered by the greedy agent, with every step's plays compared with the engine's.
    /// The old record failed this in its first thousand turns.
    #[test]
    fn the_record_and_the_engine_agree_on_random_turns_of_the_kit() {
        let mut rng = Rng::new(0x5243);
        let (games, mut called, mut calls, mut unseen) = (20_000, 0, 0, 0);
        let mut shapes = std::collections::BTreeSet::new();
        for _ in 0..games {
            let (hand, top) = (kit_cards(&mut rng, 5), kit_cards(&mut rng, 6));
            let mat = vec![id::ROYAL_CARRIAGE; rng.below(3) as usize];
            let mut answers = Rng::new(rng.next_u64());
            let (c, words) =
                carriage_turn(&hand, &top, &mat, 0, |s, d| choose(Agent::Greedy, d, &s.legal(), &mut answers));
            if !c.is_empty() {
                called += 1;
                calls += c.len();
                unseen += c.iter().filter(|&&c| c == Call::Unknown).count();
                shapes.insert(words);
            }
        }
        println!("kit turns={games} with_calls={called} calls={calls} calls_unseen={unseen} shapes={}", shapes.len());
        assert!(called >= games / 4 && shapes.len() >= games / 8, "{called} turns with calls, {} shapes", shapes.len());
        assert!(unseen * 20 <= calls, "{unseen} of {calls} calls unseen");
    }

    /// The Way kit: P0's first turn, and P1's possessed turn when P0 played Possession, with
    /// Way of the Mouse and `mouse` set aside. The piles are Throne Room, Band of Misfits,
    /// Overlord, Caravan, Royal Carriage, Possession, Smithy, Festival, Vassal and Village,
    /// less the Mouse's card. Every step's plays are compared with the engine's as the
    /// self-check compares them; the Duration rule is checked apart: a Caravan of P0 stays in
    /// play into P1's turn if and only if one of its plays followed its own instructions
    /// (Dominion-Menagerie-Rules p.3) and kept what they set up for the next turn (not a Supply
    /// Throne Room's second play, Q-0020). Returns the shapes the turn reached.
    fn way_turn(
        mouse: &str,
        hands: [&[CardId]; 2],
        top: &[CardId],
        mat: &[CardId],
        mut next: impl FnMut(&State, Decision) -> Choice,
    ) -> std::collections::BTreeSet<&'static str> {
        let all = [
            "Throne Room",
            "Band of Misfits",
            "Overlord",
            "Caravan",
            "Royal Carriage",
            "Possession",
            "Smithy",
            "Festival",
            "Vassal",
            "Village",
        ];
        let piles: Vec<&str> = all.iter().copied().filter(|&n| n != mouse).collect();
        let mut g = kit::Game::mouse(&piles, mouse, Rules { auto_single: false }, 17);
        for &c in mat {
            g.to_mat(Player::P0, c);
        }
        g.arrange(Player::P0, hands[0], top, &[id::SILVER; 8], &[]);
        g.arrange(Player::P1, hands[1], &[id::COPPER; 5], &[id::SILVER; 8], &[]);
        g.action_phase();
        let mut record = Resolving::default();
        let mut shapes = std::collections::BTreeSet::new();
        // P0's Caravan records: (a play followed its instructions, a play used the Way).
        let mut caravans: Vec<(crate::zones::PlayRef, (bool, bool))> = Vec::new();
        let mut after_call = false;
        let caravan = g.slot(id::CARAVAN);
        for n in 0.. {
            let Some(d) = g.s.decision() else { break };
            let possessed_next = g.s.turn.number == 2 && g.s.turn.kind == TurnKind::Possessed;
            if g.s.turn.number > 1 && !possessed_next {
                break;
            }
            assert!(n < 400, "a kit turn of 400 decisions");
            let c = next(&g.s, d);
            let mut plays = BTreeMap::new();
            plays_of(&g.s, d, c, &mut plays);
            record.at_turn(g.s.turn.number);
            let call = record.see(Some(&g.s), d, c);
            if let Some(Call::Replays(o)) = call {
                *plays.entry(o.card).or_default() += 1;
            }
            if let Some(&Frame::Engine(EngineFrame::ChooseWay(w))) = g.s.stack.as_slice().last() {
                let way = c != Choice::Stop;
                if let Some(r) = w.me.in_play() {
                    let on = g.s.zones.find(r).map(|rec| rec.card());
                    if on == Some(caravan) && w.me.owner() == Player::P0 && g.s.turn.number == 1 {
                        let at = caravans.iter().position(|e| e.0 == r).unwrap_or_else(|| {
                            caravans.push((r, (false, false)));
                            caravans.len() - 1
                        });
                        let e = &mut caravans[at].1;
                        // A play the rules make lose its later part (a Supply Throne Room's
                        // second play, Q-0020) does not keep the Caravan either.
                        if way {
                            e.1 = true
                        } else {
                            e.0 |= w.lasts
                        }
                    }
                }
                if way {
                    shapes.insert("way");
                    if w.me.this() == This::Supply {
                        shapes.insert("way on a Supply card");
                    }
                    if after_call {
                        shapes.insert("way on a Royal Carriage replay");
                    }
                    if g.s.turn.kind == TurnKind::Possessed {
                        assert_eq!(d.actor, Player::P0, "the possessor answers");
                        shapes.insert("way in a possessed turn");
                    }
                }
            }
            if d.kind.asker == Asker::Card(id::VASSAL) && g.s.landscapes.mouse == Some(g.slot(id::VASSAL)) {
                shapes.insert("set-aside Vassal asks");
            }
            after_call = c == Choice::Card(id::ROYAL_CARRIAGE) && d.kind.step == 1;
            let before = g.s;
            g.step(c);
            if call != Some(Call::Unknown) {
                if let Some((_, e)) = plays_match(&g.s, &before, &plays) {
                    panic!("{e} with {mouse} set aside, hands {hands:?}, top {top:?}");
                }
            }
        }
        let staying = caravans.iter().filter(|e| e.1 .0).count();
        if caravans.iter().any(|e| e.1 .0 && e.1 .1) {
            shapes.insert("a Caravan played both ways");
        }
        if caravans.iter().any(|e| !e.1 .0 && e.1 .1) {
            shapes.insert("a Caravan played by the Way only");
        }
        if g.s.decision().is_some() && g.s.turn.player == Player::P1 {
            let in_play = g.count(Loc::InPlay(Player::P0), id::CARAVAN) as usize;
            assert_eq!(in_play, staying, "Caravans staying with {mouse} set aside: {caravans:?}, hands {hands:?}");
        }
        shapes
    }

    const WAY_KIT: [CardId; 9] = [
        id::THRONE_ROOM,
        id::BAND_OF_MISFITS,
        id::OVERLORD,
        id::CARAVAN,
        id::ROYAL_CARRIAGE,
        id::POSSESSION,
        id::SMITHY,
        id::FESTIVAL,
        id::COPPER,
    ];

    /// Random turns of the Way kit with Ratcatcher, Moat, Merchant, Vassal or Village set aside
    /// for the Way, answered by the greedy agent, which picks the Way about half the time:
    /// every step's plays and the Duration rule checked, and each shape the brief of the unit
    /// names reached.
    #[test]
    fn the_way_kit_s_random_turns_agree_with_the_engine() {
        let mut rng = Rng::new(0x4d4f);
        let mut shapes = std::collections::BTreeSet::new();
        let mice = ["Ratcatcher", "Moat", "Merchant", "Vassal", "Village"];
        for i in 0..4000 {
            let mouse = mice[i % mice.len()];
            let pick = |rng: &mut Rng, n| -> Vec<CardId> {
                (0..n).map(|_| WAY_KIT[rng.below(WAY_KIT.len() as u32) as usize]).collect()
            };
            let (h0, top, h1) = (pick(&mut rng, 5), pick(&mut rng, 6), pick(&mut rng, 5));
            let mat = vec![id::ROYAL_CARRIAGE; rng.below(2) as usize];
            let mut answers = Rng::new(rng.next_u64());
            shapes.extend(way_turn(mouse, [&h0, &h1], &top, &mat, |s, d| {
                choose(Agent::Greedy, d, &s.legal(), &mut answers)
            }));
            if mouse == "Ratcatcher" {
                shapes.insert("Ratcatcher set aside");
            }
        }
        println!("way kit shapes {shapes:?}");
        for want in [
            "way",
            "way on a Supply card",
            "way on a Royal Carriage replay",
            "way in a possessed turn",
            "set-aside Vassal asks",
            "a Caravan played both ways",
            "a Caravan played by the Way only",
        ] {
            assert!(shapes.contains(want), "{want} not reached: {shapes:?}");
        }
    }

    /// The Inheritance kit's kingdom: every card it names qualifies for the token except the
    /// Commands and Royal Carriage (5 coins). The other kingdom has no card that qualifies.
    const HEIR_PILES: [&str; 10] = [
        "Throne Room",
        "Vassal",
        "Royal Carriage",
        "Band of Misfits",
        "Overlord",
        "Possession",
        "Moat",
        "Village",
        "Militia",
        "Smithy",
    ];
    const NO_HEIR_PILES: [&str; 3] = ["Royal Carriage", "Market", "Festival"];
    const HEIR_KIT: [CardId; 10] = [
        id::ESTATE,
        id::ESTATE,
        id::THRONE_ROOM,
        id::VASSAL,
        id::BAND_OF_MISFITS,
        id::OVERLORD,
        id::POSSESSION,
        id::VILLAGE,
        id::GOLD,
        id::COPPER,
    ];

    /// Test setup, not a game move: `p` has bought Inheritance and set `heir` aside from its pile.
    fn inherit(g: &mut kit::Game, p: Player, heir: Option<CardId>) {
        let card = heir.map(|c| g.slot(c));
        if let Some(k) = card {
            g.s.zones.apply(&g.s.kinds.clone(), p, p, crate::zones::Move::Inherit(k), &mut Capped::test(1));
        }
        g.s.tokens[p.index()].inherited = Heir::Bought(card);
    }

    /// One turn of the Inheritance kit, and P1's possessed turn when P0 played Possession:
    /// `heirs[p]` is under `p`'s token (`None` inside: bought with no card; outside: not
    /// bought), set at setup as a purchase would. Every step's plays are compared with the
    /// engine's as the self-check compares them, and the record's calls must be seen.
    /// Returns the shapes reached, and the engine's plays of each card in P0's turn as they
    /// stand at its last decision.
    fn heir_turn(
        piles: &[&str],
        way: bool,
        heirs: [Option<Option<CardId>>; 2],
        hands: [&[CardId]; 2],
        top: &[CardId],
        mat: &[CardId],
        next: impl FnMut(&State, Decision) -> Choice,
    ) -> (std::collections::BTreeSet<String>, BTreeMap<CardId, u8>) {
        heir_turn_on(piles, way, None, heirs, hands, top, mat, next)
    }

    /// `heir_turn`, with Reckless on the pile named.
    #[allow(clippy::too_many_arguments)]
    fn heir_turn_on(
        piles: &[&str],
        way: bool,
        reckless: Option<&str>,
        heirs: [Option<Option<CardId>>; 2],
        hands: [&[CardId]; 2],
        top: &[CardId],
        mat: &[CardId],
        mut next: impl FnMut(&State, Decision) -> Choice,
    ) -> (std::collections::BTreeSet<String>, BTreeMap<CardId, u8>) {
        let landscapes: &[&str] = if way { &["Way of the Mouse", "Inheritance"] } else { &["Inheritance"] };
        let k = Kingdom::from_names(piles, landscapes).expect("the kit");
        let k = if way { k.with_mouse("Cellar").expect("Cellar for the Way") } else { k };
        let k = reckless.map_or(k, |pile| k.with_trait("Reckless", pile).expect("a pile that takes it"));
        let mut g = kit::Game::of(k, Rules { auto_single: false }, 17);
        for (p, heir) in [Player::P0, Player::P1].into_iter().zip(heirs) {
            if let Some(heir) = heir {
                inherit(&mut g, p, heir);
            }
        }
        for &c in mat {
            g.to_mat(Player::P0, c);
        }
        g.arrange(Player::P0, hands[0], top, &[id::SILVER; 8], &[]);
        g.arrange(Player::P1, hands[1], &[id::COPPER; 5], &[id::SILVER; 8], &[]);
        g.action_phase();
        let mut record = Resolving::default();
        let mut shapes = std::collections::BTreeSet::new();
        let mut counts = BTreeMap::new();
        let name = |c: CardId| c.name().to_string();
        for n in 0.. {
            let Some(d) = g.s.decision() else { break };
            let possessed = g.s.turn.kind == TurnKind::Possessed;
            if g.s.turn.number > 1 && !(g.s.turn.number == 2 && possessed) {
                break;
            }
            if g.s.turn.number == 1 {
                counts = g.s.kinds.slots().map(|k| (g.s.id(k), g.s.turn.played.get(k))).filter(|e| e.1 > 0).collect();
            }
            assert!(n < 400, "a kit turn of 400 decisions");
            let legal = g.s.legal();
            let estates_act = g.s.inherited(g.s.turn.player) != Heir::NotBought;
            if d.kind.asker == Asker::Turn(Phase::Action)
                && d.kind.step == 0
                && g.count(Loc::Hand(d.subject), id::ESTATE) > 0
            {
                assert_eq!(
                    legal.contains(Choice::Card(id::ESTATE)) && g.s.turn.actions > 0,
                    estates_act && g.s.turn.actions > 0
                );
                if !estates_act && g.s.inherited(g.s.turn.player.other()) != Heir::NotBought {
                    shapes.insert(format!(
                        "an Estate is no Action in {} turn of a player who did not buy",
                        if possessed { "a possessed" } else { "the" }
                    ));
                }
            }
            if let Asker::Card(by) = d.kind.asker {
                if (by == id::BAND_OF_MISFITS || by == id::OVERLORD) && d.kind.step == 0 && estates_act {
                    assert!(!legal.contains(Choice::Card(id::ESTATE)), "an Estate offered to {}", by.name());
                    shapes.insert(format!("{} refuses the Estate", by.name()));
                }
            }
            let c = next(&g.s, d);
            let mut plays = BTreeMap::new();
            plays_of(&g.s, d, c, &mut plays);
            record.at_turn(g.s.turn.number);
            let call = record.see(Some(&g.s), d, c);
            assert_ne!(call, Some(Call::Unknown), "an unseen call: hands {hands:?}, top {top:?}, heirs {heirs:?}");
            if let Some(Call::Replays(o)) = call {
                played(&g.s, g.s.turn.player, o.card, 1, &mut plays);
                if o.card == id::ESTATE {
                    shapes.insert("an Estate replayed by Royal Carriage".to_string());
                }
                if Some(o.card) == reckless_pile(&g.s) {
                    shapes.insert(format!("a Reckless {} replayed", name(o.card)));
                }
            }
            let how = match (d.kind.asker, d.kind.step) {
                (Asker::Turn(Phase::Action), 0) => Some("from the hand"),
                (Asker::Card(by), 0) if by == id::THRONE_ROOM => Some("by Throne Room"),
                (Asker::Card(by), 1) if by == id::VASSAL => Some("by Vassal"),
                _ => None,
            };
            if let Some(how) = how.filter(|_| c == Choice::Card(id::ESTATE)) {
                shapes.insert(format!("an Estate played {how}{}", if possessed { " in a possessed turn" } else { "" }));
                if let Heir::Bought(h) = g.s.inherited(d.subject) {
                    shapes.insert(format!(
                        "an Estate played with {}",
                        h.map_or("no card".to_string(), |k| name(g.s.id(k)))
                    ));
                }
            }
            let estate_asks_way = match g.s.stack.as_slice().last() {
                Some(&Frame::Engine(EngineFrame::ChooseWay(w))) => {
                    let there = w.me.in_play().and_then(|r| g.s.zones.find(r));
                    there.is_some_and(|rec| g.s.id(rec.card()) == id::ESTATE)
                }
                _ => false,
            };
            if estate_asks_way {
                shapes.insert(format!(
                    "an Estate asks the Way, answered {}",
                    if c == Choice::Stop { "with its own" } else { "with the Way" }
                ));
            }
            let before = g.s;
            g.step(c);
            if let Some((_, e)) = plays_match(&g.s, &before, &plays) {
                panic!("{e}: hands {hands:?}, top {top:?}, heirs {heirs:?}, way {way}, Reckless {reckless:?}");
            }
            if c == Choice::Card(id::INHERITANCE) && g.s.inherited(d.subject) == Heir::Bought(None) {
                shapes.insert("bought with no card that qualifies".to_string());
            }
        }
        (shapes, counts)
    }

    /// Random turns of the Inheritance kit: P0's and P1's tokens drawn (nothing bought, bought
    /// with no card, or Moat, Vassal, Throne Room, Village or Militia under it), the Way in half
    /// of them, and P0 buying the Event in the other kingdom, where no card qualifies. Answered
    /// by the uniform agent; each shape the unit's brief names is reached.
    #[test]
    fn the_inheritance_kit_s_random_turns_agree_with_the_engine() {
        let mut rng = Rng::new(0x1e57);
        let mut shapes = std::collections::BTreeSet::new();
        let heirs = [id::MOAT, id::VASSAL, id::THRONE_ROOM, id::VILLAGE, id::MILITIA];
        let token = |rng: &mut Rng| match rng.below(7) {
            0 => None,
            1 => Some(None),
            i => Some(Some(heirs[i as usize - 2])),
        };
        for i in 0..6000 {
            let pick = |rng: &mut Rng, n| -> Vec<CardId> {
                (0..n).map(|_| HEIR_KIT[rng.below(HEIR_KIT.len() as u32) as usize]).collect()
            };
            let (h0, top, h1) = (pick(&mut rng, 5), pick(&mut rng, 6), pick(&mut rng, 5));
            // The Estate pile holds 8, and the kit's hands are taken from it.
            let mut estates = 0;
            let mut cap = |v: Vec<CardId>| -> Vec<CardId> {
                v.into_iter()
                    .map(|c| {
                        estates += u8::from(c == id::ESTATE);
                        if c == id::ESTATE && estates > 8 {
                            id::COPPER
                        } else {
                            c
                        }
                    })
                    .collect()
            };
            let (h0, top, h1) = (cap(h0), cap(top), cap(h1));
            let mat = vec![id::ROYAL_CARRIAGE; rng.below(3) as usize];
            let (way, no_heir) = (rng.below(2) == 1, i % 10 == 0);
            let heirs = if no_heir { [None, None] } else { [token(&mut rng), token(&mut rng)] };
            let piles: &[&str] = if no_heir { &NO_HEIR_PILES } else { &HEIR_PILES };
            let (h0, top, h1) = match no_heir {
                true => (
                    vec![id::GOLD, id::GOLD, id::GOLD, id::COPPER, id::ESTATE],
                    vec![id::COPPER; 6],
                    vec![id::COPPER; 5],
                ),
                false => (h0, top, h1),
            };
            let mut answers = Rng::new(rng.next_u64());
            let (got, _) = heir_turn(piles, way, heirs, [&h0, &h1], &top, &mat, |s, d| {
                if no_heir && d.kind.asker == Asker::Turn(Phase::Buy) && s.inherited(d.subject) == Heir::NotBought {
                    let event = Choice::Card(id::INHERITANCE);
                    if s.legal().contains(event) {
                        return event;
                    }
                }
                choose(Agent::Uniform, d, &s.legal(), &mut answers)
            });
            shapes.extend(got);
        }
        println!("inheritance kit shapes {shapes:?}");
        let want = [
            "bought with no card that qualifies",
            "an Estate played from the hand",
            "an Estate played by Throne Room",
            "an Estate played by Vassal",
            "an Estate replayed by Royal Carriage",
            "an Estate played from the hand in a possessed turn",
            "an Estate is no Action in the turn of a player who did not buy",
            "an Estate played with no card",
            "an Estate played with Moat",
            "an Estate played with Vassal",
            "an Estate played with Throne Room",
            "an Estate played with Village",
            "an Estate played with Militia",
            "Band of Misfits refuses the Estate",
            "Overlord refuses the Estate",
            "an Estate asks the Way, answered with its own",
            "an Estate asks the Way, answered with the Way",
        ];
        for w in want {
            assert!(shapes.contains(w), "{w} not reached: {shapes:?}");
        }
    }

    /// Random turns of the Inheritance kit with Reckless on each pile whose card asks, or that
    /// another card plays where it lies: the record follows a card that asks twice in a play, so
    /// that it sees which play each Carriage replays.
    #[test]
    fn the_kit_s_random_turns_with_reckless_agree_with_the_engine() {
        let mut rng = Rng::new(0x7e57);
        let mut shapes = std::collections::BTreeSet::new();
        let on = ["Throne Room", "Band of Misfits", "Overlord", "Vassal", "Village"];
        let heirs = [None, Some(Some(id::THRONE_ROOM)), Some(Some(id::VILLAGE))];
        for i in 0..6000 {
            let pick = |rng: &mut Rng, n, deck: &[CardId]| -> Vec<CardId> {
                (0..n).map(|_| deck[rng.below(deck.len() as u32) as usize]).collect()
            };
            let kit = [id::THRONE_ROOM, id::VASSAL, id::BAND_OF_MISFITS, id::OVERLORD, id::VILLAGE, id::COPPER];
            let mut h0 = pick(&mut rng, 5, &kit);
            if rng.below(2) == 1 {
                h0[4] = id::ESTATE;
            }
            let top = pick(&mut rng, 6, &kit);
            let mat = vec![id::ROYAL_CARRIAGE; 1 + rng.below(2) as usize];
            let (way, heir) = (rng.below(2) == 1, heirs[rng.below(3) as usize]);
            let mut answers = Rng::new(rng.next_u64());
            let (got, _) = heir_turn_on(
                &HEIR_PILES,
                way,
                Some(on[i % on.len()]),
                [heir, None],
                [&h0, &[id::COPPER; 5]],
                &top,
                &mat,
                |s, d| choose(Agent::Greedy, d, &s.legal(), &mut answers),
            );
            shapes.extend(got);
        }
        println!("Reckless kit shapes {shapes:?}");
        for pile in on {
            assert!(shapes.contains(&format!("a Reckless {pile} replayed")), "{pile}: {shapes:?}");
        }
        assert!(shapes.contains("an Estate replayed by Royal Carriage"), "{shapes:?}");
    }

    /// Plays `first` from the hand, picks the first of `picks` it can, declines the first
    /// `decline` Carriage windows and calls every later one, and answers Stop or the first
    /// choice elsewhere.
    fn heir_answers(first: CardId, picks: &[CardId], decline: u8) -> impl FnMut(&State, Decision) -> Choice + '_ {
        let mut windows = 0;
        move |s, d| {
            let legal = s.legal();
            let prefer: &[CardId] = match d.kind.asker {
                Asker::Turn(Phase::Action) if d.kind.step == 0 => &[first],
                Asker::Turn(Phase::Action) if legal.contains(Choice::Card(id::ROYAL_CARRIAGE)) => {
                    windows += 1;
                    if windows > decline {
                        &[id::ROYAL_CARRIAGE]
                    } else {
                        &[]
                    }
                }
                Asker::Card(_) => picks,
                _ => &[],
            };
            let after = if legal.contains(Choice::Stop) { Choice::Stop } else { legal.as_slice()[0] };
            prefer.iter().map(|&c| Choice::Card(c)).find(|&c| legal.contains(c)).unwrap_or(after)
        }
    }

    /// Throne Room under the token, and a pick by Throne Room while an Estate's play is open
    /// below (the review of pull request 45: the record took such picks as unsure and lost the
    /// rest of the turn). The card under the token picks a Throne Room from the hand, or Band of
    /// Misfits, which plays the Supply's Throne Room: the Estate's one pick was seen, so the next
    /// pick is that Throne Room's. A Throne Room from the hand plays the Estate, whose first play
    /// picks a Throne Room: that Throne Room picks in each of its plays before the Estate's
    /// second play starts, so the pick is its own. A Throne Room plays a Throne Room that plays
    /// the Estate, with no Carriage on the mat while the Estate resolves: once the Estate's two
    /// picks were seen, the next pick (a Carriage) is the lower Throne Room's, so the window
    /// after that Throne Room ends it, and the next one is the upper Throne Room's. With a
    /// Carriage on the mat from the start, or one played during the turn.
    #[test]
    fn a_throne_room_s_pick_above_an_estate_keeps_the_record() {
        let (c, e, tr, v, rc, bom) =
            (id::COPPER, id::ESTATE, id::THRONE_ROOM, id::VILLAGE, id::ROYAL_CARRIAGE, id::BAND_OF_MISFITS);
        let two = [rc; 2];
        let estate_first: &[CardId] = &[tr, bom, rc, v];
        let estate_next: &[CardId] = &[e, tr, rc, v];
        let villages: [CardId; 6] = [v, c, v, c, c, c];
        let coppers: [CardId; 6] = [v, c, c, c, c, c];
        type Turn<'a> = (CardId, &'a [CardId], &'a [CardId], &'a [CardId], &'a [CardId], u8);
        let turns: [Turn; 10] = [
            (e, &[e, tr, c, c, c], &[rc], estate_first, &villages, 0),
            (e, &[e, tr, c, c, c], &two, estate_first, &villages, 0),
            (e, &[e, tr, rc, v, c], &[], estate_first, &villages, 0),
            (e, &[e, bom, v, c, c], &[rc], estate_first, &villages, 0),
            (e, &[e, bom, v, c, c], &two, estate_first, &villages, 0),
            (e, &[e, bom, rc, v, c], &[], estate_first, &villages, 0),
            (tr, &[tr, e, tr, rc, v], &[], estate_next, &villages, 0),
            (tr, &[tr, e, tr, v, c], &two, estate_next, &villages, 0),
            (tr, &[tr, tr, e, v, rc], &[], &[tr, e, v, rc], &coppers, 1),
            (tr, &[tr, tr, e, v, v], &two, &[tr, e, rc, v], &villages, 0),
        ];
        for (first, hand, mat, picks, top, decline) in turns {
            let heirs = [Some(Some(tr)), None];
            let answers = heir_answers(first, picks, decline);
            let (shapes, _) = heir_turn(&HEIR_PILES, false, heirs, [hand, &[c; 5]], top, mat, answers);
            assert!(shapes.contains("an Estate played with Throne Room"), "{hand:?}: {shapes:?}");
        }
    }

    /// A Royal Carriage's call the record cannot tell is counted from the log. Called for an Estate
    /// with a Reckless Throne Room under the token (Dominion-Adventures-Rules p.11, p.14), it makes
    /// two plays, of the Estate and of the Throne Room, which follow their instructions three
    /// times. The Trait record agrees with the engine's count, and reports the Throne Room's play
    /// left out.
    #[test]
    fn a_call_counted_from_the_log_counts_the_card_under_the_token() {
        use kit::{Game, P0};
        let k = Kingdom::from_names(&["Throne Room", "Royal Carriage"], &["Inheritance"]).expect("runs");
        let k = k.with_trait("Reckless", "Throne Room").expect("a pile that takes it");
        let mut g = Game::of(k, Rules::default(), 17);
        let throne = g.slot(id::THRONE_ROOM);
        g.s.zones.apply(&g.s.kinds.clone(), P0, P0, crate::zones::Move::Inherit(throne), &mut Capped::test(1));
        g.s.tokens[P0.index()].inherited = Heir::Bought(Some(throne));
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::ESTATE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        assert!(g.legal().contains(&RC), "{:?}", g.asks());

        let before = g.s;
        let mut steps = Steps::measuring();
        let mut watched = Watched { inner: g.rng, journal: Journal::default() };
        g.s.step_with(RC, &mut watched, &mut steps).expect("a legal call");
        let mut plays = BTreeMap::new();
        let card = replayed(&watched.journal.in_order_seen_by(P0)).expect("a card played again");
        played(&before, P0, card, 1, &mut plays);
        assert_eq!(plays, BTreeMap::from([(id::ESTATE, 1), (id::THRONE_ROOM, 1)]));
        let engine = steps.measured().expect("measured");
        assert_eq!((engine.followed, engine.followed_again), (3, 1));
        assert_eq!(TraitRecord::default().differs(&g.s, &engine, &plays, 0), None);
        plays.remove(&id::THRONE_ROOM);
        let e = TraitRecord::default().differs(&g.s, &engine, &plays, 0).unwrap_or_default();
        assert!(e.contains("counted 1 and 0"), "{e}");
    }

    /// Vassal under the token, in the two shapes where the record cannot tell which Vassal play
    /// offers, because a set-aside Vassal may end without offering and the record does not read
    /// the discard pile (the review of pull request 45). The record is lost there, so the
    /// engine's plays are checked against counts known from the scripted answers. Declared: a
    /// Throne Room plays the Estate; its first play's Vassal turns up a Vassal and plays it,
    /// which turns up a Copper; its second play's Vassal turns up a Village (Throne Room 1,
    /// Estate 2, Vassal 3, Village 1). Reversed: a Throne Room plays Vassal; its first play
    /// offers the Estate, whose Vassal turns up a Copper; its second play offers a Village
    /// (Throne Room 1, Estate 1, Vassal 3, Village 1). With no Carriage on the mat, and with
    /// two whose windows are declined.
    #[test]
    fn vassal_shapes_the_record_cannot_tell_count_the_known_plays() {
        let (c, e, tr, va, v) = (id::COPPER, id::ESTATE, id::THRONE_ROOM, id::VASSAL, id::VILLAGE);
        type Turn<'a> = (&'a [CardId], &'a [CardId], [u8; 4]);
        let turns: [Turn; 2] = [
            (&[tr, e, c, c, c], &[va, c, v, c, c, c], [1, 2, 3, 1]),
            (&[tr, va, c, c, c], &[e, c, v, c, c, c], [1, 1, 3, 1]),
        ];
        let (two, picks) = ([id::ROYAL_CARRIAGE; 2], [e, va, v]);
        for (hand, top, want) in turns {
            for mat in [&[][..], &two[..]] {
                let answers = heir_answers(tr, &picks, 9);
                let (_, counts) =
                    heir_turn(&HEIR_PILES, false, [Some(Some(va)), None], [hand, &[c; 5]], top, mat, answers);
                let got = [tr, e, va, v].map(|k| counts.get(&k).copied().unwrap_or(0));
                assert_eq!(got, want, "{hand:?}, mat {mat:?}: Throne Room, Estate, Vassal, Village");
            }
        }
    }

    /// The reversed Vassal shape as the record holds it at the second offer: a Throne Room's
    /// Vassal record with one offer left below an Estate record that has not asked. The Estate's
    /// play may have ended without offering, so the record is unsure.
    #[test]
    fn heir_ask_is_unsure_with_a_vassal_record_below_the_estate() {
        let rec = |card, times, asked| Plays { asked, ..Plays::new(Open { card, nth: 0 }, times, false, 1) };
        let mut r = Resolving { heir: Some(id::VASSAL), ..Resolving::default() };
        r.open = vec![rec(id::THRONE_ROOM, 1, 1), rec(id::VASSAL, 2, 1), rec(id::ESTATE, 1, 0)];
        for p in &mut r.open {
            p.lo = 0;
        }
        assert_eq!(r.heir_ask(id::VASSAL), HeirAsk::Unsure);
        r.open[1].asked = 2;
        assert_eq!(r.heir_ask(id::VASSAL), HeirAsk::Estate(2));
    }
}

#[cfg(test)]
#[path = "selfcheck/again_scenes.rs"]
mod again_scenes;

#[cfg(test)]
#[path = "selfcheck/confirm_scenes.rs"]
mod confirm_scenes;

/// Test support for the rule tests of the cards: a game built by setup, with a player's hand,
/// deck and discard pile arranged by moves that tell the other player nothing a test does not
/// ask for, and the decision helpers the tests share.
#[cfg(test)]
pub(crate) mod kit {
    pub(crate) use crate::decision::{Asker, Choice, Illegal};
    pub(crate) use crate::ids::{id, CardId, Player, Slot};
    pub(crate) use crate::state::Rules;
    pub(crate) use crate::turn::{Phase, TurnKind};
    pub(crate) use crate::zones::{Group, Loc};

    use super::Capped;
    use crate::frame::{Frame, Measure, Paused, Steps};
    use crate::ids::{Boon, Hex, StateCard, BOONS, HEXES};
    use crate::setup::Kingdom;
    use crate::state::State;
    use crate::turn::{ActionPhase, EngineFrame, GainTo, Outcome};
    use crate::zones::Move;

    pub(crate) const P0: Player = Player::P0;
    pub(crate) const P1: Player = Player::P1;

    /// Steps a helper takes to reach a decision before it fails instead of running on.
    const STEP_CAP: usize = 60;

    #[derive(Clone, Copy)]
    pub(crate) struct Game {
        pub(crate) s: State,
        pub(crate) rng: Capped,
        /// The highest stack, pending, in-play and deck values seen by the steps of this test,
        /// and the extra turns started and left untaken, summed over them.
        pub(crate) max: Measure,
    }

    impl Game {
        /// The base piles and `piles`, through setup's checks, at P0's first decision.
        pub(crate) fn new(piles: &[&str]) -> Game {
            Game::with(piles, Rules::default(), 17)
        }

        pub(crate) fn with(piles: &[&str], rules: Rules, seed: u64) -> Game {
            Game::of(Kingdom::from_names(piles, &[]).expect("cards the loop runs"), rules, seed)
        }

        /// The base piles and `piles`, with Way of the Mouse and `mouse` set aside for it.
        pub(crate) fn mouse(piles: &[&str], mouse: &str, rules: Rules, seed: u64) -> Game {
            let k = Kingdom::from_names(piles, &["Way of the Mouse"]).and_then(|k| k.with_mouse(mouse));
            Game::of(k.expect("a kingdom with the Way and its card"), rules, seed)
        }

        /// The base piles and `piles`, with each Trait of `on` on the pile named after it.
        pub(crate) fn traits(piles: &[&str], landscapes: &[&str], on: &[(&str, &str)]) -> Game {
            let k = Kingdom::from_names(piles, landscapes).expect("cards the loop runs");
            let k = on.iter().fold(k, |k, (t, pile)| k.with_trait(t, pile).expect("a pile that takes the Trait"));
            Game::of(k, Rules::default(), 17)
        }

        /// A kingdom with a Liaison that names no Ally has Circle of Witches, which hears each play; one
        /// with an Omen that names no Prophecy has Great Leader, which does too.
        pub(crate) fn of(k: Kingdom, rules: Rules, seed: u64) -> Game {
            let ally = k.liaison().and_then(|_| k.clone().with_landscape("Circle of Witches").ok());
            let k = ally.unwrap_or(k);
            let prophecy = k.omen().and_then(|_| k.clone().with_landscape("Great Leader").ok());
            let k = prophecy.unwrap_or(k);
            let mut rng = Capped::test(seed);
            let s = k.start(rules, &mut rng).expect("setup");
            Game { s, rng, max: Measure::default() }
        }

        /// Test setup: from here on a decision with one legal choice is returned, not answered
        /// by the run loop.
        pub(crate) fn ask_everything(&mut self) {
            self.s.rules.auto_single = false;
        }

        pub(crate) fn slot(&self, c: CardId) -> Slot {
            self.s.slot_of(c).expect("in the game")
        }

        fn mv(&mut self, p: Player, m: Move) -> Outcome {
            self.s.zones.apply(&self.s.kinds, p, p, m, &mut self.rng)
        }

        /// An Heirloom has no pile: a copy comes back from the trash, where `arrange` put it. A
        /// Will-o'-Wisp comes from its pile beside the Supply.
        fn gain(&mut self, p: Player, c: CardId, to: GainTo) {
            let k = self.slot(c);
            if !self.s.in_supply(k) && self.s.count(Loc::Supply, k) == 0 {
                self.s.zones.trash_to_supply(k);
            }
            self.s.zones.bring_up(k);
            assert_eq!(self.mv(p, Move::Gain(k, to)).moved, 1, "the Supply has a {}", c.name());
        }

        /// Test setup, not a game move: `p` holds `hand`; its deck is `top` (the top card first)
        /// over `rest` in an order nobody knows; its discard pile is `discard`, the last card on
        /// top. The cards are taken from the Supply and the old ones go to the trash. The hand and the
        /// top cards reach their places through the deck, so only `p` knows them; the discard
        /// pile is public, as any gain is.
        pub(crate) fn arrange(
            &mut self,
            p: Player,
            hand: &[CardId],
            top: &[CardId],
            rest: &[CardId],
            discard: &[CardId],
        ) {
            for k in self.s.kinds.slots() {
                while self.s.count(Loc::Hand(p), k) > 0 {
                    self.mv(p, Move::Trash(k, Loc::Hand(p)));
                }
                while self.s.count(Loc::Discard(p), k) > 0 {
                    self.mv(p, Move::Trash(k, Loc::Discard(p)));
                }
            }
            while self.s.size(Loc::Deck(p)) > 0 {
                self.mv(p, Move::TrashFromDeck(0));
            }
            for &c in rest {
                self.gain(p, c, GainTo::Discard);
            }
            if !rest.is_empty() {
                self.mv(p, Move::Shuffle);
            }
            for &c in top.iter().rev().chain(hand.iter().rev()) {
                self.gain(p, c, GainTo::Hand);
                let k = self.slot(c);
                self.mv(p, Move::Topdeck(k));
            }
            for _ in hand {
                self.mv(p, Move::Draw);
            }
            for &c in discard {
                self.gain(p, c, GainTo::Discard);
            }
        }

        /// Test setup, not a game move: a `c` from the Supply goes onto `p`'s Tavern mat in public,
        /// through play, as if `p` had played it.
        pub(crate) fn to_mat(&mut self, p: Player, c: CardId) {
            let r = self.to_play(p, c);
            assert_eq!(self.mv(p, Move::LeavePlay(r, Loc::Tavern(p))).moved, 1);
        }

        /// Test setup, not a game move: a `c` from the Supply goes into play under `p`, as a card
        /// called or left there by an earlier play.
        pub(crate) fn to_play(&mut self, p: Player, c: CardId) -> crate::zones::PlayRef {
            self.gain(p, c, GainTo::Hand);
            let (k, hosts) = (self.slot(c), self.s.pending.hosts());
            self.s.zones.enter_play(&self.s.kinds, p, k, Loc::Hand(p), hosts, &mut self.rng).expect("a record")
        }

        /// Test setup, not a game move: the turn in progress is in `phase`.
        pub(crate) fn set_phase(&mut self, phase: Phase) {
            self.s.turn.phase = phase;
        }

        /// Test setup, not a game move: the turn in progress has `n` Actions.
        pub(crate) fn set_actions(&mut self, n: u8) {
            self.s.turn.actions = n;
        }

        /// Test setup, not a game move: the turn in progress has `n` Buys.
        pub(crate) fn add_coins(&mut self, n: u16) {
            self.s.turn.coins += n;
        }

        pub(crate) fn set_buys(&mut self, n: u8) {
            self.s.turn.buys = n;
        }

        /// Test setup: the other player knows of `p`'s discard pile only its top card, as after a
        /// Clean-up, which shows one card of the hand discarded.
        pub(crate) fn hide_discard(&mut self, p: Player) {
            let o = &mut self.s.zones.own[p.index()];
            o.discard_seen = o.discard_top.map_or(Default::default(), |t| crate::zones::Counts::default().with(t, 1));
        }

        /// Test setup: `p` gains `c` onto the deck, in sight of both.
        pub(crate) fn onto_deck(&mut self, p: Player, c: CardId) {
            self.gain(p, c, GainTo::DeckTop);
        }

        /// Test setup, as a shuffle can leave it: a `c` of `p`'s discard pile is the top card of the deck.
        pub(crate) fn from_discard_to_top(&mut self, p: Player, c: CardId) {
            let k = self.slot(c);
            assert_eq!(self.mv(p, Move::DiscardToDeck(k)).moved, 1, "the discard pile has a {}", c.name());
        }

        /// Test setup: the top `n` positions of `p`'s deck become known to both players.
        pub(crate) fn show_top(&mut self, p: Player, n: u8) {
            self.mv(p, Move::RevealInPlace(n));
        }

        /// Test setup: `c` is left with no pile, as a card that never had one.
        pub(crate) fn unpile(&mut self, c: CardId) {
            let k = self.slot(c);
            self.s.zones.remove_pile(k);
        }

        /// Test setup: the card in play whose play set aside the first group goes to `to`. No card
        /// that setup accepts takes such a card out of play.
        pub(crate) fn group_host_leaves(&mut self, to: Loc) {
            let e = self.s.pending.groups()[0];
            assert_eq!(self.mv(e.group.owner(), Move::LeavePlay(self.s.zones.handle(e.host()), to)).moved, 1);
            let State { pending, zones, .. } = &mut self.s;
            pending.left_play(|ix| zones.is_live(ix));
        }

        /// Test setup: `n` cards of `c` leave the Supply for the trash.
        pub(crate) fn drain(&mut self, c: CardId, n: u8) {
            let k = self.slot(c);
            for _ in 0..n {
                self.s.zones.bring_up(k);
                self.mv(P0, Move::Trash(k, Loc::Supply));
            }
        }

        /// Test setup: `c` lies on top of its pile, as a shuffled one may show it.
        pub(crate) fn show_on_pile(&mut self, c: CardId) {
            let k = self.slot(c);
            self.s.zones.bring_up(k);
            assert!(self.s.in_supply(k), "a {} is left", c.name());
        }

        /// Victory points of each player now (`turn::score`).
        pub(crate) fn vp(&self) -> [i16; 2] {
            crate::turn::score(&self.s).vp
        }

        /// The points each player gets from the game's Landmarks alone.
        pub(crate) fn landmark_vp(&self) -> [i16; 2] {
            let mut without = self.s;
            without.landscapes.ids = crate::state::Landscapes::NONE.ids;
            let (all, cards) = (self.vp(), crate::turn::score(&without).vp);
            [all[0] - cards[0], all[1] - cards[1]]
        }

        /// Test setup: the turn in progress goes back to its Action decision, as if it had
        /// started with the zones `arrange` set.
        pub(crate) fn action_phase(&mut self) {
            let player = self.s.turn.player;
            assert!(self.s.stack.pop().is_some_and(|f| f.asking(&self.s).is_some()));
            self.s.turn.phase = Phase::Action;
            self.s.stack.push(Frame::Engine(EngineFrame::ActionPhase(ActionPhase { player })));
            let mut steps = Steps::measuring();
            self.s.run_with(&mut self.rng, &mut steps);
            self.keep(&steps);
        }

        /// Moves a `c` of its pile, wherever it lies there, to `p`'s hand, without the gain's
        /// triggers.
        pub(crate) fn to_hand(&mut self, p: Player, c: CardId) {
            let k = self.slot(c);
            self.s.zones.bring_up(k);
            let gain = crate::zones::Move::Gain(k, crate::turn::GainTo::Hand);
            self.s.zones.apply(&self.s.kinds, p, p, gain, &mut self.rng);
        }

        /// Puts every card of the pile of `c` into play for `p`, and counts them.
        pub(crate) fn all_into_play(&mut self, p: Player, c: CardId) -> u16 {
            let k = self.slot(c);
            let n = self.s.count(Loc::Supply, k);
            for _ in 0..n {
                self.to_hand(p, c);
                let s = &mut self.s;
                s.zones.enter_play(&s.kinds, p, k, Loc::Hand(p), s.pending.hosts(), &mut self.rng).expect("room");
            }
            n.into()
        }

        /// Runs `steps` in order at the decision in progress, as a hook would plan them, up to
        /// the next decision: for a step no running card plans yet (Famine's `DiscardAside`).
        /// Runs what `hook` plans through the verbs of `card.rs`, as a hook of card `C` would: for a
        /// verb no card uses yet.
        pub(crate) fn run_plan<C>(&mut self, hook: impl FnOnce(crate::card::Plan<'_, C>)) {
            let mut measured = Steps::measuring();
            hook(crate::card::Hook::new(&self.s, &mut measured).plan());
            measured.flush(&mut self.s);
            self.s.run_with(&mut self.rng, &mut measured);
            self.keep(&measured);
        }

        pub(crate) fn run_steps(&mut self, steps: &[crate::turn::Step]) {
            for &st in steps.iter().rev() {
                self.s.stack.push(Frame::Engine(EngineFrame::Step(st)));
            }
            let mut measured = Steps::measuring();
            self.s.run_with(&mut self.rng, &mut measured);
            self.keep(&measured);
        }

        /// `run_steps` of one step on a copy: the log `viewer` reads of it.
        pub(crate) fn log_of(&self, st: crate::turn::Step, viewer: Player) -> Vec<crate::view::Entry> {
            let mut s = self.s;
            s.stack.push(Frame::Engine(EngineFrame::Step(st)));
            let mut watched = crate::view::Watched { inner: self.rng, journal: Default::default() };
            s.run_with(&mut watched, &mut Steps::measuring());
            watched.journal.seen_by(viewer)
        }

        /// Test setup: each of `players` gains a `c` in turn, as one effect that reaches them all
        /// would have them.
        pub(crate) fn gain_in_turn<R: crate::chance::Chance>(
            &mut self,
            c: CardId,
            players: &[Player],
            chance: &mut R,
        ) -> Steps {
            let card = self.slot(c);
            for &player in players.iter().rev() {
                let gain = crate::turn::Step::Gain { player, card, to: GainTo::Discard, own: true, bought: false };
                self.s.stack.push(Frame::Engine(EngineFrame::Step(gain)));
            }
            let mut steps = Steps::measuring();
            self.s.run_with(chance, &mut steps);
            steps
        }

        /// The log `viewer` gets of the step that answers with `c`, on a copy of the game.
        pub(crate) fn log_of_choice(&self, c: Choice, viewer: Player) -> Vec<crate::view::Entry> {
            let mut s = self.s;
            let mut watched = crate::view::Watched { inner: self.rng, journal: Default::default() };
            s.step_with(c, &mut watched, &mut Steps::measuring()).unwrap_or_else(|e| panic!("{c:?}: {e:?}"));
            watched.journal.seen_by(viewer)
        }

        /// `step`, with what the first player saw of it.
        pub(crate) fn logged(&mut self, c: Choice) -> Vec<crate::view::Entry> {
            let mut steps = Steps::measuring();
            let mut watched = crate::view::Watched { inner: self.rng, journal: Default::default() };
            self.s.step_with(c, &mut watched, &mut steps).unwrap_or_else(|e| panic!("{c:?}: {e:?}"));
            self.rng = watched.inner;
            self.keep(&steps);
            watched.journal.in_order_seen_by(Player::P0)
        }

        pub(crate) fn step(&mut self, c: Choice) {
            let mut steps = Steps::measuring();
            self.s.step_with(c, &mut self.rng, &mut steps).unwrap_or_else(|e| panic!("{c:?}: {e:?}"));
            self.keep(&steps);
        }

        /// Also fails the test when a set pick of the step closed below its effective minimum.
        fn keep(&mut self, steps: &Steps) {
            let m = steps.measured().unwrap_or_default();
            assert_eq!(m.short_sets, 0, "a set pick closed below its effective minimum");
            let x = &mut self.max;
            (x.stack, x.pending, x.records) =
                (x.stack.max(m.stack), x.pending.max(m.pending), x.records.max(m.records));
            (x.pinned, x.deck) = (x.pinned.max(m.pinned), x.deck.max(m.deck));
            for i in 0..2 {
                x.extra_turns[i] += m.extra_turns[i];
                x.extra_turns_not_taken[i] += m.extra_turns_not_taken[i];
            }
        }

        /// The kingdom's bounds: stack, pending entries, pinned records.
        pub(crate) fn bounds(&self, piles: &[&str]) -> (usize, usize, usize) {
            let k = Kingdom::from_names(piles, &[]).expect("cards the loop runs");
            (k.stack_bound(), k.waiting_effects_bound(), k.pinned_bound())
        }

        pub(crate) fn play(&mut self, c: CardId) {
            self.step(Choice::Card(c));
        }

        pub(crate) fn legal(&self) -> Vec<Choice> {
            self.s.legal().as_slice().to_vec()
        }

        /// The cards `p`'s waiting effects hold, one sorted list for each group.
        pub(crate) fn groups(&self, p: Player) -> Vec<Vec<CardId>> {
            let mut by = std::collections::BTreeMap::<Group, Vec<CardId>>::new();
            for w in self.s.zones.waiting.as_slice().iter().filter(|w| w.group.owner() == p) {
                let (k, _) = w.card.card().expect("a card that waits");
                by.entry(w.group).or_default().push(self.s.id(k));
            }
            by.into_values()
                .map(|mut cards| {
                    cards.sort_unstable();
                    cards
                })
                .collect()
        }

        /// Who decides now, and which pause asks: the card (or phase) and the pause's position.
        pub(crate) fn asks(&self) -> Option<(Player, Asker, u8)> {
            self.s.decision().map(|d| (d.subject, d.kind.asker, d.kind.step))
        }

        /// Steps `c` on a copy and expects a refusal that leaves the state as it was.
        pub(crate) fn refused(&self, c: Choice) {
            let (mut s, mut rng) = (self.s, self.rng);
            assert_eq!(s.step(c, &mut rng), Err(Illegal::NotOffered(c)), "{c:?}");
            assert_eq!(s, self.s, "{c:?} changed the state");
        }

        /// Steps each choice on a copy and expects it accepted.
        pub(crate) fn accepted(&self, legal: &[Choice]) {
            for &c in legal {
                let (mut s, mut rng) = (self.s, self.rng);
                assert_eq!(s.step(c, &mut rng), Ok(()), "{c:?}");
            }
        }

        /// Every state the decisions of `asker` lead to from here: each legal choice is taken in
        /// turn, and the search goes on while `asker` still asks.
        pub(crate) fn every_end(&self, asker: Asker) -> Vec<Game> {
            let (mut ends, mut open) = (Vec::new(), vec![*self]);
            while let Some(g) = open.pop() {
                if g.asks().map(|a| a.1) != Some(asker) {
                    ends.push(g);
                    continue;
                }
                for c in g.legal() {
                    let mut next = g;
                    next.step(c);
                    open.push(next);
                }
            }
            ends
        }

        /// Ends the set pick of `by` where it still asks: it ends by itself once no kind is left to
        /// pick.
        pub(crate) fn close(&mut self, by: CardId) {
            if self.s.decision().is_some_and(|d| d.kind.asker == Asker::Card(by)) {
                self.step(Choice::Stop);
            }
        }

        /// Answers Stop until `p` faces the decision of `phase`.
        pub(crate) fn until(&mut self, p: Player, phase: Phase) {
            for _ in 0..STEP_CAP {
                if self.asks() == Some((p, Asker::Turn(phase), 0)) {
                    return;
                }
                self.step(Choice::Stop);
            }
            panic!("{p:?} did not face the {phase:?} decision within {STEP_CAP} steps");
        }

        /// Test setup: `p` holds `treasures` over a deck of Coppers, in its turn in progress or
        /// the next one of its own, and has played them all: at its Buy decision.
        pub(crate) fn buy_phase(&mut self, p: Player, treasures: &[CardId]) {
            while self.turn().0 != p {
                self.next_turn();
            }
            self.arrange(p, treasures, &[id::COPPER; 5], &[], &[]);
            self.action_phase();
            self.until(p, Phase::Treasure);
            self.step(Choice::Mode(0));
            self.until(p, Phase::Buy);
        }

        pub(crate) fn count(&self, at: Loc, c: CardId) -> u8 {
            self.s.count(at, self.slot(c))
        }

        pub(crate) fn size(&self, at: Loc) -> u16 {
            self.s.size(at)
        }

        /// Cards of `c` in zone `at` that `viewer` knows of (`Zones::seen_by`).
        pub(crate) fn seen(&self, viewer: Player, at: Loc, c: CardId) -> u8 {
            self.s.zones.seen_by(viewer, at).get(self.slot(c))
        }

        /// How many cards of zone `at` `viewer` knows of, whatever their kind.
        pub(crate) fn known(&self, viewer: Player, at: Loc) -> u16 {
            self.s.zones.seen_by(viewer, at).total()
        }

        pub(crate) fn top_of_discard(&self, p: Player) -> Option<CardId> {
            self.s.zones.discard_top(p).map(|k| self.s.id(k))
        }

        /// Who chooses now: the decision's actor, the controller in a possessed turn.
        pub(crate) fn actor(&self) -> Option<Player> {
            self.s.decision().map(|d| d.actor)
        }

        /// The turn in progress: its player, its kind, and its number.
        pub(crate) fn turn(&self) -> (Player, TurnKind, u16) {
            (self.s.turn.player, self.s.turn.kind, self.s.turn.number)
        }

        /// Answers Stop, or the first legal choice where Stop is not offered, until a later turn
        /// than this one is in progress, and returns at its first decision.
        pub(crate) fn next_turn(&mut self) {
            let from = self.s.turn.number;
            for _ in 0..STEP_CAP {
                if self.s.turn.number > from || self.s.decision().is_none() {
                    return;
                }
                let legal = self.legal();
                self.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
            }
            panic!("no turn after turn {from} within {STEP_CAP} steps");
        }

        /// The turn has left its Action phase: the decision is the Treasure or the Buy one.
        pub(crate) fn past_actions(&self) -> bool {
            matches!(self.asks(), Some((_, Asker::Turn(Phase::Treasure | Phase::Buy), 0)))
        }

        /// Extra turns that did not fit in the queue (`ExtraTurns::dropped`).
        pub(crate) fn dropped(&self) -> u8 {
            self.s.extra.dropped
        }

        /// Test setup, not a game move: the entry `c` has registered in `from` is registered here
        /// too, at `when`, as if `c` had been played now.
        pub(crate) fn listen(&mut self, from: &Game, c: CardId, when: crate::turn::When) {
            let mut all = from.s.pending.entries().iter().enumerate();
            let (_, e) = all.find(|&(i, _)| from.s.pending.card_id(i as u8) == c).expect("an entry of the card");
            self.s.pending.add(e.player, when, e.policy, None, e.frame);
        }

        /// Test setup: as `listen`, for `p` and with `policy`.
        pub(crate) fn listen_as(
            &mut self,
            from: &Game,
            c: CardId,
            (p, when, policy): (Player, crate::turn::When, crate::state::Policy),
        ) {
            let mut all = from.s.pending.entries().iter().enumerate();
            let (_, e) = all.find(|&(i, _)| from.s.pending.card_id(i as u8) == c).expect("an entry of the card");
            self.s.pending.add(p, when, policy, None, e.frame);
        }

        /// Test setup: an entry for one event alone with the frame `c` has registered in `from`.
        pub(crate) fn listen_once(&mut self, from: &Game, c: CardId, when: crate::turn::When) {
            let mut all = from.s.pending.entries().iter().enumerate();
            let (_, e) = all.find(|&(i, _)| from.s.pending.card_id(i as u8) == c).expect("an entry of the card");
            self.s.pending.add(e.player, when, crate::state::Policy::THIS_TURN, None, e.frame);
        }

        /// Entries in the pending table.
        pub(crate) fn pending(&self) -> usize {
            self.s.pending.len()
        }

        pub(crate) fn coins(&self) -> u16 {
            self.s.turn.coins
        }

        /// Plays of kind `c` this turn (`Turn::played`).
        pub(crate) fn played(&self, c: CardId) -> u8 {
            self.s.turn.played.get(self.slot(c))
        }

        /// Cards of kind `c` set aside for the game with no owner: Way of the Mouse's card.
        pub(crate) fn set_aside_for_game(&self, c: CardId) -> u8 {
            self.s.zones.unowned_aside().get(self.slot(c))
        }

        pub(crate) fn actions(&self) -> u8 {
            self.s.turn.actions
        }

        pub(crate) fn potions(&self) -> u8 {
            self.s.turn.potions
        }

        pub(crate) fn buys(&self) -> u8 {
            self.s.turn.buys
        }

        /// The Debt tokens `p` holds.
        pub(crate) fn debt(&self, p: Player) -> u32 {
            self.s.tokens[p.index()].debt
        }

        /// The victory tokens of each player.
        pub(crate) fn vp_tokens(&self) -> [i16; 2] {
            self.s.tokens.map(|t| t.vp)
        }

        /// Test setup: Druid's three Boons are `three`, and the other nine are the deck.
        pub(crate) fn deal_boons(&mut self, mut three: [CardId; 3]) {
            three.sort();
            let deck: Vec<CardId> = BOONS.into_iter().filter(|b| !three.contains(b)).collect();
            self.s.fate.druid = Some(three.map(Boon::of));
            self.set_boons(&deck, &[]);
        }

        /// Test setup: the Boon deck and its discard pile are these, and the Boons left over that
        /// are not Druid's lie in front of P1.
        pub(crate) fn set_boons(&mut self, deck: &[CardId], discard: &[CardId]) {
            let bits = |cards: &[CardId]| cards.iter().fold(0, |m, &c| m | Boon::of(c).bit());
            let druid = self.s.fate.druid.iter().flatten().fold(0, |m, b| m | b.bit());
            (self.s.fate.boons, self.s.fate.boons_discard) = (bits(deck), bits(discard));
            self.s.tokens[1].kept_boons = Boon::ALL & !(druid | bits(deck) | bits(discard));
        }

        pub(crate) fn boon_deck(&self) -> Vec<CardId> {
            fate_in(&BOONS, self.s.fate.boons)
        }

        pub(crate) fn boon_discard(&self) -> Vec<CardId> {
            fate_in(&BOONS, self.s.fate.boons_discard)
        }

        /// The Boons in front of `p`.
        pub(crate) fn boons_kept(&self, p: Player) -> Vec<CardId> {
            fate_in(&BOONS, self.s.tokens[p.index()].kept_boons)
        }

        /// Test setup: the Hex deck is `hexes`, and the others are its discard pile.
        pub(crate) fn set_hexes(&mut self, hexes: &[CardId]) {
            let bits = hexes.iter().fold(0, |m, &c| m | Hex::of(c).bit());
            (self.s.fate.hexes, self.s.fate.hexes_discard) = (bits, Hex::ALL & !bits);
        }

        pub(crate) fn hex_deck(&self) -> Vec<CardId> {
            fate_in(&HEXES, self.s.fate.hexes)
        }

        pub(crate) fn hex_discard(&self) -> Vec<CardId> {
            fate_in(&HEXES, self.s.fate.hexes_discard)
        }

        /// The States `p` holds.
        pub(crate) fn states(&self, p: Player) -> Vec<StateCard> {
            StateCard::ALL.into_iter().filter(|&st| self.s.holds_state(p, st)).collect()
        }

        /// Test setup: `p` holds `st`, as after a Hex.
        pub(crate) fn hold(&mut self, p: Player, st: StateCard) {
            self.s.tokens[p.index()].states |= st.bit();
        }

        /// Test setup: `p` has a cube on the Project `c`, as after buying it in an earlier turn.
        pub(crate) fn own(&mut self, p: Player, c: CardId) {
            let l = self.s.landscape_index(c).expect("a landscape of the game");
            self.s.tokens[p.index()].projects |= 1 << l;
        }

        /// The Projects `p` has a cube on.
        pub(crate) fn projects(&self, p: Player) -> Vec<CardId> {
            self.s.observe(p.other()).projects(p).collect()
        }

        /// Test setup: `p` holds the Artifact `a`.
        pub(crate) fn give(&mut self, p: Player, a: crate::ids::Artifact) {
            self.s.landscapes.artifacts[a as usize] = Some(p);
        }

        /// Sets the turn's `NoActionBuys`, as Deluded does.
        pub(crate) fn no_action_buys(&mut self) {
            self.s.turn.flags |= crate::turn::Flag::NoActionBuys.bit();
        }

        /// Test setup, not a game move: `p` holds `n` Debt tokens.
        pub(crate) fn set_debt(&mut self, p: Player, n: u32) {
            self.s.tokens[p.index()].debt = n;
        }

        /// Test setup, not a game move: `p` holds `coffers` Coffers, `villagers` Villagers and
        /// the one-of-a-kind tokens of `marks`.
        pub(crate) fn set_tokens(&mut self, p: Player, coffers: u16, villagers: u16, marks: u8) {
            let t = &mut self.s.tokens[p.index()];
            (t.coffers, t.villagers, t.marks) = (coffers, villagers, marks);
        }

        /// Coffers, Villagers and marks of `p`.
        pub(crate) fn tokens(&self, p: Player) -> (u16, u16, u8) {
            let t = &self.s.tokens[p.index()];
            (t.coffers, t.villagers, t.marks)
        }

        /// Test setup, not a game move: `p` holds `n` Favors.
        pub(crate) fn set_favors(&mut self, p: Player, n: u16) {
            self.s.tokens[p.index()].favors = n;
        }

        /// Test setup, not a game move: `n` Suns are left on a Prophecy that has not come true.
        pub(crate) fn set_sun(&mut self, n: u8) {
            assert!(n > 0 && self.sun() > 0, "the last Sun is taken by a play");
            self.s.landscapes.sun = n;
        }

        pub(crate) fn sun(&self) -> u8 {
            self.s.landscapes.sun
        }

        /// The Favors of P0 and of P1.
        pub(crate) fn favors(&self) -> [u16; 2] {
            self.s.tokens.map(|t| t.favors)
        }

        /// Test setup, not a game move: `p` has bought Inheritance with a `c` from the Supply
        /// under the Estate token.
        pub(crate) fn set_heir(&mut self, p: Player, c: CardId) {
            let k = self.slot(c);
            assert_eq!(self.mv(p, Move::Inherit(k)).moved, 1);
            self.s.tokens[p.index()].inherited = crate::state::Heir::Bought(Some(k));
        }

        /// Test setup, not a game move: `p` has bought Inheritance with no card under the token,
        /// for a card's legal test that reads the Estate's types by turn.
        pub(crate) fn set_inherited(&mut self, p: Player) {
            self.s.tokens[p.index()].inherited = crate::state::Heir::Bought(None);
        }

        /// A kit game at P0's Action decision with `hand` over `top` and a Royal Carriage on
        /// P0's mat.
        pub(crate) fn with_carriage(card: &str, hand: &[CardId], top: &[CardId]) -> Game {
            let mut g = Game::new(&[card, "Royal Carriage"]);
            g.to_mat(Player::P0, id::ROYAL_CARRIAGE);
            g.arrange(Player::P0, hand, top, &[], &[]);
            g.action_phase();
            g
        }

        /// Calls the Carriage in the window of a resolved Action.
        pub(crate) fn call_carriage(&mut self) {
            assert_eq!(self.asks().map(|a| a.2), Some(1), "no window");
            self.step(Choice::Card(id::ROYAL_CARRIAGE));
        }

        /// A kit game at P0's Action decision, P0 holding `hand` over `top`, with `heir` under
        /// P0's Estate token.
        pub(crate) fn inheriting(heir: CardId, hand: &[CardId], top: &[CardId]) -> Game {
            let mut g = Game::new(&[heir.name()]);
            g.set_heir(Player::P0, heir);
            g.arrange(Player::P0, hand, top, &[], &[]);
            g.action_phase();
            g
        }
    }

    /// P0 buys Inheritance in turn 1 and sets `heir` aside; returns at P0's Action decision of
    /// turn 3.
    pub(crate) fn inheriting(piles: &[&str], heir: CardId) -> Game {
        let k = crate::setup::Kingdom::from_names(piles, &["Inheritance"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::GOLD, id::GOLD, id::COPPER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.step(Choice::Card(id::INHERITANCE));
        if g.asks().is_some_and(|a| a.1 == Asker::Card(id::INHERITANCE)) {
            g.step(Choice::Card(heir));
        }
        while g.turn().2 < 3 {
            g.next_turn();
        }
        assert_eq!((g.turn().0, g.s.inherited(P0)), (P0, crate::state::Heir::Bought(Some(g.slot(heir)))));
        g
    }

    pub(crate) fn card(c: CardId) -> Choice {
        Choice::Card(c)
    }

    /// `x` played by each card or Way that plays a card which is not in play, as far as its cost
    /// allows: Overlord, Band of Misfits, an Estate under Inheritance and Way of the Mouse. P0
    /// holds `hand` beside the card that plays, over `top`, and `x`'s instructions have run up to
    /// their first decision.
    pub(crate) fn commanded(x: CardId, hand: &[CardId], top: &[CardId]) -> Vec<(CardId, Game)> {
        commanded_beside(&[], x, hand, top)
    }

    /// `commanded` in kingdoms that have the piles of `beside` too.
    pub(crate) fn commanded_beside(beside: &[&str], x: CardId, hand: &[CardId], top: &[CardId]) -> Vec<(CardId, Game)> {
        let cost = crate::ids::info(x).cost.expect("a card with a cost").coins;
        let start = |mut g: Game, by: CardId| {
            g.arrange(P0, &[&[by], hand].concat(), top, &[], &[]);
            g.action_phase();
            g.play(by);
            g
        };
        let mut out = Vec::new();
        for by in [id::OVERLORD, id::BAND_OF_MISFITS] {
            if cost <= if by == id::OVERLORD { 5 } else { 4 } {
                let mut g = start(Game::new(&[&[x.name(), by.name(), "Village", "Moat"], beside].concat()), by);
                g.play(x);
                out.push((by, g));
            }
        }
        if cost <= 4 {
            let mut g = Game::traits(&[&[x.name(), "Village", "Moat"], beside].concat(), &["Inheritance"], &[]);
            let k = g.slot(x);
            g.run_steps(&[crate::turn::Step::Inherit { player: P0, card: Some(k) }]);
            out.push((id::INHERITANCE, start(g, id::ESTATE)));
        }
        if (2..=3).contains(&cost) {
            let piles = [&["Village", "Moat"], beside].concat();
            let mut g = start(Game::mouse(&piles, x.name(), Rules::default(), 17), id::VILLAGE);
            g.step(card(id::WAY_OF_THE_MOUSE));
            out.push((id::WAY_OF_THE_MOUSE, g));
        }
        out
    }

    /// P1's turn under P0's Possession, at its Action decision: P1 holds `hand` over `top`.
    pub(crate) fn possessed(piles: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&[piles, &["Possession"]].concat());
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, hand, top, &[], &[]);
        g.next_turn();
        g.action_phase();
        assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Possessed));
        g
    }

    /// The cards of `table` whose bit `pile` has.
    fn fate_in(table: &[CardId], pile: u16) -> Vec<CardId> {
        table.iter().enumerate().filter(|&(i, _)| pile >> i & 1 != 0).map(|(_, &c)| c).collect()
    }

    /// Two worlds that `build` makes from the same game: world A with `(x, y)`, world B with
    /// `(y, x)`. A test swaps two cards between places `viewer` has not seen.
    pub(crate) fn worlds(piles: &[&str], x: CardId, y: CardId, build: impl Fn(&mut Game, CardId, CardId)) -> [Game; 2] {
        [(x, y), (y, x)].map(|(x, y)| {
            let mut g = Game::new(piles);
            build(&mut g, x, y);
            g
        })
    }

    /// Steps both worlds with the same choices, read from world A, and compares `viewer`'s
    /// observations at every decision, through the viewer's next own decision in a turn after
    /// `after`. Fails where the viewer tells the worlds apart or they ask differently. Returns
    /// who asked at each decision compared. This pins a private look, draw or move: a step built
    /// with a wider visibility shows the swapped card and fails here, though the checkers, which
    /// read visibility from the step, pass it.
    pub(crate) fn alike(
        viewer: Player,
        [mut a, mut b]: [Game; 2],
        after: u16,
        mut choose: impl FnMut(&Game) -> Choice,
    ) -> Vec<Asker> {
        let mut asked = Vec::new();
        for n in 0..STEP_CAP {
            assert_eq!(a.s.decision(), b.s.decision(), "the worlds ask differently at decision {n}");
            let Some(d) = a.s.decision() else { return asked };
            let turn = a.s.turn.number;
            let same = a.s.observe(viewer) == b.s.observe(viewer);

            assert!(same, "{viewer:?} told the worlds apart at decision {n}, turn {turn}: {d:?}");
            asked.push(d.kind.asker);
            if n > 0 && d.actor == viewer && turn > after {
                return asked;
            }
            let c = choose(&a);
            a.step(c);
            b.step(c);
        }
        panic!("no decision of {viewer:?} after turn {after} within {STEP_CAP} steps");
    }

    /// Cards discarded together, a swapped one among them: each world answers the picks with its
    /// own list, which differ in that card, and both must end in the same top card. The owner
    /// tells the worlds apart and the other player does not, after any of the answers.
    pub(crate) fn alike_discarding([mut a, mut b]: [Game; 2], owner: Player, picks: [&[Choice]; 2]) {
        assert_eq!(picks[0].len(), picks[1].len());
        for (&x, &y) in picks[0].iter().zip(picks[1]) {
            assert!(a.s.observe(owner.other()) == b.s.observe(owner.other()), "a card picked so far shows");
            a.step(x);
            b.step(y);
        }
        assert_eq!(a.s.decision(), b.s.decision());
        assert_eq!(a.top_of_discard(owner), b.top_of_discard(owner), "the public card is the same");
        assert!(a.s.observe(owner) != b.s.observe(owner), "the worlds differ for their owner");
        assert!(a.s.observe(owner.other()) == b.s.observe(owner.other()), "a card under the top one shows");
    }

    /// The worlds for a draw of `n` cards in P0's turn: P0 holds `card`, `n` swapped cards and
    /// three Coppers, and the other swapped card is on top of P0's deck `n` times, over Coppers.
    /// The worlds differ at every position drawn. Once `card` has drawn them, both worlds hold
    /// the same hand, so only the draw can tell them apart.
    pub(crate) fn drawing(piles: &[&str], card: CardId, n: usize) -> [Game; 2] {
        worlds(piles, id::GOLD, id::SILVER, |g, x, y| {
            let mut hand = vec![card];
            hand.extend(vec![x; n]);
            hand.extend([id::COPPER; 3]);
            let mut top = vec![y; n];
            top.extend([id::COPPER; 16]);
            g.arrange(P0, &hand, &top, &[], &[]);
            g.action_phase();
        })
    }

    /// A way an Action is played: from hand, twice by Throne Room, twice with a Royal Carriage
    /// call, from the Supply by Overlord or Band of Misfits, or by an Estate under Inheritance.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub(crate) enum Host {
        Hand,
        Throne,
        Carriage,
        Overlord,
        Misfits,
        Estate,
    }

    impl Host {
        /// The ways `card`'s cost allows: Overlord up to 5, Band of Misfits and Inheritance up
        /// to 4.
        pub(crate) fn of(card: CardId) -> &'static [Host] {
            use Host::*;
            match super::info(card).cost.map_or(0, |c| c.coins) {
                0..=4 => &[Hand, Throne, Carriage, Overlord, Misfits, Estate],
                5 => &[Hand, Throne, Carriage, Overlord],
                _ => &[Hand, Throne, Carriage],
            }
        }

        pub(crate) fn plays(self) -> u16 {
            if matches!(self, Host::Throne | Host::Carriage) {
                2
            } else {
                1
            }
        }

        /// Before the second play's decisions: a Royal Carriage is called here.
        pub(crate) fn again(self, g: &mut Game) {
            if self == Host::Carriage {
                g.step(Choice::Card(id::ROYAL_CARRIAGE));
            }
        }
    }

    /// P0 has just started playing `card` through `host`, holding `hand` beside it, over `top`
    /// and then twelve Coppers.
    pub(crate) fn hosted(host: Host, card: CardId, hand: &[CardId], top: &[CardId]) -> Game {
        hosted_beside(&[], host, card, hand, top)
    }

    /// `hosted` in a kingdom that has the piles of `beside` too.
    pub(crate) fn hosted_beside(beside: &[&str], host: Host, card: CardId, hand: &[CardId], top: &[CardId]) -> Game {
        hosted_after(beside, host, card, hand, top, |_| {})
    }

    /// `hosted_beside`, with `ready` done to the game before the play.
    pub(crate) fn hosted_after(
        beside: &[&str],
        host: Host,
        card: CardId,
        hand: &[CardId],
        top: &[CardId],
        ready: impl FnOnce(&mut Game),
    ) -> Game {
        let piles = [card.name(), "Throne Room", "Royal Carriage", "Overlord", "Band of Misfits"];
        let mut g = Game::traits(&[&piles, beside].concat(), &["Inheritance"], &[]);
        let first = match host {
            Host::Hand | Host::Carriage => card,
            Host::Throne => id::THRONE_ROOM,
            Host::Overlord => id::OVERLORD,
            Host::Misfits => id::BAND_OF_MISFITS,
            Host::Estate => id::ESTATE,
        };
        let mut held = vec![first];
        if host == Host::Throne {
            held.push(card);
        }
        held.extend(hand);
        let mut deck = top.to_vec();
        deck.extend([id::COPPER; 12]);
        g.arrange(P0, &held, &deck, &[], &[]);
        if host == Host::Carriage {
            g.to_mat(P0, id::ROYAL_CARRIAGE);
        }
        if host == Host::Estate {
            let heir = g.slot(card);
            let kinds = g.s.kinds;
            g.s.zones.apply(&kinds, P0, P0, crate::zones::Move::Inherit(heir), &mut Capped::test(1));
            g.s.tokens[P0.index()].inherited = crate::state::Heir::Bought(Some(heir));
        }
        ready(&mut g);
        g.action_phase();
        g.play(first);
        if !matches!(host, Host::Hand | Host::Carriage | Host::Estate) {
            g.step(Choice::Card(card));
        }
        g
    }

    /// `drawing` for a card that draws `n`, with one more swapped card held that nothing draws,
    /// its partner deep in the deck: the hands stay apart after the draw.
    pub(crate) fn holding(piles: &[&str], card: CardId, n: usize) -> [Game; 2] {
        worlds(piles, id::GOLD, id::SILVER, |g, x, y| {
            let mut hand = vec![card, id::COPPER];
            hand.extend(vec![x; n + 1]);
            let mut top = vec![y; n];
            top.extend([id::COPPER; 16]);
            top.push(y);
            g.arrange(P0, &hand, &top, &[], &[]);
            g.action_phase();
        })
    }

    /// Steps both worlds with `choices` and compares `viewer`'s observations after each. The turn
    /// must not end: its Clean-up shows a card of hands that differ.
    pub(crate) fn unseen(viewer: Player, [mut a, mut b]: [Game; 2], choices: &[Choice]) {
        let turn = a.s.turn.number;
        for &c in choices {
            a.step(c);
            b.step(c);
            assert_eq!(a.s.turn.number, turn, "the turn ended at {c:?}");
            assert!(a.s.observe(viewer) == b.s.observe(viewer), "{viewer:?} told the worlds apart at {c:?}");
        }
    }

    /// Plays the first card of `cards` offered, else Stop, else the first legal choice.
    pub(crate) fn playing(cards: &'static [CardId]) -> impl FnMut(&Game) -> Choice {
        move |g| {
            let legal = g.legal();
            match cards.iter().find(|&&c| legal.contains(&Choice::Card(c))) {
                Some(&c) => Choice::Card(c),
                None if legal.contains(&Choice::Stop) => Choice::Stop,
                None => legal[0],
            }
        }
    }

    /// The cards a legal list offers by name, in order, with `Stop` as `None`.
    pub(crate) fn offered(legal: &[Choice]) -> Vec<Option<&'static str>> {
        legal
            .iter()
            .map(|c| match c {
                Choice::Card(id) => Some(id.name()),
                _ => None,
            })
            .collect()
    }
}
