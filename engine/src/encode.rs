//! The numeric encoding of one `Observation`: a fixed-length row of `i16`.
//!
//! Built from the observation's public readers and nothing else, so a row can hold no more than
//! the viewer may know (design document `docs/design/batch-and-python.md`). Lossless for those
//! readers: `difference` rebuilds every reader's value from a row and names the first one that
//! does not match. Counts stay integers; normalising, embedding and dropping fields is the
//! learning side's work.
//!
//! Cards are laid out per kind of the game, not per card of the whole card list: slot `j` of
//! every per-kind block is the `j`-th kind of the game by ascending card number, and the `card`
//! block says which card number that is. A game holds at most 63 kinds (ADR 0010).

use core::fmt;

pub use crate::answers::EFFECT_MODES;
use crate::ids::{id, Artifact};
use crate::setup::SetupError;
use crate::{Asker, CARD_COUNT};
use crate::{CardId, Choice, Decision, DecisionKind, GameResult, Legal, Observation, Phase, Player, Position, Zone};

/// Bumped whenever a field moves, changes meaning, or changes size. Every row carries it.
pub const VERSION: i16 = 8;
/// Kinds one game can hold (ADR 0010: a deck position keeps its kind in 6 bits, one value is
/// the unknown marker).
pub const KINDS: usize = 63;
/// Positions one deck can hold in this version of the row. No two-player game of any expansion
/// holds more cards than 771 (`deck_bound` in `tools/cards/capacity.py`, which CI compares with
/// this constant); 832 is the next multiple of 64. The engine's own deck holds more (`DECK_CAP` in
/// `zones.rs`): `check_setup` refuses a game past `DECK` when it is set up for the batch
/// environment or the Python binding, and `encode` returns an error for such a deck. Widening the
/// row is a new encoding version.
pub const DECK: usize = 832;
/// The largest turn number a row holds: `turn_number` and `turns` are `int16`.
pub const MAX_TURN: u16 = i16::MAX as u16;
/// Landscapes one game can hold: the capacity of the engine's list of them, which `encode`
/// asserts (a game cannot hold more, and no kingdom setup accepts has more than two).
pub const MAX_LANDSCAPES: usize = 6;
/// Cubes a player can have on Projects.
pub const PROJECT_CUBES: usize = crate::state::Tokens::CUBES as usize;

/// The plays still owed whose order a row holds: what an `i16` holds as bits.
pub const OWED_PLAYS: usize = 15;

const P0: Player = Player::P0;
const P1: Player = Player::P1;

/// The zones in the order of the `size` and `known` blocks.
pub const ZONES: [Zone; 16] = [
    Zone::Hand(P0),
    Zone::Hand(P1),
    Zone::Deck(P0),
    Zone::Deck(P1),
    Zone::Discard(P0),
    Zone::Discard(P1),
    Zone::InPlay(P0),
    Zone::InPlay(P1),
    Zone::Tavern(P0),
    Zone::Tavern(P1),
    Zone::Aside(P0),
    Zone::Aside(P1),
    Zone::Supply,
    Zone::Trash,
    Zone::PossessedTrash(P0),
    Zone::PossessedTrash(P1),
];

/// Phase numbers in the `asker` and `phase` fields.
pub const PHASES: [Phase; 6] = [Phase::Start, Phase::Action, Phase::Treasure, Phase::Buy, Phase::Night, Phase::Cleanup];

/// A deck position the viewer has not seen.
pub const UNKNOWN_POSITION: i16 = -1;
/// A position past the end of the deck.
pub const NO_POSITION: i16 = -2;
/// `turn_kind` of the turn in progress: an ordinary turn, the extra turn Outpost gives, or a turn
/// under Possession.
pub const ORDINARY_TURN: i16 = 0;
pub const OUTPOST_TURN: i16 = 1;
pub const POSSESSED_TURN: i16 = 2;

/// One block of the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: &'static str,
    pub offset: usize,
    pub len: usize,
    pub shape: &'static str,
    /// The `Observation` reader the values come from.
    pub reader: &'static str,
    pub meaning: &'static str,
}

impl Field {
    const fn after(
        prev: &Field,
        name: &'static str,
        len: usize,
        shape: &'static str,
        reader: &'static str,
        meaning: &'static str,
    ) -> Field {
        Field { name, offset: prev.offset + prev.len, len, shape, reader, meaning }
    }

    fn of<'a>(&self, row: &'a [i16]) -> &'a [i16] {
        &row[self.offset..self.offset + self.len]
    }

    fn at(&self, row: &[i16]) -> i16 {
        row[self.offset]
    }
}

/// The layout. Each field starts where the one before it ends; `FIELDS` lists them in order.
pub mod field {
    use super::{Artifact, Field, DECK, EFFECT_MODES, KINDS, MAX_LANDSCAPES, PROJECT_CUBES, ZONES};
    use crate::Legal;

    pub const VERSION: Field = Field {
        name: "version",
        offset: 0,
        len: 1,
        shape: "()",
        reader: "encode::VERSION",
        meaning: "encoding version",
    };
    pub const VIEWER: Field = Field::after(&VERSION, "viewer", 1, "()", "viewer", "player whose observation this is");
    pub const DECIDING: Field =
        Field::after(&VIEWER, "deciding", 1, "()", "decision", "1 when a decision is pending, 0 when the game is over");
    pub const ACTOR: Field = Field::after(&DECIDING, "actor", 1, "()", "decision", "player who chooses; -1 when none");
    pub const SUBJECT: Field = Field::after(
        &ACTOR,
        "subject",
        1,
        "()",
        "decision",
        "player whose decision it is under the rules; -1 when none",
    );
    pub const ASKER_KIND: Field = Field::after(
        &SUBJECT,
        "asker_kind",
        1,
        "()",
        "decision",
        "0 when the turn structure asks, 1 when a card asks; -1 when none",
    );
    pub const ASKER: Field = Field::after(
        &ASKER_KIND,
        "asker",
        1,
        "()",
        "decision",
        "phase number when the turn structure asks, card number when a card asks; -1 when none",
    );
    pub const STEP: Field = Field::after(
        &ASKER,
        "step",
        1,
        "()",
        "decision",
        "which decision of the asker (DecisionKind::step); -1 when none",
    );
    pub const LISTED: Field = Field::after(
        &STEP,
        "listed",
        1,
        "()",
        "legal",
        "1 when the viewer is the actor and the legal choices are listed, else 0",
    );
    pub const LEGAL_LEN: Field = Field::after(&LISTED, "legal_len", 1, "()", "legal", "number of legal choices listed");
    pub const OVER: Field = Field::after(&LEGAL_LEN, "over", 1, "()", "result", "1 when the game is over");
    pub const VP: Field =
        Field::after(&OVER, "vp", 2, "(2,)", "result", "final victory points by player; 0 before the end");
    pub const WINNER: Field =
        Field::after(&VP, "winner", 1, "()", "result", "winning player; -1 for a tie and before the end");
    pub const TURNS: Field =
        Field::after(&WINNER, "turns", 1, "()", "result", "turn number at the end; 0 before the end");
    pub const PHASE: Field = Field::after(&TURNS, "phase", 1, "()", "phase", "phase number of the turn in progress");
    pub const TURN_PLAYER: Field =
        Field::after(&PHASE, "turn_player", 1, "()", "turn_player", "player whose turn is in progress");
    pub const TURN_NUMBER: Field = Field::after(&TURN_PLAYER, "turn_number", 1, "()", "turn_number", "turn number");
    pub const DISCARD_TOP: Field = Field::after(
        &TURN_NUMBER,
        "discard_top",
        2,
        "(2,)",
        "discard_top",
        "card number on top of each player's discard pile; -1 when none",
    );
    pub const DEBT: Field = Field::after(&DISCARD_TOP, "debt", 2, "(2,)", "debt", "Debt tokens each player holds");
    pub const LANDSCAPES: Field = Field::after(
        &DEBT,
        "landscapes",
        MAX_LANDSCAPES,
        "(6,)",
        "landscapes",
        "card number of each landscape of the game, ascending; -1 past the last",
    );
    pub const MOUSE: Field = Field::after(
        &LANDSCAPES,
        "mouse",
        1,
        "()",
        "mouse",
        "card number of the card Way of the Mouse sets aside; -1 when the game has no Way",
    );
    pub const INHERITED_BOUGHT: Field = Field::after(
        &MOUSE,
        "inherited_bought",
        2,
        "(2,)",
        "inherited",
        "1 when the player bought Inheritance, else 0",
    );
    pub const INHERITED_CARD: Field = Field::after(
        &INHERITED_BOUGHT,
        "inherited_card",
        2,
        "(2,)",
        "inherited",
        "card number under the player's Estate token; -1 when not bought or when no card qualified",
    );
    pub const KIND_COUNT: Field =
        Field::after(&INHERITED_CARD, "kinds", 1, "()", "known, unknown", "number of kinds in the game");
    pub const SIZE: Field = Field::after(&KIND_COUNT, "size", ZONES.len(), "(16,)", "size", "cards in each zone");
    pub const CARD: Field = Field::after(
        &SIZE,
        "card",
        KINDS,
        "(63,)",
        "known, unknown",
        "card number of each kind slot, ascending; -1 past `kinds`",
    );
    pub const KNOWN: Field = Field::after(
        &CARD,
        "known",
        ZONES.len() * KINDS,
        "(16, 63)",
        "known",
        "cards of each kind slot the viewer knows are in each zone",
    );
    pub const UNKNOWN: Field = Field::after(
        &KNOWN,
        "unknown",
        KINDS,
        "(63,)",
        "unknown",
        "the other player's cards of each kind slot whose place the viewer cannot tell",
    );
    pub const DECK_POSITION: Field = Field::after(
        &UNKNOWN,
        "deck_position",
        2 * DECK,
        "(2, 832)",
        "deck_position",
        "each deck from the top: card number when known, -1 when not, -2 past its end",
    );
    pub const LEGAL: Field = Field::after(
        &DECK_POSITION,
        "legal",
        Legal::MAX,
        "(128,)",
        "legal",
        "the legal choices as action indices, in the engine's order; -1 past `legal_len`",
    );
    pub const TURN_ACTIONS: Field =
        Field::after(&LEGAL, "turn_actions", 1, "()", "actions", "Actions the turn has left, at most 255");
    pub const TURN_BUYS: Field =
        Field::after(&TURN_ACTIONS, "turn_buys", 1, "()", "buys", "Buys the turn has left, at most 255");
    pub const TURN_COINS: Field =
        Field::after(&TURN_BUYS, "turn_coins", 1, "()", "coins", "coins the turn has to spend");
    pub const TURN_POTIONS: Field =
        Field::after(&TURN_COINS, "turn_potions", 1, "()", "potions", "Potions the turn has to spend, at most 255");
    pub const TURN_BOUGHT: Field = Field::after(
        &TURN_POTIONS,
        "turn_bought",
        1,
        "()",
        "bought",
        "1 when something was bought this turn: no more Treasures",
    );
    pub const TURN_KIND: Field = Field::after(
        &TURN_BOUGHT,
        "turn_kind",
        1,
        "()",
        "outpost_turn, possessed_turn",
        "0 an ordinary turn, 1 Outpost's extra turn, 2 a turn under Possession",
    );
    pub const PREVIOUS_TURN_SAME_PLAYER: Field = Field::after(
        &TURN_KIND,
        "previous_turn_same_player",
        1,
        "()",
        "previous_turn_same_player",
        "1 when the turn before this one was the turn player's too",
    );
    pub const OUTPOST_PLAYED: Field = Field::after(
        &PREVIOUS_TURN_SAME_PLAYER,
        "outpost_played",
        1,
        "()",
        "outpost_played",
        "1 when an Outpost's own instructions were followed this turn; 0 for one used for a Way",
    );
    pub const NO_ACTION_BUYS: Field = Field::after(
        &OUTPOST_PLAYED,
        "no_action_buys",
        1,
        "()",
        "no_action_buys",
        "1 when Deluded holds this Buy phase: no Action may be bought",
    );
    pub const ENVIOUS_TREASURE: Field = Field::after(
        &NO_ACTION_BUYS,
        "envious_treasure",
        1,
        "()",
        "envious_treasure",
        "1 when Envious holds this Buy phase: Silver and Gold make one coin",
    );
    pub const CLEANUP_DRAW: Field =
        Field::after(&ENVIOUS_TREASURE, "cleanup_draw", 1, "()", "cleanup_draw", "cards this turn's Clean-up draws");
    pub const TURN_PLAYED: Field = Field::after(
        &CLEANUP_DRAW,
        "turn_played",
        KINDS,
        "(63,)",
        "plays",
        "plays of each kind slot this turn, at most 255",
    );
    pub const MOUSE_PLAYED: Field = Field::after(
        &TURN_PLAYED,
        "mouse_played",
        1,
        "()",
        "mouse, plays",
        "plays of Way of the Mouse's card this turn, which has no kind slot; 0 without the Way",
    );
    pub const PILE_TRAIT: Field = Field::after(
        &MOUSE_PLAYED,
        "pile_trait",
        KINDS,
        "(63,)",
        "traits",
        "card number of the Trait on the pile of each kind slot; -1 when none",
    );
    pub const COFFERS: Field = Field::after(&PILE_TRAIT, "coffers", 2, "(2,)", "coffers", "Coffers each player holds");
    pub const VILLAGERS: Field =
        Field::after(&COFFERS, "villagers", 2, "(2,)", "villagers", "Villagers each player holds");
    pub const FAVORS: Field = Field::after(&VILLAGERS, "favors", 2, "(2,)", "favors", "Favors each player holds");
    pub const MINUS_CARD: Field =
        Field::after(&FAVORS, "minus_card", 2, "(2,)", "minus_card", "1 when the player holds their -1 Card token");
    pub const MINUS_COIN: Field =
        Field::after(&MINUS_CARD, "minus_coin", 2, "(2,)", "minus_coin", "1 when the player holds their -1 coin token");
    pub const JOURNEY: Field = Field::after(
        &MINUS_COIN,
        "journey_face_down",
        2,
        "(2,)",
        "journey_face_down",
        "1 when the player's Journey token lies face down",
    );
    pub const PROJECTS: Field = Field::after(
        &JOURNEY,
        "projects",
        2 * PROJECT_CUBES,
        "(2,2)",
        "projects",
        "card numbers of the Projects each player has a cube on, ascending; -1 past the last",
    );
    pub const ARTIFACTS: Field = Field::after(
        &PROJECTS,
        "artifacts",
        Artifact::COUNT,
        "(5,)",
        "holder",
        "player who holds each Artifact (Flag, Horn, Key, Lantern, Treasure Chest); -1 when nobody",
    );
    pub const PICKED: Field = Field::after(
        &ARTIFACTS,
        "picked",
        KINDS,
        "(63,)",
        "picked",
        "cards of each kind slot the actor has already picked in the set the decision takes; they still lie where they were",
    );
    pub const ANSWERED: Field = Field::after(
        &PICKED,
        "answered",
        EFFECT_MODES,
        "(6,)",
        "answered",
        "times the actor has already chosen each mode in the effect that asks (Sentry's first card); 0 for the other player",
    );
    pub const PLAYS_OWED: Field = Field::after(
        &ANSWERED,
        "plays_owed",
        KINDS,
        "(63,)",
        "plays_owed",
        "times effects in progress will still play the card of each kind slot again (Throne Room)",
    );
    pub const OWED_AT: Field = Field::after(
        &PLAYS_OWED,
        "owed_at",
        KINDS,
        "(63,)",
        "plays_owed",
        "which of the next 15 plays still owed are of the kind slot's card: bit i for the play that i others come before",
    );
    pub const HAND_SHOWN: Field = Field::after(
        &OWED_AT,
        "hand_shown",
        KINDS,
        "(63,)",
        "hand_shown",
        "cards of each kind slot in the viewer's own hand that the other player knows are there",
    );
    pub const DISCARD_SHOWN: Field = Field::after(
        &HAND_SHOWN,
        "discard_shown",
        KINDS,
        "(63,)",
        "discard_shown",
        "cards of each kind slot in the viewer's own discard pile that the other player knows are there",
    );
    pub const DECK_SHOWN: Field = Field::after(
        &DISCARD_SHOWN,
        "deck_shown",
        2,
        "(2,)",
        "deck_shown",
        "which of the top 15 cards of each deck the player who is not the viewer has seen: bit i for position i from the top",
    );

    pub const ALL: [Field; 59] = [
        VERSION,
        VIEWER,
        DECIDING,
        ACTOR,
        SUBJECT,
        ASKER_KIND,
        ASKER,
        STEP,
        LISTED,
        LEGAL_LEN,
        OVER,
        VP,
        WINNER,
        TURNS,
        PHASE,
        TURN_PLAYER,
        TURN_NUMBER,
        DISCARD_TOP,
        DEBT,
        LANDSCAPES,
        MOUSE,
        INHERITED_BOUGHT,
        INHERITED_CARD,
        KIND_COUNT,
        SIZE,
        CARD,
        KNOWN,
        UNKNOWN,
        DECK_POSITION,
        LEGAL,
        TURN_ACTIONS,
        TURN_BUYS,
        TURN_COINS,
        TURN_POTIONS,
        TURN_BOUGHT,
        TURN_KIND,
        PREVIOUS_TURN_SAME_PLAYER,
        OUTPOST_PLAYED,
        NO_ACTION_BUYS,
        ENVIOUS_TREASURE,
        CLEANUP_DRAW,
        TURN_PLAYED,
        MOUSE_PLAYED,
        PILE_TRAIT,
        COFFERS,
        VILLAGERS,
        FAVORS,
        MINUS_CARD,
        MINUS_COIN,
        JOURNEY,
        PROJECTS,
        ARTIFACTS,
        PICKED,
        ANSWERED,
        PLAYS_OWED,
        OWED_AT,
        HAND_SHOWN,
        DISCARD_SHOWN,
        DECK_SHOWN,
    ];
}

/// Every field in row order.
pub const FIELDS: [Field; 59] = field::ALL;
/// Entries in one row.
pub const LEN: usize = field::DECK_SHOWN.offset + field::DECK_SHOWN.len;

/// The kinds of one game, ascending by card number. A game's kinds never change, so a caller
/// finds them once, from the game's first observation, and passes them to every `encode` of
/// that game.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kinds {
    len: u8,
    ids: [CardId; KINDS],
    /// Where each kind is in `Observation::kinds`.
    at: [u8; KINDS],
}

/// The card with number `n`, `n < CARD_COUNT`.
fn card(n: usize) -> CardId {
    match Choice::from_index(Choice::FIRST_CARD + n as u16) {
        Some(Choice::Card(c)) => c,
        _ => unreachable!("every number below CARD_COUNT is a card choice"),
    }
}

impl Kinds {
    /// Every kind of the game that the observation places or counts somewhere. Every card of the
    /// game is in some zone or among the other player's `unknown` cards, and every kind starts with a
    /// pile or, an Heirloom, with a card in each player's deck, so only Way of the Mouse's card,
    /// which no zone holds, is left out.
    pub fn of(obs: &Observation) -> Kinds {
        let mut there = obs.unknown_by_kind();
        for zone in ZONES.into_iter().filter(|&z| obs.size(z) > 0) {
            for (sum, n) in there.iter_mut().zip(obs.known_by_kind(zone)) {
                *sum |= n;
            }
        }
        let of_game = obs.kinds().iter().enumerate().filter(|&(i, _)| there[i] > 0);
        let mut found: Vec<(CardId, u8)> = of_game.map(|(i, &c)| (c, i as u8)).collect();
        found.sort_unstable();
        let mut k = Kinds { len: found.len() as u8, ids: [card(0); KINDS], at: [0; KINDS] };
        for (j, (c, i)) in found.into_iter().enumerate() {
            (k.ids[j], k.at[j]) = (c, i);
        }
        k
    }

    pub fn as_slice(&self) -> &[CardId] {
        &self.ids[..self.len as usize]
    }
}

/// The cards and landscapes that give victory tokens.
pub(crate) const TOKEN_GIVERS: [CardId; 11] = [
    id::GROUNDSKEEPER,
    id::TOMB,
    id::CHARIOT_RACE,
    id::SACRIFICE,
    id::DOMINATE,
    id::RITUAL,
    id::WEDDING,
    id::SALT_THE_EARTH,
    id::MONUMENT,
    id::BISHOP,
    id::COLLECTION,
];

const WINDOW_CARD: &str =
    "encoding version 8 has no field for the card a window is about or whether it still lies there";

/// The cards that put cards in a place this version has no field for. Each has a pile, full when
/// `check_setup` reads it.
const NO_FIELD: [(CardId, &str); 36] = [
    (id::ENCHANTRESS, "encoding version 8 has no field for the effects that last until a player's next turn"),
    (id::LIGHTHOUSE, "encoding version 8 has no field for the effects that last until a player's next turn"),
    (id::SWAMP_HAG, "encoding version 8 has no field for the effects that last until a player's next turn"),
    (id::PRIEST, "encoding version 8 has no field for the effects that act on each trash of the turn"),
    (id::GALLERIA, "encoding version 8 has no field for the effects that act on each gain of the turn"),
    (id::ISLAND, "encoding version 8 has no field for the Island mats"),
    (id::HAVEN, "encoding version 8 has no field for cards that wait set aside"),
    (id::ARCHIVE, "encoding version 8 has no field for cards that wait set aside"),
    (id::GEAR, "encoding version 8 has no field for cards that wait set aside"),
    (id::CRYPT, "encoding version 8 has no field for cards that wait set aside"),
    (id::NATIVE_VILLAGE, "encoding version 8 has no field for the Native Village mats"),
    (id::HIGHWAY, "encoding version 8 has no field for the turn's cost reduction"),
    (id::BRIDGE, "encoding version 8 has no field for the turn's cost reduction"),
    (id::INVENTOR, "encoding version 8 has no field for the turn's cost reduction"),
    (id::FOOL, "encoding version 8 has no field for the States"),
    (id::HAGGLER, "encoding version 8 has no field for the effects that act on each gain of the turn"),
    (id::HOARD, "encoding version 8 has no field for the effects that act on each gain of the turn"),
    (id::WATCHTOWER, WINDOW_CARD),
    (id::TUNNEL, WINDOW_CARD),
    (id::DEN_OF_SIN, WINDOW_CARD),
    (id::TRACKER, "encoding version 8 has no field for the effects that act on each gain of the turn"),
    (id::TIARA, "encoding version 8 has no field for the effects that act on each gain of the turn"),
    (id::MONKEY, "encoding version 8 has no field for the effects that last until a player's next turn"),
    (id::GUARDIAN, "encoding version 8 has no field for the effects that last until a player's next turn"),
    (id::HAUNTED_WOODS, "encoding version 8 has no field for the effects that last until a player's next turn"),
    (id::CORSAIR, "encoding version 8 has no field for the effects that last until a player's next turn"),
    (id::FRIGATE, "encoding version 8 has no field for the effects that last until a player's next turn"),
    (
        id::HIRELING,
        "encoding version 8 has no field for the effects that last for the rest of the game or until an event",
    ),
    (
        id::SAMURAI,
        "encoding version 8 has no field for the effects that last for the rest of the game or until an event",
    ),
    (
        id::ABUNDANCE,
        "encoding version 8 has no field for the effects that last for the rest of the game or until an event",
    ),
    (
        id::SECLUDED_SHRINE,
        "encoding version 8 has no field for the effects that last for the rest of the game or until an event",
    ),
    (
        id::ROAD_NETWORK,
        "encoding version 8 has no field for the effects that last for the rest of the game or until an event",
    ),
    (id::PROCESSION, "encoding version 8 has no field for the trash and the gain that wait for a play to end"),
    (id::SPECIALIST, "encoding version 8 has no field for the card a question is about"),
    (id::CROWN, "encoding version 8 is not checked with an Action played in the Buy phase"),
    (id::CRYSTAL_BALL, "encoding version 8 is not checked with an Action played in the Buy phase"),
];

/// The cards that bring the pile of Ruins.
const LOOTERS: [CardId; 1] = [id::CULTIST];

/// `Capacity` when the game holds more cards than one deck's positions in a row (`DECK`): a deck
/// can hold every card of the game, so only a game of at most `DECK` cards is certain to encode.
/// The row carries every landscape's identity (`landscapes`, `mouse`, `inherited_*`, `pile_trait`).
/// Tomb is refused (`NotEncoded`): no field holds the victory tokens the players have during the
/// game, and so is every card that gives them (`TOKEN_GIVERS`). So is Druid: no field holds its three Boons. Bard, Idol and Pixie
/// are accepted: the cards The River's Gift still owes them are in no row, as no waiting effect is,
/// and the row names no Boon of theirs to tell it by. Werewolf, Skulk, Cursed Village and Fool are
/// refused: no field holds the States, nor which Hexes are left. So are
/// Haven, Archive, Gear, Crypt, Island and Native Village, in the kingdom or as Way of the Mouse's card: no field holds the
/// cards on the players' mats, nor those that wait set aside. Highway, Bridge and Inventor are refused: no field holds how
/// much the costs are lowered. Obelisk is refused: no field holds the pile it chose. A pile of
/// several kinds is refused: no field holds the order of its cards, whose top alone can be had. Haggler,
/// Hoard, Galleria, Tracker, Tiara, Way of the Seal and Travelling Fair are refused, and Collection by its
/// tokens: no field holds how many effects of theirs act on a gain of the turn. Desperation is refused: no field says
/// it was bought this turn. Procession and Specialist are refused: no field
/// says what waits below a play of theirs, or which card a Specialist asks about. Crown and Crystal
/// Ball are refused until rows of a Buy phase with Actions in it are checked.
/// a card gained that the row does not name. The other Allies are accepted: `favors` holds what pays them.
/// Asceticism is refused: no field holds the number agreed to so far.
/// Pooka is no refusal: its Heirloom is a kind of the row (`card`), placed
/// as any other card is, and the Supply never holds one.
/// Called when a game is set up for the batch environment or the Python binding.
pub fn check_setup(obs: &Observation) -> Result<(), SetupError> {
    let in_game =
        |&c: &CardId| obs.landscapes().contains(&c) || obs.known(Zone::Supply, c) > 0 || obs.mouse() == Some(c);
    if let Some(&card) = TOKEN_GIVERS.iter().find(|&c| in_game(c)) {
        return Err(SetupError::NotEncoded { card, why: "encoding version 8 has no field for victory tokens" });
    }
    if in_game(&id::OBELISK) {
        return Err(SetupError::NotEncoded {
            card: id::OBELISK,
            why: "encoding version 8 has no field for Obelisk's pile",
        });
    }
    if let Some(first) = obs.first_of_columns() {
        // No kingdom names the Ruins: the card that brings them is refused.
        let brings = LOOTERS.iter().copied().find(|c| first == id::ABANDONED_MINE && in_game(c));
        let card = brings.unwrap_or(first);
        return Err(SetupError::NotEncoded {
            card,
            why: "encoding version 8 has no field for the order of a pile of several kinds",
        });
    }
    if obs.druid_boons().next().is_some() {
        return Err(SetupError::NotEncoded {
            card: id::DRUID,
            why: "encoding version 8 has no field for Druid's Boons",
        });
    }
    if obs.landscapes().contains(&id::TRAPPERS_LODGE) {
        return Err(SetupError::NotEncoded { card: id::TRAPPERS_LODGE, why: WINDOW_CARD });
    }
    if obs.landscapes().contains(&id::DESPERATION) {
        return Err(SetupError::NotEncoded {
            card: id::DESPERATION,
            why: "encoding version 8 has no field for the Events bought this turn",
        });
    }
    if let Some(&card) = [id::WAY_OF_THE_SEAL, id::TRAVELLING_FAIR].iter().find(|c| obs.landscapes().contains(c)) {
        return Err(SetupError::NotEncoded {
            card,
            why: "encoding version 8 has no field for the effects that act on each gain of the turn",
        });
    }
    if obs.landscapes().contains(&id::ASCETICISM) {
        return Err(SetupError::NotEncoded {
            card: id::ASCETICISM,
            why: "encoding version 8 has no field for the coins agreed so far",
        });
    }
    if obs.has_hexes() {
        let card = [id::WEREWOLF, id::SKULK, id::CURSED_VILLAGE].into_iter().find(in_game).unwrap_or(id::WEREWOLF);
        return Err(SetupError::NotEncoded { card, why: "encoding version 8 has no field for the States" });
    }
    let no_field = NO_FIELD.iter().find(|&&(c, _)| in_game(&c));
    if let Some(&(card, why)) = no_field {
        return Err(SetupError::NotEncoded { card, why });
    }
    fits(ZONES.iter().map(|&z| usize::from(obs.size(z))).sum())
}

fn fits(cards: usize) -> Result<(), SetupError> {
    if cards > DECK {
        return Err(SetupError::Capacity {
            what: "cards in the game that a row of encoding version 8 can encode",
            need: cards,
            max: DECK,
        });
    }
    Ok(())
}

/// A value of an observation that its field cannot hold in this version. In a game the batch
/// environment runs, the turn limit stays below `MAX_TURN` and `check_setup` refuses a game whose
/// deck could pass `DECK`. A turn's coins are the one value the setup does not bound: the engine
/// counts to 65,535 and the row holds 32,767.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EncodeError {
    pub field: &'static str,
    pub value: u16,
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} does not fit encoding version {VERSION}", self.field, self.value)
    }
}

fn int(value: u16, field: &'static str) -> Result<i16, EncodeError> {
    i16::try_from(value).map_err(|_| EncodeError { field, value })
}

fn player_number(p: Player) -> i16 {
    p.index() as i16
}

fn phase_number(p: Phase) -> i16 {
    match p {
        Phase::Start => 0,
        Phase::Action => 1,
        Phase::Treasure => 2,
        Phase::Buy => 3,
        Phase::Night => 4,
        Phase::Cleanup => 5,
    }
}

fn card_number(c: CardId) -> i16 {
    c.index() as i16
}

/// Fills the per-kind `field` with 0 and adds each number of `counts` in its card's slot.
fn kind_counts(row: &mut [i16], field: &Field, ids: &[CardId], counts: impl Iterator<Item = (CardId, u8)>) {
    let slots = &mut row[field.offset..field.offset + KINDS];
    slots.fill(0);
    for (c, n) in counts {
        let j = ids.iter().position(|&k| k == c).expect("a counted card is a kind of the game");
        slots[j] += i16::from(n);
    }
}

/// Fills `plays_owed` and `owed_at` from the plays owed, the next to come first.
fn owed_plays(row: &mut [i16], ids: &[CardId], owed: impl Iterator<Item = (CardId, u8)>) {
    let (counts, order) = row[field::PLAYS_OWED.offset..].split_at_mut(KINDS);
    let order = &mut order[..KINDS];
    counts.fill(0);
    order.fill(0);
    let mut before = 0;
    for (c, n) in owed {
        let j = ids.iter().position(|&k| k == c).expect("a card played again is a kind of the game");
        counts[j] += i16::from(n);
        for i in before..(before + usize::from(n)).min(OWED_PLAYS) {
            order[j] |= 1 << i;
        }
        before += usize::from(n);
    }
}

/// Writes `obs` into `row`, which holds exactly `LEN` entries. `kinds` are the kinds of the
/// observed game (`Kinds::of`). On `Err` the row is partly written.
pub fn encode(obs: &Observation, kinds: &Kinds, row: &mut [i16]) -> Result<(), EncodeError> {
    use field as f;
    assert_eq!(row.len(), LEN, "an encoded row holds encode::LEN entries");
    row[f::VERSION.offset] = VERSION;
    row[f::VIEWER.offset] = player_number(obs.viewer());

    let d = obs.decision();
    row[f::DECIDING.offset] = d.is_some() as i16;
    let (actor, subject, asker_kind, asker, step) = match d {
        Some(d) => {
            let (kind, asker) = match d.kind.asker {
                Asker::Turn(p) => (0, phase_number(p)),
                Asker::Card(c) => (1, card_number(c)),
            };
            (player_number(d.actor), player_number(d.subject), kind, asker, d.kind.step as i16)
        }
        None => (-1, -1, -1, -1, -1),
    };
    row[f::ACTOR.offset] = actor;
    row[f::SUBJECT.offset] = subject;
    row[f::ASKER_KIND.offset] = asker_kind;
    row[f::ASKER.offset] = asker;
    row[f::STEP.offset] = step;

    let legal = obs.legal();
    let choices = legal.as_ref().map_or(&[][..], Legal::as_slice);
    row[f::LISTED.offset] = legal.is_some() as i16;
    row[f::LEGAL_LEN.offset] = choices.len() as i16;
    let out = &mut row[f::LEGAL.offset..f::LEGAL.offset + f::LEGAL.len];
    out.fill(-1);
    for (o, c) in out.iter_mut().zip(choices) {
        *o = c.index() as i16;
    }

    let r = obs.result();
    row[f::OVER.offset] = r.is_some() as i16;
    let vp = r.map_or([0; 2], |r| r.vp);
    row[f::VP.offset] = vp[0];
    row[f::VP.offset + 1] = vp[1];
    row[f::WINNER.offset] = r.and_then(|r| r.winner).map_or(-1, player_number);
    row[f::TURNS.offset] = int(r.map_or(0, |r| r.turns), "the final turn number")?;
    row[f::PHASE.offset] = phase_number(obs.phase());
    row[f::TURN_PLAYER.offset] = player_number(obs.turn_player());
    row[f::TURN_NUMBER.offset] = int(obs.turn_number(), "the turn number")?;
    for (i, p) in [P0, P1].into_iter().enumerate() {
        row[f::DECK_SHOWN.offset + i] = obs.deck_shown(p) as i16;
        row[f::DISCARD_TOP.offset + i] = obs.discard_top(p).map_or(-1, card_number);
        // The row holds no more: no choice differs between Debts that large.
        row[f::DEBT.offset + i] = obs.debt(p).min(i16::MAX as u32) as i16;
        row[f::COFFERS.offset + i] = int(obs.coffers(p).into(), "the Coffers")?;
        row[f::VILLAGERS.offset + i] = int(obs.villagers(p).into(), "the Villagers")?;
        row[f::FAVORS.offset + i] = int(obs.favors(p), "the Favors")?;
        row[f::MINUS_CARD.offset + i] = obs.minus_card(p) as i16;
        row[f::MINUS_COIN.offset + i] = obs.minus_coin(p) as i16;
        row[f::JOURNEY.offset + i] = obs.journey_face_down(p) as i16;
        let mut cubes: Vec<i16> = obs.projects(p).map(card_number).collect();
        cubes.sort_unstable();
        cubes.resize(PROJECT_CUBES, -1);
        let at = f::PROJECTS.offset + i * PROJECT_CUBES;
        row[at..at + PROJECT_CUBES].copy_from_slice(&cubes);
        let heir = obs.inherited(p);
        row[f::INHERITED_BOUGHT.offset + i] = heir.is_some() as i16;
        row[f::INHERITED_CARD.offset + i] = heir.flatten().map_or(-1, card_number);
    }
    for a in Artifact::ALL {
        row[f::ARTIFACTS.offset + a as usize] = obs.holder(a).map_or(-1, |p| p.index() as i16);
    }
    let named = obs.landscapes();
    assert!(named.len() <= MAX_LANDSCAPES, "the engine holds at most {MAX_LANDSCAPES} landscapes");
    let slots = &mut row[f::LANDSCAPES.offset..f::LANDSCAPES.offset + MAX_LANDSCAPES];
    slots.fill(-1);
    for (o, c) in slots.iter_mut().zip(named) {
        *o = card_number(*c);
    }
    if named.len() > 1 {
        slots[..named.len()].sort_unstable();
    }
    row[f::MOUSE.offset] = obs.mouse().map_or(-1, card_number);

    let ids = kinds.as_slice();
    let at = &kinds.at[..ids.len()];
    debug_assert!(
        ids.iter().zip(at).all(|(c, &i)| obs.kinds().get(usize::from(i)) == Some(c)),
        "`Kinds` of a game with other cards, or with these in another order"
    );
    row[f::KIND_COUNT.offset] = ids.len() as i16;
    let cards = &mut row[f::CARD.offset..f::CARD.offset + KINDS];
    cards.fill(-1);
    for (o, &c) in cards.iter_mut().zip(ids) {
        *o = card_number(c);
    }
    row[f::KNOWN.offset..f::KNOWN.offset + f::KNOWN.len].fill(0);
    for (z, zone) in ZONES.into_iter().enumerate() {
        let size = obs.size(zone);
        row[f::SIZE.offset + z] = int(size, "a zone's size")?;
        if size == 0 {
            continue;
        }
        let counts = obs.known_by_kind(zone);
        let known = &mut row[f::KNOWN.offset + z * KINDS..f::KNOWN.offset + (z + 1) * KINDS];
        for (o, &i) in known.iter_mut().zip(at) {
            *o = i16::from(counts[i as usize]);
        }
    }
    let unknown = &mut row[f::UNKNOWN.offset..f::UNKNOWN.offset + KINDS];
    unknown.fill(0);
    let counts = obs.unknown_by_kind();
    for (o, &i) in unknown.iter_mut().zip(at) {
        *o = i16::from(counts[i as usize]);
    }
    row[f::TURN_PLAYED.offset..f::TURN_PLAYED.offset + KINDS].fill(0);
    row[f::MOUSE_PLAYED.offset] = 0;
    for (c, n) in obs.plays() {
        let at = match ids.iter().position(|&k| k == c) {
            Some(j) => f::TURN_PLAYED.offset + j,
            None => {
                assert_eq!(obs.mouse(), Some(c), "a play of a card that is no kind of the game");
                f::MOUSE_PLAYED.offset
            }
        };
        row[at] = i16::from(n);
    }
    kind_counts(row, &f::PICKED, ids, obs.picked());
    owed_plays(row, ids, obs.plays_owed());
    kind_counts(row, &f::HAND_SHOWN, ids, obs.hand_shown());
    kind_counts(row, &f::DISCARD_SHOWN, ids, obs.discard_shown());
    for (o, n) in row[f::ANSWERED.offset..].iter_mut().zip(obs.answered()) {
        *o = i16::from(n);
    }
    let on_piles = &mut row[f::PILE_TRAIT.offset..f::PILE_TRAIT.offset + KINDS];
    on_piles.fill(-1);
    for (card, pile) in obs.traits() {
        let j = ids.iter().position(|&c| c == pile).expect("a Trait's pile is a kind of the game");
        on_piles[j] = card_number(card);
    }

    for (i, p) in [P0, P1].into_iter().enumerate() {
        let at = f::DECK_POSITION.offset + i * DECK;
        let positions = &mut row[at..at + DECK];
        let size = obs.size(Zone::Deck(p));
        let len = size as usize;
        if len > DECK {
            return Err(EncodeError { field: "a deck's size", value: size });
        }
        for (depth, o) in positions[..len].iter_mut().enumerate() {
            *o = match obs.deck_position(p, depth as u16) {
                Some(Position::Known(c)) => card_number(c),
                Some(Position::Unknown) => UNKNOWN_POSITION,
                None => unreachable!("a position above the deck's size"),
            };
        }
        positions[len..].fill(NO_POSITION);
    }

    // Written last: before the per-kind blocks these writes made `actor_row` 4 to 8 percent
    // slower (measured with examples/speed.rs; the cause is not known).
    row[f::TURN_ACTIONS.offset] = i16::from(obs.actions());
    row[f::TURN_BUYS.offset] = i16::from(obs.buys());
    row[f::TURN_COINS.offset] = int(obs.coins(), "the turn's coins")?;
    row[f::TURN_POTIONS.offset] = i16::from(obs.potions());
    row[f::TURN_BOUGHT.offset] = obs.bought() as i16;
    row[f::TURN_KIND.offset] = match (obs.outpost_turn(), obs.possessed_turn()) {
        (true, _) => OUTPOST_TURN,
        (_, true) => POSSESSED_TURN,
        _ => ORDINARY_TURN,
    };
    row[f::PREVIOUS_TURN_SAME_PLAYER.offset] = obs.previous_turn_same_player() as i16;
    row[f::OUTPOST_PLAYED.offset] = obs.outpost_played() as i16;
    row[f::NO_ACTION_BUYS.offset] = obs.no_action_buys() as i16;
    row[f::ENVIOUS_TREASURE.offset] = obs.envious_treasure() as i16;
    row[f::CLEANUP_DRAW.offset] = i16::from(obs.cleanup_draw());
    Ok(())
}

/// The action indices an encoded row lists as legal, in the engine's order; empty when the
/// viewer is not the one deciding.
pub fn legal_indices(row: &[i16]) -> &[i16] {
    &field::LEGAL.of(row)[..field::LEGAL_LEN.at(row) as usize]
}

/// The readers of `Observation`, answered from an encoded row alone.
#[derive(Clone, Copy, Debug)]
pub struct Decoded<'a> {
    row: &'a [i16],
}

fn player(v: i16) -> Player {
    match v {
        0 => P0,
        1 => P1,
        _ => panic!("player number {v} in an encoded row"),
    }
}

impl<'a> Decoded<'a> {
    pub fn new(row: &'a [i16]) -> Decoded<'a> {
        assert_eq!(row.len(), LEN, "an encoded row holds encode::LEN entries");
        assert_eq!(row[0], VERSION, "a row of another encoding version");
        Decoded { row }
    }

    pub fn viewer(&self) -> Player {
        player(field::VIEWER.at(self.row))
    }

    pub fn decision(&self) -> Option<Decision> {
        use field as f;
        if f::DECIDING.at(self.row) == 0 {
            return None;
        }
        let asker = match f::ASKER_KIND.at(self.row) {
            0 => Asker::Turn(PHASES[f::ASKER.at(self.row) as usize]),
            _ => Asker::Card(card(f::ASKER.at(self.row) as usize)),
        };
        Some(Decision {
            actor: player(f::ACTOR.at(self.row)),
            subject: player(f::SUBJECT.at(self.row)),
            kind: DecisionKind { asker, step: f::STEP.at(self.row) as u8 },
        })
    }

    /// The legal choices in the engine's order, when the viewer is the actor.
    pub fn legal(&self) -> Option<Vec<Choice>> {
        use field as f;
        if f::LISTED.at(self.row) == 0 {
            return None;
        }
        let n = f::LEGAL_LEN.at(self.row) as usize;
        Some(
            f::LEGAL.of(self.row)[..n]
                .iter()
                .map(|&i| Choice::from_index(i as u16).expect("an action index"))
                .collect(),
        )
    }

    pub fn result(&self) -> Option<GameResult> {
        use field as f;
        if f::OVER.at(self.row) == 0 {
            return None;
        }
        let vp = f::VP.of(self.row);
        let winner = f::WINNER.at(self.row);
        Some(GameResult {
            vp: [vp[0], vp[1]],
            winner: (winner >= 0).then(|| player(winner)),
            turns: f::TURNS.at(self.row) as u16,
        })
    }

    pub fn phase(&self) -> Phase {
        PHASES[field::PHASE.at(self.row) as usize]
    }

    pub fn turn_player(&self) -> Player {
        player(field::TURN_PLAYER.at(self.row))
    }

    pub fn turn_number(&self) -> u16 {
        field::TURN_NUMBER.at(self.row) as u16
    }

    pub fn size(&self, zone: Zone) -> u16 {
        field::SIZE.of(self.row)[zone_index(zone)] as u16
    }

    fn slot(&self, c: CardId) -> Option<usize> {
        let n = field::KIND_COUNT.at(self.row) as usize;
        field::CARD.of(self.row)[..n].iter().position(|&x| x == card_number(c))
    }

    pub fn known(&self, zone: Zone, c: CardId) -> u8 {
        let Some(j) = self.slot(c) else { return 0 };
        field::KNOWN.of(self.row)[zone_index(zone) * KINDS + j] as u8
    }

    pub fn unknown(&self, c: CardId) -> u8 {
        self.slot(c).map_or(0, |j| field::UNKNOWN.of(self.row)[j] as u8)
    }

    pub fn discard_top(&self, p: Player) -> Option<CardId> {
        let v = field::DISCARD_TOP.of(self.row)[p.index()];
        (v >= 0).then(|| card(v as usize))
    }

    pub fn debt(&self, p: Player) -> u32 {
        field::DEBT.of(self.row)[p.index()] as u32
    }

    pub fn coffers(&self, p: Player) -> u16 {
        field::COFFERS.of(self.row)[p.index()] as u16
    }

    pub fn villagers(&self, p: Player) -> u16 {
        field::VILLAGERS.of(self.row)[p.index()] as u16
    }

    pub fn favors(&self, p: Player) -> u16 {
        field::FAVORS.of(self.row)[p.index()] as u16
    }

    pub fn minus_card(&self, p: Player) -> bool {
        field::MINUS_CARD.of(self.row)[p.index()] != 0
    }

    pub fn minus_coin(&self, p: Player) -> bool {
        field::MINUS_COIN.of(self.row)[p.index()] != 0
    }

    pub fn journey_face_down(&self, p: Player) -> bool {
        field::JOURNEY.of(self.row)[p.index()] != 0
    }

    /// The Projects `p` has a cube on, ascending by card number.
    pub fn projects(&self, p: Player) -> Vec<CardId> {
        let cubes = &field::PROJECTS.of(self.row)[p.index() * PROJECT_CUBES..][..PROJECT_CUBES];
        cubes.iter().take_while(|&&v| v >= 0).map(|&v| card(v as usize)).collect()
    }

    pub fn holder(&self, a: Artifact) -> Option<Player> {
        let held = field::ARTIFACTS.of(self.row)[a as usize];
        [Player::P0, Player::P1].into_iter().find(|p| p.index() as i16 == held)
    }

    /// The landscapes of the game, ascending by card number.
    pub fn landscapes(&self) -> Vec<CardId> {
        field::LANDSCAPES.of(self.row).iter().take_while(|&&v| v >= 0).map(|&v| card(v as usize)).collect()
    }

    pub fn mouse(&self) -> Option<CardId> {
        let v = field::MOUSE.at(self.row);
        (v >= 0).then(|| card(v as usize))
    }

    pub fn inherited(&self, p: Player) -> Option<Option<CardId>> {
        let v = field::INHERITED_CARD.of(self.row)[p.index()];
        (field::INHERITED_BOUGHT.of(self.row)[p.index()] == 1).then(|| (v >= 0).then(|| card(v as usize)))
    }

    pub fn actions(&self) -> u8 {
        field::TURN_ACTIONS.at(self.row) as u8
    }

    pub fn buys(&self) -> u8 {
        field::TURN_BUYS.at(self.row) as u8
    }

    pub fn coins(&self) -> u16 {
        field::TURN_COINS.at(self.row) as u16
    }

    pub fn potions(&self) -> u8 {
        field::TURN_POTIONS.at(self.row) as u8
    }

    pub fn bought(&self) -> bool {
        field::TURN_BOUGHT.at(self.row) == 1
    }

    pub fn outpost_turn(&self) -> bool {
        field::TURN_KIND.at(self.row) == OUTPOST_TURN
    }

    pub fn possessed_turn(&self) -> bool {
        field::TURN_KIND.at(self.row) == POSSESSED_TURN
    }

    pub fn previous_turn_same_player(&self) -> bool {
        field::PREVIOUS_TURN_SAME_PLAYER.at(self.row) == 1
    }

    pub fn outpost_played(&self) -> bool {
        field::OUTPOST_PLAYED.at(self.row) == 1
    }

    pub fn no_action_buys(&self) -> bool {
        field::NO_ACTION_BUYS.at(self.row) == 1
    }

    pub fn envious_treasure(&self) -> bool {
        field::ENVIOUS_TREASURE.at(self.row) == 1
    }

    pub fn cleanup_draw(&self) -> u8 {
        field::CLEANUP_DRAW.at(self.row) as u8
    }

    /// The cards played this turn and their plays, ascending by card number.
    pub fn plays(&self) -> Vec<(CardId, u8)> {
        let in_slots = field::CARD.of(self.row).iter().zip(field::TURN_PLAYED.of(self.row));
        let mut plays: Vec<(CardId, u8)> =
            in_slots.filter(|(_, &n)| n > 0).map(|(&c, &n)| (card(c as usize), n as u8)).collect();
        let mouse_played = field::MOUSE_PLAYED.at(self.row);
        if mouse_played > 0 {
            plays.push((self.mouse().expect("plays of the Way's card without it"), mouse_played as u8));
        }
        plays.sort_unstable();
        plays
    }

    /// The kinds with a number above 0 in the per-kind `f`, ascending by card number.
    fn counted(&self, f: &Field) -> Vec<(CardId, u8)> {
        let slots = field::CARD.of(self.row).iter().zip(f.of(self.row));
        slots.filter(|(_, &n)| n > 0).map(|(&c, &n)| (card(c as usize), n as u8)).collect()
    }

    pub fn picked(&self) -> Vec<(CardId, u8)> {
        self.counted(&field::PICKED)
    }

    /// The plays owed, summed by card.
    pub fn plays_owed(&self) -> Vec<(CardId, u8)> {
        self.counted(&field::PLAYS_OWED)
    }

    pub fn hand_shown(&self) -> Vec<(CardId, u8)> {
        self.counted(&field::HAND_SHOWN)
    }

    pub fn discard_shown(&self) -> Vec<(CardId, u8)> {
        self.counted(&field::DISCARD_SHOWN)
    }

    pub fn answered(&self) -> [u8; EFFECT_MODES] {
        let mut times = field::ANSWERED.of(self.row).iter().map(|&n| n as u8);
        [(); EFFECT_MODES].map(|()| times.next().expect("a mode"))
    }

    /// The cards of the plays owed, the next to come first: the first `OWED_PLAYS` of them.
    pub fn owed_order(&self) -> Vec<CardId> {
        let at = field::OWED_AT.of(self.row);
        let of = |i: usize| at.iter().position(|&bits| bits >> i & 1 != 0);
        (0..OWED_PLAYS).map_while(of).map(|j| card(field::CARD.of(self.row)[j] as usize)).collect()
    }

    pub fn deck_shown(&self, p: Player) -> u16 {
        field::DECK_SHOWN.of(self.row)[p.index()] as u16
    }

    /// Each Trait and the pile it is on, in the piles' kind order.
    pub fn traits(&self) -> Vec<(CardId, CardId)> {
        let piles = field::CARD.of(self.row).iter().zip(field::PILE_TRAIT.of(self.row));
        piles.filter(|(_, &t)| t >= 0).map(|(&pile, &t)| (card(t as usize), card(pile as usize))).collect()
    }

    pub fn deck_position(&self, p: Player, i: u16) -> Option<Position> {
        let deck = &field::DECK_POSITION.of(self.row)[p.index() * DECK..(p.index() + 1) * DECK];
        match *deck.get(i as usize)? {
            NO_POSITION => None,
            UNKNOWN_POSITION => Some(Position::Unknown),
            c => Some(Position::Known(card(c as usize))),
        }
    }
}

fn zone_index(zone: Zone) -> usize {
    ZONES.iter().position(|&z| z == zone).expect("every zone is in ZONES")
}

/// `counts` summed by card, ascending by card number.
fn by_card(counts: Vec<(CardId, u8)>) -> Vec<(CardId, u8)> {
    let mut sums = std::collections::BTreeMap::new();
    for (c, n) in counts {
        *sums.entry(c).or_insert(0) += n;
    }
    sums.into_iter().collect()
}

/// The first reader of `obs` whose value `row` does not give back, by name: every reader, every
/// zone, every card number, every deck position up to `DECK`. `None` when the row is lossless.
pub fn difference(obs: &Observation, row: &[i16]) -> Option<String> {
    let d = Decoded::new(row);
    let mut first: Option<String> = None;
    let mut check = |what: &dyn Fn() -> String, same: bool| {
        if !same && first.is_none() {
            first = Some(what());
        }
    };
    check(&|| "viewer".into(), d.viewer() == obs.viewer());
    check(&|| format!("decision {:?} against {:?}", d.decision(), obs.decision()), d.decision() == obs.decision());
    let legal = obs.legal().map(|l| l.as_slice().to_vec());
    check(&|| format!("legal {:?} against {:?}", d.legal(), legal), d.legal() == legal);
    check(&|| format!("result {:?} against {:?}", d.result(), obs.result()), d.result() == obs.result());
    check(&|| "phase".into(), d.phase() == obs.phase());
    check(&|| "turn_player".into(), d.turn_player() == obs.turn_player());
    check(&|| "turn_number".into(), d.turn_number() == obs.turn_number());
    let held = |a: &Artifact| d.holder(*a) == obs.holder(*a);
    check(&|| "artifacts".into(), Artifact::ALL.iter().all(held));
    let mut landscapes = obs.landscapes().to_vec();
    landscapes.sort_unstable();
    check(&|| format!("landscapes {:?} against {landscapes:?}", d.landscapes()), d.landscapes() == landscapes);
    check(&|| format!("mouse {:?} against {:?}", d.mouse(), obs.mouse()), d.mouse() == obs.mouse());
    check(&|| format!("actions {} against {}", d.actions(), obs.actions()), d.actions() == obs.actions());
    check(&|| format!("buys {} against {}", d.buys(), obs.buys()), d.buys() == obs.buys());
    check(&|| format!("coins {} against {}", d.coins(), obs.coins()), d.coins() == obs.coins());
    check(&|| format!("potions {} against {}", d.potions(), obs.potions()), d.potions() == obs.potions());
    check(&|| "bought".into(), d.bought() == obs.bought());
    check(&|| "outpost_turn".into(), d.outpost_turn() == obs.outpost_turn());
    check(&|| "possessed_turn".into(), d.possessed_turn() == obs.possessed_turn());
    check(&|| "previous_turn_same_player".into(), d.previous_turn_same_player() == obs.previous_turn_same_player());
    check(&|| "outpost_played".into(), d.outpost_played() == obs.outpost_played());
    check(&|| "no_action_buys".into(), d.no_action_buys() == obs.no_action_buys());
    check(&|| "envious_treasure".into(), d.envious_treasure() == obs.envious_treasure());
    check(&|| "cleanup_draw".into(), d.cleanup_draw() == obs.cleanup_draw());
    let mut plays: Vec<(CardId, u8)> = obs.plays().collect();
    plays.sort_unstable();
    check(&|| format!("plays {:?} against {plays:?}", d.plays()), d.plays() == plays);
    let mut traits: Vec<(CardId, CardId)> = obs.traits().collect();
    traits.sort_unstable_by_key(|&(_, pile)| pile);
    check(&|| format!("traits {:?} against {traits:?}", d.traits()), d.traits() == traits);
    let mut same_counts = |name: &str, row: Vec<(CardId, u8)>, obs: Vec<(CardId, u8)>| {
        let obs = by_card(obs);
        check(&|| format!("{name} {row:?} against {obs:?}"), row == obs);
    };
    same_counts("picked", d.picked(), obs.picked().collect());
    same_counts("plays_owed", d.plays_owed(), obs.plays_owed().collect());
    let order = obs.plays_owed().flat_map(|(c, n)| std::iter::repeat_n(c, n.into())).take(OWED_PLAYS);
    let order: Vec<CardId> = order.collect();
    same_counts("hand_shown", d.hand_shown(), obs.hand_shown().collect());
    same_counts("discard_shown", d.discard_shown(), obs.discard_shown().collect());
    check(&|| format!("owed_order {:?} against {order:?}", d.owed_order()), d.owed_order() == order);
    check(&|| format!("answered {:?} against {:?}", d.answered(), obs.answered()), d.answered() == obs.answered());
    for p in [P0, P1] {
        check(&|| format!("deck_shown of {p:?}"), d.deck_shown(p) == obs.deck_shown(p));
        check(&|| format!("discard_top of {p:?}"), d.discard_top(p) == obs.discard_top(p));
        check(&|| format!("debt of {p:?}"), d.debt(p) == obs.debt(p).min(i16::MAX as u32));
        check(&|| format!("coffers of {p:?}"), d.coffers(p) == obs.coffers(p));
        check(&|| format!("villagers of {p:?}"), d.villagers(p) == obs.villagers(p));
        check(&|| format!("favors of {p:?}"), d.favors(p) == obs.favors(p));
        check(&|| format!("minus_card of {p:?}"), d.minus_card(p) == obs.minus_card(p));
        check(&|| format!("minus_coin of {p:?}"), d.minus_coin(p) == obs.minus_coin(p));
        check(&|| format!("journey of {p:?}"), d.journey_face_down(p) == obs.journey_face_down(p));
        let mut cubes: Vec<CardId> = obs.projects(p).collect();
        cubes.sort_unstable();
        check(&|| format!("projects of {p:?}"), d.projects(p) == cubes);
        check(&|| format!("inherited of {p:?}"), d.inherited(p) == obs.inherited(p));
        for i in 0..=DECK as u16 {
            check(&|| format!("deck_position {i} of {p:?}"), d.deck_position(p, i) == obs.deck_position(p, i));
        }
    }
    for zone in ZONES {
        check(&|| format!("size of {zone:?}"), d.size(zone) == obs.size(zone));
    }
    for n in 0..CARD_COUNT {
        let c = card(n);
        check(&|| format!("unknown {}", c.name()), d.unknown(c) == obs.unknown(c));
        for zone in ZONES {
            check(&|| format!("known {} in {zone:?}", c.name()), d.known(zone, c) == obs.known(zone, c));
        }
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::id;
    use crate::selfcheck::kit::Game;
    use crate::{Kingdom, Rng, Rules, State};

    fn game(seed: u64, decisions: usize) -> (State, Kinds) {
        let mut rng = Rng::new(seed);
        let k = Kingdom::from_names(&["Village", "Smithy", "Library", "Militia", "Moat"], &[]).expect("base set");
        let mut s = k.start(Rules::default(), &mut rng).expect("set up");
        let kinds = Kinds::of(&s.observe(P0));
        for _ in 0..decisions {
            if s.decision().is_none() {
                break;
            }
            let legal = s.legal();
            s.step(legal.as_slice()[rng.below(legal.len() as u32) as usize], &mut rng).expect("legal");
        }
        (s, kinds)
    }

    #[test]
    fn the_fields_tile_the_row_in_order() {
        let mut at = 0;
        for f in FIELDS {
            assert_eq!(f.offset, at, "{} starts where the field before it ends", f.name);
            at += f.len;
        }
        assert_eq!(at, LEN);
        let names: std::collections::HashSet<&str> = FIELDS.iter().map(|f| f.name).collect();
        assert_eq!(names.len(), FIELDS.len());
        assert_eq!(field::KNOWN.len, ZONES.len() * KINDS);
        assert_eq!(field::LEGAL.len, Legal::MAX);
        for (i, &p) in PHASES.iter().enumerate() {
            assert_eq!(phase_number(p), i as i16, "PHASES lists the phases by their number");
        }
        println!("encode::LEN {LEN} bytes {}", LEN * 2);
    }

    #[test]
    fn the_kinds_are_the_basic_and_kingdom_cards_by_card_number() {
        let (s, kinds) = game(3, 0);
        let mut want: Vec<CardId> = ["Copper", "Silver", "Gold", "Estate", "Duchy", "Province", "Curse"]
            .iter()
            .chain(&["Village", "Smithy", "Library", "Militia", "Moat"])
            .map(|n| CardId::by_name(n).expect("a card"))
            .collect();
        want.sort();
        assert_eq!(kinds.as_slice(), want.as_slice());
        let (later, _) = game(3, 150);
        assert_eq!(Kinds::of(&later.observe(P1)), kinds, "a game's kinds do not change");
        assert_eq!(Kinds::of(&s.observe(P1)), kinds, "both players see the same kinds");
    }

    /// The row holds `DECK` positions a deck, the engine's deck more: a game of more cards than the
    /// row can hold is refused when it is set up for a caller that encodes, at `DECK` and no later,
    /// and every game the engine runs today is inside it.
    #[test]
    fn a_game_the_row_cannot_hold_is_refused_at_setup() {
        assert!(DECK < crate::zones::DECK_CAP, "the row is the narrower of the two");
        assert!(fits(DECK).is_ok());
        let Err(SetupError::Capacity { need, max, .. }) = fits(DECK + 1) else {
            panic!("one card too many was accepted")
        };
        assert_eq!((need, max), (DECK + 1, DECK));
        let (s, _) = game(5, 0);
        assert_eq!(
            check_setup(&s.observe(P0)),
            Ok(()),
            "{} cards",
            ZONES.iter().map(|&z| s.observe(P0).size(z) as usize).sum::<usize>()
        );
    }

    /// A game from the kingdom named, on from its start until `stop` holds at some decision,
    /// answering at random but taking a card of `want` whenever a decision offers one. The first
    /// of seeds 1 to 60 whose game gets there; the tests below need positions no random game
    /// reaches fast, and the seed makes each one the same every run.
    fn reach(
        piles: &[&str],
        landscapes: &[&str],
        mouse: Option<&str>,
        want: &[CardId],
        stop: impl Fn(&State) -> bool,
    ) -> (State, Kinds) {
        for seed in 1..=60 {
            let k = Kingdom::from_names(piles, landscapes);
            let k = match mouse {
                Some(m) => k.and_then(|k| k.with_mouse(m)),
                None => k,
            };
            let mut rng = Rng::new(seed);
            let mut s = k.expect("a kingdom").start(Rules::default(), &mut rng).expect("set up");
            let kinds = Kinds::of(&s.observe(P0));
            for _ in 0..5_000 {
                if stop(&s) {
                    return (s, kinds);
                }
                if s.decision().is_none() {
                    break;
                }
                let legal = s.legal();
                let pick = legal
                    .as_slice()
                    .iter()
                    .copied()
                    .find(|c| matches!(c, Choice::Card(x) if want.contains(x)))
                    .unwrap_or_else(|| legal.as_slice()[rng.below(legal.len() as u32) as usize]);
                s.step(pick, &mut rng).expect("legal");
            }
        }
        panic!("no game of seeds 1 to 60 reached the position");
    }

    fn bought_for(p: Player) -> [i16; 2] {
        let mut bought = [0, 0];
        bought[p.index()] = 1;
        bought
    }

    fn row_of(s: &State, kinds: &Kinds, viewer: Player) -> (Observation, Vec<i16>) {
        let view = s.observe(viewer);
        let mut row = vec![0i16; LEN];
        encode(&view, kinds, &mut row).expect("fits");
        assert_eq!(difference(&view, &row), None, "the row gives back every reader");
        (view, row)
    }

    /// The place to pay Debt before Poor House takes its coins is told apart by the card's number and
    /// the step after the card's own, with "go on" and the payment in the row's legal list.
    #[test]
    fn the_place_to_pay_before_a_loss_is_told_apart_in_the_row() {
        let asks = |s: &State| s.decision().is_some_and(|d| d.kind.asker == Asker::Card(id::POOR_HOUSE));
        let want = [id::POOR_HOUSE, id::OVERLORD];
        let (s, kinds) = reach(&["Poor House", "Overlord"], &[], None, &want, asks);
        let actor = s.decision().expect("the place to pay").actor;
        let (_, row) = row_of(&s, &kinds, actor);
        let told = (field::ASKER_KIND.at(&row), field::ASKER.at(&row), field::STEP.at(&row));
        assert_eq!(told, (1, card_number(id::POOR_HOUSE), 1));
        let mut legal = legal_indices(&row).to_vec();
        legal.sort_unstable();
        assert_eq!(legal, [Choice::PAY_DEBT.index() as i16, Choice::Stop.index() as i16]);
    }

    /// Setup accepts a game with a Way: the row carries the Way and the card it sets aside.
    /// The Way choice is a decision of the turn structure with two answers, Stop for the card's
    /// own instructions and the Way's card number, and both are in the row's legal list.
    #[test]
    fn a_game_with_a_way_is_accepted_at_setup_and_its_row_carries_the_way() {
        let way = id::WAY_OF_THE_MOUSE;
        let asks = |s: &State| s.decision().is_some_and(|d| d.kind.step == 2 && matches!(d.kind.asker, Asker::Turn(_)));
        let (s, kinds) = reach(&["Smithy"], &["Way of the Mouse"], Some("Village"), &[id::SMITHY], asks);
        assert_eq!(check_setup(&s.observe(P0)), Ok(()));
        let actor = s.decision().expect("the Way choice").actor;
        for viewer in [P0, P1] {
            let (view, row) = row_of(&s, &kinds, viewer);
            assert_eq!(field::LANDSCAPES.of(&row), &[card_number(way), -1, -1, -1, -1, -1]);
            assert_eq!(field::MOUSE.at(&row), card_number(id::VILLAGE), "the card the Way sets aside");
            assert_eq!(view.mouse(), Some(id::VILLAGE));
            if viewer == actor {
                let want = [Choice::Stop.index() as i16, Choice::Card(way).index() as i16];
                assert_eq!(legal_indices(&row), &want, "the card's own instructions, or the Way");
            }
        }
    }

    /// The Way's card has no kind slot, so the row counts its plays in a field of its own.
    #[test]
    fn a_row_counts_the_plays_of_the_way_s_card() {
        let plays = |s: &State| s.observe(P0).plays().find(|&(c, _)| c == id::VILLAGE).map_or(0, |(_, n)| n);
        let played = |s: &State| plays(s) > 0;
        let (s, kinds) = reach(&["Smithy"], &["Way of the Mouse"], Some("Village"), &[id::SMITHY], played);
        for viewer in [P0, P1] {
            let (view, row) = row_of(&s, &kinds, viewer);
            assert_eq!(
                view.plays().collect::<Vec<_>>().len(),
                field::TURN_PLAYED.of(&row).iter().filter(|&&n| n > 0).count() + 1
            );
            assert_eq!(field::MOUSE_PLAYED.at(&row), i16::from(plays(&s)));
            assert!(field::MOUSE_PLAYED.at(&row) > 0);
        }
    }

    /// Setup accepts a game with a Trait, and both players' rows name it on its pile's kind
    /// slot and nowhere else: two games that differ in the pile alone differ in the row.
    #[test]
    fn a_game_with_a_trait_is_accepted_and_its_row_names_the_trait_s_pile() {
        let cheap = id::CHEAP;
        let reckless = id::RECKLESS;
        for on in [
            &[(cheap, id::SMITHY)][..],
            &[(cheap, id::VILLAGE)],
            &[(reckless, id::SMITHY)],
            &[(reckless, id::VILLAGE)],
            &[(reckless, id::SMITHY), (cheap, id::VILLAGE)],
        ] {
            let mut k = Kingdom::from_names(&["Smithy", "Village"], &[]).expect("runs");
            for (t, pile) in on {
                k = k.with_trait(t.name(), pile.name()).expect("takes it");
            }
            let s = k.start(Rules::default(), &mut Rng::new(3)).expect("set up");
            assert_eq!(check_setup(&s.observe(P0)), Ok(()));
            let kinds = Kinds::of(&s.observe(P0));
            let want: Vec<i16> = (0..KINDS)
                .map(|j| {
                    let pile = kinds.as_slice().get(j);
                    on.iter().find(|(_, p)| Some(p) == pile).map_or(-1, |&(t, _)| card_number(t))
                })
                .collect();
            for viewer in [P0, P1] {
                let (_, row) = row_of(&s, &kinds, viewer);
                assert_eq!(field::PILE_TRAIT.of(&row), want, "{on:?} {viewer:?}");
            }
        }
    }

    /// Every card and landscape that gives victory tokens is refused by name, Chariot Race as the
    /// Way of the Mouse's card too; the other Empires cards of the same unit are encoded.
    #[test]
    fn a_game_that_can_give_victory_tokens_is_refused_by_the_encoding() {
        let refused = |k: crate::setup::Kingdom| {
            let s = k.start(crate::state::Rules::default(), &mut crate::selfcheck::Capped::test(3)).expect("runs");
            match check_setup(&s.observe(P0)) {
                Err(SetupError::NotEncoded { card, .. }) => Some(card),
                Ok(()) => None,
                other => panic!("{other:?}"),
            }
        };
        let of = |piles: &[&str], landscapes: &[&str]| {
            crate::setup::Kingdom::from_names(piles, landscapes).expect("cards the loop runs")
        };
        for name in ["Chariot Race", "Sacrifice"] {
            assert_eq!(refused(of(&[name], &[])), CardId::by_name(name), "{name}");
        }
        for name in ["Dominate", "Ritual", "Wedding", "Salt the Earth"] {
            assert_eq!(refused(of(&["Village"], &[name])), CardId::by_name(name), "{name}");
        }
        let mouse = of(&["Village"], &["Way of the Mouse"]).with_mouse("Chariot Race").expect("a Mouse card");
        assert_eq!(refused(mouse), Some(id::CHARIOT_RACE));
        assert_eq!(refused(of(&["City Quarter", "Royal Blacksmith"], &["Delve", "Windfall"])), None);
    }

    /// The encoding refuses a game with Tomb by its own message: both players see the tokens, and
    /// a row has no field for them. A game with Pooka is encoded, its Heirloom a kind like any
    /// other, with no pile.
    #[test]
    fn a_game_with_tomb_is_refused_by_the_encoding_and_one_with_pooka_is_not() {
        let start = |landscapes: &[&str]| {
            let k = crate::setup::Kingdom::from_names(&["Pooka", "Chapel"], landscapes).expect("runs");
            k.start(crate::state::Rules::default(), &mut crate::selfcheck::Capped::test(3)).expect("the engine runs it")
        };
        let (tomb, pooka) = (start(&["Tomb"]), start(&[]));
        for viewer in [P0, P1] {
            match check_setup(&tomb.observe(viewer)) {
                Err(SetupError::NotEncoded { card, why }) => {
                    assert_eq!(card, id::TOMB);
                    assert!(why.contains("encoding version 8") && why.contains("victory tokens"), "{why}");
                }
                other => panic!("{other:?}"),
            }
            assert_eq!(check_setup(&pooka.observe(viewer)), Ok(()));
        }
        let (s, kinds) = reach(&["Pooka", "Chapel"], &[], None, &[id::POOKA, id::CURSED_GOLD], |s| {
            s.slot_of(id::CURSED_GOLD).is_some_and(|k| s.played_this_turn(k) > 0)
        });
        for viewer in [P0, P1] {
            row_of(&s, &kinds, viewer);
        }
    }

    /// The encoding refuses a game with Druid, in the kingdom or under Way of the Mouse, by its own
    /// message: both players see its three Boons, and a row has no field for them. The kingdoms
    /// the batch environment draws by default leave it out.
    #[test]
    fn a_game_with_druid_is_refused_by_the_encoding_and_not_drawn_for_it() {
        use crate::selfcheck::kit::Game;
        use crate::state::Rules;
        let games = [Game::new(&["Druid"]), Game::mouse(&["Village"], "Druid", Rules::default(), 3)];
        for (g, viewer) in games.iter().flat_map(|g| [(g, P0), (g, P1)]) {
            match check_setup(&g.s.observe(viewer)) {
                Err(SetupError::NotEncoded { card, why }) => {
                    assert_eq!(card, id::DRUID);
                    assert!(why.contains("encoding version 8") && why.contains("Druid's Boons"), "{why}");
                }
                other => panic!("{other:?}"),
            }
        }
        let drawn = crate::batch::accepted_kingdom_cards();
        assert!(drawn.contains(&id::POOKA) && !drawn.contains(&id::DRUID), "{drawn:?}");
    }

    /// The encoding refuses a game with Werewolf by its own message: both players see the States,
    /// and a row has no field for them. The kingdoms the batch environment draws leave it out.
    #[test]
    fn a_game_with_werewolf_is_refused_by_the_encoding_and_not_drawn_for_it() {
        let g = crate::selfcheck::kit::Game::new(&["Werewolf"]);
        for viewer in [P0, P1] {
            match check_setup(&g.s.observe(viewer)) {
                Err(SetupError::NotEncoded { card, why }) => {
                    assert_eq!(card, id::WEREWOLF);
                    assert!(why.contains("encoding version 8") && why.contains("the States"), "{why}");
                }
                other => panic!("{other:?}"),
            }
        }
        assert!(!crate::batch::accepted_kingdom_cards().contains(&id::WEREWOLF));
    }

    /// The encoding refuses a game with a card that uses a mat, in the kingdom or under Way of the
    /// Mouse, by the card's name, and the batch environment's default kingdoms leave it out.
    /// Treasure Map moves cards among the zones of a row alone, so a row can say its games.
    #[test]
    fn a_game_with_a_mat_is_refused_by_the_encoding_and_not_drawn_for_it() {
        use crate::selfcheck::kit::Game;
        use crate::state::Rules;
        let mouse = Game::mouse(&["Village"], "Native Village", Rules::default(), 3);
        let piles = NO_FIELD.iter().map(|&(c, _)| match c {
            id::ROAD_NETWORK => (c, Game::traits(&["Village"], &[c.name()], &[])),
            _ => (c, Game::new(&[c.name()])),
        });
        for (want, g) in piles.chain([(id::NATIVE_VILLAGE, mouse)]) {
            for viewer in [P0, P1] {
                match check_setup(&g.s.observe(viewer)) {
                    Err(SetupError::NotEncoded { card, why }) => {
                        assert_eq!(card, want);
                        assert!(why.contains("encoding version 8"), "{why}");
                    }
                    other => panic!("{want:?} {other:?}"),
                }
            }
        }
        let drawn = crate::batch::accepted_kingdom_cards();
        assert!(drawn.contains(&id::TREASURE_MAP) && NO_FIELD.iter().all(|(c, _)| !drawn.contains(c)), "{drawn:?}");
    }

    /// Favors are in the row of both players, and pay an Ally. Trappers' Lodge asks about a card the
    /// row does not name, so its games are refused; a game with another Ally is encoded.
    #[test]
    fn a_row_carries_the_favors_and_a_game_with_trappers_lodge_is_refused() {
        let held = |s: &State| [P0, P1].iter().any(|&p| s.observe(p).favors(p) > 1);
        let (s, kinds) = reach(&["Underling", "Smithy"], &["Circle of Witches"], None, &[id::UNDERLING], held);
        for viewer in [P0, P1] {
            let (view, row) = row_of(&s, &kinds, viewer);
            assert_eq!(field::FAVORS.of(&row), &[P0, P1].map(|p| s.favors(p) as i16), "viewer {viewer:?}");
            assert_eq!([P0, P1].map(|p| Decoded::new(&row).favors(p)), [P0, P1].map(|p| view.favors(p)));
        }
        for ally in ["Cave Dwellers", "Circle of Witches", "Coastal Haven", "Trappers' Lodge"] {
            let k = Kingdom::from_names(&["Underling"], &[ally]).expect("a kingdom");
            let g = k.start(Rules::default(), &mut Rng::new(3)).expect("set up");
            let refused = match check_setup(&g.observe(P0)) {
                Err(SetupError::NotEncoded { card, .. }) => Some(card),
                other => other.map(|()| None).expect("no other refusal"),
            };
            assert_eq!(refused, Some(id::TRAPPERS_LODGE).filter(|c| c.name() == ally), "{ally}");
        }
    }

    /// A game without a Way has no landscape and no set-aside card in the row.
    #[test]
    fn a_game_without_landscapes_has_none_in_its_row() {
        let (s, kinds) = game(5, 40);
        let (_, row) = row_of(&s, &kinds, P0);
        assert_eq!(field::LANDSCAPES.of(&row), &[-1; MAX_LANDSCAPES]);
        assert_eq!(field::MOUSE.at(&row), -1);
        assert_eq!(field::DEBT.of(&row), &[0, 0]);
        assert_eq!(field::INHERITED_BOUGHT.of(&row), &[0, 0]);
        assert_eq!(field::INHERITED_CARD.of(&row), &[-1, -1]);
    }

    /// Setup accepts a game with Inheritance. After the purchase the row says who bought it, and
    /// not the other player; the card under the token is set aside a decision later, and the row
    /// holds -1 until then and its card number after.
    #[test]
    fn a_game_with_inheritance_is_accepted_at_setup_and_its_row_carries_the_purchase() {
        let event = id::INHERITANCE;
        let owner = |s: &State| [P0, P1].into_iter().find(|&p| s.observe(p).inherited(p).is_some());
        let (s, kinds) = reach(&["Smithy", "Village"], &["Inheritance"], None, &[event], |s| owner(s).is_some());
        assert_eq!(check_setup(&s.observe(P0)), Ok(()));
        let buyer = owner(&s).expect("a buyer");
        let (view, row) = row_of(&s, &kinds, buyer.other());
        assert_eq!(view.inherited(buyer), Some(None), "the token's card is not chosen yet");
        assert_eq!(
            (field::INHERITED_BOUGHT.of(&row), field::INHERITED_CARD.of(&row)),
            (&bought_for(buyer)[..], &[-1, -1][..])
        );
        assert_eq!(field::LANDSCAPES.of(&row)[0], card_number(event));

        let placed = |s: &State| [P0, P1].iter().any(|&p| matches!(s.observe(p).inherited(p), Some(Some(_))));
        let (s, kinds) = reach(&["Smithy", "Village"], &["Inheritance"], None, &[event], placed);
        let buyer = [P0, P1].into_iter().find(|&p| s.observe(p).inherited(p).is_some()).expect("a buyer");
        let (view, row) = row_of(&s, &kinds, buyer);
        let under = view.inherited(buyer).flatten().expect("a card under the token");
        assert!([id::SMITHY, id::VILLAGE].contains(&under), "{}", under.name());
        let mut card = [-1, -1];
        card[buyer.index()] = card_number(under);
        assert_eq!(
            (field::INHERITED_BOUGHT.of(&row), field::INHERITED_CARD.of(&row)),
            (&bought_for(buyer)[..], &card[..])
        );
        assert_eq!(view.inherited(buyer.other()), None);
    }

    /// The Event is a buy answer: some decision before the purchase lists its card number, and
    /// the row's landscape list says that this number is a landscape of the game.
    #[test]
    fn the_event_is_a_buy_answer_in_the_legal_list() {
        let event = id::INHERITANCE;
        let offered = |s: &State| {
            let Some(d) = s.decision() else { return false };
            let legal = s.observe(d.actor).legal().expect("the actor's list");
            legal.as_slice().contains(&Choice::Card(event))
        };
        let (s, kinds) = reach(&["Smithy", "Village"], &["Inheritance"], None, &[], offered);
        let actor = s.decision().expect("a decision").actor;
        let (_, row) = row_of(&s, &kinds, actor);
        assert!(legal_indices(&row).contains(&(Choice::Card(event).index() as i16)), "the Event is a legal index");
        assert!(field::LANDSCAPES.of(&row).contains(&card_number(event)));
    }

    /// Debt: right after the buy that gives it, the buyer's field holds the cost's Debt and the
    /// other player's holds 0, in both players' rows.
    #[test]
    fn a_row_carries_each_players_debt() {
        let owes = |s: &State| [P0, P1].iter().any(|&p| s.observe(p).debt(p) > 0);
        let (s, kinds) = reach(&["Overlord", "Smithy"], &[], None, &[id::OVERLORD], owes);
        let debtor = [P0, P1].into_iter().find(|&p| s.observe(p).debt(p) > 0).expect("a debtor");
        let cost = i16::from(crate::ids::info(id::OVERLORD).cost.expect("Overlord has a cost").debt);
        assert!(cost > 0, "Overlord's cost has Debt");
        let mut want = [0, 0];
        want[debtor.index()] = cost;
        for viewer in [P0, P1] {
            let (_, row) = row_of(&s, &kinds, viewer);
            assert_eq!(field::DEBT.of(&row), &want, "viewer {viewer:?}");
        }
    }

    /// The row's field is an `i16`: a larger Debt reads as its largest number, never as a smaller
    /// or a negative one.
    #[test]
    fn a_debt_past_the_row_reads_as_the_largest_number_it_holds() {
        let mut g = crate::selfcheck::kit::Game::new(&["Smithy"]);
        let kinds = Kinds::of(&g.s.observe(P0));
        for (held, shown) in [(32_767, 32_767), (32_768, 32_767), (65_536, 32_767), (u32::MAX, 32_767)] {
            g.set_debt(P0, held);
            let (_, row) = row_of(&g.s, &kinds, P0);
            assert_eq!(field::DEBT.of(&row), &[shown, 0], "{held}");
        }
    }

    /// Setup accepts Projects and Flag Bearer. Two states that differ only in a cube, or only in
    /// who holds an Artifact, give different rows to both players, in that field alone; a window
    /// that offers a Project's trigger lists the Project.
    #[test]
    fn a_cube_and_a_holder_are_in_the_row() {
        use crate::selfcheck::kit::{card, Game};
        let k = Kingdom::from_names(&["Flag Bearer", "Moneylender"], &["Barracks", "Sewers"]).expect("runs");
        let mut g = Game::of(k, Rules::default(), 7);
        g.arrange(P0, &[id::MONEYLENDER, id::COPPER, id::ESTATE], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        let kinds = Kinds::of(&g.s.observe(P0));
        assert_eq!(check_setup(&g.s.observe(P0)), Ok(()));
        let changed = |a: &[i16], b: &[i16]| (0..LEN).filter(|&i| a[i] != b[i]).collect::<Vec<_>>();
        for viewer in [P0, P1] {
            let (_, plain) = row_of(&g.s, &kinds, viewer);
            for p in [P0, P1] {
                let mut with = g;
                with.own(p, id::BARRACKS);
                let (_, row) = row_of(&with.s, &kinds, viewer);
                assert_eq!(changed(&plain, &row), [field::PROJECTS.offset + p.index() * PROJECT_CUBES]);
                assert_eq!(Decoded::new(&row).projects(p), [id::BARRACKS]);
                for a in Artifact::ALL {
                    let mut with = g;
                    with.give(p, a);
                    let (_, row) = row_of(&with.s, &kinds, viewer);
                    assert_eq!(changed(&plain, &row), [field::ARTIFACTS.offset + a as usize]);
                    assert_eq!(Decoded::new(&row).holder(a), Some(p));
                }
            }
        }
        g.own(P0, id::SEWERS);
        g.play(id::MONEYLENDER);
        g.step(card(id::COPPER));
        let (_, row) = row_of(&g.s, &kinds, P0);
        let legal = Decoded::new(&row).legal().expect("P0 decides");
        assert!(legal.contains(&card(id::SEWERS)), "{legal:?}");
    }

    /// The comparison sees a change in each of the landscape fields, in a game that has them.
    #[test]
    fn a_changed_entry_of_a_landscape_field_is_a_difference() {
        let event = id::INHERITANCE;
        let placed = |s: &State| [P0, P1].iter().any(|&p| matches!(s.observe(p).inherited(p), Some(Some(_))));
        let (s, kinds) =
            reach(&["Smithy", "Village"], &["Way of the Mouse", "Inheritance"], Some("Moat"), &[event], placed);
        let buyer = [P0, P1].into_iter().find(|&p| s.observe(p).inherited(p).is_some()).expect("a buyer");
        let (view, row) = row_of(&s, &kinds, P0);
        let b = buyer.index();
        let changes = [
            ("landscapes", field::LANDSCAPES.offset, row[field::LANDSCAPES.offset] + 1),
            ("landscapes end", field::LANDSCAPES.offset + 2, card_number(id::VILLAGE)),
            ("projects", field::PROJECTS.offset, card_number(id::VILLAGE)),
            ("artifacts", field::ARTIFACTS.offset, 1),
            ("mouse", field::MOUSE.offset, row[field::MOUSE.offset] + 1),
            ("mouse_played", field::MOUSE_PLAYED.offset, row[field::MOUSE_PLAYED.offset] + 1),
            ("inherited_bought", field::INHERITED_BOUGHT.offset + b, 0),
            ("inherited_bought other", field::INHERITED_BOUGHT.offset + 1 - b, 1),
            ("inherited_card", field::INHERITED_CARD.offset + b, row[field::INHERITED_CARD.offset + b] + 1),
            ("debt", field::DEBT.offset, 1),
        ];
        for (name, at, v) in changes {
            let mut changed = row.clone();
            assert_ne!(changed[at], v, "{name}: the change changes the entry");
            changed[at] = v;
            assert!(difference(&view, &changed).is_some(), "{name} changed and the row still compares equal");
        }
    }

    #[test]
    fn a_row_carries_each_players_tokens() {
        let held = |s: &State| [P0, P1].iter().any(|&p| s.observe(p).coffers(p) > 0);
        let (s, kinds) = reach(&["Baker", "Smithy"], &[], None, &[id::BAKER], held);
        for viewer in [P0, P1] {
            let (view, row) = row_of(&s, &kinds, viewer);
            let want = [P0, P1].map(|p| view.coffers(p) as i16);
            assert_eq!(field::COFFERS.of(&row), &want, "viewer {viewer:?}");
            for f in
                [field::COFFERS, field::VILLAGERS, field::FAVORS, field::MINUS_CARD, field::MINUS_COIN, field::JOURNEY]
            {
                let mut changed = row.clone();
                changed[f.offset] += 1;
                if f.offset >= field::MINUS_CARD.offset {
                    changed[f.offset] = 1 - row[f.offset];
                }
                assert!(difference(&view, &changed).is_some(), "{} changed", f.name);
            }
        }
    }

    /// The fields in which the rows of the players deciding `a` and `b` differ.
    fn fields_apart(a: &State, b: &State) -> Vec<&'static str> {
        let [x, y] = [a, b].map(|s| {
            let actor = s.decision().expect("in progress").actor;
            row_of(s, &Kinds::of(&s.observe(actor)), actor).1
        });
        FIELDS.iter().filter(|f| f.of(&x) != f.of(&y)).map(|f| f.name).collect()
    }

    /// The numbers above 0 of a per-kind field in the row of the player deciding `s`.
    fn numbers(s: &State, f: Field) -> Vec<(CardId, u8)> {
        let actor = s.decision().expect("in progress").actor;
        let row = row_of(s, &Kinds::of(&s.observe(actor)), actor).1;
        Decoded::new(&row).counted(&f)
    }

    /// Chapel with one and with two Coppers picked: the cards still lie in the hand and the legal
    /// choices are the same, and the row tells the two apart. The other player's row holds no pick.
    #[test]
    fn a_row_holds_the_cards_already_picked() {
        let mut one = Game::new(&["Chapel"]);
        one.arrange(P0, &[id::CHAPEL, id::COPPER, id::COPPER, id::COPPER, id::ESTATE], &[], &[], &[]);
        one.action_phase();
        one.play(id::CHAPEL);
        one.step(Choice::Card(id::COPPER));
        let mut two = one;
        two.step(Choice::Card(id::COPPER));
        assert_eq!(fields_apart(&one.s, &two.s), ["picked"]);
        assert_eq!(numbers(&two.s, field::PICKED), [(id::COPPER, 2)]);
        assert_eq!(two.s.observe(P1).picked().count(), 0);
    }

    /// The decision of P0 after `play`, a card of the hand `hand` with the deck `deck`, and `answers`.
    fn asked(hand: &[CardId], deck: &[CardId], answers: &[Choice]) -> Game {
        let mut g = Game::new(&["Throne Room", "Sentry", "Scrap"]);
        g.arrange(P0, hand, deck, &[], &[]);
        g.action_phase();
        g.play(hand[0]);
        answers.iter().for_each(|&c| g.step(c));
        g
    }

    /// Sentry asks for the fate of its second card after each fate of the first: the row counts the
    /// modes chosen in the effect, none before the first, and the other player's row holds none.
    #[test]
    fn a_row_holds_the_modes_chosen_in_the_effect_that_asks() {
        let sentry = |modes: &[u8]| {
            let modes: Vec<Choice> = modes.iter().map(|&m| Choice::Mode(m)).collect();
            asked(&[id::SENTRY], &[id::COPPER; 3], &modes)
        };
        let of = |g: &Game, p: Player| field::ANSWERED.of(&row_of(&g.s, &Kinds::of(&g.s.observe(p)), p).1).to_vec();
        let first = sentry(&[]);
        assert_eq!(of(&first, P0), [0; EFFECT_MODES]);
        let after = [0, 1, 2].map(|m| sentry(&[m]));
        for (m, g) in after.iter().enumerate() {
            let mut want = [0; EFFECT_MODES];
            want[m] = 1;
            assert_eq!(of(g, P0), want);
            assert_eq!(of(g, P1), [0; EFFECT_MODES], "the other player is not told");
        }
        for [a, b] in [[&first, &after[1]], [&first, &after[2]], [&after[1], &after[2]]] {
            assert_eq!(fields_apart(&a.s, &b.s), ["answered"]);
        }
    }

    /// A mode chosen twice counts twice: Sentry, both cards kept, asks which goes on top.
    #[test]
    fn a_row_counts_a_mode_chosen_twice() {
        let g = asked(&[id::SENTRY], &[id::COPPER, id::GOLD, id::ESTATE], &[Choice::Mode(2); 2]);
        assert_eq!(g.s.decision().map(|d| d.kind.asker), Some(Asker::Card(id::SENTRY)));
        assert_eq!(g.s.observe(P0).answered(), [0, 0, 2, 0, 0, 0]);
    }

    /// Scrap's third pick after a card or an Action, then a coin: the choices left are the same.
    #[test]
    fn a_row_holds_the_benefits_already_picked() {
        let [card, action] = [0, 1].map(|m| {
            let picks = [Choice::Card(id::SILVER), Choice::Mode(m), Choice::Mode(3)];
            asked(&[id::SCRAP, id::SILVER, id::ESTATE], &[id::COPPER], &picks)
        });
        assert_eq!(card.s.observe(P0).answered(), [1, 0, 0, 1, 0, 0]);
        assert_eq!(fields_apart(&card.s, &action.s), ["answered"]);
    }

    /// A Throne Room's second play of Sentry is an effect of its own: it starts with no mode chosen.
    #[test]
    fn a_second_play_starts_with_no_mode_chosen() {
        let answers = [Choice::Card(id::SENTRY), Choice::Mode(1), Choice::Mode(0)];
        let mut g = asked(&[id::THRONE_ROOM, id::SENTRY], &[id::COPPER; 6], &answers);
        assert_eq!(g.s.decision().map(|d| (d.kind.asker, d.kind.step)), Some((Asker::Card(id::SENTRY), 0)));
        assert_eq!(g.s.observe(P0).answered(), [0; EFFECT_MODES]);
        g.step(Choice::Mode(2));
        assert_eq!(g.s.observe(P0).answered(), [0, 0, 1, 0, 0, 0]);
    }

    /// A Throne Room that plays Vassal, whose top card is Cellar, and a Vassal whose top card is a
    /// Throne Room that plays Cellar: the same cards are in play with the same plays, and what comes
    /// after the Cellar is another Vassal in one and another Cellar in the other.
    #[test]
    fn a_row_holds_the_plays_a_throne_room_still_owes() {
        let start = |hand: CardId, top: CardId, order: [CardId; 3]| {
            let mut g = Game::new(&["Throne Room", "Vassal", "Cellar"]);
            let other = if hand == id::THRONE_ROOM { id::VASSAL } else { id::CELLAR };
            g.arrange(P0, &[hand, other, id::COPPER, id::ESTATE], &[top], &[], &[]);
            g.action_phase();
            order.into_iter().for_each(|c| g.play(c));
            g
        };
        let vassal = start(id::THRONE_ROOM, id::CELLAR, [id::THRONE_ROOM, id::VASSAL, id::CELLAR]);
        let cellar = start(id::VASSAL, id::THRONE_ROOM, [id::VASSAL, id::THRONE_ROOM, id::CELLAR]);
        assert_eq!(numbers(&vassal.s, field::PLAYS_OWED), [(id::VASSAL, 1)]);
        assert_eq!(numbers(&cellar.s, field::PLAYS_OWED), [(id::CELLAR, 1)]);
        assert_eq!(fields_apart(&vassal.s, &cellar.s), ["plays_owed", "owed_at"]);
        let mut second = cellar;
        second.step(Choice::Stop);
        assert_eq!(numbers(&second.s, field::PLAYS_OWED), [], "the last play owes none");
    }

    /// The most coins P0 can have from here to the end of the Action phase, the Coppers held counted.
    fn most_coins(g: &Game) -> u16 {
        let view = g.s.observe(P0);
        if view.phase() != Phase::Action {
            return view.coins() + u16::from(view.known(Zone::Hand(P0), id::COPPER));
        }
        let after = |c: &Choice| {
            let mut next = *g;
            next.step(*c);
            most_coins(&next)
        };
        let legal = g.legal();
        let tried = if g.s.decision().is_some_and(|d| d.actor == P1) { &legal[..1] } else { &legal[..] };
        tried.iter().map(after).max().expect("a choice")
    }

    /// Three Throne Rooms, Vassal and Artisan in two orders: after Artisan either Vassal or a Throne
    /// Room comes next, and the other after it. The same cards lie in the same places with the same
    /// plays, and the card Artisan does better to put back is Smithy in one and Militia in the other.
    #[test]
    fn a_row_holds_the_order_of_the_plays_owed() {
        let (room, vassal, artisan) = (id::THRONE_ROOM, id::VASSAL, id::ARTISAN);
        let after = |order: [CardId; 5]| {
            let mut g = Game::new(&["Throne Room", "Vassal", "Artisan", "Smithy", "Militia"]);
            let deck = [&[room][..], &[id::COPPER; 12]].concat();
            g.arrange(P0, &[room, room, vassal, artisan, id::SMITHY], &deck, &[], &[]);
            g.arrange(P1, &[id::ESTATE; 5], &[], &[], &[]);
            g.action_phase();
            // Artisan's first play gains a Copper and puts it back, its second gains a Militia.
            order.into_iter().chain([id::COPPER, id::COPPER, id::MILITIA]).for_each(|c| g.play(c));
            g
        };
        let vassal_last = after([room, vassal, room, room, artisan]);
        let vassal_next = after([room, room, vassal, room, artisan]);
        let order = |g: &Game| Decoded::new(&row_of(&g.s, &Kinds::of(&g.s.observe(P0)), P0).1).owed_order();
        assert_eq!(order(&vassal_last), [room, vassal]);
        assert_eq!(order(&vassal_next), [vassal, room]);
        assert_eq!(fields_apart(&vassal_last.s, &vassal_next.s), ["owed_at"]);
        let put_back = |g: &Game| {
            [id::SMITHY, id::MILITIA].map(|c| {
                let mut g = *g;
                g.play(c);
                most_coins(&g)
            })
        };
        assert_eq!([put_back(&vassal_last), put_back(&vassal_next)], [[11, 9], [11, 12]]);
    }

    /// King's Court plays a Throne Room three times, which plays Smithy twice, and the other way round:
    /// each play still owed has its place.
    #[test]
    fn a_row_holds_the_order_of_nested_replays() {
        let (court, room, sentry) = (id::KINGS_COURT, id::THRONE_ROOM, id::SENTRY);
        let start = |cards: [CardId; 2]| {
            let mut g = Game::new(&["King's Court", "Throne Room", "Sentry"]);
            g.arrange(P0, &[court, room, sentry, sentry], &[id::COPPER; 8], &[], &[]);
            g.action_phase();
            cards.into_iter().chain([sentry]).for_each(|c| g.play(c));
            g
        };
        let mut g = start([court, room]);
        let owed = |g: &Game| {
            let row = row_of(&g.s, &Kinds::of(&g.s.observe(P0)), P0).1;
            (Decoded::new(&row).owed_order(), numbers(&g.s, field::OWED_AT))
        };
        let (order, bits) = owed(&g);
        assert_eq!(order, [sentry, room, room]);
        assert_eq!(bits.iter().find(|b| b.0 == room), Some(&(room, 0b110)));
        g.step(Choice::Mode(1));
        g.step(Choice::Mode(1));
        assert_eq!(owed(&g).0, [room, room], "Sentry's last play under this Throne Room");
        assert_eq!(owed(&start([room, court])).0, [sentry, sentry, court]);
    }

    /// Two games with the same cards in the same places: in one the other player saw the card on top of
    /// the deck and both cards of the discard pile, in the other the pile's top card alone. The rows
    /// tell them apart, also once the card on top is in the hand.
    #[test]
    fn a_row_holds_what_the_other_player_knows_of_the_viewer_s_cards() {
        let start = |shown: bool| {
            let mut g = Game::new(&["Village"]);
            g.arrange(P0, &[id::VILLAGE, id::VILLAGE], &[id::SILVER, id::COPPER], &[], &[id::ESTATE, id::GOLD]);
            if shown {
                g.show_top(P0, 1);
            } else {
                g.hide_discard(P0);
            }
            g.action_phase();
            g
        };
        let (mut known, mut hidden) = (start(true), start(false));
        assert_eq!(fields_apart(&known.s, &hidden.s), ["discard_shown", "deck_shown"]);
        assert_eq!(numbers(&known.s, field::DISCARD_SHOWN), [(id::ESTATE, 1), (id::GOLD, 1)]);
        assert_eq!(numbers(&hidden.s, field::DISCARD_SHOWN), [(id::GOLD, 1)]);
        assert_eq!([known.s.observe(P0).deck_shown(P0), hidden.s.observe(P0).deck_shown(P0)], [1, 0]);
        known.play(id::VILLAGE);
        hidden.play(id::VILLAGE);
        assert_eq!(fields_apart(&known.s, &hidden.s), ["hand_shown", "discard_shown"]);
        assert_eq!(numbers(&known.s, field::HAND_SHOWN), [(id::SILVER, 1)]);
        assert_eq!(numbers(&hidden.s, field::HAND_SHOWN), []);
    }

    /// The viewer sees that the other player looked at the top of a deck, and not the card.
    #[test]
    fn a_row_holds_which_top_cards_of_their_deck_the_other_player_has_seen() {
        let deck = |top: CardId| {
            let mut g = Game::new(&["Village"]);
            g.arrange(P0, &[id::VILLAGE], &[], &[], &[]);
            g.arrange(P1, &[id::COPPER], &[top, id::COPPER], &[id::ESTATE, id::SILVER, id::GOLD], &[]);
            g.action_phase();
            g
        };
        let (gold, silver) = (deck(id::GOLD), deck(id::SILVER));
        let view = gold.s.observe(P0);
        assert_eq!((view.deck_shown(P1), view.deck_position(P1, 0)), (0b11, Some(Position::Unknown)));
        let row = |g: &Game| row_of(&g.s, &Kinds::of(&g.s.observe(P0)), P0).1;
        assert_eq!(field::DECK_SHOWN.of(&row(&gold)), field::DECK_SHOWN.of(&row(&silver)));
    }

    /// A row of another encoding version is refused, not read.
    #[test]
    #[should_panic(expected = "a row of another encoding version")]
    fn a_row_of_another_version_is_refused() {
        let (s, kinds) = game(5, 10);
        let (_, mut row) = row_of(&s, &kinds, P0);
        row[field::VERSION.offset] = VERSION - 1;
        Decoded::new(&row);
    }

    /// A row of another length, such as a version 3 row of 2,090 entries, is refused at the length
    /// check, before the version is read.
    #[test]
    #[should_panic(expected = "an encoded row holds encode::LEN entries")]
    fn a_row_of_another_length_is_refused() {
        let (s, kinds) = game(5, 10);
        let (_, mut row) = row_of(&s, &kinds, P0);
        row.truncate(2090);
        row[field::VERSION.offset] = 3;
        Decoded::new(&row);
    }

    /// A turn number past `MAX_TURN` is an error value, not a panic.
    #[test]
    fn a_turn_number_past_the_encoding_is_an_error() {
        let (mut s, kinds) = game(9, 0);
        let mut rng = Rng::new(9);
        let mut row = vec![0i16; LEN];
        while s.observe(P0).turn_number() <= MAX_TURN {
            let legal = s.legal();
            let stop = legal.as_slice().iter().copied().find(|&c| c == Choice::Stop).unwrap_or(legal.as_slice()[0]);
            s.step(stop, &mut rng).expect("legal");
        }
        let actor = s.decision().expect("a game that never buys goes on").actor;
        let e = encode(&s.observe(actor), &kinds, &mut row).expect_err("the turn number does not fit");
        assert_eq!(e.field, "the turn number");
        assert_eq!(e.to_string(), format!("the turn number {} does not fit encoding version 8", MAX_TURN as u32 + 1));
    }

    /// The comparison sees a change in any field: a row with one entry changed is not lossless.
    #[test]
    fn a_changed_entry_is_a_difference() {
        let (s, kinds) = game(5, 120);
        let viewer = s.decision().expect("in progress").actor;
        let view = s.observe(viewer);
        let mut row = vec![0i16; LEN];
        encode(&view, &kinds, &mut row).expect("fits");
        assert_eq!(difference(&view, &row), None);
        let supply = ZONES.iter().position(|&z| z == Zone::Supply).expect("in ZONES");
        let turn = |f: Field| (f.name, f.offset, row[f.offset] + 1);
        let changes: [(&str, usize, i16); 36] = [
            ("viewer", field::VIEWER.offset, 1 - row[field::VIEWER.offset]),
            ("actor", field::ACTOR.offset, 1 - row[field::ACTOR.offset]),
            ("step", field::STEP.offset, row[field::STEP.offset] + 1),
            ("asker", field::ASKER.offset, row[field::ASKER.offset] + 1),
            ("listed", field::LISTED.offset, 0),
            ("legal", field::LEGAL.offset, row[field::LEGAL.offset] + 1),
            ("over", field::OVER.offset, 1),
            ("phase", field::PHASE.offset, (row[field::PHASE.offset] + 1) % 6),
            ("turn_number", field::TURN_NUMBER.offset, row[field::TURN_NUMBER.offset] + 1),
            ("discard_top", field::DISCARD_TOP.offset, -1 - row[field::DISCARD_TOP.offset]),
            ("kinds", field::KIND_COUNT.offset, row[field::KIND_COUNT.offset] - 1),
            ("size", field::SIZE.offset + supply, row[field::SIZE.offset + supply] + 1),
            ("card", field::CARD.offset, row[field::CARD.offset + 1]),
            ("known", field::KNOWN.offset + supply * KINDS, row[field::KNOWN.offset + supply * KINDS] + 1),
            ("unknown", field::UNKNOWN.offset, row[field::UNKNOWN.offset] + 1),
            ("deck_position", field::DECK_POSITION.offset, {
                let v = row[field::DECK_POSITION.offset];
                if v >= 0 {
                    UNKNOWN_POSITION
                } else {
                    row[field::CARD.offset]
                }
            }),
            turn(field::TURN_ACTIONS),
            turn(field::TURN_BUYS),
            turn(field::TURN_COINS),
            turn(field::TURN_POTIONS),
            ("turn_bought", field::TURN_BOUGHT.offset, 1 - row[field::TURN_BOUGHT.offset]),
            turn(field::TURN_KIND),
            ("previous", field::PREVIOUS_TURN_SAME_PLAYER.offset, 1 - row[field::PREVIOUS_TURN_SAME_PLAYER.offset]),
            ("outpost_played", field::OUTPOST_PLAYED.offset, 1),
            ("no_action_buys", field::NO_ACTION_BUYS.offset, 1),
            ("envious_treasure", field::ENVIOUS_TREASURE.offset, 1),
            turn(field::CLEANUP_DRAW),
            turn(field::TURN_PLAYED),
            ("pile_trait", field::PILE_TRAIT.offset, row[field::CARD.offset]),
            turn(field::PICKED),
            turn(field::ANSWERED),
            turn(field::PLAYS_OWED),
            turn(field::OWED_AT),
            turn(field::HAND_SHOWN),
            turn(field::DISCARD_SHOWN),
            ("deck_shown", field::DECK_SHOWN.offset, row[field::DECK_SHOWN.offset] ^ 1),
        ];
        for (name, at, v) in changes {
            let mut changed = row.clone();
            assert_ne!(changed[at], v, "{name}: the change changes the entry");
            changed[at] = v;
            assert!(difference(&view, &changed).is_some(), "{name} changed and the row still compares equal");
        }
    }
}
