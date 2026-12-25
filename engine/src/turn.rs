//! The turn structure, the engine's steps and decisions, extra turns, and turn control.
//!
//! The engine's frames are the same kind of data as card frames and pair with their answers the
//! same way (`Decide`). Only engine code can push them: `Plan::engine` is hidden from `cards/`,
//! and they are `Decide<Engine>`, a brand card code cannot name.
//!
//! The turn as a numbered procedure, with every window, is `docs/rules/turn-structure.md`.

use core::cmp::Ordering;

use crate::card::{AttackId, Autoplay, Fired, Hook, Live, Me, PlayAt, PlayId, PlaysCards, This, TriggerSpec};
use crate::cards::Impl;
use crate::chance::Chance;
use crate::decision::{
    answer, legal_of, modes, Among, Answer, Asker, Choice, Decide, DecisionKind, GameResult, Illegal, Legal, Place,
};
use crate::frame::{card_kind, Answered, Asking, Delivery, Frame, Paused, Steps};
use crate::ids::{id, info, Artifact, Boon, CardId, Cost, Held, Hex, Player, Slot, StateCard, Types};
use crate::state::{Heir, Inline, Listener, Lost, Marks, State, Tokens, Uses};
use crate::view::Play;
use crate::zones::{Counts, Group, Loc, Move, PlayRef, Vis};

/// The brand of the turn structure's own hooks and pauses. Hidden from `cards/`.
pub(in crate::kernel) struct Engine;

impl PlaysCards for Engine {}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Phase {
    #[default]
    Start,
    Action,
    /// Playing Treasures, before the first buy (Dominion2nd p.5; no Treasures after buying an
    /// Event either, Dominion-Adventures-Rules p.5). Separate from buying, so that within one
    /// decision `Choice::Card(Silver)` means one thing.
    Treasure,
    Buy,
    /// After Buy, before Clean-up (Dominion-Nocturne-Rules p.3).
    Night,
    Cleanup,
}

/// Timings that collect triggers and pending effects.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum When {
    #[default]
    StartOfTurn,
    /// A turn begins, before anything of its start: the window opens ahead of `StartOfTurn`'s, and only
    /// when an effect waits for it (Donate, its one user).
    TurnBegins,
    /// Another player played an Attack: the window opens ahead of that Attack's effects
    /// (Dominion2nd p.13).
    AttackPlayed,
    /// A card was played: after it entered play, before its instructions (Merchant's Silver).
    Played,
    /// An Action played from a zone has finished resolving (Dominion-Adventures-Rules p.8, p.14),
    /// in play still or not: `Fired::play` says which (`PlayId::in_play`). With an Ally that hears
    /// it, every play, of a Treasure too, of a card where it lies and of a replay: its `WANTS` reads
    /// the kind.
    ActionResolved,
    /// The Buy phase starts: when the Action phase ends, before the first Treasure decision.
    /// Deluded and Envious take hold here (Dominion-Nocturne-Rules p.10, Dominion2nd p.5).
    BuyPhaseStart,
    /// The Buy phase ends, a purchase in it or not, and is still the phase: before Night or Clean-up,
    /// and before each return to the Action phase (`Step::ReturnToAction`), so more than once in a
    /// turn that returns (Wine Merchant).
    BuyPhaseEnd,
    Gain,
    Trash,
    /// A card was discarded, from anywhere but play: that is `LeavesPlay`.
    Discard,
    /// A card was discarded from play, in Clean-up or before it (Treasury). A timing of its own:
    /// what hears a discard "other than during Clean-up" (Tunnel) does not hear it.
    LeavesPlay,
    Shuffle,
    CleanupStart,
    /// The hand is about to be discarded in Clean-up, after the effects of its start and the cards that
    /// left play one at a time (Coastal Haven).
    /// Opens only in a game whose Ally hears it. What `Plan::keep_selected` marks here stays in the
    /// hand.
    HandCleanup,
    /// After the Clean-up draw and before this turn's pending effects expire (The River's Gift,
    /// Dominion-Nocturne-Rules p.11).
    TurnEnd,
    /// Not a window: a player is about to follow the instructions of a card just played. What a
    /// standing listener puts in their place is an answer of `ChooseWay` (Enchantress).
    Instructions,
}

/// Something that can put an effect into a window (B2). Each is named in a decision by its
/// card number (`State::source_id`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Source {
    /// A card in a zone: a Reaction in hand, a Reserve card on the Tavern mat, a card in play; or a
    /// pile of the game whose rule acts (`Live::Pile`).
    Card(Slot),
    /// The card this window's move moved, for its own trigger (`Live::Moved`), wherever the card
    /// is by now.
    Moved(Slot),
    /// A landscape by its index in `Landscapes::ids` (Tomb, Barracks).
    Landscape(u8),
    /// A State or an Artifact the player holds (Deluded, Key).
    Held(Held),
    /// The effect of a play that keeps a set-aside group, shown as its card.
    Group(Group),
    /// A pending effect, by its index in `State::pending`. Shown in a decision as the card that
    /// registered it, which may be a kind, a Boon, a landscape or a State (B2).
    Pending(u8),
    /// The return of a possessed player's set-aside trash at the end of the possessed turn, shown
    /// as Possession. It happens at the same time as the other effects of the turn's end, and the
    /// possessor picks the order (`docs/rules/cards/nocturne.md`, Possession): offered only while
    /// another effect waits. Otherwise `end_turn` returns the cards.
    PossessedTrash,
}

/// What a window is about, beside its timing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum About {
    #[default]
    Nothing,
    /// A play: the Attack for Moat, the resolved Action for Royal Carriage, the played card for
    /// Merchant.
    Play(PlayRef),
    /// A play of a card where it lies, by kind: it has no record in play (Band of Misfits'
    /// Supply card). Its `Played` window is about it, and with an Ally that hears one its
    /// `ActionResolved` window.
    InPlace(Slot),
    /// The card a gain, trash or discard moved (Tomb, Market Square, Rats).
    Moved(Moved),
}

/// The card a window's move moved, by kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Moved {
    pub(crate) card: Slot,
    /// Its own trigger may still act in this window: it has not, and the move does not rule it out
    /// (`Plan::gain_plain`).
    pub(crate) own: bool,
    /// The window right below is about another card of the same move (`Step::TrashSelected`). The
    /// own triggers of all of them wait together (`Window::group`).
    pub(crate) more: bool,
    pub(crate) by: By,
}

/// Where a move put the card its window is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Spot {
    Discard,
    Hand,
    DeckTop,
    Trash,
    /// The trash of a possessed player's own turn (`Loc::PossessedTrash`).
    PossessedTrash,
    /// Still in play: of a window that is only asked what would act in it (`heard_leaving`).
    InPlay,
}

impl Spot {
    const ALL: [Spot; 6] = [Spot::Discard, Spot::Hand, Spot::DeckTop, Spot::Trash, Spot::PossessedTrash, Spot::InPlay];

    /// The place, for a move that takes the card from it. The card of a discard pile's window is
    /// the one on top until something covers it (`Loc::DiscardTop`).
    fn loc(self, p: Player) -> Loc {
        match self {
            Spot::Discard => Loc::DiscardTop(p),
            Spot::Hand => Loc::Hand(p),
            Spot::DeckTop => Loc::Deck(p),
            Spot::Trash => Loc::Trash,
            Spot::PossessedTrash => Loc::PossessedTrash(p),
            Spot::InPlay => Loc::InPlay(p),
        }
    }
}

/// Where a step takes the card its window is about (`Step::TakeMoved`): a place of the player the
/// move happened to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TakeTo {
    DeckTop,
    Hand,
    Trash,
    /// Among the cards of a waiting effect, face up.
    #[allow(dead_code, reason = "no card uses it yet")]
    Aside(Group),
}

/// Whom a move happened to (the player who gained, trashed or discarded the card), whether that
/// player bought the card, where the move put it while it still lies there, and whether the other
/// player saw it. In a possessed turn the possessor gains what the possessed player buys, and has
/// not bought it. One byte: with two more a `Window` would grow every frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct By(u8);

impl By {
    const BOUGHT: u8 = 2;
    const HIDDEN: u8 = 4;
    /// The lowest bit of the place: 0, or one more than its index in `Spot::ALL`.
    const PLACE: u32 = 3;

    pub(in crate::kernel) const fn effect(player: Player) -> By {
        By(player.0)
    }

    pub(in crate::kernel) fn gain(player: Player, bought: bool) -> By {
        By(player.0 | if bought { By::BOUGHT } else { 0 })
    }

    pub(in crate::kernel) fn player(self) -> Player {
        Player(self.0 & 1)
    }

    pub(in crate::kernel) fn bought(self) -> bool {
        self.0 & By::BOUGHT != 0
    }

    pub(in crate::kernel) fn put(self, place: Spot) -> By {
        By(self.gone().0 | (place as u8 + 1) << By::PLACE)
    }

    /// The card has left the place, or was lost sight of there: no effect of the window can move it.
    fn gone(self) -> By {
        By(self.0 & ((1 << By::PLACE) - 1))
    }

    fn place(self) -> Option<Spot> {
        Spot::ALL.get((self.0 >> By::PLACE).wrapping_sub(1) as usize).copied()
    }

    /// Whether the card came to its player's hand.
    pub(crate) fn to_hand(self) -> bool {
        self.place() == Some(Spot::Hand)
    }

    /// One of several cards discarded at once: the other player saw how many, and the top one.
    pub(in crate::kernel) fn unseen(self) -> By {
        By(self.0 | By::HIDDEN)
    }

    pub(in crate::kernel) fn is_unseen(self) -> bool {
        self.0 & By::HIDDEN != 0
    }

    pub(in crate::kernel) fn shown(self) -> By {
        By(self.0 & !By::HIDDEN)
    }
}

/// What a step did, delivered to an `After` continuation (B10). `moved` counts the cards the
/// step moved (0 when the card had already left its source); `card` is the last card moved.
/// `moved` saturates at 255: the engine reads it only as zero or non-zero, or as a small count.
/// The player's log holds the whole number (`zones::Done`).
/// The outcome lives until its continuation takes it, which is after the window its step opened: a
/// decision there (Tomb's, over a Treasure Map or a card Locusts trashed; Tunnel's, over the card
/// Vassal discarded) holds one. A move that opens a window is public (`moved_with_window`), and such
/// a step's card is in sight of both players (`Step::shows_its_card`). No game that setup accepts
/// holds the outcome of another step at a decision point; its `card` may name a card the other
/// player may not know, and `frame.rs` declares it unreached (`Hidden::unreached`, in the `Holds`
/// of `EngineFrame::Deliver`): an observation that meets one counts it instead of hiding it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Outcome {
    pub(crate) moved: u8,
    pub(crate) card: Option<Slot>,
    /// Of a move that opened a window for its one card: where it put the card, while it lies there.
    pub(crate) by: By,
    /// Of a step that played a card into play or again: the play, over by the time the
    /// continuation runs.
    pub(crate) play: Option<PlayId>,
}

impl Outcome {
    /// The card still lies where the step put it, so the continuation can take it from there. Not
    /// once an effect of the window moved it, though a copy of its kind lies there: a continuation
    /// that moves the card it gained asks this, and not whether the kind is there.
    pub(crate) fn lies(self) -> bool {
        self.by.place().is_some()
    }
}

/// Flags of the turn in progress (B5). Read by card code through `State::turn_has`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Flag {
    /// An Outpost was played this turn (Seaside2nd p.5).
    OutpostPlayed,
    /// Deluded took hold at the start of this Buy phase: no Action may be bought.
    NoActionBuys,
    /// Envious took hold at the start of this Buy phase: Silver's and Gold's coin output drops
    /// to one each.
    EnviousTreasure,
    /// The turn's player has played an Action this turn. Not read from `Turn::played`, which counts
    /// the plays of both players (`State::first_action`).
    ActionPlayed,
    /// An Event or a Project was bought: no Treasure is played for the rest of the turn, in a Buy
    /// phase after a return to the Action phase either, where a card bought before does not forbid
    /// it (assumption, Q-0121; a Project as an Event, `docs/rules/cards/renaissance.md`).
    LandscapeBought,
    /// The turn's player gained a Victory card in a Buy phase of this turn, whichever (Treasury).
    VictoryGained,
    /// A Snowy Village was followed: no Action comes to the turn any more (`gain_actions`).
    NoMoreActions,
}

impl Flag {
    pub(crate) const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// The turn in progress.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Turn {
    pub(crate) player: Player,
    /// Who makes `player`'s decisions this turn. `player` except in a possessed turn.
    pub(crate) controller: Player,
    pub(crate) kind: TurnKind,
    pub(crate) phase: Phase,
    pub(crate) actions: u8,
    pub(crate) buys: u8,
    pub(crate) coins: u16,
    pub(crate) potions: u8,
    /// Something was bought: no more Treasures in this Buy phase.
    pub(crate) bought: bool,
    /// Cards the turn's player gained in the Buy phase in progress, or the last one.
    pub(crate) gained: u8,
    /// Cards drawn in this turn's Clean-up: 5, two fewer after Outpost, two more for each Expedition.
    pub(crate) cleanup_draw: u8,
    /// Coins off every card's cost for the rest of the turn (Highway).
    pub(crate) cheaper: u8,
    pub(crate) flags: u8,
    pub(crate) previous_was_mine: bool,
    /// Plays this turn per kind (Merchant's first Silver), counted with `Counts::bump`. Cleared
    /// at the start of each turn.
    pub(crate) played: crate::zones::Counts,
    pub(crate) number: u16,
    /// A decision of this turn was returned to the caller.
    pub(crate) returned: bool,
    /// The turn before this one returned no decision: the first decision of this turn is
    /// returned even with one legal choice, so `step` cannot run on for ever when every choice
    /// is forced (`docs/rules/turn-structure.md`, A1).
    pub(crate) return_first: bool,
}

impl Turn {
    pub(crate) fn has(&self, f: Flag) -> bool {
        self.flags & f.bit() != 0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum TurnKind {
    #[default]
    Normal,
    Outpost,
    /// Possessed by the other player: the possessor decides, gains go to the possessor's discard
    /// pile, trashed cards of the possessed player are set aside until after Clean-up
    /// (Dominion-Alchemy-Rules p.5). With two players the possessor is implied.
    Possessed,
}

/// Extra turns waiting, in the order they were reserved. They run after the current turn is
/// completely over (Dominion-Alchemy-Rules p.5).
///
/// During a turn, `ExtraTurn` steps only mark `this_turn`. When the turn is over its extra turns
/// join the end of `queue`: the turn player's Outpost turn first, then the other player's
/// possessed turn. `take` follows the rule of the Japanese Dominion wiki's pages for Possession
/// and for the 2023 errata on extra turns: the waiting turns of the player who had the last turn
/// go first, then the other player's; each in the order reserved, which with two players,
/// Outpost and Possession takes the same turns as every order that player could choose (the
/// model test `the_queue_takes_the_turn_the_page_s_rule_takes`). Taking the whole queue in the
/// order reserved, the user's answer to Q-0011, differs once Outpost's 2023 limit applies.
///
/// Capacity 4. The same model test finds 3 as the longest queue. If an entry would still not
/// fit, `dropped` counts it and the turn is not taken. Nothing panics. The bound holds for one
/// entry per kind and turn: a rule that reserved one entry per play would fill the queue with
/// possessed turns that lapse and drop a valid Outpost turn, as in the three-turn game of
/// `possessions_played_twice_in_three_turns_drop_no_turn`. A unit that adds extra-turn cards
/// or another counting rule derives the capacity again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ExtraTurns {
    pub(crate) queue: Inline<ExtraTurn, 4>,
    pub(crate) this_turn: ThisTurn,
    pub(crate) dropped: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ExtraTurn {
    pub(crate) player: Player,
    pub(crate) kind: TurnKind,
}

/// The extra turns the turn in progress has earned so far: one of each kind, however many
/// times Outpost or Possession was played this turn. A second Outpost turn from one turn would
/// always be its player's third turn in a row, a second possessed turn its player's second extra
/// turn in a row, so neither is ever taken (2023 errata).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ThisTurn {
    /// An Outpost turn for the turn player.
    pub(crate) outpost: bool,
    /// A possessed turn for the other player.
    pub(crate) possessed: bool,
}

/// Extra turns that left the queue untaken: Outpost turns, then possessed turns.
pub(crate) type NotTaken = [u8; 2];

impl ExtraTurns {
    /// Called once the turn is over, before the next turn is chosen.
    pub(crate) fn end_turn(&mut self, player: Player) {
        let earned = core::mem::take(&mut self.this_turn);
        let outpost = earned.outpost.then_some(ExtraTurn { player, kind: TurnKind::Outpost });
        let possessed = earned.possessed.then_some(ExtraTurn { player: player.other(), kind: TurnKind::Possessed });
        for e in [outpost, possessed].into_iter().flatten() {
            if self.queue.is_full() {
                self.dropped = self.dropped.saturating_add(1);
            } else {
                self.queue.push(e);
            }
        }
    }

    /// The next extra turn after the turn `prev`, and the turns that left the queue untaken on
    /// the way. The 2023 errata limit both kinds when they would be taken: an Outpost turn is not
    /// taken as its player's third turn in a row (`prev` and the turn before it are that
    /// player's), a possessed turn not as its player's second extra turn in a row (`prev` is an
    /// extra turn of that player). A turn of the other player in between breaks a row: for
    /// Possession the reading of Q-0017.
    fn take(&mut self, prev: &Turn) -> (Option<(Player, TurnKind)>, NotTaken) {
        let mut not_taken = [0; 2];
        for who in [prev.player, prev.player.other()] {
            while let Some(i) = self.queue.as_slice().iter().position(|e| e.player == who) {
                let e = self.queue.remove(i);
                let mine = prev.number > 0 && prev.player == e.player;
                match e.kind {
                    TurnKind::Outpost if mine && prev.previous_was_mine => not_taken[0] += 1,
                    TurnKind::Possessed if mine && prev.kind != TurnKind::Normal => not_taken[1] += 1,
                    _ => return (Some((e.player, e.kind)), not_taken),
                }
            }
        }
        (None, not_taken)
    }
}

/// Where a gain puts the card. In a possessed turn the possessor gains the card to its own place
/// whatever the effect names (F7).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum GainTo {
    /// No place named: the card's own place (`Behavior::GAINED_TO`), the discard pile unless the
    /// card says another.
    Discard,
    Hand,
    DeckTop,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Counter {
    Actions(u8),
    Buys(u8),
    Coins(u8),
    /// Coins taken away, never under 0 (Poor House).
    LoseCoins(u8),
    /// Potions to spend (`Turn::potions`).
    Potions(u8),
    /// Debt taken by an instruction. It goes to who controls the turn, as a bought card's does.
    Debt(u8),
    /// Coins off every cost this turn.
    Cheaper(u8),
    /// Victory tokens for a player. In a possessed turn the possessed player keeps them: of the
    /// tokens that player would get, only Debt goes to the possessor (Dominion-Alchemy-Rules p.5,
    /// and the 2023 errata).
    VpTokens(Player, i8),
    /// Coffers and Villagers a player gets; in a possessed turn too they stay with that player.
    Coffers(Player, u8),
    Villagers(Player, u8),
    /// Favors a player gets, and pays the Ally; in a possessed turn too they are that player's.
    Favors(Player, u8),
    SpendFavors(Player, u8),
    /// Coffers removed without the coin (Butcher), never under 0.
    #[allow(dead_code, reason = "made by a verb no card uses yet")]
    RemoveCoffers(Player, u8),
    /// The -1 Card and -1 coin tokens put on a player; one already there stays one.
    MinusCard(Player),
    MinusCoin(Player),
    /// The player got coins out of their own turn: there is nothing to spend, and the -1 coin token
    /// goes (Dominion-Adventures-Rules p.11).
    NoMinusCoin(Player),
    /// The Journey token turns over.
    #[allow(dead_code, reason = "made by a verb no card uses yet")]
    FlipJourney(Player),
}

/// What the -1 Card token does to the cards a `Step::Draw` moves to the hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Drawing {
    /// "+n Cards": the token takes one and goes.
    Cards,
    /// Up to a number of cards in hand: the token goes and takes none (`Plan::draw_up`).
    UpTo,
    /// Cards looked at go to the hand, which is no draw: the token stays (`Plan::take_looked`).
    Take,
}

/// One step of a plan (G1). Each runs to completion, with every window it opens, before the
/// next step of the same plan starts. Closed: card code builds them only through `Plan`.
///
/// Every move names its verb, and the verb fixes who sees the card (`zones::Move`, B1). A move
/// whose card has already left its source does nothing and reports `moved: 0`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Step {
    Counter(Counter),
    /// Draws `left` more cards. Pauses at a shuffle, which is a window (`When::Shuffle`).
    Draw {
        player: Player,
        left: u8,
        kind: Drawing,
    },
    /// Looks at the top `n` cards; they stay, known to the owner.
    Look {
        player: Player,
        n: u8,
    },
    /// Reveals one card in hand. It stays in hand, seen by both.
    Reveal {
        player: Player,
        card: Slot,
    },
    RevealHand {
        player: Player,
    },
    /// Reveals the top `n` cards of the deck into the open set-aside group, face up.
    RevealTop {
        player: Player,
        n: u8,
    },
    /// Reveals the top `n` cards of the deck; they stay.
    RevealInPlace {
        player: Player,
        n: u8,
    },
    /// Deck top to hand, shown.
    TopToHand {
        player: Player,
    },
    /// One card of kind `card` among the top `n`, which a reveal showed everybody, to hand.
    ShownToHand {
        player: Player,
        card: Slot,
        n: u8,
    },
    /// Shows the whole discard pile.
    RevealDiscard {
        player: Player,
    },
    /// The player looks through their discard pile: seen by the player, and by whoever controls
    /// the player's turn.
    LookDiscard {
        player: Player,
    },
    Gain {
        player: Player,
        card: Slot,
        to: GainTo,
        /// Whether the card's own trigger acts on this gain (`Moved::own`).
        own: bool,
        /// `player` bought the card (`Moved::by`).
        bought: bool,
    },
    GainFromTrash {
        player: Player,
        card: Slot,
        to: GainTo,
    },
    /// The card the nearest window below is about, from where its move put it. Each does nothing
    /// once the card has left that place.
    TakeMoved {
        to: TakeTo,
    },
    PlayMoved,
    /// Shows that card, one of several discarded at once.
    RevealMoved,
    Trash {
        player: Player,
        card: Slot,
        from: Loc,
        /// The landscape that does not act on it, by its index (`Plan::trash_unheard`).
        unheard: Option<u8>,
    },
    Discard {
        player: Player,
        card: Slot,
        from: Loc,
    },
    /// Hand to the top of the deck. Seen by the owner only.
    Topdeck {
        player: Player,
        card: Slot,
    },
    /// Hand to the top of the deck, shown to both (Bureaucrat).
    RevealTopdeck {
        player: Player,
        card: Slot,
    },
    /// Discard pile to the top of the deck after a search (Harbinger).
    DiscardToDeck {
        player: Player,
        card: Slot,
    },
    /// `n` copies of a named card from the discard pile to the top of the deck at once, shown to
    /// both (Bad Omens).
    DiscardToDeckShown {
        player: Player,
        card: Slot,
        n: u8,
    },
    /// A card of the discard pile to hand: revealed (Settlers), or not (Mountain Village).
    DiscardToHand {
        player: Player,
        card: Slot,
        shown: bool,
    },
    /// Hand to the open set-aside group, face up (Library's skipped card).
    SetAside {
        player: Player,
        card: Slot,
    },
    /// Hand to the Tavern mat (Miser).
    HandToTavern {
        player: Player,
        card: Slot,
    },
    /// A card of the open set-aside group to hand, face up (Sage).
    AsideToHand {
        player: Player,
        card: Slot,
    },
    /// The open set-aside group to deck top (`Move::AsideToDeck`).
    AsideToDeck {
        player: Player,
        card: Slot,
        shown: bool,
    },
    /// The `i`-th card from the top of the deck: discarded, or trashed. Public.
    DiscardFromDeck {
        player: Player,
        i: u8,
    },
    TrashFromDeck {
        player: Player,
        i: u8,
    },
    /// The top `n` positions of the deck, which the owner has seen, discarded at once: the
    /// number is public, and one of them on top (`Move::DiscardMany`).
    DiscardTop {
        player: Player,
        n: u8,
    },
    /// The top `n` positions of the deck, which the owner has seen, trashed at once.
    TrashTop {
        player: Player,
        n: u8,
    },
    /// The positions from the top whose bit is set, which both players have seen, discarded at
    /// once (Wandering Minstrel).
    DiscardFromTop {
        player: Player,
        positions: u8,
    },
    /// The whole hand, trashed at once (Count).
    TrashHand {
        player: Player,
    },
    /// The cards the player looks at are back on the deck (`EngineFrame::Looked`).
    PutBack {
        player: Player,
    },
    /// The first two cards the player looks at trade places.
    SwapLooked {
        player: Player,
    },
    /// Moves a known card of kind `card` from position `at` or below up to position `at`.
    /// Of the known cards put back at positions `at` to `end`, `end` not included, one of kind
    /// `card` goes to position `at`.
    PlaceKnown {
        player: Player,
        card: Slot,
        at: u8,
        end: u8,
    },
    /// Bulk moves: one step whatever the number of cards (B10).
    DiscardSelected {
        from: Loc,
    },
    /// The selected cards to the discard pile, each shown; the windows open after all have moved.
    DiscardShown {
        from: Loc,
    },
    TrashSelected {
        from: Loc,
    },
    /// The open set-aside group, or its cards that have either type whose bit index is in
    /// `only`, discarded at once.
    DiscardAside {
        player: Player,
        only: Option<[u8; 2]>,
    },
    ShuffleAsideIntoDeck {
        player: Player,
    },
    /// The cards of the hand or the discard pile that are not selected, shuffled into the deck.
    ShuffleIntoDeck {
        from: Loc,
    },
    /// The deck and the discard pile to the hand.
    PilesToHand {
        player: Player,
    },
    DeckToDiscard {
        player: Player,
    },
    /// Plays `card` from `from`, `times` plays in a row. `by` keeps it (`Zones::keep`).
    /// `repeats_last`: the plays after the first keep what they set up for later turns
    /// (`Plan::play` decides).
    Play {
        owner: Player,
        card: Slot,
        from: Loc,
        by: Option<PlayRef>,
        times: u8,
        repeats_last: bool,
    },
    /// The card of `target` again. `by` keeps it; `lasts`: what the play sets up for a later turn
    /// is kept (`Plan::replay` decides both). Nothing for a play in place.
    Replay {
        target: PlayId,
        by: Option<PlayRef>,
        lasts: bool,
    },
    /// Band of Misfits or Overlord (`me`) plays the top card of `card`'s Supply pile where it
    /// lies.
    PlaySupply {
        card: Slot,
        me: Me,
    },
    /// Plays `card`, set aside for the game, which does not move: Way of the Mouse's card, or
    /// the card under the Estate token of the player of the Estate `me` (Inheritance).
    PlayAside {
        me: Me,
        card: Slot,
    },
    /// "This" (`me`'s `This`) from play to `to`, a mat of its owner's or the trash (with the trash
    /// window): the one form of "this card, if it is still where this play left it". Moves nothing when "this" is
    /// not in play: the card left play since this play began, even if another copy of its kind
    /// is in play now, or it was played where it lay.
    MoveThis {
        me: Me,
        to: Loc,
    },
    /// Hand to a face-up mat of the player's.
    ToMat {
        player: Player,
        card: Slot,
        mat: Loc,
    },
    /// Deck top to the Native Village mat, face down.
    TopToVillage {
        player: Player,
    },
    /// The whole Native Village mat to hand.
    VillageToHand {
        player: Player,
    },
    /// Hand to the face-down cards of a waiting effect, or to those no effect brings back.
    SetAsideDown {
        player: Player,
        card: Slot,
        to: Loc,
    },
    /// A waiting effect's card back to its owner's hand.
    Return {
        card: Slot,
        group: Group,
    },
    /// Deck top to a waiting effect's group, face down.
    TopToWaiting {
        player: Player,
        group: Group,
    },
    /// The selected cards of the hand or in play to a group, face down.
    SetAsideSelected {
        from: Loc,
        group: Group,
    },
    /// Every card of a group back to its owner's hand.
    ReturnGroup {
        group: Group,
    },
    /// Every card of a group to those no effect brings back.
    StrandGroup {
        group: Group,
    },
    ExtraTurn {
        player: Player,
        kind: TurnKind,
    },
    /// Back to the Action phase, at once, in the Buy phase of `player`'s own turn: that Buy phase
    /// ends first, with its window. Nothing at any other moment.
    ReturnToAction {
        player: Player,
    },
    /// The card a `Discard` took out of play goes on to its pile, after its window and if it still
    /// lies where it was put, which the outcome it receives says (Reckless).
    ReturnDiscarded {
        player: Player,
        card: Slot,
    },
    /// The cost of the card being bought (`card::Price`).
    PayCost {
        card: Slot,
    },
    SetFlag(Flag),
    CleanupDraw(i8),
    /// `player` receives a Boon: one named, which stays where it is, one of Druid's three
    /// (Dominion-Nocturne-Rules p.6) or one a card turned over and holds, or, with none named, the
    /// next Boon of the deck.
    /// Panics on a Boon kept until Clean-up when it is not `player`'s turn: not built.
    ReceiveBoon {
        player: Player,
        held: Option<Boon>,
    },
    /// The next Boon of the deck, turned over and held by the card being played.
    TurnBoon,
    /// A held Boon to the discard pile, or, `received` and of the kind kept, to `player`.
    SpendBoon {
        player: Player,
        boon: Boon,
        received: bool,
    },
    /// A Boon from the deck, resolved, goes to the Boon discard pile. While it resolves it is in
    /// no pile, so a shuffle then leaves it out.
    DiscardBoon(Boon),
    /// Turns over the next Hex; every other player not made unaffected by the play of this Attack
    /// follows it (Dominion-Nocturne-Rules p.3).
    HexOthers(Me),
    /// `player` receives a Hex: the one `HexOthers` turned over, or, with none named, the next
    /// Hex of the deck.
    ReceiveHex {
        player: Player,
        hex: Option<Hex>,
    },
    /// A Hex, followed by all who received it, goes to the Hex discard pile. Until then it is in
    /// no pile.
    DiscardHex(Hex),
    /// Takes a side of a State; the other side of the same card goes.
    TakeState {
        player: Player,
        state: StateCard,
    },
    ReturnState {
        player: Player,
        state: StateCard,
    },
    /// Nothing when `player` holds it already.
    TakeArtifact {
        player: Player,
        artifact: Artifact,
    },
    /// Inheritance: `player` bought it, and `card`, when one qualified, leaves the Supply to be
    /// set aside for the game under `player`'s Estate token.
    Inherit {
        player: Player,
        card: Option<Slot>,
    },
    Unaffected {
        player: Player,
        attack: PlayRef,
    },
}

/// The engine's frames.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum EngineFrame {
    #[default]
    Idle,
    StartTurn,
    ActionPhase(ActionPhase),
    Treasures(Treasures),
    Buys(Buys),
    Night(NightPhase),
    Cleanup,
    EndTurn,
    Window(Window),
    /// Right below the window of a gain, trash or discard, while `EachTime` listeners may act on
    /// it: what they still owe the event. Right below a `WindowEach`, the same for each of its
    /// windows. Does nothing once its window has closed.
    Marks(Marks),
    /// The windows of `n` cards of kind `card` that one move took, none of which has an own trigger:
    /// opens one and waits below it for the rest, so that a large hand trashed at once keeps one
    /// frame a kind and not one a card. `more`: the frame below is about other cards of the move.
    WindowEach {
        when: When,
        player: Player,
        card: Slot,
        n: u8,
        more: bool,
    },
    /// One play of `me`: the reaction window if it is an Attack (once per play), the `Played`
    /// window, the Way choice, then its instructions `follow` times (Reckless: twice, still one
    /// play, F2), then `Resolved`. `lasts`: what the instructions set up for a later turn is
    /// kept; when not, it is dropped as the hook writes it (`Steps::drop_lasting`).
    Playing {
        me: Me,
        follow: u8,
        lasts: bool,
    },
    ChooseWay(ChooseWay),
    WhichFirst(WhichFirst),
    MayAct(MayAct),
    /// After `me` resolved: the `ActionResolved` window, then the next play of a `times` play.
    Resolved {
        me: Me,
        plays_left: u8,
        repeats_last: bool,
    },
    /// Hands `outcome` to the `After` continuation directly below it (B10). `shown`: its card
    /// is in sight of both players (`Step::shows_its_card`).
    Deliver {
        outcome: Outcome,
        shown: bool,
    },
    Step(Step),
    /// The phase the turn in progress has reached.
    SetPhase(Phase),
    /// An Action-phase play uses one Action (Dominion2nd p.4).
    UseAction,
    /// Pays for a bought card: one Buy, and its cost or what it takes instead (`card::Price`); no Treasure
    /// may follow (Dominion2nd p.5).
    Pay(Slot),
    /// `player` buys the Event or Project at this index of the landscapes: pays as for a card, marks
    /// a once-per-game Event used or puts a cube on the Project, then runs its `BUY` hook, if it has
    /// one. Nothing is gained.
    Event {
        player: Player,
        index: u8,
    },
    /// "Play all Treasures": plays the lowest Treasure in hand that is safe to autoplay, then
    /// runs again, so the stack holds one frame for the whole run.
    PlayAll(Player),
    /// After a play's `ActionResolved` window: the next play of a `times` play, or the end of
    /// the play, which clears its record's busy mark so it can settle.
    NextPlay {
        me: Me,
        plays_left: u8,
        repeats_last: bool,
    },
    /// Clean-up: the cards in play whose discard something hears, one at a time as their player says
    /// (`Leaving`), then `DiscardRest`.
    CleanupDiscard,
    Leaving(Leaving),
    /// Hand and play to the discard pile, then the draw, the window and `EndTurn`
    /// (`docs/rules/turn-structure.md` 10.2 to 10.5).
    DiscardRest,
    /// Resolves the source a window picked. The window is the frame below.
    Fire(Source),
    /// Below everything a hook that looks at or reveals cards on top of `player`'s deck wrote: the
    /// top `n` positions are those cards, set apart from the deck until this frame ends, when the
    /// card has placed them (`apart`). The step that shows the cards sets `n`; a move that takes
    /// one of them lowers it.
    Looked {
        player: Player,
        n: u8,
    },
}

/// "Play an Action card, or stop."
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ActionPhase {
    pub(crate) player: Player,
}

impl Decide<Engine> for ActionPhase {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.player
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.player)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        match a {
            None => true,
            Some(c) => s.turn.actions > 0 && s.types_of(c).has(Types::ACTION),
        }
    }

    /// Stop ends the Action phase: the start-of-Buy-phase window opens here, before the first
    /// Treasure decision, so Envious lowers Silver and Gold (Dominion-Nocturne-Rules p.10).
    fn resume(self, h: Hook<'_, Engine>, a: Option<Slot>) {
        let mut p = h.plan();
        match a {
            Some(c) => {
                p.engine(EngineFrame::UseAction);
                p.play(self.player, c, Loc::Hand(self.player), None, 1);
                p.engine(EngineFrame::ActionPhase(self));
            }
            None => {
                p.engine(EngineFrame::SetPhase(Phase::Treasure));
                p.engine(window(When::BuyPhaseStart, self.player, About::Nothing));
                p.engine(EngineFrame::Treasures(Treasures { player: self.player }));
            }
        }
    }
}

/// The Treasure step's answer: one Treasure, every Treasure that is safe to autoplay, or stop.
/// "Play all" is the user's decision of 2026-12-16; it leaves Treasures marked `Autoplay::Unsafe`
/// in hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TreasureAnswer {
    Card(Slot),
    PlayAll,
    Stop,
}

impl TreasureAnswer {
    pub(crate) const PLAY_ALL_MODE: u8 = 0;
}

impl Answer for TreasureAnswer {
    type Among = Among;

    fn each(among: Among, s: &State, f: &mut dyn FnMut(TreasureAnswer)) {
        let Place::Zone(at @ Loc::Hand(p)) = among.place else { return };
        let treasure = |k: Slot| s.types_of(k).has(Types::TREASURE);
        f(TreasureAnswer::Stop);
        if s.turn.has(Flag::LandscapeBought) {
            return;
        }
        if safe_treasure(s, p).is_some() {
            f(TreasureAnswer::PlayAll);
        }
        s.zones.kinds_in(at, among.floor, &mut |k| {
            if treasure(k) {
                f(TreasureAnswer::Card(k));
            }
        });
    }

    fn choice(self, s: &State) -> Choice {
        match self {
            TreasureAnswer::Card(c) => Choice::Card(s.id(c)),
            TreasureAnswer::PlayAll => Choice::Mode(Self::PLAY_ALL_MODE),
            TreasureAnswer::Stop => Choice::Stop,
        }
    }

    fn parse(among: Among, s: &State, c: Choice) -> Option<TreasureAnswer> {
        find_answer(among, s, c)
    }
}

/// The answer among those `each` offers whose choice is `c`, so parsing accepts exactly what
/// the legal list shows.
fn find_answer<A: Answer>(among: A::Among, s: &State, c: Choice) -> Option<A> {
    let mut found = None;
    A::each(among, s, &mut |a| {
        if found.is_none() && a.choice(s) == c {
            found = Some(a);
        }
    });
    found
}

/// The lowest Treasure kind in `p`'s hand that "play all" plays (Q-0006).
fn safe_treasure(s: &State, p: Player) -> Option<Slot> {
    let mut found = None;
    s.zones.kinds_in(Loc::Hand(p), Slot::FIRST, &mut |k| {
        if found.is_none() && s.types_of(k).has(Types::TREASURE) && s.behavior(k).autoplay() == Autoplay::Safe {
            found = Some(k);
        }
    });
    found
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Treasures {
    pub(crate) player: Player,
}

impl Decide<Engine> for Treasures {
    type Answer = TreasureAnswer;

    fn subject(&self) -> Player {
        self.player
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.player)
    }

    fn resume(self, h: Hook<'_, Engine>, a: TreasureAnswer) {
        let mut p = h.plan();
        match a {
            TreasureAnswer::Card(c) => {
                p.play(self.player, c, Loc::Hand(self.player), None, 1);
                p.engine(EngineFrame::Treasures(self));
            }
            TreasureAnswer::PlayAll => {
                p.engine(EngineFrame::PlayAll(self.player));
                p.engine(EngineFrame::Treasures(self));
            }
            TreasureAnswer::Stop => {
                p.engine(EngineFrame::SetPhase(Phase::Buy));
                p.engine(EngineFrame::Buys(Buys { player: self.player }));
            }
        }
    }
}

/// The Buy step's answer. Paying off Debt is not one: it is offered at every decision of the
/// turn's player (`offers_debt`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BuyAnswer {
    Card(Slot),
    /// A landscape by its index in `Landscapes::ids`: an Event or a Project.
    Event(u8),
    Stop,
}

impl Answer for BuyAnswer {
    type Among = ();

    /// A card is offered while a Buy is left, no Debt is held, its Supply pile has a card, and
    /// the coins and Potions in hand cover its cost (Dominion2nd p.5, Dominion-Alchemy-Rules
    /// p.2, Dominion-Empires-Rules p.4), or the player can pay in the card's own way (`Price`); Deluded
    /// keeps Actions out (Dominion-Nocturne-Rules
    /// p.10).
    fn each(_: (), s: &State, f: &mut dyn FnMut(BuyAnswer)) {
        let t = &s.turn;
        let tokens = &s.tokens[t.player.index()];
        f(BuyAnswer::Stop);
        if t.buys == 0 || tokens.debt > 0 {
            return;
        }
        s.zones.kinds_in(Loc::Supply, Slot::FIRST, &mut |k| {
            let action = s.types_of(k).has(Types::ACTION);
            let pays = || s.affords(s.cost_of(k)) || s.kinds.priced && s.behavior(k).has_price(s, t.player);
            if s.zones.in_supply(k) && !(action && t.has(Flag::NoActionBuys)) && pays() {
                f(BuyAnswer::Card(k));
            }
        });
        for (i, &id) in s.landscapes.ids.as_slice().iter().enumerate() {
            let used = Impl::of(id).is_some_and(|e| e.once_per_game() || e.once_per_turn())
                && tokens.events_used >> i & 1 != 0;
            let types = info(id).types;
            let event = types.has(Types::EVENT) && !used;
            let project = types.has(Types::PROJECT) && tokens.takes_project(i);
            if (event || project) && info(id).cost.is_some_and(|c| s.affords(c)) {
                f(BuyAnswer::Event(i as u8));
            }
        }
    }

    fn choice(self, s: &State) -> Choice {
        match self {
            BuyAnswer::Card(c) => Choice::Card(s.id(c)),
            BuyAnswer::Event(i) => Choice::Card(s.landscape_id(i)),
            BuyAnswer::Stop => Choice::Stop,
        }
    }

    fn parse(_: (), s: &State, c: Choice) -> Option<BuyAnswer> {
        find_answer((), s, c)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Buys {
    pub(crate) player: Player,
}

impl Decide<Engine> for Buys {
    type Answer = BuyAnswer;

    fn subject(&self) -> Player {
        self.player
    }

    fn among(&self, _s: &State) {}

    /// An Event with `Behavior::ONCE_PER_GAME` or `ONCE_PER_TURN` is offered only while its bit in
    /// `Tokens::events_used` is clear; buying it sets the bit (Inheritance, B5). A Project
    /// is offered while its player has a cube left and none on it (`Tokens::takes_project`).
    fn resume(self, h: Hook<'_, Engine>, a: BuyAnswer) {
        let night = h.state().kinds.night;
        let end = Window::new(When::BuyPhaseEnd, self.player, About::Nothing);
        let heard = a == BuyAnswer::Stop && listens(h.state(), When::BuyPhaseEnd);
        let owed = if heard { h.state().pending.marks(&end) } else { None };
        let mut p = h.plan();
        match a {
            BuyAnswer::Card(c) => {
                p.engine(EngineFrame::Pay(c));
                p.gain_bought(self.player, c, GainTo::Discard);
                p.engine(EngineFrame::Buys(self));
            }
            BuyAnswer::Event(index) => {
                p.engine(EngineFrame::Event { player: self.player, index });
                p.engine(EngineFrame::Buys(self));
            }
            BuyAnswer::Stop => {
                if heard {
                    p.engine(EngineFrame::Window(end));
                }
                if let Some(m) = owed {
                    p.engine(EngineFrame::Marks(m));
                }
                if night {
                    p.engine(EngineFrame::SetPhase(Phase::Night));
                    p.engine(EngineFrame::Night(NightPhase { player: self.player }));
                } else {
                    p.engine(EngineFrame::SetPhase(Phase::Cleanup));
                    p.engine(EngineFrame::Cleanup);
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NightPhase {
    pub(crate) player: Player,
}

impl Decide<Engine> for NightPhase {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.player
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.player)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::NIGHT))
    }

    /// Night cards, each by its own decision, as many as the player likes
    /// (Dominion-Nocturne-Rules p.3). Stop ends the phase and starts Clean-up. As in the Action
    /// phase, only this decision waits below a play, which the stack bound counts
    /// (`setup::stack_bound_of`).
    fn resume(self, h: Hook<'_, Engine>, a: Option<Slot>) {
        let mut p = h.plan();
        match a {
            Some(c) => {
                p.play(self.player, c, Loc::Hand(self.player), None, 1);
                p.engine(EngineFrame::Night(self));
            }
            None => {
                p.engine(EngineFrame::SetPhase(Phase::Cleanup));
                p.engine(EngineFrame::Cleanup);
            }
        }
    }
}

/// "Which card in play is discarded next, alone, so that what hears it can act, or all the rest at
/// once." Asked in Clean-up while something hears a card that leaves play now (`heard_leaving`), and
/// again after each. Stop, the rest at once, is not offered while what hears one of them must act.
/// The cards in play are public, and so is what hears them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Leaving {
    pub(crate) player: Player,
}

impl Decide<Engine> for Leaving {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.player
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::InPlay(self.player))
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        let mut offered = a.is_none();
        heard_leaving(s, self.player, &mut |k, must| match a {
            Some(c) => offered |= c == k,
            None => offered &= !must,
        });
        offered
    }

    fn resume(self, h: Hook<'_, Engine>, a: Option<Slot>) {
        let ally = landscape_hears(h.state(), When::HandCleanup);
        let mut p = h.plan();
        match a {
            Some(c) => {
                p.discard(self.player, c, Loc::InPlay(self.player));
                p.engine(EngineFrame::CleanupDiscard);
            }
            None => {
                if ally {
                    p.engine(window(When::HandCleanup, self.player, About::Nothing));
                }
                p.engine(EngineFrame::DiscardRest);
            }
        }
    }
}

/// The kinds with a card of `p`'s that Clean-up takes out of play now and whose discard something
/// hears: its own trigger, another card's, an Artifact `p` holds, an effect of this turn. With each,
/// whether one of these must act. Read off the window the discard would open, so what the window
/// offers is what makes the card one to name. A copy that stays in play is not among them.
fn heard_leaving(s: &State, p: Player, f: &mut dyn FnMut(Slot, bool)) {
    if !listens(s, When::LeavesPlay) {
        return;
    }
    let by = By::effect(p).put(Spot::InPlay);
    for (card, _) in s.zones.leaving_cards(p, s.pending.hosts()).iter() {
        let about = About::Moved(Moved { card, own: true, more: false, by });
        let w = Window::new(When::LeavesPlay, p, about);
        let (mut heard, mut must) = (false, false);
        let mut hear = |_, optional: bool| {
            heard = true;
            must |= !optional;
        };
        w.sources(s, &mut hear);
        let marks = s.pending.marks(&w).unwrap_or(Marks::NONE);
        w.marked(s, &marks, &mut hear);
        if heard {
            f(card, must);
        }
    }
}

/// Whether an Ally acts before the hand is discarded, and Clean-up does not discard yet.
pub(crate) fn hand_heard(s: &State) -> bool {
    landscape_hears(s, When::HandCleanup)
}

/// Whether Clean-up asks which card leaves play next (`Leaving`), and does not discard yet.
pub(crate) fn some_leaving_heard(s: &State) -> bool {
    let mut heard = false;
    heard_leaving(s, s.turn.player, &mut |_, _| heard = true);
    heard
}

/// The bit of `Window::used_landscapes`, above every landscape's and below `ARTIFACT_USED`, for
/// Lost in the Woods, the one State that stays with its holder once its trigger has run.
const STAYING_STATE: u8 = 1 << 6;
const _: () = assert!(crate::setup::LANDSCAPES <= 6);

/// A trigger window. Candidates are recomputed from the state each time the window is on top,
/// so the window stores no list that could go stale. The player picks which source resolves
/// next, even when some are mandatory (Dominion2nd p.9); same-kind sources are one choice.
/// When effects of both players wait, the turn's player resolves first (Dominion2nd p.9).
///
/// Candidates: the triggers of cards in the zones their `Live` names, listed by
/// `State::behavior` (an Estate gains no trigger of the card under a token); the own trigger of
/// the moved card, and of the other cards of the same move (`Window::group`); landscapes; the
/// States and Artifacts the player holds; pending entries that have a frame and `wants` the event. An entry
/// that only keeps a card in play is never a candidate.
///
/// Picking a Tavern card calls it first (`fire`); picking a pending effect resolves one copy, which
/// lowers the entry's count (`Uses::Once`) or what it owes this event (`Marks`). A `Uses::Chosen`
/// entry is the one pending effect the player may leave.
/// `Fired` is built here, at the moment of firing, and passed to the trigger directly: it is never
/// stored in a frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Window {
    pub(crate) when: When,
    pub(crate) player: Player,
    pub(crate) about: About,
    /// Hand and in-play sources already used in this window, a bit for each kind of the game with
    /// such a trigger (`KindTable::staying_place`). Assumption (Q-0005): a reaction kind that stays in
    /// hand is offered once per window. A source that leaves its place when chosen (not `Live::stays`) is not
    /// marked: the count there limits it, and a second copy, one drawn in this window too, can be chosen
    /// (Dominion-Adventures-Rules p.5, p.11). Pending effects are not marked here either: a copy of a
    /// `Once` entry resolves once and is gone, and what an entry of another kind owes is in the frame below
    /// (`Marks`).
    pub(crate) used: [u8; STAYING_CAP / 8],
    /// Landscape sources already used, a bit per landscape index, `ARTIFACT_USED` and `STAYING_STATE`.
    pub(crate) used_landscapes: u8,
}

/// Most kinds of one game with a trigger that stays in the hand or in play when it is chosen
/// (`Kingdom::staying_bound`): one bit each in `Window::used`.
pub(crate) const STAYING_CAP: usize = 16;

/// In `Window::used_landscapes`: the Artifact of this timing has acted. One bit is enough while no
/// two Artifacts act at one time (Key at the start of the turn, Treasure Chest at the start of the
/// Buy phase, Horn in Clean-up), which the test `no_two_artifacts_act_at_one_time` holds.
const ARTIFACT_USED: u8 = 1 << 7;
const _: () = assert!(crate::encode::MAX_LANDSCAPES <= 6, "a landscape's bit is neither of the two above");

impl Decide<Engine> for Window {
    type Answer = Option<Source>;

    fn subject(&self) -> Player {
        self.player
    }

    fn among(&self, _s: &State) -> Window {
        *self
    }

    /// Stop closes the window. A source resolves (`Fire`), and the window opens again with that
    /// source marked used, unless it leaves by resolving: a Tavern card, a Reaction discarded from
    /// hand, a pending effect. The mark follows the zone of the trigger the window offered, not
    /// the hand: a mark set because a copy of a called Tavern card is in hand would show that copy
    /// to the other player, who sees the window. An own trigger is marked as it fires
    /// (`take_own`), because its window may be one below this one.
    fn resume(self, h: Hook<'_, Engine>, a: Option<Source>) {
        let Some(src) = a else { return };
        let mut again = self;
        match src {
            Source::Card(k) => {
                if self.card_trigger(h.state(), k).is_some_and(|(_, t)| t.live.stays()) {
                    let place = h.state().kinds.staying_place(k);
                    again.used[place / 8] |= 1 << (place % 8);
                }
            }
            Source::Landscape(i) => again.used_landscapes |= 1 << i,
            Source::Held(Held::Artifact(_)) => again.used_landscapes |= ARTIFACT_USED,
            Source::Held(Held::State(StateCard::LostInTheWoods)) => again.used_landscapes |= STAYING_STATE,
            // Any other State's trigger returns the State.
            Source::Held(Held::State(_)) => {}
            Source::Moved(_) | Source::Pending(_) | Source::Group(_) | Source::PossessedTrash => {}
        }
        let next = match src {
            Source::Group(group) if self.order_matters(h.state(), group) => {
                EngineFrame::WhichFirst(WhichFirst { group })
            }
            _ => EngineFrame::Fire(src),
        };
        let mut p = h.plan();
        p.engine(next);
        p.engine(EngineFrame::Window(again));
    }
}

/// Which of one card's set-aside groups comes first, asked right after a window's answer named
/// the card (`Window::order_matters`). It asks about one group after another, and the last goes
/// unasked, so no number of them needs more than two modes. The window is the frame below.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct WhichFirst {
    pub(crate) group: Group,
}

modes! {
    pub(crate) enum First { This, Another }
}

/// A place inside a card's instructions where the turn's player may do what is allowed at any time,
/// before the next instruction reads or changes what that would change (Q-0021: Debt is paid
/// between a card's coins and their loss). Stop, "go on", is its own answer, and it has that answer
/// only while the act the card names is possible: otherwise it is not asked, and after an act it
/// comes back while another is possible. Every token move allowed then is offered beside Stop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct MayAct {
    /// The card whose instructions these are, which is the asker.
    pub(crate) card: CardId,
    pub(crate) act: Act,
}

/// The act that changes what a card's next instruction does, named by the card (`Plan::may_act`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Act {
    /// Paying Debt with the coins that are there. A loss of coins names it: a coin from a Coffers is
    /// worth no more before the loss than after it, and a Villagers gives no coin.
    PayDebt,
    /// Paying Debt, also with the coin of a Coffers: for a card that reads whether Debt is held.
    #[allow(dead_code, reason = "for the card units that wait for it (Change)")]
    PayDebtFromCoffers,
    /// Spending a Coffers: for a card that reads or offers to pay coins.
    #[allow(dead_code, reason = "for the card units that wait for it (Black Market)")]
    SpendCoffers,
}

impl Act {
    fn possible(self, s: &State) -> bool {
        let p = s.turn.player;
        match self {
            Act::PayDebt => offers_debt(s, p),
            Act::PayDebtFromCoffers => offers_debt(s, p) || (s.tokens[p.index()].debt > 0 && offers_coffers(s, p)),
            Act::SpendCoffers => offers_coffers(s, p),
        }
    }
}

impl Decide<Engine> for WhichFirst {
    type Answer = First;

    fn subject(&self) -> Player {
        self.group.owner()
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Engine>, a: First) {
        let another = |g| h.state().pending.another(g);
        let next = match a {
            First::This => EngineFrame::Fire(Source::Group(self.group)),
            First::Another => {
                let group = another(self.group).expect("asked only while another group of the card waits");
                match another(group) {
                    Some(_) => EngineFrame::WhichFirst(WhichFirst { group }),
                    None => EngineFrame::Fire(Source::Group(group)),
                }
            }
        };
        h.plan().engine(next);
    }
}

impl Window {
    /// Whether the player who has just named the card of group `g` is asked which of its groups
    /// comes first (`WhichFirst`). Only while something else waits here too: with nothing to run
    /// between them, the groups of one card come to the same end in any order, and no player
    /// learns anything on the way. Which effects wait is public, so asking tells nothing.
    fn order_matters(&self, s: &State, g: Group) -> bool {
        if s.pending.another(g).is_none() {
            return false;
        }
        let card = s.source_id(Source::Group(g));
        let mut other = false;
        self.sources(s, &mut |src, _| other |= s.source_id(src) != card);
        other
    }

    pub(in crate::kernel) fn new(when: When, player: Player, about: About) -> Window {
        Window { when, player, about, used: [0; STAYING_CAP / 8], used_landscapes: 0 }
    }

    fn unused(&self, s: &State, k: Slot) -> bool {
        let place = s.kinds.staying_place(k);
        self.used[place / 8] >> (place % 8) & 1 == 0
    }

    /// The trigger this window offers for the player's card of kind `k`, with its index: the
    /// first of the card's triggers at this timing whose `Live` zone holds the card, if the card
    /// wants this event.
    fn card_trigger(&self, s: &State, k: Slot) -> Option<(usize, TriggerSpec)> {
        let p = self.player;
        let here = |live: Live| match live {
            Live::Hand => s.count(Loc::Hand(p), k) > 0 && self.unused(s, k),
            Live::HandDiscard => s.count(Loc::Hand(p), k) > 0,
            Live::InPlay => s.count(Loc::InPlay(p), k) > 0,
            Live::Tavern | Live::TavernDiscard => !self.for_an_ally() && s.count(Loc::Tavern(p), k) > 0,
            Live::Pile => s.zones.has_pile(k) && self.unused(s, k),
            Live::Moved | Live::Table | Live::Owned | Live::Held(_) => false,
        };
        let imp = s.behavior(k);
        (0..)
            .map_while(|i| imp.trigger(i).map(|t| (i, t)))
            .find(|(_, t)| t.when == self.when && here(t.live))
            .filter(|_| imp.wants(s, || self.fired(s, Source::Card(k), None)))
    }

    /// A window after a play that only an Ally hears: the cards on the Tavern mat wait for the one
    /// after an Action played from its owner's cards, which asks about them once.
    fn for_an_ally(&self) -> bool {
        self.when == When::ActionResolved && matches!(self.about, About::InPlace(_))
    }

    /// The own trigger of the card this window is about, while it may act. It is found by the
    /// card's kind alone: the card may have moved on (`docs/rules/turn-structure.md` W9), save a
    /// discarded one, which shows or plays itself from the discard pile.
    fn own_trigger(&self, s: &State) -> Option<(Slot, usize, TriggerSpec)> {
        let About::Moved(m @ Moved { card, own: true, .. }) = self.about else { return None };
        if self.when == When::Discard && lies(s, m.card, m.by).is_none() {
            return None;
        }
        own_trigger(s, card, self.when)
            .filter(|_| s.behavior(card).wants(s, || self.fired(s, Source::Moved(card), None)))
            .map(|(i, t)| (card, i, t))
    }

    /// The windows below this one that are about other cards of the same move, top first. This
    /// window is the top frame or has just been taken off it; an equal window below it offers the
    /// same own trigger, so skipping one does not matter.
    pub(in crate::kernel) fn group<'s>(&self, s: &'s State) -> impl Iterator<Item = Window> + 's {
        let mut more = self.shares_its_move();
        let this = *self;
        let of_the_move = self.below(s).iter().rev().map_while(move |f| {
            let (w, n) = match *f {
                Frame::Engine(EngineFrame::Window(w)) if more => (w, 1),
                Frame::Engine(EngineFrame::Marks(_)) if more => return Some(std::iter::repeat_n(this, 0)),
                Frame::Engine(EngineFrame::WindowEach { when, player, card, n, more: below }) if more => {
                    (window_each(when, player, card, below), n)
                }
                _ => return None,
            };
            more = w.shares_its_move();
            Some(std::iter::repeat_n(w, n.into()))
        });
        of_the_move.flatten()
    }

    /// The frames below this window, which is the top frame or has just been taken off it.
    fn below<'s>(&self, s: &'s State) -> &'s [Frame] {
        let stack = s.stack.as_slice();
        match stack.split_last() {
            Some((top, below)) if *top == Frame::Engine(EngineFrame::Window(*self)) => below,
            _ => stack,
        }
    }

    /// What the `EachTime` listeners still owe this window's event.
    fn marks<'s>(&self, s: &'s State) -> Option<&'s Marks> {
        match self.below(s).last() {
            Some(Frame::Engine(EngineFrame::Marks(m))) => Some(m),
            _ => None,
        }
    }

    /// The player this window's event happened to.
    pub(in crate::kernel) fn happened_to(&self) -> Player {
        match self.about {
            About::Moved(m) => m.by.player(),
            About::Nothing | About::Play(_) | About::InPlace(_) => self.player,
        }
    }

    fn shares_its_move(&self) -> bool {
        matches!(self.about, About::Moved(Moved { more: true, .. }))
    }

    /// The trigger this window offers for the landscape at index `l`: its first at this timing, if
    /// the landscape wants this event; for a Project, only to a player with a cube on it.
    fn landscape_trigger(&self, s: &State, l: u8) -> Option<(Impl, usize, TriggerSpec)> {
        let imp = Impl::of(s.landscape_id(l))?;
        let mut all = (0..).map_while(|i| imp.trigger(i).map(|t| (imp, i, t)));
        let here = |live: Live| live == Live::Table || live == Live::Owned && s.owns(self.player, l);
        all.find(|(_, _, t)| t.when == self.when && here(t.live))
            .filter(|_| imp.wants(s, || self.fired(s, Source::Landscape(l), None)))
    }

    /// The trigger this window offers for a held State or Artifact: its card's trigger for it.
    fn held_trigger(&self, held: Held) -> Option<(Impl, usize, TriggerSpec)> {
        let imp = Impl::of(held.card())?;
        let mut all = (0..).map_while(|i| imp.trigger(i).map(|t| (imp, i, t)));
        all.find(|(_, _, t)| t.when == self.when && t.live == Live::Held(held))
    }

    /// The effects waiting in this window for its player, each with whether it is optional
    /// (W3): the moved card's own trigger, card triggers in the zones their `Live` names,
    /// landscapes, what the player holds, and pending effects with a frame that want this event (a pending
    /// effect is mandatory). While one of these waits, so do the own triggers of the other cards
    /// of the same move, in the windows below: any may go first, and none holds this window open.
    pub(crate) fn sources(&self, s: &State, f: &mut dyn FnMut(Source, bool)) {
        let p = self.player;
        let waiting = core::cell::Cell::new(false);
        let mut f = |src: Source, optional: bool| {
            waiting.set(true);
            f(src, optional);
        };
        // In a window about another player's event only a listener acts: a trigger hears its own
        // player's events.
        let mine = self.happened_to() == p;
        if s.kinds.triggers && mine {
            if let Some((k, _, t)) = self.own_trigger(s) {
                f(Source::Moved(k), t.optional);
            }
            for k in s.kinds.slots() {
                if let Some((_, t)) = self.card_trigger(s, k) {
                    f(Source::Card(k), t.optional);
                }
            }
        }
        let heard = if mine { s.landscapes.triggers & !self.used_landscapes } else { 0 };
        for i in (0..s.landscapes.ids.len() as u8).filter(|&i| heard >> i & 1 != 0) {
            if let Some((_, _, t)) = self.landscape_trigger(s, i) {
                f(Source::Landscape(i), t.optional);
            }
        }
        if mine && s.holds_any(p) {
            let artifact_used = self.used_landscapes & ARTIFACT_USED != 0;
            let state_used = self.used_landscapes & STAYING_STATE != 0;
            let used = |h: &Held| match h {
                Held::Artifact(_) => artifact_used,
                Held::State(st) => state_used && *st == StateCard::LostInTheWoods,
            };
            for held in s.held(p).filter(|h| !used(h)) {
                if let Some((_, _, t)) = self.held_trigger(held) {
                    f(Source::Held(held), t.optional);
                }
            }
        }
        for (i, e) in s.pending.entries().iter().enumerate().filter(|(_, e)| e.policy.uses == Uses::Once) {
            if self.wanted(s, i, e) {
                f(Source::Pending(i as u8), false);
            }
        }
        if let Some(marks) = self.marks(s) {
            self.marked(s, marks, &mut f);
        }
        if self.when == When::StartOfTurn {
            for e in s.pending.groups_waiting(p) {
                f(Source::Group(e.group), false);
            }
        }
        if self.when == When::TurnEnd && waiting.get() && s.zones.size(Loc::PossessedTrash(p)) > 0 {
            f(Source::PossessedTrash, false);
        }
        if waiting.get() && s.kinds.triggers {
            for (k, ..) in self.group(s).filter_map(|w| w.own_trigger(s)) {
                f(Source::Moved(k), true);
            }
        }
    }

    /// The pending effects that act on this window's event as `marks` owe it, each with whether its
    /// player may leave it.
    fn marked(&self, s: &State, marks: &Marks, f: &mut dyn FnMut(Source, bool)) {
        let entries = s.pending.entries().iter().enumerate();
        let placed = entries.filter(|(_, e)| e.has_place(self.when, self.player));
        for (place, (i, e)) in placed.enumerate() {
            if marks.left(place) > 0 && self.wanted(s, i, e) {
                f(Source::Pending(i as u8), e.policy.uses == Uses::Chosen);
            }
        }
    }

    /// Whether entry `i` of the pending effects may act on this window's event and wants it.
    fn wanted(&self, s: &State, i: usize, e: &Listener) -> bool {
        let wants = |fr: Frame| fr.wants(s, &self.fired(s, Source::Pending(i as u8), None));
        e.stands_in(self) && e.frame.is_some_and(wants)
    }

    /// The `Fired` a source of this window receives, built when it fires. `me`: the card just called;
    /// that of a pending effect is the card its next copy hangs on.
    pub(crate) fn fired(&self, s: &State, source: Source, me: Option<Me>) -> Fired {
        let me = match source {
            Source::Pending(i) => s.hanging_on(i.into()),
            _ => me,
        };
        let (attack, play) = match self.about {
            About::Play(host) if self.when == When::AttackPlayed => (Some(AttackId { host }), None),
            About::Play(host) => {
                let there =
                    s.zones.find(host).map(|r| PlayId { owner: r.owner(), card: r.card(), at: PlayAt::InPlay(host) });
                (None, there.or_else(|| self.resolved_and_gone(s, host)))
            }
            About::InPlace(card) => (None, Some(PlayId { owner: self.player, card, at: PlayAt::InPlace })),
            About::Nothing | About::Moved(_) => (None, None),
        };
        let (moved, bought, at) = match self.about {
            About::Moved(m) => (Some(m.card), m.by.bought(), lies(s, m.card, m.by)),
            About::Nothing | About::Play(_) | About::InPlace(_) => (None, false, None),
        };
        let (lies, set_aside) = (at.is_some(), matches!(at, Some(Loc::PossessedTrash(_))));
        let player = match source {
            Source::Pending(i) => s.pending.entries()[i as usize].player,
            Source::Group(_)
            | Source::Card(_)
            | Source::Moved(_)
            | Source::Landscape(_)
            | Source::Held(_)
            | Source::PossessedTrash => self.player,
        };
        Fired { player, subject: self.happened_to(), source, attack, play, moved, bought, lies, set_aside, me }
    }

    /// The play an `ActionResolved` window is about, once its card has left play and `host` names
    /// no record: the window's `NextPlay`, the nearest one below it, holds the kind.
    fn resolved_and_gone(&self, s: &State, host: PlayRef) -> Option<PlayId> {
        if self.when != When::ActionResolved {
            return None;
        }
        s.stack.as_slice().iter().rev().find_map(|f| match f {
            Frame::Engine(EngineFrame::NextPlay { me, .. }) if me.record() == Some(host) => {
                Some(PlayId { owner: me.owner, card: me.card, at: PlayAt::Gone(host) })
            }
            _ => None,
        })
    }
}

fn window(when: When, player: Player, about: About) -> EngineFrame {
    EngineFrame::Window(Window::new(when, player, about))
}

/// The window of a card of an `EngineFrame::WindowEach`, which a trash opens.
fn window_each(when: When, player: Player, card: Slot, more: bool) -> Window {
    let by = By::effect(player).put(Spot::Trash);
    Window::new(when, player, About::Moved(Moved { card, own: true, more, by }))
}

/// Where `card` still lies as its move put it (`by`), for a move that takes it from there. A card is
/// known by its kind: a copy in the hand, the discard pile or the trash stands for it, so a card
/// that others cover in the discard pile is found there, and one covered on the deck is not.
fn lies(s: &State, card: Slot, by: By) -> Option<Loc> {
    let (p, place) = (by.player(), by.place()?);
    let there = match place {
        Spot::Discard => s.count(Loc::Discard(p), card) > 0,
        Spot::DeckTop => {
            let under = u8::try_from(apart(s, p, false)).ok()?;
            s.known_top(p, under) == Some(card)
        }
        Spot::Hand | Spot::Trash | Spot::PossessedTrash | Spot::InPlay => s.count(place.loc(p), card) > 0,
    };
    there.then(|| place.loc(p))
}

/// The card the nearest window is about, with that window's index in the stack, while it lies where
/// its move put it.
fn moved_card(s: &State) -> Option<(usize, Moved, Loc)> {
    let (i, w) = s.stack.as_slice().iter().enumerate().rev().find_map(|(i, f)| match f {
        Frame::Engine(EngineFrame::Window(w)) => Some((i, w)),
        _ => None,
    })?;
    let About::Moved(m) = w.about else { return None };
    lies(s, m.card, m.by).map(|at| (i, m, at))
}

/// The player and the card of `moved_card`: what a step that takes it moves (`obscheck.rs`).
pub(crate) fn takes(s: &State) -> Option<(Player, Slot)> {
    moved_card(s).map(|(_, m, _)| (m.by.player(), m.card))
}

fn set_by(s: &mut State, i: usize, by: impl FnOnce(By) -> By) {
    if let Frame::Engine(EngineFrame::Window(Window { about: About::Moved(m), .. })) = &mut s.stack.as_mut_slice()[i] {
        m.by = by(m.by);
    }
}

/// The card of the window at `i` is taken: no other effect of the window finds it, none of the other
/// player's window about the same event (`open_both`), and neither does the continuation of the step
/// that moved it, whose `Deliver` waits right below the windows and their marks.
fn taken(s: &mut State, i: usize) {
    let Frame::Engine(EngineFrame::Window(Window { player, about: About::Moved(m), .. })) = s.stack.as_slice()[i]
    else {
        unreachable!("the window at `i` is about a card moved")
    };
    set_by(s, i, By::gone);
    let mut second = false;
    for f in s.stack.as_mut_slice()[..i].iter_mut().rev() {
        match f {
            Frame::Engine(EngineFrame::Marks(_)) => {}
            Frame::Engine(EngineFrame::Window(Window { player: p, about: About::Moved(x), .. }))
                if !second && *p != player && (x.card, x.by) == (m.card, m.by) =>
            {
                second = true;
                x.by = x.by.gone();
            }
            Frame::Engine(EngineFrame::Deliver { outcome, .. }) => {
                outcome.by = outcome.by.gone();
                return;
            }
            _ => return,
        }
    }
}

/// Every move of a card by the run loop is an `mv` here. After it the windows and the outcomes
/// whose card no longer lies where its move put it lose sight of it for good, so that a later copy
/// of its kind there is not taken for it. The discard pile of `shuffled` is a new one.
fn moving<R>(s: &mut State, shuffled: Option<Player>, mv: impl FnOnce(&mut State) -> R) -> R {
    let r = mv(s);
    for i in 0..s.stack.len() {
        let (card, by) = match s.stack.as_slice()[i] {
            Frame::Engine(EngineFrame::Window(Window { about: About::Moved(m), .. })) => (m.card, m.by),
            Frame::Engine(EngineFrame::Deliver { outcome: Outcome { card: Some(card), by, .. }, .. }) => (card, by),
            _ => continue,
        };
        let Some(place) = by.place() else { continue };
        if place == Spot::Discard && shuffled == Some(by.player()) || lies(s, card, by).is_none() {
            match &mut s.stack.as_mut_slice()[i] {
                Frame::Engine(EngineFrame::Deliver { outcome, .. }) => outcome.by = by.gone(),
                _ => set_by(s, i, By::gone),
            }
        }
    }
    r
}

/// A card of `owner` enters play with a record of its own (`Zones::enter_play`). From the deck it
/// leaves as by a move (`apply`): one of the cards the resolving card looks at (`Loc::DeckTop`) from
/// among those, and the top card from under those that lie apart.
fn enter_play(s: &mut State, owner: Player, card: Slot, from: Loc, chance: &mut dyn Chance) -> Option<PlayRef> {
    let looked = matches!(from, Loc::DeckTop(..));
    let above = match from {
        Loc::Deck(p) | Loc::DeckTop(p, _) => apart(s, p, looked),
        _ => 0,
    };
    moving(s, None, |s| {
        let hosts = s.pending.named();
        let host = match above {
            0 => s.zones.enter_play(&s.kinds, owner, card, from, hosts, chance),
            n => s.zones.beneath(owner, n, |z| z.enter_play(&s.kinds, owner, card, from, hosts, chance)),
        };
        if looked && host.is_some() {
            set_looked(s, owner, |n| n.saturating_sub(1));
        }
        host
    })
}

/// Plans the window `w` of its player's event, and the window of the other player about the same
/// event when a listener of theirs hears it (`Acts::Owner`, `Hears::Others`). The one whose turn it
/// is acts first (`docs/rules/turn-structure.md` W2). Only the move of one card has the second
/// window: the windows of cards moved together are one player's (`Window::group`).
fn open_both(s: &mut State, steps: &mut Steps, w: Window) {
    let about = match w.about {
        About::Moved(m) => About::Moved(Moved { own: false, ..m }),
        about => about,
    };
    let other = Window::new(w.when, w.player.other(), about);
    if !s.pending.entries().iter().any(|e| e.stands_in(&other)) {
        open(s, steps, w);
        return;
    }
    let first = s.turn.player == w.player;
    for w in if first { [w, other] } else { [other, w] } {
        open(s, steps, w);
    }
}

/// Plans the window of an event that happens now, with what the listeners owe the event. The copies
/// of a `Uses::Next` listener that wants it are its own from here on, whatever happens before they act.
fn open(s: &mut State, steps: &mut Steps, w: Window) {
    steps.push(Frame::Engine(EngineFrame::Window(w)));
    let Some(mut m) = s.pending.marks(&w) else { return };
    for i in 0..s.pending.entries().len() {
        let e = s.pending.entries()[i];
        if e.policy.uses == Uses::Next && e.count > 0 && e.stands_in(&w) {
            if w.wanted(s, i, &e) {
                s.pending.give_up(i);
            } else {
                m.forget(s.pending.place(i, w.player));
            }
        }
    }
    if m != Marks::NONE {
        steps.push(Frame::Engine(EngineFrame::Marks(m)));
    }
}

/// The `Chosen` entry `i` has no copy left: one registered from now on did not hear the events whose
/// windows are open.
fn forget(s: &mut State, i: usize) {
    let (when, p) = (s.pending.entries()[i].when, s.pending.entries()[i].player);
    let place = s.pending.place(i, p);
    let stack = s.stack.as_mut_slice();
    for at in 1..stack.len() {
        let ours = matches!(stack[at], Frame::Engine(EngineFrame::Window(w)) if w.when == when && w.player == p);
        if let (true, Frame::Engine(EngineFrame::Marks(m))) = (ours, &mut stack[at - 1]) {
            m.forget(place);
        }
    }
}

/// The trigger of `card` that acts when `card` itself is moved at `when` (`Live::Moved`), with
/// its index.
pub(crate) fn own_trigger(s: &State, card: Slot, when: When) -> Option<(usize, TriggerSpec)> {
    let imp = s.behavior(card);
    (0..).map_while(|i| imp.trigger(i).map(|t| (i, t))).find(|(_, t)| t.when == when && t.live == Live::Moved)
}

/// "Use a Way instead of this card's instructions, or not." Stop: the card's own instructions.
/// Asked for each play of an Action card in a game with a Way, after the `Played` window (the
/// "first" abilities), and never for the play of Way of the Mouse's card (Q-0019). Its subject
/// is the card's owner; in a possessed turn the possessor answers (`State::actor`).
///
/// Where a standing effect replaces the instructions of this play (Enchantress), it stands here in
/// place of Stop, named by its card: the player uses it or a Way, and without a Way it is the one
/// answer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ChooseWay {
    pub(crate) me: Me,
    /// The card whose standing effect replaces the instructions (`instead`): of two kinds that
    /// would, the one that registered first. The rules leave the choice to the player, which a
    /// second such card has to add.
    pub(crate) instead: Option<Slot>,
    /// As `EngineFrame::Playing`, for the card's own instructions when no Way is used.
    pub(crate) follow: u8,
    pub(crate) lasts: bool,
}

/// The Way choice's answer: the card's own instructions (Stop), the effect of a card that replaces
/// them, or the Way at this index of the landscapes. The last two are named by their card number
/// (the action space's card part, no new number).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WayAnswer {
    Own,
    Instead(Slot),
    Way(u8),
}

impl Answer for WayAnswer {
    type Among = ChooseWay;

    fn each(d: ChooseWay, s: &State, f: &mut dyn FnMut(WayAnswer)) {
        f(d.instead.map_or(WayAnswer::Own, WayAnswer::Instead));
        if !offers_way(s, d.me, d.me.card) {
            return;
        }
        for (i, &l) in s.landscapes.ids.as_slice().iter().enumerate() {
            if info(l).types.has(Types::WAY) {
                f(WayAnswer::Way(i as u8));
            }
        }
    }

    fn choice(self, s: &State) -> Choice {
        match self {
            WayAnswer::Own => Choice::Stop,
            WayAnswer::Instead(k) => Choice::Card(s.id(k)),
            WayAnswer::Way(i) => Choice::Card(s.landscape_id(i)),
        }
    }

    fn parse(d: ChooseWay, s: &State, c: Choice) -> Option<WayAnswer> {
        find_answer(d, s, c)
    }
}

impl Decide<Engine> for ChooseWay {
    type Answer = WayAnswer;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> ChooseWay {
        *self
    }

    /// A Way replaces the card's instructions for this play, so a Trait that follows the
    /// instructions twice does not run the Way twice (DomPlunder p.8). Nothing of the card's
    /// own instructions runs, so a Duration played by a Way registers nothing and leaves play
    /// at Clean-up unless another of its plays followed them (Dominion-Menagerie-Rules p.3). What
    /// stands in their place does the same.
    fn resume(self, h: Hook<'_, Engine>, a: WayAnswer) {
        match a {
            WayAnswer::Own => {
                let mut p = h.plan();
                p.engine(EngineFrame::Playing { me: self.me, follow: self.follow, lasts: self.lasts });
            }
            WayAnswer::Instead(k) => {
                let by = h.state().id(k);
                let of_card = |e: &Listener| e.frame.is_some_and(|f| f.card() == Some(by));
                let found = instead(h.state(), self.me).find(|(e, _)| of_card(e));
                let (e, fired) = found.expect("an entry leaves only between two turns");
                h.instead(e.frame.expect("asked right above"), fired);
            }
            WayAnswer::Way(i) => {
                let way = h.state().landscape_id(i);
                h.way(way, self.me);
            }
        }
    }
}

/// The `DecisionKind` of a turn-structure decision: the phase, then 0 for the phase's own
/// decision, 1 for a window, 2 for the Way choice, 3 for which of one card's effects comes first.
fn turn_kind(phase: Phase, step: u8) -> DecisionKind {
    DecisionKind { asker: Asker::Turn(phase), step }
}

impl Paused for EngineFrame {
    fn asking(&self, s: &State) -> Option<Asking> {
        let (subject, kind) = match self {
            EngineFrame::ActionPhase(d) => (d.player, turn_kind(Phase::Action, 0)),
            EngineFrame::Treasures(d) => (d.player, turn_kind(Phase::Treasure, 0)),
            EngineFrame::Buys(d) => (d.player, turn_kind(Phase::Buy, 0)),
            EngineFrame::Night(d) => (d.player, turn_kind(Phase::Night, 0)),
            EngineFrame::Leaving(d) => (d.player, turn_kind(Phase::Cleanup, 0)),
            EngineFrame::Window(w) => (w.player, turn_kind(s.turn.phase, 1)),
            EngineFrame::ChooseWay(c) => (c.me.owner(), turn_kind(s.turn.phase, 2)),
            EngineFrame::WhichFirst(w) => (w.group.owner(), turn_kind(s.turn.phase, 3)),
            // The decision after those of the card's own frame list.
            EngineFrame::MayAct(d) => {
                let own = Impl::of(d.card).expect("a card file planned it").frames();
                (s.turn.player, card_kind(d.card, own))
            }
            _ => return None,
        };
        Some(Asking { subject, kind })
    }

    fn legal(&self, s: &State, out: &mut Legal) {
        match self {
            EngineFrame::ActionPhase(d) => legal_of::<Engine, _>(d, s, out),
            EngineFrame::Treasures(d) => legal_of::<Engine, _>(d, s, out),
            EngineFrame::Buys(d) => legal_of::<Engine, _>(d, s, out),
            EngineFrame::Night(d) => legal_of::<Engine, _>(d, s, out),
            EngineFrame::Leaving(d) => legal_of::<Engine, _>(d, s, out),
            EngineFrame::Window(d) => legal_of::<Engine, _>(d, s, out),
            EngineFrame::ChooseWay(d) => legal_of::<Engine, _>(d, s, out),
            EngineFrame::WhichFirst(d) => legal_of::<Engine, _>(d, s, out),
            EngineFrame::MayAct(d) if d.act.possible(s) => out.push(Choice::Stop),
            _ => {}
        }
    }

    fn answer(self, s: &mut State, steps: &mut Steps, c: Choice) -> Result<Answered, Illegal> {
        let h = Hook::new(&*s, steps);
        match self {
            EngineFrame::ActionPhase(d) => answer::<Engine, _>(d, h, c),
            EngineFrame::Treasures(d) => answer::<Engine, _>(d, h, c),
            EngineFrame::Buys(d) => answer::<Engine, _>(d, h, c),
            EngineFrame::Night(d) => answer::<Engine, _>(d, h, c),
            EngineFrame::Leaving(d) => answer::<Engine, _>(d, h, c),
            EngineFrame::Window(d) => answer::<Engine, _>(d, h, c),
            EngineFrame::ChooseWay(d) => answer::<Engine, _>(d, h, c),
            EngineFrame::WhichFirst(d) => answer::<Engine, _>(d, h, c),
            EngineFrame::MayAct(_) if c == Choice::Stop => Ok(()),
            _ => Err(Illegal::NotOffered(c)),
        }
        .map(|()| Answered::Done)
    }

    /// The turn procedure and the steps; `docs/rules/turn-structure.md` numbers each step.
    fn proceed(self, s: &mut State, steps: &mut Steps, chance: &mut dyn Chance) {
        match self {
            EngineFrame::StartTurn => {
                if let Some(j) = chance.journal() {
                    j.turn_began();
                }
                start_turn(s, steps, chance);
            }
            EngineFrame::SetPhase(phase) => {
                match (s.turn.phase, phase) {
                    (Phase::Start, Phase::Action) => steps.window_closed(s),
                    (Phase::Treasure | Phase::Buy, Phase::Action) => leave_buy_phase(s),
                    (_, Phase::Treasure) => s.turn.gained = 0,
                    _ => {}
                }
                s.turn.phase = phase;
            }
            EngineFrame::UseAction => s.turn.actions = s.turn.actions.saturating_sub(1),
            EngineFrame::Pay(card) => {
                use_buy(s);
                let (p, imp) = (s.turn.player, s.behavior(card));
                if imp.has_price(s, p) {
                    imp.pay(&*s, steps, p);
                } else {
                    pay(s, s.cost_of(card));
                }
            }
            EngineFrame::Event { player, index } => buy_landscape(s, steps, player, index, chance),
            EngineFrame::PlayAll(p) => {
                if let Some(t) = safe_treasure(s, p) {
                    steps.push(step(Step::Play {
                        owner: p,
                        card: t,
                        from: Loc::Hand(p),
                        by: None,
                        times: 1,
                        repeats_last: true,
                    }));
                    steps.push(Frame::Engine(EngineFrame::PlayAll(p)));
                }
            }
            EngineFrame::Playing { me, follow, lasts } => {
                steps.followed(follow < self::follow(s, me.card));
                steps.set_lasts(lasts);
                s.behavior(me.card).play(&*s, steps, me);
                steps.set_lasts(true);
                if !lasts {
                    steps.drop_lasting();
                }
                if follow > 1 {
                    steps.push(Frame::Engine(EngineFrame::Playing { me, follow: follow - 1, lasts }));
                }
            }
            EngineFrame::Resolved { me, plays_left, repeats_last } => {
                // A card played where it lies opens no window of its own: its host's play resolves
                // right after it, with nothing between the two, and opens one (Q-0140). An Ally acts
                // once for each play, that one and a Treasure's too, so with one that hears them each
                // has its window (`Window::for_an_ally`).
                let about = match me.record() {
                    Some(r) if s.types_of(me.card).has(Types::ACTION) => Some(About::Play(r)),
                    _ if landscape_hears(s, When::ActionResolved) => Some(About::InPlace(me.card)),
                    _ => None,
                };
                if let Some(about) = about {
                    open(s, steps, Window::new(When::ActionResolved, me.owner, about));
                }
                steps.push(Frame::Engine(EngineFrame::NextPlay { me, plays_left, repeats_last }));
            }
            EngineFrame::NextPlay { me, plays_left, repeats_last } => match me.this() {
                This::InPlay | This::Gone if plays_left > 0 => {
                    let played = s.zones.find(me.host).map_or(me.card, |c| c.card());
                    played_in_place(s, me.owner, played, Play::Again, chance);
                    plan_play(s, steps, me, played, plays_left - 1, repeats_last, repeats_last);
                }
                This::InPlay => s.zones.set_busy(me.host, false),
                This::Gone => {}
                // `Step::PlaySupply` is the only place that builds `This::Supply`, and it passes 0:
                // a repeat of a card played where it lies (Throne Room's, Royal Carriage's) would
                // have to say which Supply card to play again, and a silent skip would hide it.
                This::Supply if plays_left > 0 => unreachable!("a card played where it lies is played once"),
                // The host's own play is still in progress: its busy mark stays.
                This::Supply => {}
                // As a Supply card: played once per play of the card that used the Way or of the
                // Estate; a repeat repeats that card, whose play plays the set-aside card again.
                This::Aside if plays_left > 0 => unreachable!("a set-aside card is played once per play"),
                // The host's own play (the card that used the Way, or the Estate) is in progress.
                This::Aside => {}
            },
            EngineFrame::Cleanup => {
                let p = s.turn.player;
                steps.push(Frame::Engine(window(When::CleanupStart, p, About::Nothing)));
                steps.push(Frame::Engine(EngineFrame::CleanupDiscard));
            }
            EngineFrame::CleanupDiscard if some_leaving_heard(s) => {
                steps.push(Frame::Engine(EngineFrame::Leaving(Leaving { player: s.turn.player })));
            }
            // The window's marks on the hand stand for no longer than this step (`Plan::keep_selected`), so
            // it comes once no card in play is asked about.
            EngineFrame::CleanupDiscard if landscape_hears(s, When::HandCleanup) => {
                steps.push(Frame::Engine(window(When::HandCleanup, s.turn.player, About::Nothing)));
                steps.push(Frame::Engine(EngineFrame::DiscardRest));
            }
            EngineFrame::CleanupDiscard | EngineFrame::DiscardRest => cleanup_discard(s, steps, chance),
            EngineFrame::EndTurn => end_turn(s, chance),
            EngineFrame::Deliver { outcome, shown: _ } => {
                let next = s.stack.pop().expect("Deliver is pushed only above an after frame");
                next.deliver(&*s, steps, Delivery::Outcome(outcome));
            }
            EngineFrame::Step(st) => {
                if let Some(o) = run_step(st, s, steps, chance) {
                    if s.stack.last().is_some_and(Paused::is_after) {
                        let shown = st.shows_its_card();
                        steps.push(Frame::Engine(EngineFrame::Deliver { outcome: o, shown }));
                    }
                }
            }
            EngineFrame::Fire(src) => fire(s, steps, src, chance),
            EngineFrame::WindowEach { when, player, card, n, more } => {
                let w = window_each(when, player, card, n > 1 || more);
                steps.push(Frame::Engine(EngineFrame::Window(w)));
                if n > 1 {
                    // The marks below are those of the last window: the others take a copy.
                    if let Some(&marks @ Frame::Engine(EngineFrame::Marks(_))) = s.stack.last() {
                        steps.push(marks);
                    }
                    steps.push(Frame::Engine(EngineFrame::WindowEach { when, player, card, n: n - 1, more }));
                }
            }
            EngineFrame::Idle | EngineFrame::Looked { .. } | EngineFrame::Marks(_) => {}
            EngineFrame::ActionPhase(_)
            | EngineFrame::Treasures(_)
            | EngineFrame::Buys(_)
            | EngineFrame::Night(_)
            | EngineFrame::Leaving(_)
            | EngineFrame::Window(_)
            | EngineFrame::ChooseWay(_)
            | EngineFrame::WhichFirst(_)
            | EngineFrame::MayAct(_) => unreachable!("a decision frame is answered, not run"),
        }
    }

    /// The one engine frame below a `Deliver` that is no card's: the return of a discarded card to its
    /// pile, which runs only while the card lies where the discard put it.
    fn deliver(self, _s: &State, steps: &mut Steps, d: Delivery) {
        match (self, d) {
            (EngineFrame::Step(st @ Step::ReturnDiscarded { .. }), Delivery::Outcome(o)) => {
                if o.lies() {
                    steps.push(step(st));
                }
            }
            _ => unreachable!("no other engine frame receives a delivery"),
        }
    }
}

/// The Buy phase is over and the Action phase goes on: the frame that would have asked for the next
/// Treasure or purchase, or have gone on to Night or Clean-up, asks for an Action instead, and "play
/// all Treasures" ends. All else on the stack stays, and runs in the Action phase: the rest of the
/// window whose effect returned, the play it stands in. So no frame reads later that a return
/// happened, and the stack is no deeper after any number of returns.
fn leave_buy_phase(s: &mut State) {
    let player = s.turn.player;
    let mut decisions = 0;
    for f in s.stack.as_mut_slice() {
        let Frame::Engine(f) = f else { continue };
        match f {
            EngineFrame::Treasures(_) | EngineFrame::Buys(_) | EngineFrame::Night(_) | EngineFrame::Cleanup => {
                *f = EngineFrame::ActionPhase(ActionPhase { player });
                decisions += 1;
            }
            EngineFrame::PlayAll(_) | EngineFrame::SetPhase(_) => *f = EngineFrame::Idle,
            _ => {}
        }
    }
    assert_eq!(decisions, 1, "one frame of the Buy phase waits at the bottom of the stack");
}

fn step(st: Step) -> Frame {
    Frame::Engine(EngineFrame::Step(st))
}

/// Resolves the source a window picked. The window, with that source marked used, is the frame
/// below (`Window::resume`). `Fired` is built from it now, at the moment of firing. A card source
/// runs the trigger the window offered for it, a Tavern card once it is called and a Reaction
/// that leaves the hand once it is discarded; a pending effect gives up one copy and runs.
fn fire(s: &mut State, steps: &mut Steps, src: Source, chance: &mut dyn Chance) {
    let Some(&Frame::Engine(EngineFrame::Window(w))) = s.stack.last() else {
        unreachable!("Fire is planned above the window it fires from")
    };
    let fired = w.fired(s, src, None);
    match src {
        Source::Card(k) => {
            let offered = Window { used: [0; STAYING_CAP / 8], ..w };
            let (i, t) = offered.card_trigger(s, k).expect("a card source the window listed has its trigger");
            let me = match t.live {
                Live::Tavern => match call(s, w.player, k, chance) {
                    Some(me) => Some(me),
                    None => return,
                },
                Live::HandDiscard => {
                    steps.push(step(Step::Discard { player: w.player, card: k, from: Loc::Hand(w.player) }));
                    None
                }
                Live::TavernDiscard => {
                    steps.push(step(Step::Discard { player: w.player, card: k, from: Loc::Tavern(w.player) }));
                    None
                }
                Live::Hand | Live::InPlay | Live::Pile | Live::Moved | Live::Table | Live::Owned | Live::Held(_) => {
                    None
                }
            };
            s.behavior(k).fire(i, &*s, steps, Fired { me, ..fired });
        }
        Source::Moved(k) => {
            let w = take_own(s, k);
            let (i, _) = own_trigger(s, k, w.when).expect("an own trigger the window listed is the card's");
            let fired = w.fired(s, src, None);
            steps.own_fired(w.when, fired.player);
            s.behavior(k).fire(i, &*s, steps, fired);
        }
        Source::Pending(i) => {
            let i = i as usize;
            let frame = match s.pending.entries()[i].policy.uses {
                Uses::Once => s.pending.take_one(i).frame,
                uses @ (Uses::EachTime | Uses::Next | Uses::Chosen) => {
                    let (place, below) = (s.pending.place(i, w.player), s.stack.len() - 2);
                    let Frame::Engine(EngineFrame::Marks(m)) = &mut s.stack.as_mut_slice()[below] else {
                        unreachable!("a window lists such a listener only from the marks below it")
                    };
                    m.take(place);
                    if uses == Uses::Chosen && !s.pending.use_one(i) {
                        forget(s, i);
                    }
                    s.pending.entries()[i].frame
                }
                Uses::Standing => unreachable!("a standing fact is in no window"),
            };
            if let Some(f) = frame {
                f.deliver(&*s, steps, Delivery::Fired(fired));
            }
        }
        Source::Group(g) => {
            let card = s.pending.group(g).expect("a group source the window listed has its effect").card;
            s.pending.run_group(g);
            let ran = s.behavior(card).group(&*s, steps, g);
            debug_assert!(ran, "a card that keeps a group has a `GROUP` hook");
        }
        Source::Landscape(l) => {
            let (imp, i, _) = w.landscape_trigger(s, l).expect("a landscape source the window listed has its trigger");
            imp.fire(i, &*s, steps, fired);
        }
        Source::Held(held) => {
            let (imp, i, _) = w.held_trigger(held).expect("a held source the window listed has its trigger");
            imp.fire(i, &*s, steps, fired);
        }
        Source::PossessedTrash => return_possessed_trash(s, w.player, chance),
    }
}

/// Of the windows about cards `p` discarded together, for a viewer who did not see them: only the
/// first stays, whose question that viewer sees asked. How many more wait is `p`'s to know.
pub(crate) fn hide_waiting_discards(stack: &mut crate::state::Stack, p: Player) {
    let of_a_move = |f: &Frame| match f {
        Frame::Engine(EngineFrame::Window(Window { when: When::Discard, about: About::Moved(m), .. })) => Some(*m),
        _ => None,
    };
    let mut i = stack.len();
    while i > 1 {
        i -= 1;
        let Some(top) = of_a_move(&stack.as_slice()[i]).filter(|m| m.more && m.by.player() == p) else { continue };
        let Some(next) = of_a_move(&stack.as_slice()[i - 1]).filter(|m| m.by.is_unseen()) else { continue };
        let more = Moved { more: next.more, ..top };
        if let Frame::Engine(EngineFrame::Window(w)) = &mut stack.as_mut_slice()[i] {
            w.about = About::Moved(more);
        }
        stack.remove(i - 1);
    }
}

/// Marks the own trigger of a moved `card` used and returns its window: the top one, or the
/// nearest below it of the same move (`Window::group`), which changes places with the top one. So
/// what the trigger leads to, and the rest of its window, comes before the window it was picked in
/// goes on.
fn take_own(s: &mut State, card: Slot) -> Window {
    let stack = s.stack.as_mut_slice();
    let top = stack.len() - 1;
    let at = |f: &Frame| match f {
        Frame::Engine(EngineFrame::Window(Window { about: About::Moved(m), .. })) => *m,
        _ => unreachable!("an own trigger is listed from the windows of one move, on top of the stack"),
    };
    let marks = |f: &Frame| matches!(f, Frame::Engine(EngineFrame::Marks(_)));
    let mut i = top;
    while !(at(&stack[i]).own && at(&stack[i]).card == card) {
        assert!(at(&stack[i]).more, "the window listed an own trigger of its move");
        i -= 1 + usize::from(marks(&stack[i - 1]));
    }
    let mores = [i, top].map(|j| at(&stack[j]).more);
    stack.swap(i, top);
    if i != top && marks(&stack[top - 1]) {
        assert!(marks(&stack[i - 1]), "the windows of one move open together: all have marks or none");
        stack.swap(i - 1, top - 1);
    }
    for (j, more) in [i, top].into_iter().zip(mores) {
        if let Frame::Engine(EngineFrame::Window(Window { about: About::Moved(m), .. })) = &mut stack[j] {
            m.more = more;
            m.own &= j != top;
        }
    }
    match stack[top] {
        Frame::Engine(EngineFrame::Window(w)) => w,
        _ => unreachable!("matched above"),
    }
}

/// Calls `owner`'s Reserve card of kind `card`: Tavern mat to play, with a record of its own, so
/// that its trigger names this copy (`Fired::me`) and no other. Calling is not playing: no play is
/// counted, no `Played` window opens and no Action is used, and the card is in play until the
/// turn's Clean-up discards it (Dominion-Adventures-Rules p.5). Its record is not busy, so it can
/// settle into counts like any card in play. `None`, and nothing moved, when no record is free,
/// which the pinned bound rules out.
fn call(s: &mut State, owner: Player, card: Slot, chance: &mut dyn Chance) -> Option<Me> {
    let host = enter_play(s, owner, card, Loc::Tavern(owner), chance)?;
    s.zones.set_busy(host, false);
    Some(Me::new(owner, host, This::InPlay, card))
}

/// Whether anything in the game can put an effect into a window at `when`: a kind's trigger at
/// that timing, a landscape's, a held State's or Artifact's, or a pending effect waiting for it. A bulk move
/// opens its windows, one per card moved, only then. Otherwise each would close at once (W7),
/// and one move would put a frame per card on the stack, past any bound setup can derive.
fn listens(s: &State, when: When) -> bool {
    let at = |imp: Impl| triggers(imp).any(|t| t.when == when);
    let holders = || [Player::P0, Player::P1].into_iter().filter(|&p| s.holds_any(p));
    let held = || holders().flat_map(|p| s.held(p));
    s.kinds.heard >> when as u32 & 1 != 0
        || s.landscapes.triggers != 0 && s.landscapes.ids.as_slice().iter().filter_map(|&id| Impl::of(id)).any(at)
        || held().filter_map(|h| Impl::of(h.card())).any(at)
        || s.pending.entries().iter().any(|e| e.when == when && e.count > 0 && e.frame.is_some())
        || when == When::StartOfTurn && !s.pending.groups().is_empty()
}

/// Whether a landscape has a trigger at `when`: for a moment that has a window only in the games of
/// the landscapes that hear it. `Kingdom::landscape_hears` asks the same for the bounds.
fn landscape_hears(s: &State, when: When) -> bool {
    let l = &s.landscapes;
    l.triggers != 0 && (0..l.ids.len()).any(|i| l.triggers >> i & 1 != 0 && hears(l.ids.as_slice()[i], when))
}

/// Whether `c` has a trigger at `when`.
pub(crate) fn hears(c: CardId, when: When) -> bool {
    Impl::of(c).is_some_and(|imp| triggers(imp).any(|t| t.when == when))
}

fn triggers(imp: Impl) -> impl Iterator<Item = TriggerSpec> {
    (0..).map_while(move |i| imp.trigger(i))
}

/// Turn-structure 1 and 2: the next turn, its counters, what lasted until now for the player over,
/// the start-of-turn window, then the Action phase.
fn start_turn(s: &mut State, steps: &mut Steps, chance: &mut dyn Chance) {
    let prev = s.turn;
    let normal = || {
        let [a, b] = [Player::P0, Player::P1].map(|p| s.tokens[p.index()].normal_turns);
        if a <= b {
            Player::P0
        } else {
            Player::P1
        }
    };
    let (taken, not_taken) = s.extra.take(&prev);
    steps.extra_turns_not_taken(not_taken);
    let (player, kind) = taken.unwrap_or_else(|| (normal(), TurnKind::Normal));
    s.turn = Turn {
        player,
        controller: if kind == TurnKind::Possessed { player.other() } else { player },
        kind,
        phase: Phase::Start,
        actions: 1,
        buys: 1,
        coins: 0,
        potions: 0,
        bought: false,
        gained: 0,
        cleanup_draw: 5,
        cheaper: 0,
        flags: 0,
        previous_was_mine: previous_was_mine(&prev, player),
        played: Counts::default(),
        number: prev.number.saturating_add(1),
        returned: false,
        return_first: prev.number > 0 && !prev.returned,
    };
    if kind == TurnKind::Normal {
        let t = &mut s.tokens[player.index()];
        t.normal_turns = t.normal_turns.saturating_add(1);
    }
    steps.turn_started(s);
    if kind == TurnKind::Possessed {
        look_face_down(s, player, chance);
    }
    s.pending.start_turn(player);
    let begins = Window::new(When::TurnBegins, player, About::Nothing);
    if s.pending.entries().iter().any(|e| e.stands_in(&begins)) {
        steps.push(Frame::Engine(EngineFrame::Window(begins)));
    }
    open(s, steps, Window::new(When::StartOfTurn, player, About::Nothing));
    steps.push(Frame::Engine(EngineFrame::SetPhase(Phase::Action)));
    steps.push(Frame::Engine(EngineFrame::ActionPhase(ActionPhase { player })));
}

/// The player who controls the turn of `p` sees the cards `p` has face down and may look at at any
/// time, those of earlier turns included (Dominion-Alchemy-Rules p.5, Q-0062). A card put face
/// down during the turn is one its controller sees go there.
fn look_face_down(s: &mut State, p: Player, chance: &mut dyn Chance) {
    apply(s, p, Move::LookMat(Loc::VillageMat(p)), chance);
    apply(s, p, Move::LookMat(Loc::Stranded(p)), chance);
    let waiting = s.zones.waiting;
    for w in waiting.as_slice().iter().filter(|w| w.group.owner() == p) {
        if let Some((card, _)) = w.card.card() {
            apply(s, p, Move::LookWaiting(card, w.group), chance);
        }
    }
}

/// Whether the turn before a turn of `player` was `player`'s, whatever its kind; a possessed turn
/// is its possessed player's. The queue reads it for Outpost's limit under the 2023 errata (page
/// on the 2023 errata about extra turns, supplied by the user): an Outpost turn is not taken as
/// its player's third turn in a row. Outpost reads it to decide whether it stays in play. That
/// the two coincide with two players, Outpost and Possession is what the model test
/// `an_outpost_turn_is_taken_exactly_when_the_turn_before_the_play_was_another_player_s` shows;
/// the rule itself is the errata's limit, not the older condition of Seaside2nd p.5.
fn previous_was_mine(prev: &Turn, player: Player) -> bool {
    prev.number > 0 && prev.player == player
}

/// Q-0021, the user's answer B (with the 2024 errata): the player whose turn it is may pay off one
/// Debt with one coin at any decision that player answers in the turn, a card's decision as much
/// as a phase's, using no Buy (Dominion-Empires-Rules p.4); the other player never may in this
/// turn. `subject` is the player the decision is for. In a possessed turn that is the possessed
/// player, whose Debt and coins these are; the possessor answers (`State::actor`). The table of
/// decision kinds is in the design document (engine-architecture.md, Debt).
pub(crate) fn offers_debt(s: &State, subject: Player) -> bool {
    subject == s.turn.player && s.tokens[subject.index()].debt > 0 && s.turn.coins > 0
}

/// A Coffers may be returned at every decision of its player's own turn, a card's as much as a
/// phase's, as Debt is paid (`offers_debt`); `subject` is the player the decision is for. In a
/// possessed turn that is the possessed player, whose Coffers these are, and the possessor
/// answers.
pub(crate) fn offers_coffers(s: &State, subject: Player) -> bool {
    subject == s.turn.player && s.tokens[subject.index()].coffers > 0
}

/// One Coffers less, one coin more; the same decision is asked again.
pub(crate) fn spend_coffers(s: &mut State) {
    s.tokens[s.turn.player.index()].coffers -= 1;
    gain_coins(s, 1);
}

/// One Villagers less, one Action more; the same decision is asked again.
pub(crate) fn spend_villager(s: &mut State) {
    s.tokens[s.turn.player.index()].villagers -= 1;
    gain_actions(s, 1);
}

/// The turn's Actions grow by `n`, or by none once `Flag::NoMoreActions` is set. The one place Actions
/// are got.
fn gain_actions(s: &mut State, n: u8) {
    if !s.turn.has(Flag::NoMoreActions) {
        s.turn.actions = s.turn.actions.saturating_add(n);
    }
}

/// The turn's coins grow by `n`, one less under the -1 coin token, which then goes. Getting no
/// coin leaves it (Dominion-Adventures-Rules p.7). The one place coins are got.
fn gain_coins(s: &mut State, n: u8) {
    let marks = &mut s.tokens[s.turn.player.index()].marks;
    let less = u8::from(n > 0 && *marks & Tokens::MINUS_COIN != 0);
    *marks &= !(less * Tokens::MINUS_COIN);
    s.turn.coins = s.turn.coins.saturating_add((n - less) as u16);
}

/// The cards an instruction to draw `left` draws for `p`: under the -1 Card token one less, and
/// the token goes, also when no card can be drawn (Q-0100). An instruction to draw up to a
/// number of cards still reaches its number (Dominion-Adventures-Rules, 2022, p.5), and one to
/// take cards looked at is no draw (p.7).
fn lose_minus_card(s: &mut State, p: Player, left: u8, kind: Drawing) -> u8 {
    let marks = &mut s.tokens[p.index()].marks;
    if left == 0 || kind == Drawing::Take || *marks & Tokens::MINUS_CARD == 0 {
        return left;
    }
    *marks &= !Tokens::MINUS_CARD;
    left - u8::from(kind == Drawing::Cards)
}

/// One coin less, one Debt less; the same decision is asked again.
pub(crate) fn pay_off_debt(s: &mut State) {
    s.turn.coins -= 1;
    s.tokens[s.turn.player.index()].debt -= 1;
}

/// A purchase uses a Buy, and no Treasure may be played after it (Dominion2nd p.5).
fn use_buy(s: &mut State) {
    s.turn.buys = s.turn.buys.saturating_sub(1);
    s.turn.bought = true;
}

/// The cost of what is bought leaves the turn's coins and Potions. A Debt cost becomes Debt tokens
/// (Dominion-Empires-Rules
/// p.4), the possessor's in a possessed turn (Possession page of the supplied wiki, and the
/// Empires rulebook p.4): `Turn::controller`, who is the player in any other turn.
fn pay(s: &mut State, cost: Cost) {
    let t = &mut s.turn;
    t.coins = t.coins.saturating_sub(cost.coins as u16);
    t.potions = t.potions.saturating_sub(cost.potion as u8);
    let tokens = &mut s.tokens[t.controller.index()];
    tokens.debt = tokens.debt.saturating_add(cost.debt.into());
}

/// Buying an Event or a Project is not a gain and moves no card: the purchase is logged for both players, and
/// the Event's hook plans what it does (Inheritance). A Debt in its cost becomes Debt tokens
/// (`pay`); no Event this engine runs has a Potion cost. In a possessed turn the cube on a Project
/// is `player`'s, the possessed player's: only gains go to the possessor
/// (`docs/rules/cards/renaissance.md`, Q-0203).
fn buy_landscape(s: &mut State, steps: &mut Steps, player: Player, index: u8, chance: &mut dyn Chance) {
    let id = s.landscape_id(index);
    use_buy(s);
    pay(s, info(id).cost.unwrap_or_default());
    s.turn.flags |= Flag::LandscapeBought.bit();
    if Impl::of(id).is_some_and(|e| e.once_per_game() || e.once_per_turn()) {
        s.tokens[player.index()].events_used |= 1 << index;
    }
    if info(id).types.has(Types::PROJECT) {
        s.tokens[player.index()].projects |= 1 << index;
    }
    if let Some(j) = chance.journal() {
        j.bought(player, id);
    }
    if let Some(e) = Impl::of(id) {
        e.buy(s, steps, player);
    }
}

/// Turn-structure 10.2 to 10.5, once no card in play is heard or its player leaves the rest: hand, less
/// the cards the Ally keeps in it, and every in-play card that does not stay go to the discard pile at
/// once, the next hand is drawn, the end-of-turn window opens, the turn ends.
/// Of the in-play cards, those of a Reckless pile go to that pile (DomPlunder p.8). They are
/// discarded and then returned; they move before the rest because nothing can act between the
/// two, so that the top `Chance` draws is a card that is still in the discard pile.
fn cleanup_discard(s: &mut State, steps: &mut Steps, chance: &mut dyn Chance) {
    let p = s.turn.player;
    for tokens in &mut s.tokens {
        s.fate.boons_discard |= core::mem::take(&mut tokens.kept_boons);
    }
    lose_lasting(s, chance);
    let hosts = s.pending.hosts();
    let traits = s.landscapes.traits;
    for &(pile, _) in traits.as_slice() {
        if s.traits_of(pile).any(|t| t.return_from_play) {
            if s.zones.column(pile).is_none() {
                steps.returned(apply(s, p, Move::ReturnFromPlay(hosts, pile), chance).moved);
            }
            // Of a pile of several kinds one at a time in the order of play, so that the last
            // played lies on top. Nobody is asked (Q-0420).
            while let Some(k) = s.zones.first_to_return(p, hosts) {
                steps.returned(apply(s, p, Move::ReturnFromPlay(hosts, k), chance).moved);
            }
        }
    }
    apply(s, p, Move::Cleanup(hosts), chance);
    debug_assert!(s.pending.held_by(|ix| s.zones.is_live(ix)), "Clean-up keeps the cards later effects hang on");
    // The Flag adds to whatever the hand is to be (Dominion-Renaissance-Rules p.5).
    let left = s.turn.cleanup_draw.saturating_add(u8::from(s.holder(Artifact::Flag) == Some(p)));
    steps.push(step(Step::Draw { player: p, left, kind: Drawing::Cards }));
    steps.push(Frame::Engine(window(When::TurnEnd, p, About::Nothing)));
    steps.push(Frame::Engine(EngineFrame::EndTurn));
}

/// A Duration that is not in play as the turn ends loses what it had to come, and a card that repeated
/// one loses what its repeats set up (the supplied page on the February 2025 errata). Decided as
/// Clean-up begins to move cards: it takes out of play only what stays for nothing. So a Duration left
/// with nothing to come is discarded in this Clean-up, as one that never had anything is (reading, Q-0580).
fn lose_lasting(s: &mut State, chance: &mut dyn Chance) {
    while let Some(lost) = s.pending.next_lost() {
        match lost {
            Lost::Group(group) => apply(s, group.owner(), Move::StrandGroup(group), chance),
            Lost::Aside(p, card) => apply(s, p, Move::StrandOne(card, Group::haven(p)), chance),
            Lost::Effect => continue,
        };
    }
}

/// Turn-structure 10.6 and 11: this turn's pending effects expire, a possessed player's set-aside
/// trash goes to their discard pile, the turn's extra turns join the queue, and the game is
/// over once no Province is left in the Supply or a third Supply pile has run out; the check
/// waits for the turn to finish (Dominion2nd p.4, p.6).
fn end_turn(s: &mut State, chance: &mut dyn Chance) {
    s.pending.end_turn();
    let p = s.turn.player;
    if s.turn.kind == TurnKind::Possessed {
        return_possessed_trash(s, p, chance);
    }
    for (i, &id) in s.landscapes.ids.as_slice().iter().enumerate() {
        if Impl::of(id).is_some_and(Impl::once_per_turn) {
            s.tokens[p.index()].events_used &= !(1 << i);
        }
    }
    s.extra.end_turn(p);
    let provinces_gone = s.slot_of(id::PROVINCE).is_some_and(|k| s.count(Loc::Supply, k) == 0);
    if provinces_gone || s.empty_supply_piles() >= 3 {
        s.result = Some(score(s));
    }
}

/// Puts `p`'s cards trashed in a possessed turn into their discard pile
/// (Dominion-Alchemy-Rules p.5). Not a discard: no Discard window opens, so nothing can react to
/// the return (the Japanese Dominion wiki's page for Possession).
fn return_possessed_trash(s: &mut State, p: Player, chance: &mut dyn Chance) {
    let set_aside = Loc::PossessedTrash(p);
    for k in s.kinds.slots() {
        for _ in 0..s.count(set_aside, k) {
            apply(s, p, Move::Discard(k, set_aside), chance);
        }
    }
}

/// Takes the next Boon off the deck. An empty deck is first the discard pile shuffled, and only
/// that: the Boons kept in front of players, Druid's and one being resolved stay where they are
/// (Dominion-Nocturne-Rules p.3). `None` when no Boon is in either.
fn next_boon(s: &mut State, chance: &mut dyn Chance) -> Option<Boon> {
    let fate = &mut s.fate;
    if fate.boons == 0 {
        fate.boons = core::mem::take(&mut fate.boons_discard);
    }
    (fate.boons != 0).then(|| Boon::take(&mut fate.boons, chance))
}

/// Takes the next Hex off the deck, as `next_boon` does a Boon. `None` when no Hex is in either
/// pile.
fn next_hex(s: &mut State, chance: &mut dyn Chance) -> Option<Hex> {
    let fate = &mut s.fate;
    if fate.hexes == 0 {
        fate.hexes = core::mem::take(&mut fate.hexes_discard);
    }
    (fate.hexes != 0).then(|| Hex::take(&mut fate.hexes, chance))
}

/// Victory points of every card a player has, wherever it is, plus tokens, the States held, each
/// State card once (Dominion2nd p.6, Dominion-Nocturne-Rules p.11), and the game's Landmarks. On
/// a tie the player with fewer turns wins, counting no extra turn (Dominion2nd p.6,
/// Dominion-Alchemy-Rules p.6); equal turns share the win.
pub(crate) fn score(s: &State) -> GameResult {
    let mut vp = [0i16; Player::COUNT];
    for p in [Player::P0, Player::P1] {
        let mut total = s.tokens[p.index()].vp;
        for (k, n) in s.zones.owned(p).iter() {
            let card = s.behavior(k);
            if let Some(f) = card.score() {
                let n = if card.scores_on_mat() { s.count(Loc::Tavern(p), k).into() } else { n };
                total = total.saturating_add(f(s, p).saturating_mul(n as i16));
            }
        }
        let mut cards = Vec::new();
        for st in StateCard::ALL.into_iter().filter(|&st| s.holds_state(p, st)) {
            if !cards.contains(&st.card()) {
                cards.push(st.card());
                if let Some(f) = Impl::of(st.card()).and_then(Impl::score) {
                    total = total.saturating_add(f(s, p));
                }
            }
        }
        for &l in s.landscapes.ids.as_slice() {
            if let Some(f) = Impl::of(l).and_then(Impl::score) {
                total = total.saturating_add(f(s, p));
            }
        }
        vp[p.index()] = total;
    }
    let turns = [Player::P0, Player::P1].map(|p| s.tokens[p.index()].normal_turns);
    let winner = match (vp[0].cmp(&vp[1]), turns[0].cmp(&turns[1])) {
        (Ordering::Greater, _) => Some(Player::P0),
        (Ordering::Less, _) => Some(Player::P1),
        (Ordering::Equal, Ordering::Less) => Some(Player::P0),
        (Ordering::Equal, Ordering::Greater) => Some(Player::P1),
        (Ordering::Equal, Ordering::Equal) => None,
    };
    GameResult { vp, winner, turns: s.turn.number }
}

/// Who learns what a move of `owner`'s cards shows: whoever controls `owner`'s turn.
fn controller(s: &State, owner: Player) -> Player {
    if owner == s.turn.player {
        s.turn.controller
    } else {
        owner
    }
}

/// The look at the top of `p`'s deck that the resolving card has open: its `Looked` frame's index
/// and count. Another card resolves inside a card's text only from a window (`Window::resume`), so
/// the resolving card's frames are those above the nearest one.
pub(crate) fn own_look(s: &State, p: Player) -> Option<(usize, u8)> {
    let mut own = s.stack.as_slice().iter().enumerate().rev();
    own.find_map(|(i, f)| match f {
        Frame::Engine(EngineFrame::Window(_)) => Some(None),
        Frame::Engine(EngineFrame::Looked { player, n }) if *player == p => Some(Some((i, *n))),
        _ => None,
    })?
}

/// How many cards on top of `p`'s deck lie apart from it now, looked at or revealed by a card
/// whose text is not done: a move takes, puts and shuffles the cards under them, and the card puts
/// back on top what it has left (DomPlunder p.5 for one card, read as the rule for every card:
/// Q-0141). `own`: without the resolving card's, for a move that names those.
fn apart(s: &State, p: Player, own: bool) -> usize {
    let looked = s.stack.as_slice().iter().map(|f| match f {
        Frame::Engine(EngineFrame::Looked { player, n }) if *player == p => usize::from(*n),
        _ => 0,
    });
    let mine = if own { own_look(s, p).map_or(0, |(_, n)| usize::from(n)) } else { 0 };
    looked.sum::<usize>() - mine
}

fn set_looked(s: &mut State, p: Player, count: impl FnOnce(u8) -> u8) {
    if let Some((i, was)) = own_look(s, p) {
        s.stack.as_mut_slice()[i] = Frame::Engine(EngineFrame::Looked { player: p, n: count(was) });
    }
}

fn apply(s: &mut State, owner: Player, m: Move, chance: &mut dyn Chance) -> Outcome {
    let ctl = controller(s, owner);
    let new_pile = matches!(m, Move::Shuffle | Move::PilesToHand | Move::ShuffleIntoDeck(Loc::Discard(_)));
    moving(s, new_pile.then_some(owner), |s| {
        let o = match apart(s, owner, m.names_the_top()) {
            0 => s.zones.apply(&s.kinds, owner, ctl, m, chance),
            n => s.zones.beneath(owner, n, |z| z.apply(&s.kinds, owner, ctl, m, chance)),
        };
        if m.names_the_top() && !matches!(m, Move::PlaceKnown(..)) {
            set_looked(s, owner, |n| n.saturating_sub(o.moved));
        }
        if m.leaves_play() {
            let State { pending, zones, .. } = s;
            pending.left_play(|ix| zones.is_live(ix));
        }
        o
    })
}

/// D1: a verb that needs `n` cards from a deck holding fewer shuffles first, when the discard
/// pile has cards, then opens the shuffle window (D2), and runs again below it. `true` when it
/// shuffled: the step is not done.
fn shuffle_first(s: &mut State, steps: &mut Steps, chance: &mut dyn Chance, p: Player, n: u16, again: Step) -> bool {
    let named = matches!(again, Step::DiscardFromDeck { .. } | Step::TrashFromDeck { .. } | Step::TopToHand { .. });
    let there = usize::from(s.zones.size(Loc::Deck(p))) - apart(s, p, named);
    if there >= usize::from(n) || s.zones.size(Loc::Discard(p)) == 0 {
        return false;
    }
    if apply(s, p, Move::Shuffle, chance).moved == 0 {
        return false;
    }
    steps.push(Frame::Engine(window(When::Shuffle, p, About::Nothing)));
    steps.push(step(again));
    true
}

/// A move with the window it opens for the card it moved. The window names the card to both
/// players, so the move is one both see.
fn moved_with_window(
    s: &mut State,
    steps: &mut Steps,
    chance: &mut dyn Chance,
    p: Player,
    m: Move,
    w: When,
) -> Outcome {
    let place = put_by(s, p, m, w);
    moved_with_window_of(s, steps, chance, p, m, (w, true, By::effect(p).put(place), 0))
}

/// One card of kind `card` goes from `p`'s play to the discard pile, alone, one that nothing keeps
/// there, and what hears it acts (`When::LeavesPlay`). A card of a Reckless pile goes on to its pile
/// after that, unless an effect took it.
fn discard_from_play(s: &mut State, steps: &mut Steps, chance: &mut dyn Chance, p: Player, card: Slot) -> Outcome {
    if !s.zones.free_one(p, s.pending.hosts(), card) {
        return Outcome::default();
    }
    let o = moved_with_window(s, steps, chance, p, Move::Discard(card, Loc::InPlay(p)), When::LeavesPlay);
    if o.moved > 0 && s.traits_of(card).any(|t| t.return_from_play) {
        steps.push(Frame::Engine(EngineFrame::Deliver { outcome: o, shown: true }));
        steps.push(step(Step::ReturnDiscarded { player: p, card }));
    }
    o
}

/// Where `m` of `p`'s card puts it, for the window at `w`.
fn put_by(s: &State, p: Player, m: Move, w: When) -> Spot {
    // `zones::trash_for`: a possessed player's own cards.
    let theirs = match m {
        Move::Trash(_, from) => from.owner() == Some(p),
        _ => true,
    };
    match w {
        When::Trash if theirs && controller(s, p) != p => Spot::PossessedTrash,
        When::Trash => Spot::Trash,
        _ => Spot::Discard,
    }
}

/// A gain of `card` to `to` by `player`, whose own trigger acts on it if `own`; `gain` is its move.
/// F7: what a possessed player would gain, the possessor gains, at the card's own gain place and not
/// the one the effect names (Dominion-Alchemy-Rules p.5, the Japanese Dominion wiki's page for
/// Possession). The Gain window is the possessor's. The effect that asked learns that its player
/// gained nothing.
fn gain(
    s: &mut State,
    steps: &mut Steps,
    chance: &mut dyn Chance,
    (player, card, to): (Player, Slot, GainTo),
    gain: impl Fn(Slot, GainTo) -> Move,
    (own, bought): (bool, bool),
) -> Outcome {
    let possessed = s.turn.kind == TurnKind::Possessed && player == s.turn.player;
    let (gainer, by) = match possessed {
        true => (s.turn.controller, By::effect(s.turn.controller)),
        false => (player, By::gain(player, bought)),
    };
    let to = if possessed || to == GainTo::Discard { s.behavior(card).gained_to() } else { to };
    let place = match to {
        GainTo::Discard => Spot::Discard,
        GainTo::Hand => Spot::Hand,
        GainTo::DeckTop => Spot::DeckTop,
    };
    let o = moved_with_window_of(s, steps, chance, gainer, gain(card, to), (When::Gain, own, by.put(place), 0));
    if o.moved > 0 && s.in_buy_phase_of(gainer) {
        s.turn.gained = s.turn.gained.saturating_add(1);
        if s.types_of(card).has(Types::VICTORY) {
            s.turn.flags |= Flag::VictoryGained.bit();
        }
    }
    if possessed {
        Outcome::default()
    } else {
        o
    }
}

/// `moved_with_window`, where `w` says also whether the card's own trigger may act, whether the
/// card was bought and where it goes, and which landscapes do not hear it (`Plan::trash_unheard`).
fn moved_with_window_of(
    s: &mut State,
    steps: &mut Steps,
    chance: &mut dyn Chance,
    p: Player,
    m: Move,
    (w, own, by, used_landscapes): (When, bool, By, u8),
) -> Outcome {
    debug_assert_eq!(m.vis(), Vis::Public, "{m:?} opens a window that names its card");
    let o = apply(s, p, m, chance);
    if let (1.., Some(card)) = (o.moved, o.card) {
        let window = Window::new(w, p, About::Moved(Moved { card, own, more: false, by }));
        open_both(s, steps, Window { used_landscapes, ..window });
        return Outcome { by, ..o };
    }
    o
}

/// The windows of the cards `picked` that one move took: every card moves first, then each has its
/// own (Dominion-Rules-DarkAges p.3, p.6). Those of cards with an own trigger come first, so that a
/// Reaction one of them draws can still answer the others. Of a discard they are the only ones:
/// nothing else listens to one, and a frame for each kind would tell the other player how many
/// kinds went. `by` says where they went and whether the other player saw them.
fn open_each(s: &mut State, steps: &mut Steps, player: Player, when: When, by: By, picked: &Counts) {
    if !listens(s, when) {
        return;
    }
    let own = |s: &State, k: Slot| own_trigger(s, k, when).is_some();
    let heard = |&(k, _): &(Slot, u8)| own(s, k) || when != When::Discard;
    let mut left: u16 = picked.iter().filter(heard).map(|(_, n)| u16::from(n)).sum();
    for (card, n) in picked.iter() {
        if !own(s, card) {
            continue;
        }
        for _ in 0..n {
            left -= 1;
            open(s, steps, Window::new(when, player, About::Moved(Moved { card, own: true, more: left > 0, by })));
        }
    }
    if left == 0 {
        return;
    }
    for (card, n) in picked.iter().filter(|&(k, _)| !own(s, k)) {
        left -= u16::from(n);
        steps.push(Frame::Engine(EngineFrame::WindowEach { when, player, card, n, more: left > 0 }));
        if let Some(m) = s.pending.marks(&window_each(when, player, card, left > 0)) {
            steps.push(Frame::Engine(EngineFrame::Marks(m)));
        }
    }
}

impl Step {
    /// Whether the card of the step's outcome is in sight of both players: a play, a trash, a gain, a
    /// discard (of several together, the card is the one on top), or a move of the card a window
    /// is about.
    fn shows_its_card(&self) -> bool {
        match self {
            Step::Trash { .. }
            | Step::TrashFromDeck { .. }
            | Step::Play { .. }
            | Step::Replay { .. }
            | Step::Gain { .. }
            | Step::GainFromTrash { .. }
            | Step::TakeMoved { .. }
            | Step::RevealMoved
            | Step::Discard { .. }
            | Step::DiscardFromDeck { .. }
            | Step::DiscardTop { .. }
            | Step::DiscardFromTop { .. }
            | Step::DiscardSelected { .. }
            | Step::DiscardShown { .. }
            | Step::DiscardAside { .. } => true,
            Step::MoveThis { to, .. } => *to == Loc::Trash,
            _ => false,
        }
    }
}

/// Runs one step. `None` when it paused for a shuffle and runs again below the shuffle window;
/// otherwise its outcome.
fn run_step(st: Step, s: &mut State, steps: &mut Steps, chance: &mut dyn Chance) -> Option<Outcome> {
    let none = Outcome::default();
    let o = match st {
        Step::Counter(c) => {
            let t = &mut s.turn;
            match c {
                Counter::Actions(n) => gain_actions(s, n),
                Counter::Buys(n) => t.buys = t.buys.saturating_add(n),
                Counter::Coins(n) => gain_coins(s, n),
                Counter::LoseCoins(n) => t.coins = t.coins.saturating_sub(n as u16),
                Counter::Potions(n) => t.potions = t.potions.saturating_add(n),
                Counter::Debt(n) => {
                    let debt = &mut s.tokens[t.controller.index()].debt;
                    *debt = debt.saturating_add(n.into());
                }
                Counter::Cheaper(n) => t.cheaper = t.cheaper.saturating_add(n),
                Counter::VpTokens(p, n) => {
                    let vp = &mut s.tokens[p.index()].vp;
                    *vp = vp.saturating_add(n as i16);
                }
                Counter::Coffers(p, n) => {
                    let c = &mut s.tokens[p.index()].coffers;
                    *c = c.saturating_add(n as u16);
                }
                Counter::Villagers(p, n) => {
                    let v = &mut s.tokens[p.index()].villagers;
                    *v = v.saturating_add(n as u16);
                }
                Counter::Favors(p, n) => {
                    let f = &mut s.tokens[p.index()].favors;
                    *f = f.saturating_add(n as u16);
                }
                Counter::SpendFavors(p, n) => {
                    let f = &mut s.tokens[p.index()].favors;
                    *f = f.checked_sub(n as u16).expect("an Ally is offered to a player who can pay it");
                }
                Counter::RemoveCoffers(p, n) => {
                    let c = &mut s.tokens[p.index()].coffers;
                    *c = c.saturating_sub(n as u16);
                }
                Counter::MinusCard(p) => s.tokens[p.index()].marks |= Tokens::MINUS_CARD,
                Counter::MinusCoin(p) => s.tokens[p.index()].marks |= Tokens::MINUS_COIN,
                Counter::NoMinusCoin(p) => s.tokens[p.index()].marks &= !Tokens::MINUS_COIN,
                Counter::FlipJourney(p) => s.tokens[p.index()].marks ^= Tokens::JOURNEY_DOWN,
            }
            none
        }
        Step::Draw { player, left, kind } => {
            // The token goes before the shuffle is asked for, so a step that runs again below the
            // shuffle window finds it gone.
            let left = lose_minus_card(s, player, left, kind);
            let st = Step::Draw { player, left, kind };
            if shuffle_first(s, steps, chance, player, left as u16, st) {
                return None;
            }
            let mut o = none;
            for _ in 0..left {
                let d = apply(s, player, Move::Draw, chance);
                if d.moved == 0 {
                    break;
                }
                o = Outcome { moved: o.moved.saturating_add(1), ..d };
            }
            o
        }
        Step::Look { player, n } | Step::RevealInPlace { player, n } => {
            if shuffle_first(s, steps, chance, player, n as u16, st) {
                return None;
            }
            assert_eq!(
                apart(s, player, false),
                0,
                "a look inside a look at one deck: the inner card reads positions from the top (`State::known_top`)"
            );
            let m = if matches!(st, Step::Look { .. }) { Move::Look(n) } else { Move::RevealInPlace(n) };
            let o = apply(s, player, m, chance);
            set_looked(s, player, |_| o.moved);
            o
        }
        Step::RevealTop { player, n } => {
            if shuffle_first(s, steps, chance, player, n as u16, st) {
                return None;
            }
            let mut o = none;
            for _ in 0..n {
                let r = apply(s, player, Move::RevealTop, chance);
                if r.moved == 0 {
                    break;
                }
                o = Outcome { moved: o.moved.saturating_add(1), ..r };
            }
            o
        }
        Step::TopToHand { player } => {
            if shuffle_first(s, steps, chance, player, 1, st) {
                return None;
            }
            apply(s, player, Move::TopToHand, chance)
        }
        Step::ShownToHand { player, card, n } => {
            let o = apply(s, player, Move::ShownToHand(card, n), chance);
            assert_eq!(o.moved, 1, "a card taken from among cards of which not all were shown, or not one of them");
            o
        }
        Step::DiscardFromDeck { player, i } => {
            if shuffle_first(s, steps, chance, player, i as u16 + 1, st) {
                return None;
            }
            moved_with_window(s, steps, chance, player, Move::DiscardFromDeck(i), When::Discard)
        }
        Step::TrashFromDeck { player, i } => {
            if shuffle_first(s, steps, chance, player, i as u16 + 1, st) {
                return None;
            }
            moved_with_window(s, steps, chance, player, Move::TrashFromDeck(i), When::Trash)
        }
        Step::Reveal { player, card } => apply(s, player, Move::Reveal(card), chance),
        Step::RevealHand { player } => apply(s, player, Move::RevealHand, chance),
        Step::RevealDiscard { player } => apply(s, player, Move::RevealDiscard, chance),
        Step::LookDiscard { player } => apply(s, player, Move::LookDiscard, chance),
        Step::Gain { player, card, to, own, bought } => {
            gain(s, steps, chance, (player, card, to), Move::Gain, (own, bought))
        }
        Step::GainFromTrash { player, card, to } => {
            gain(s, steps, chance, (player, card, to), Move::GainFromTrash, (true, false))
        }
        Step::TakeMoved { to } => {
            let Some((i, m, from)) = moved_card(s) else { return Some(none) };
            let p = m.by.player();
            let to = match to {
                TakeTo::DeckTop => Loc::Deck(p),
                TakeTo::Hand => Loc::Hand(p),
                TakeTo::Trash => Loc::Trash,
                TakeTo::Aside(group) => Loc::Waiting(group),
            };
            if to == from || to == Loc::Trash && matches!(from, Loc::PossessedTrash(_)) {
                return Some(none);
            }
            let o = match to {
                Loc::Trash => moved_with_window(s, steps, chance, p, Move::Trash(m.card, from), When::Trash),
                _ => apply(s, p, Move::TakeMoved(m.card, from, to), chance),
            };
            if o.moved > 0 {
                taken(s, i);
            }
            o
        }
        Step::PlayMoved => {
            let Some((i, m, from)) = moved_card(s) else { return Some(none) };
            taken(s, i);
            let (owner, card) = (m.by.player(), m.card);
            return run_step(
                Step::Play { owner, card, from, by: None, times: 1, repeats_last: true },
                s,
                steps,
                chance,
            );
        }
        Step::RevealMoved => {
            let Some((i, m, _)) = moved_card(s) else { return Some(none) };
            set_by(s, i, By::shown);
            apply(s, m.by.player(), Move::RevealDiscarded(m.card), chance)
        }
        Step::Trash { player, card, from, unheard } => {
            let m = Move::Trash(card, from);
            let by = By::effect(player).put(put_by(s, player, m, When::Trash));
            let used_landscapes = unheard.map_or(0, |l| 1 << l);
            moved_with_window_of(s, steps, chance, player, m, (When::Trash, true, by, used_landscapes))
        }
        Step::Discard { player, card, from: Loc::InPlay(_) } => discard_from_play(s, steps, chance, player, card),
        Step::ReturnDiscarded { player, card } => {
            let o = apply(s, player, Move::TakeMoved(card, Loc::DiscardTop(player), Loc::Supply), chance);
            steps.returned(o.moved);
            o
        }
        Step::Discard { player, card, from } => {
            moved_with_window(s, steps, chance, player, Move::Discard(card, from), When::Discard)
        }
        Step::Topdeck { player, card } => apply(s, player, Move::Topdeck(card), chance),
        Step::RevealTopdeck { player, card } => apply(s, player, Move::RevealTopdeck(card), chance),
        Step::DiscardToDeck { player, card } => apply(s, player, Move::DiscardToDeck(card), chance),
        Step::DiscardToDeckShown { player, card, n } => apply(s, player, Move::DiscardToDeckShown(card, n), chance),
        Step::DiscardToHand { player, card, shown } => apply(s, player, Move::DiscardToHand(card, shown), chance),
        Step::SetAside { player, card } => apply(s, player, Move::SetAside(card), chance),
        Step::HandToTavern { player, card } => apply(s, player, Move::ToTavern(card), chance),
        Step::AsideToHand { player, card } => apply(s, player, Move::AsideToHand(card), chance),
        Step::AsideToDeck { player, card, shown } => apply(s, player, Move::AsideToDeck(card, shown), chance),
        Step::PlaceKnown { player, card, at, end } => apply(s, player, Move::PlaceKnown(card, at, end), chance),
        Step::DiscardTop { player, n } | Step::TrashTop { player, n } => {
            let from = Loc::DeckTop(player, n);
            for i in 0..n {
                if let Some(k) = s.known_top(player, i) {
                    s.zones.select(from, k);
                }
            }
            let all = match st {
                Step::DiscardTop { .. } => Step::DiscardSelected { from },
                _ => Step::TrashSelected { from },
            };
            return run_step(all, s, steps, chance);
        }
        Step::DiscardFromTop { player, positions } => {
            let mut picked = Counts::default();
            for i in (0..u8::BITS as u8).filter(|i| positions >> i & 1 != 0) {
                if let Some(k) = s.known_top(player, i) {
                    picked = picked.with(k, picked.get(k) + 1);
                }
            }
            let o = apply(s, player, Move::DiscardFromTop(positions), chance);
            if o.moved > 0 {
                open_each(s, steps, player, When::Discard, By::effect(player).put(Spot::Discard), &picked);
            }
            o
        }
        Step::TrashHand { player } => {
            let from = Loc::Hand(player);
            for k in s.kinds.slots() {
                for _ in 0..s.zones.count(from, k) {
                    s.zones.select(from, k);
                }
            }
            return run_step(Step::TrashSelected { from }, s, steps, chance);
        }
        Step::PutBack { player } => {
            set_looked(s, player, |_| 0);
            none
        }
        Step::SwapLooked { player } => {
            s.zones.swap_top(player);
            none
        }
        Step::DiscardSelected { from } | Step::TrashSelected { from } => {
            let Some(p) = from.owner() else { return Some(none) };
            let picked = *s.zones.selected(p);
            let by = By::effect(p);
            let (m, w, by) = match st {
                Step::DiscardSelected { .. } => {
                    (Move::DiscardMany(from), When::Discard, by.put(Spot::Discard).unseen())
                }
                _ if controller(s, p) != p => (Move::TrashMany(from), When::Trash, by.put(Spot::PossessedTrash)),
                _ => (Move::TrashMany(from), When::Trash, by.put(Spot::Trash)),
            };
            let o = apply(s, p, m, chance);
            s.zones.clear_selected(p);
            if o.moved > 0 {
                open_each(s, steps, p, w, by, &picked);
            }
            o
        }
        Step::DiscardAside { player, only } => {
            let has = |k: Slot| only.is_none_or(|[a, b]| s.types_of(k).has(Types(1 << a | 1 << b)));
            let mask = s.kinds.slots().filter(|&k| has(k)).fold(0u64, |m, k| m | 1 << k.index());
            let at = Loc::Aside(player);
            let picked = s.kinds.slots().filter(|&k| has(k)).fold(Counts::default(), |c, k| c.with(k, s.count(at, k)));
            let o = apply(s, player, Move::DiscardAside(mask), chance);
            if o.moved > 0 {
                open_each(s, steps, player, When::Discard, By::effect(player).put(Spot::Discard), &picked);
            }
            o
        }
        Step::ShuffleAsideIntoDeck { player } => apply(s, player, Move::ShuffleAsideIntoDeck, chance),
        Step::ShuffleIntoDeck { from } => {
            let Some(player) = from.owner() else { return Some(none) };
            apply(s, player, Move::ShuffleIntoDeck(from), chance)
        }
        Step::PilesToHand { player } => apply(s, player, Move::PilesToHand, chance),
        Step::DeckToDiscard { player } => apply(s, player, Move::DeckToDiscard, chance),
        Step::Play { owner, card, from, by, times, repeats_last } => {
            let Some(host) = enter_play(s, owner, card, from, chance) else {
                // No free in-play record, which a pinned bound too small would cause: nothing is
                // played, and a "play all" waiting below stops instead of picking the same card
                // again forever.
                if s.stack.last() == Some(&Frame::Engine(EngineFrame::PlayAll(owner))) {
                    s.stack.pop();
                }
                return Some(none);
            };
            if let Some(by) = by {
                s.zones.keep(host, by);
            }
            let me = Me::new(owner, host, This::InPlay, card);
            let me = plan_one(s, steps, me, card, true).repeated_by(by);
            steps.push(Frame::Engine(EngineFrame::Resolved { me, plays_left: times.saturating_sub(1), repeats_last }));
            Outcome { moved: 1, card: Some(card), play: Some(PlayId { owner, card, at: PlayAt::Over(host) }), ..none }
        }
        Step::MoveThis { me, to } => match me.this() {
            This::InPlay if to == Loc::Trash => {
                moved_with_window(s, steps, chance, me.owner, Move::LeavePlay(me.host, to), When::Trash)
            }
            // A card of a kind with no pile stays where it is.
            This::InPlay if to == Loc::Supply && !s.can_return(me) => none,
            This::InPlay => apply(s, me.owner, Move::LeavePlay(me.host, to), chance),
            This::Gone | This::Supply | This::Aside => none,
        },
        Step::ExtraTurn { player, kind } => {
            // With two players the queue derives whose extra turn it is from the turn player
            // (`ExtraTurns::end_turn`): an Outpost turn is the turn player's, a possessed turn the
            // other player's. A step that names another player would be dropped silently.
            let whose = if kind == TurnKind::Possessed { s.turn.player.other() } else { s.turn.player };
            assert_eq!(player, whose, "an extra turn of {kind:?} for {player:?} in a turn of {:?}", s.turn.player);
            let earned = &mut s.extra.this_turn;
            match kind {
                TurnKind::Outpost => earned.outpost = true,
                TurnKind::Possessed => earned.possessed = true,
                TurnKind::Normal => {}
            }
            none
        }
        Step::ReturnToAction { player } => {
            if s.in_buy_phase_of(player) {
                let ends =
                    |f: &Frame| matches!(f, Frame::Engine(EngineFrame::Window(Window { when: When::BuyPhaseEnd, .. })));
                // One end has one window, also when an effect of that window returns.
                if !s.stack.as_slice().iter().any(ends) {
                    open(s, steps, Window::new(When::BuyPhaseEnd, player, About::Nothing));
                }
                steps.push(Frame::Engine(EngineFrame::SetPhase(Phase::Action)));
            }
            none
        }
        Step::PayCost { card } => {
            pay(s, s.cost_of(card));
            none
        }
        Step::SetFlag(f) => {
            s.turn.flags |= f.bit();
            none
        }
        Step::CleanupDraw(by) => {
            s.turn.cleanup_draw = s.turn.cleanup_draw.saturating_add_signed(by);
            none
        }
        Step::ToMat { player, card, mat } => apply(s, player, Move::ToMat(card, mat), chance),
        Step::TopToVillage { player } => {
            if shuffle_first(s, steps, chance, player, 1, st) {
                return None;
            }
            apply(s, player, Move::TopToVillage, chance)
        }
        Step::VillageToHand { player } => apply(s, player, Move::VillageToHand, chance),
        Step::SetAsideDown { player, card, to } => apply(s, player, Move::SetAsideDown(card, to), chance),
        Step::Return { card, group } => {
            let o = apply(s, group.owner(), Move::Return(card, group), chance);
            if s.zones.size(Loc::Waiting(group)) == 0 {
                s.pending.release(group);
            }
            o
        }
        Step::TopToWaiting { player, group } => {
            if shuffle_first(s, steps, chance, player, 1, st) {
                return None;
            }
            apply(s, player, Move::TopToWaiting(group), chance)
        }
        Step::SetAsideSelected { from, group } => {
            let player = group.owner();
            let hosts = s.pending.hosts();
            let o = apply(s, player, Move::SelectedToWaiting(from, hosts, group), chance);
            s.zones.clear_selected(player);
            o
        }
        Step::ReturnGroup { group } => {
            s.pending.release(group);
            apply(s, group.owner(), Move::ReturnGroup(group), chance)
        }
        Step::StrandGroup { group } => apply(s, group.owner(), Move::StrandGroup(group), chance),
        Step::Inherit { player, card } => {
            let o = match card {
                Some(k) => apply(s, player, Move::Inherit(k), chance),
                None => none,
            };
            let set = card.filter(|_| o.moved > 0);
            s.tokens[player.index()].inherited = Heir::Bought(set);
            o
        }
        Step::Unaffected { player, attack } => {
            // The play waits right below the window the Reaction answers in. The mark is the play's, so
            // the second play of a repeated Attack can be answered again (inferred from Dominion2nd
            // p.13 and p.14; assumption, Q-0013).
            let playing = s.stack.as_mut_slice().iter_mut().rev().find_map(|f| match f {
                Frame::Engine(EngineFrame::Playing { me, .. } | EngineFrame::ChooseWay(ChooseWay { me, .. })) => {
                    Some(me)
                }
                _ => None,
            });
            let playing = playing.filter(|me| me.host == attack && me.owner.other() == player);
            playing.expect("the Attack waits below its window").spare_the_other();
            none
        }
        Step::Replay { target, by, lasts } => {
            let Some(r) = target.host() else { return Some(none) };
            let PlayId { owner, card, at } = target;
            // `by` keeps the target (`Zones::keep`) before anything else runs, as Throne Room does in
            // `Step::Play`: the called Royal Carriage is not busy, and once kept it cannot settle.
            // It then leaves play no earlier than the target (Dominion-Adventures-Rules p.15).
            // Reading, through the one-step rule of `Zones::staying`: a Carriage that replayed a
            // Throne Room which played a Duration card is discarded while that Throne Room stays
            // (Q-0026).
            if let Some(by) = by {
                s.zones.keep(r, by);
            }
            played_in_place(s, owner, card, Play::Again, chance);
            let me = Me::new(owner, r, This::InPlay, card).repeated_by(by);
            if matches!(at, PlayAt::Over(_)) {
                s.zones.set_busy(r, true);
                plan_play(s, steps, me, card, 0, true, lasts);
            } else {
                // One play and no `Resolved`: the replay runs inside the target's `ActionResolved`
                // window, which opens again after it and offers the next call, and the target's own
                // `NextPlay`, below that window, keeps its record busy until its last play is done. An
                // Ally that hears a play has acted in that window perhaps, and this is another play: it
                // has a window of its own.
                plan_one(s, steps, me, card, lasts);
                if landscape_hears(s, When::ActionResolved) {
                    open(s, steps, Window::new(When::ActionResolved, owner, About::InPlace(card)));
                }
            }
            Outcome { moved: 1, card: Some(card), play: Some(PlayId { owner, card, at: PlayAt::Over(r) }), ..none }
        }
        Step::PlaySupply { card, me } => {
            played_in_place(s, me.owner, card, Play::Supply, chance);
            plan_play(s, steps, me.follows(This::Supply, card), card, 0, true, true);
            none
        }
        // The set-aside card does not move and is not in play: one play of its kind, hosted by
        // the record of the card played by the Way or of the Estate (Dominion-Menagerie-Rules
        // p.14; `docs/rules/cards/adventures.md`, Inheritance).
        Step::PlayAside { me, card } => {
            played_in_place(s, me.owner, card, Play::Aside, chance);
            plan_play(s, steps, me.follows(This::Aside, card), card, 0, true, true);
            none
        }
        Step::TurnBoon => {
            if let Some(boon) = next_boon(s, chance) {
                s.fate.turned |= boon.bit();
            }
            none
        }
        Step::SpendBoon { player, boon, received } => {
            s.fate.turned &= !boon.bit();
            if received && Impl::of(boon.id()).is_some_and(Impl::keep_until_cleanup) {
                s.tokens[player.index()].kept_boons |= boon.bit();
            } else {
                s.fate.boons_discard |= boon.bit();
            }
            none
        }
        // Each goes by the move of one card, which is public; the windows open after all have gone.
        Step::DiscardShown { from } => {
            let Some(p) = from.owner() else { return Some(none) };
            let picked = *s.zones.selected(p);
            s.zones.clear_selected(p);
            let mut moved = none;
            for k in s.kinds.slots() {
                for _ in 0..picked.get(k) {
                    moved.moved += apply(s, p, Move::Discard(k, from), chance).moved;
                }
            }
            if moved.moved > 0 {
                open_each(s, steps, p, When::Discard, By::effect(p).put(Spot::Discard), &picked);
            }
            moved
        }
        Step::ReceiveBoon { player, held } => {
            let Some(boon) = held.or_else(|| next_boon(s, chance)) else { return Some(none) };
            let imp = Impl::of(boon.id()).expect("every Boon has a card file");
            // The Boons kept until Clean-up are also the ones that give Actions, Buys or coins, or
            // draw at the end of the turn, and those steps act on the turn in progress.
            assert!(
                player == s.turn.player || !imp.keep_until_cleanup(),
                "{} received by a player whose turn it is not: not built",
                boon.id().name()
            );
            if let Some(j) = chance.journal() {
                j.received(player, boon.id());
            }
            imp.receive(&*s, steps, player);
            if held.is_none() {
                if imp.keep_until_cleanup() {
                    s.tokens[player.index()].kept_boons |= boon.bit();
                } else {
                    steps.push(step(Step::DiscardBoon(boon)));
                }
            }
            none
        }
        Step::DiscardBoon(boon) => {
            s.fate.boons_discard |= boon.bit();
            none
        }
        // One Hex for all, turned over also when nobody has to follow it (the Japanese Dominion
        // wiki's page for Hexes).
        Step::HexOthers(me) => {
            let Some(hex) = next_hex(s, chance) else { return Some(none) };
            let victim = me.owner.other();
            if !me.spares(victim) {
                steps.push(step(Step::ReceiveHex { player: victim, hex: Some(hex) }));
            }
            steps.push(step(Step::DiscardHex(hex)));
            none
        }
        Step::ReceiveHex { player, hex: turned } => {
            let Some(hex) = turned.or_else(|| next_hex(s, chance)) else { return Some(none) };
            if let Some(j) = chance.journal() {
                j.received(player, hex.id());
            }
            Impl::of(hex.id()).expect("every Hex has a card file").receive(&*s, steps, player);
            if turned.is_none() {
                steps.push(step(Step::DiscardHex(hex)));
            }
            none
        }
        Step::DiscardHex(hex) => {
            s.fate.hexes_discard |= hex.bit();
            none
        }
        Step::TakeState { player, state } => {
            let states = &mut s.tokens[player.index()].states;
            *states = *states & !state.card_bits() | state.bit();
            if let Some(j) = chance.journal() {
                j.state(player, state, true);
            }
            none
        }
        Step::ReturnState { player, state } => {
            s.tokens[player.index()].states &= !state.bit();
            if let Some(j) = chance.journal() {
                j.state(player, state, false);
            }
            none
        }
        Step::TakeArtifact { player, artifact } => {
            let holder = &mut s.landscapes.artifacts[artifact as usize];
            if holder.replace(player) != Some(player) {
                if let Some(j) = chance.journal() {
                    j.took(player, artifact);
                }
            }
            none
        }
    };
    Some(o)
}

/// Reports to the journal a play of `owner`'s `card` that moves no card (`view::Play`): the
/// play itself is public, so every log holds it (`Zones::enter_play` reports the plays that move
/// a card).
fn played_in_place(s: &State, owner: Player, card: Slot, how: Play, chance: &mut dyn Chance) {
    if let Some(j) = chance.journal() {
        j.played_in_place(owner, s.kinds.id_of(card), how);
    }
}

/// Turn-structure 7.2 to 7.6 for one play of `me`, a play of `played` (its record's kind, or the
/// card played where it lies): the `Played` window, the Attack window of the other player, the
/// instructions (or the Way choice), then `Resolved`. Each play counts in the turn's plays of
/// its kind. The Attack window names `me.host`; the play waiting below it holds
/// whether the other player is unaffected. `lasts`:
/// this play keeps what it sets up for a later turn; `repeats_last`: the plays left will.
fn plan_play(s: &mut State, steps: &mut Steps, me: Me, played: Slot, plays_left: u8, repeats_last: bool, lasts: bool) {
    let me = plan_one(s, steps, me, played, lasts);
    steps.push(Frame::Engine(EngineFrame::Resolved { me, plays_left, repeats_last }));
}

/// The frames of one play of `me` up to its instructions, without `Resolved`; and `me` as this play
/// begins, its card in play or gone (`This::Gone`).
fn plan_one(s: &mut State, steps: &mut Steps, me: Me, played: Slot, lasts: bool) -> Me {
    let gone = me.record().is_some_and(|r| s.zones.find(r).is_none());
    let me = me.follows(if gone { This::Gone } else { me.this() }, me.card);
    let mut playing = me;
    s.turn.played.bump(played);
    let about = match me.this() {
        This::InPlay | This::Gone => About::Play(me.host),
        This::Supply | This::Aside => About::InPlace(played),
    };
    // The player whose turn it is acts first on a play (`docs/rules/turn-structure.md` W2): a Kiln
    // before the other player decides about a Moat.
    open(s, steps, Window::new(When::Played, me.owner, about));
    if s.types_of(played).has(Types::ATTACK) {
        let victim = me.owner.other();
        // Decided as the Attack is played, before a Reaction can answer it: a fact that begins in
        // the window does not cover this Attack. The window opens all the same.
        if s.pending.unaffected_by(me.owner, victim) {
            playing.spare_the_other();
        }
        open(s, steps, Window::new(When::AttackPlayed, victim, About::Play(me.host)));
    }
    let follow = follow(s, played);
    let instead = instead(s, me).find(|(e, fired)| e.frame.is_some_and(|f| f.wants(s, fired)));
    let instead = instead.and_then(|(e, _)| e.frame.and_then(|f| f.card()));
    let instead = instead.map(|c| s.slot_of(c).expect("what replaces instructions is a card of the game"));
    if me.owner == s.turn.player && s.types_of(played).has(Types::ACTION) {
        s.turn.flags |= Flag::ActionPlayed.bit();
    }
    if instead.is_some() || offers_way(s, me, played) {
        steps.push(Frame::Engine(EngineFrame::ChooseWay(ChooseWay { me: playing, instead, follow, lasts })));
    } else {
        steps.push(Frame::Engine(EngineFrame::Playing { me: playing, follow, lasts }));
    }
    me
}

/// The standing listeners that hear the play `me` as its instructions are about to be followed
/// (`Plan::instead_for_others`), each with what its frame receives. Which of them wants the play is
/// decided once, as the card is played: what the windows between do does not change it.
fn instead(s: &State, me: Me) -> impl Iterator<Item = (Listener, Fired)> + '_ {
    let at = match me.this() {
        This::InPlay => PlayAt::InPlay(me.host),
        This::Gone => PlayAt::Gone(me.host),
        This::Supply | This::Aside => PlayAt::InPlace,
    };
    let play = PlayId { owner: me.owner, card: me.card, at };
    let about = Fired {
        player: me.owner,
        subject: me.owner,
        source: Source::Pending(0),
        attack: None,
        play: Some(play),
        moved: None,
        bought: false,
        lies: false,
        set_aside: false,
        me: None,
    };
    let hears = move |e: &Listener| e.when == When::Instructions && e.hears(me.owner);
    let all = s.pending.entries().iter().enumerate();
    all.filter(move |(_, e)| hears(e))
        .map(move |(i, &e)| (e, Fired { player: e.player, source: Source::Pending(i as u8), ..about }))
}

/// Whether a play of `played` asks the Way choice: in a game with a Way, a play of an Action
/// card (Dominion-Menagerie-Rules p.3), except the play of Way of the Mouse's card (Q-0019).
/// A game without a Way asks nothing new.
///
/// The play of the card under the Estate token is not asked either. Here the engine departs from
/// the rules, which let it use the Way (Q-0128). With a Militia under the token the order differs
/// too: the engine asks at the Estate, before a Moat can answer; the rules ask at the Militia,
/// after it.
fn offers_way(s: &State, me: Me, played: Slot) -> bool {
    s.has_way() && !matches!(me.this(), This::Aside) && s.types_of(played).has(Types::ACTION)
}

/// Times one play follows the card's instructions: a Trait on its pile may say twice (F2).
pub(crate) fn follow(s: &State, played: Slot) -> u8 {
    s.traits_of(played).map(|t| t.follow).max().unwrap_or(1).max(1)
}

macro_rules! engine_into {
    ($($T:ident => $V:ident),*) => {
        $( impl ::core::convert::From<$T> for EngineFrame {
            fn from(x: $T) -> EngineFrame { EngineFrame::$V(x) }
        } )*
    };
}
engine_into!(ActionPhase => ActionPhase, Treasures => Treasures, Buys => Buys, NightPhase => Night, Window => Window, ChooseWay => ChooseWay);

#[cfg(test)]
mod tests {
    /// A place to act inside a card asks while the act its card names is possible, and no more: what
    /// the turn's player holds decides, never what the other player holds. Each act is offered beside
    /// Stop whichever is named.
    #[test]
    fn the_named_act_decides_whether_the_place_asks() {
        use super::{Act, EngineFrame, MayAct};
        use crate::frame::{Frame, Paused};
        use crate::selfcheck::kit::*;
        let (stop, pay, spend) = (Choice::Stop, Choice::PAY_DEBT, Choice::SPEND_COFFERS);
        for (coins, coffers, debt, any, asks) in [
            (0, 0, 1, vec![], [false, false, false]),
            (1, 0, 0, vec![], [false, false, false]),
            (1, 0, 1, vec![stop, pay], [true, true, false]),
            (0, 1, 1, vec![stop, spend], [false, true, true]),
            (1, 1, 0, vec![stop, spend], [false, false, true]),
            (1, 1, 1, vec![stop, spend, pay], [true, true, true]),
        ] {
            let mut g = Game::new(&["Poor House"]);
            g.add_coins(coins);
            g.set_debt(P0, debt);
            g.set_tokens(P0, coffers, 1, 0);
            g.set_debt(P1, 1);
            g.set_tokens(P1, 1, 1, 0);
            for (act, asks) in [Act::PayDebt, Act::PayDebtFromCoffers, Act::SpendCoffers].into_iter().zip(asks) {
                let mut legal = crate::decision::Legal::EMPTY;
                Frame::Engine(EngineFrame::MayAct(MayAct { card: id::POOR_HOUSE, act })).legal(&g.s, &mut legal);
                let want = if asks { &any[..] } else { &[] };
                assert_eq!(legal.as_slice(), want, "{act:?}: {coins} coins, {coffers} Coffers, {debt} Debt");
            }
        }
    }

    /// No coin and no card to draw leave the two one-less tokens where they lie.
    #[test]
    fn no_coin_and_a_draw_of_none_keep_the_tokens() {
        use super::{Counter, Drawing, Step};
        use crate::selfcheck::kit::*;
        use crate::state::Tokens;
        let mut g = Game::new(&["Baker"]);
        let both = Tokens::MINUS_COIN | Tokens::MINUS_CARD;
        g.set_tokens(P0, 0, 0, both);
        g.run_steps(&[Step::Counter(Counter::Coins(0))]);
        g.run_steps(&[Step::Draw { player: P0, left: 0, kind: Drawing::Cards }]);
        assert_eq!(g.tokens(P0).2, both);
    }

    /// Later cards rely on these two.
    #[test]
    fn the_journey_token_turns_back_and_coffers_leave_one_for_one() {
        use super::{Counter, Step};
        use crate::selfcheck::kit::*;
        use crate::state::Tokens;
        let mut g = Game::new(&["Baker"]);
        g.set_tokens(P0, 5, 0, 0);
        let flip = Step::Counter(Counter::FlipJourney(P0));
        g.run_steps(&[flip]);
        assert_eq!(g.tokens(P0).2, Tokens::JOURNEY_DOWN);
        g.run_steps(&[flip]);
        assert_eq!(g.tokens(P0).2, 0);
        g.run_steps(&[Step::Counter(Counter::RemoveCoffers(P0, 2))]);
        assert_eq!((g.tokens(P0).0, g.coins()), (3, 0));
    }

    use super::{ExtraTurn, ExtraTurns, NotTaken, Player, ThisTurn, Turn, TurnKind};
    use std::collections::{BTreeSet, HashSet, VecDeque};

    const N: u8 = 0;
    const O: u8 = 1;
    const P: u8 = 2;

    /// A turn of the model: its player and its kind (`N`, `O` or `P`).
    type T = (u8, u8);

    fn kind(k: TurnKind) -> u8 {
        match k {
            TurnKind::Normal => N,
            TurnKind::Outpost => O,
            TurnKind::Possessed => P,
        }
    }

    fn turn_kind(k: u8) -> TurnKind {
        [TurnKind::Normal, TurnKind::Outpost, TurnKind::Possessed][k as usize]
    }

    /// A point between two turns: the last two turns (`None` before the game has had them), the
    /// waiting extra turns in the engine's order, and the player of the last normal turn.
    #[derive(Clone, PartialEq, Eq, Hash)]
    struct Between {
        before: Option<T>,
        prev: Option<T>,
        waiting: Vec<T>,
        last_normal: Option<u8>,
    }

    /// What the engine does at a point between turns.
    struct Next {
        /// The extra turn `ExtraTurns::take` takes, if any.
        taken: Option<T>,
        /// The turn that starts: that extra turn, or the next normal turn.
        turn: T,
        not_taken: NotTaken,
        queue: ExtraTurns,
    }

    impl Between {
        fn start() -> Between {
            Between { before: None, prev: None, waiting: Vec::new(), last_normal: None }
        }

        fn prev_turn(&self) -> Turn {
            let Some((p, k)) = self.prev else { return Turn::default() };
            let previous_was_mine = self.before.is_some_and(|b| b.0 == p);
            Turn { player: Player(p), kind: turn_kind(k), number: 2, previous_was_mine, ..Turn::default() }
        }

        fn next(&self) -> Next {
            let mut queue = ExtraTurns::default();
            for &(p, k) in &self.waiting {
                queue.queue.push(ExtraTurn { player: Player(p), kind: turn_kind(k) });
            }
            let (taken, not_taken) = queue.take(&self.prev_turn());
            let taken = taken.map(|(p, k)| (p.0, kind(k)));
            let turn = taken.unwrap_or((self.last_normal.map_or(0, |p| 1 - p), N));
            Next { taken, turn, not_taken, queue }
        }

        /// The point after the next turn, in which its player plays Outpost (any number of
        /// times) or not, and Possession (any number of times) or not.
        fn after(&self, outpost: bool, possessed: bool) -> (Between, u8) {
            let Next { turn, mut queue, .. } = self.next();
            queue.this_turn = ThisTurn { outpost, possessed };
            queue.end_turn(Player(turn.0));
            let waiting = queue.queue.as_slice().iter().map(|e| (e.player.0, kind(e.kind))).collect();
            let last_normal = if turn.1 == N { Some(turn.0) } else { self.last_normal };
            (Between { before: self.prev, prev: Some(turn), waiting, last_normal }, queue.dropped)
        }
    }

    /// Whether the 2023 errata let turn `t` follow `before` and `prev` (Japanese Dominion wiki,
    /// pages for Possession and on the 2023 errata about extra turns): an Outpost turn not as its
    /// player's third turn in a row, a possessed turn not as its player's second extra turn in a
    /// row.
    fn allowed(before: Option<T>, prev: Option<T>, t: T) -> bool {
        let mine = |x: Option<T>| x.is_some_and(|x| x.0 == t.0);
        match t.1 {
            O => !(mine(prev) && mine(before)),
            P => !(mine(prev) && prev.is_some_and(|p| p.1 != N)),
            _ => true,
        }
    }

    /// The pages' rule for the waiting turns: those of the player who had the turn before go
    /// first, that player choosing among them, then the other player's; a turn the errata do not
    /// allow resolves to nothing. Each turn that may come next (`None` when none does), with the
    /// turns still waiting after it, one per choice.
    fn page_next(before: Option<T>, prev: Option<T>, waiting: &[T]) -> BTreeSet<(Option<T>, Vec<T>)> {
        let mut next = BTreeSet::new();
        let mut open = vec![waiting.to_vec()];
        while let Some(pool) = open.pop() {
            let mover = prev.map_or(0, |p| p.0);
            let mine: Vec<T> = pool.iter().copied().filter(|t| t.0 == mover).collect();
            let first = if mine.is_empty() { pool.clone() } else { mine };
            if first.is_empty() {
                next.insert((None, Vec::new()));
            }
            for t in first {
                let mut rest = pool.clone();
                rest.remove(rest.iter().position(|&u| u == t).expect("in the pool"));
                if allowed(before, prev, t) {
                    next.insert((Some(t), rest));
                } else {
                    open.push(rest);
                }
            }
        }
        next
    }

    /// Q-0011 under the 2023 errata, two players, Outpost and Possession. The engine's queue and
    /// the pages' rule run side by side with the same plays: each turn plays Outpost 0, 1 or 2
    /// times (the pages' rule reserving a turn per play, the engine one) and Possession or not;
    /// the pages' rule follows every order its player could choose. At every step of every path
    /// every choice takes the turn the engine takes. The queue never holds more than 3 entries.
    /// (The order reserved, the user's answer to Q-0011, does take other turns: the game test
    /// `an_outpost_turn_that_would_be_a_third_in_a_row_lapses_before_the_possessed_turn`.)
    #[test]
    fn the_queue_takes_the_turn_the_page_s_rule_takes() {
        let start = (Between::start(), Vec::new());
        let (mut seen, mut open) = (HashSet::from([start.clone()]), VecDeque::from([start]));
        let (mut joint, mut choices, mut not_taken, mut longest) = (0, 0, [0; 2], 0);
        while let Some((b, pool)) = open.pop_front() {
            joint += 1;
            let next = b.next();
            for (n, x) in not_taken.iter_mut().zip(next.not_taken) {
                *n += x as usize;
            }
            longest = longest.max(b.waiting.len());
            for (taken, rest) in page_next(b.before, b.prev, &pool) {
                choices += 1;
                assert_eq!(taken, next.taken, "waiting {:?} after {:?}, {:?}", b.waiting, b.before, b.prev);
                for outposts in 0..=2 {
                    for possessed in [false, true] {
                        let (a, dropped) = b.after(outposts > 0, possessed);
                        assert_eq!(dropped, 0, "the queue overflowed");
                        let mut pool = rest.clone();
                        pool.extend(std::iter::repeat_n((next.turn.0, O), outposts));
                        pool.extend(possessed.then_some((1 - next.turn.0, P)));
                        pool.sort();
                        if seen.insert((a.clone(), pool.clone())) {
                            open.push_back((a, pool));
                        }
                    }
                }
            }
        }
        println!(
            "extra turn model: joint_points={joint} page_choices={choices} \
             outpost_not_taken={} possessed_not_taken={} longest_queue={longest}",
            not_taken[0], not_taken[1]
        );
        assert_eq!(longest, 3);
        assert!(
            choices > joint && not_taken[0] > 0 && not_taken[1] > 0,
            "the search reaches the cases the rules split on"
        );
    }

    /// Every point between turns the engine reaches in the model above.
    fn reachable() -> Vec<Between> {
        let (mut seen, mut open, mut all) = (HashSet::new(), VecDeque::from([Between::start()]), Vec::new());
        while let Some(b) = open.pop_front() {
            for outpost in [false, true] {
                for possessed in [false, true] {
                    let (a, _) = b.after(outpost, possessed);
                    if seen.insert(a.clone()) {
                        open.push_back(a);
                    }
                }
            }
            all.push(b);
        }
        all
    }

    /// Outpost's 2023 limit (the player's third turn in a row) is checked when its turn would be
    /// taken. With two players, Outpost and Possession, an Outpost turn is taken, and taken as
    /// the very next turn, exactly when the turn before the one that played Outpost was another
    /// player's: the condition Seaside2nd p.5 checked on play, which the card still uses to keep
    /// itself in play. Otherwise it leaves the queue untaken at once. So the turn after the
    /// player's own Outpost turn or own possessed turn gives no Outpost turn, and a possessed turn
    /// does. The Possession page's footnote, which forbids two extra turns in a row for Outpost
    /// too, would refuse that last case.
    #[test]
    fn an_outpost_turn_is_taken_exactly_when_the_turn_before_the_play_was_another_player_s() {
        let (mut taken, mut refused, mut after_own_extra, mut in_a_possessed_turn) = (0, 0, 0, 0);
        for b in reachable() {
            let turn = b.next().turn;
            let other_before = b.prev.is_none_or(|p| p.0 != turn.0);
            for possessed in [false, true] {
                let (a, _) = b.after(true, possessed);
                let next = a.next();
                assert_eq!(next.taken == Some((turn.0, O)), other_before, "{:?} then {turn:?}", b.prev);
                assert!(!next
                    .queue
                    .queue
                    .as_slice()
                    .iter()
                    .any(|e| e.player.0 == turn.0 && e.kind == TurnKind::Outpost));
                if other_before {
                    taken += 1;
                    in_a_possessed_turn += usize::from(turn.1 == P);
                } else {
                    refused += 1;
                    after_own_extra += usize::from(b.prev.is_some_and(|p| p.1 != N));
                }
            }
        }
        println!("outpost model: taken={taken} refused={refused} after_own_extra_turn={after_own_extra} in_a_possessed_turn={in_a_possessed_turn}");
        assert!(after_own_extra > 0 && in_a_possessed_turn > 0);
    }

    /// The full-queue branch, which no point of the model reaches: a turn that does not fit is
    /// counted in `dropped`.
    #[test]
    fn a_full_queue_counts_the_turn_dropped() {
        let (p0, p1) = (Player::P0, Player::P1);
        let mut e = ExtraTurns::default();
        for (player, kind) in
            [(p0, TurnKind::Outpost), (p1, TurnKind::Possessed), (p1, TurnKind::Outpost), (p0, TurnKind::Outpost)]
        {
            e.queue.push(ExtraTurn { player, kind });
        }
        e.this_turn = ThisTurn { outpost: true, possessed: true };
        e.end_turn(p0);
        assert_eq!((e.dropped, e.queue.len()), (2, 4));
    }

    /// The limits on their own. After P1's possessed turn, P1's next possessed turn leaves the
    /// queue untaken and P0's behind it is taken; after P0's normal turn, P1's is taken. After
    /// P0's normal turn and P0's Outpost turn, P0's next Outpost turn is not taken and P1's
    /// possessed turn is.
    #[test]
    fn the_queue_leaves_untaken_the_turns_the_errata_do_not_allow() {
        let (p0, p1) = (Player::P0, Player::P1);
        let push = |e: &mut ExtraTurns, turns: &[(Player, TurnKind)]| {
            for &(player, kind) in turns {
                e.queue.push(ExtraTurn { player, kind });
            }
        };
        let mut e = ExtraTurns::default();
        push(&mut e, &[(p1, TurnKind::Possessed), (p0, TurnKind::Possessed)]);
        let possessed = Turn { player: p1, kind: TurnKind::Possessed, number: 2, ..Turn::default() };
        assert_eq!(e.take(&possessed), (Some((p0, TurnKind::Possessed)), [0, 1]));
        push(&mut e, &[(p1, TurnKind::Possessed)]);
        let normal = Turn { player: p0, number: 3, ..Turn::default() };
        assert_eq!(e.take(&normal), (Some((p1, TurnKind::Possessed)), [0, 0]));
        push(&mut e, &[(p1, TurnKind::Possessed), (p0, TurnKind::Outpost)]);
        let outpost =
            Turn { player: p0, kind: TurnKind::Outpost, number: 2, previous_was_mine: true, ..Turn::default() };
        assert_eq!(e.take(&outpost), (Some((p1, TurnKind::Possessed)), [1, 0]));
    }
}

/// The turn and game end, checked against the rulebook; and every decision this engine can
/// reach, with its legal list, a refused choice, and each legal choice accepted.
#[cfg(test)]
mod rules {
    use super::*;
    use crate::ids::CardId;
    use crate::selfcheck::Capped;
    use crate::setup::Kingdom;
    use crate::state::Rules;

    const P0: Player = Player::P0;
    const P1: Player = Player::P1;

    /// Steps a test takes to reach a decision before it fails instead of running on.
    const STEP_CAP: usize = 50;

    struct Game {
        s: State,
        rng: Capped,
    }

    impl Game {
        fn new(piles: &[&str], rules: Rules) -> Game {
            let mut rng = Capped::test(17);
            let s = Kingdom::from_names(piles, &[]).expect("runs").start(rules, &mut rng).expect("setup");
            Game { s, rng }
        }

        fn slot(&self, c: CardId) -> Slot {
            self.s.slot_of(c).expect("in the game")
        }

        fn mv(&mut self, p: Player, m: Move) {
            self.s.zones.apply(&self.s.kinds, p, p, m, &mut self.rng);
        }

        /// Test setup, not a game move: `p`'s hand becomes `cards`, taken from the Supply; the
        /// old hand goes to the trash.
        fn hand(&mut self, p: Player, cards: &[(CardId, u8)]) {
            for k in self.s.kinds.slots() {
                while self.s.count(Loc::Hand(p), k) > 0 {
                    self.mv(p, Move::Trash(k, Loc::Hand(p)));
                }
            }
            for &(c, n) in cards {
                for _ in 0..n {
                    self.mv(p, Move::Gain(self.slot(c), GainTo::Hand));
                }
            }
        }

        /// Test setup: the turn in progress goes back to its Action decision, as if it had
        /// started with the hand `hand` set. The phase decision on top gives way to the Action
        /// decision, and the loop runs to the next decision.
        fn action_phase(&mut self) {
            let player = self.s.turn.player;
            assert!(self.s.stack.pop().is_some_and(|f| f.asking(&self.s).is_some()));
            self.s.turn.phase = Phase::Action;
            self.s.stack.push(Frame::Engine(EngineFrame::ActionPhase(ActionPhase { player })));
            self.s.run(&mut self.rng);
        }

        /// Test setup: `n` cards of `c` leave the Supply for the trash.
        fn drain(&mut self, c: CardId, n: u8) {
            for _ in 0..n {
                self.mv(P0, Move::Trash(self.slot(c), Loc::Supply));
            }
        }

        fn step(&mut self, c: Choice) {
            self.s.step(c, &mut self.rng).unwrap_or_else(|e| panic!("{c:?}: {e:?}"));
        }

        fn card(&self, c: CardId) -> Choice {
            Choice::Card(c)
        }

        fn phase(&self) -> Option<(Player, Phase, u8)> {
            let d = self.s.decision()?;
            match d.kind.asker {
                Asker::Turn(ph) => Some((d.subject, ph, d.kind.step)),
                Asker::Card(_) => None,
            }
        }

        /// Answers Stop until `p` faces the decision of `phase`, for at most `STEP_CAP` steps.
        fn until(&mut self, p: Player, phase: Phase) {
            for _ in 0..STEP_CAP {
                if self.phase() == Some((p, phase, 0)) {
                    return;
                }
                self.step(Choice::Stop);
            }
            panic!("{p:?} did not face the {phase:?} decision within {STEP_CAP} steps");
        }

        fn counters(&self) -> (u8, u8, u16) {
            (self.s.turn.actions, self.s.turn.buys, self.s.turn.coins)
        }
    }

    /// Dominion2nd p.4, p.5, p.7: one Action to start; +Actions, +Buys and +coins add to the
    /// turn's counters; playing an Action uses one; a Treasure adds its coins; a buy uses a Buy
    /// and its cost. The next turn starts fresh (p.5).
    #[test]
    fn actions_buys_and_coins_over_a_turn() {
        let mut g = Game::new(&["Village", "Festival", "Market"], Rules::default());
        g.hand(P0, &[(id::VILLAGE, 1), (id::FESTIVAL, 1), (id::MARKET, 1), (id::SILVER, 1), (id::COPPER, 1)]);
        g.action_phase();
        assert_eq!(g.phase(), Some((P0, Phase::Action, 0)));
        assert_eq!(g.counters(), (1, 1, 0));
        g.step(g.card(id::VILLAGE));
        assert_eq!(g.counters(), (2, 1, 0), "Village gives two Actions, and playing it used one");
        g.step(g.card(id::FESTIVAL));
        assert_eq!(g.counters(), (3, 2, 2), "Festival gives two Actions, a Buy and two coins");
        g.step(g.card(id::MARKET));
        assert_eq!(g.counters(), (3, 3, 3), "Market gives an Action, a Buy and a coin");
        assert_eq!(g.s.played_this_turn(g.slot(id::MARKET)), 1);
        g.until(P0, Phase::Treasure);
        g.step(g.card(id::SILVER));
        assert_eq!(g.counters().2, 5, "Silver: 2 coins");
        g.step(g.card(id::COPPER));
        assert_eq!(g.counters().2, 6, "Copper: 1 coin");
        g.until(P0, Phase::Buy);
        g.step(g.card(id::SILVER));
        assert_eq!(g.counters(), (3, 2, 3), "a Silver costs 3 and a Buy");
        g.step(g.card(id::VILLAGE));
        assert_eq!(g.counters(), (3, 1, 0));
        assert!(g.s.turn.bought);
        g.until(P1, Phase::Treasure);
        assert_eq!((g.s.turn.player, g.counters()), (P1, (1, 1, 0)), "the next turn starts fresh");
    }

    /// Dominion2nd p.5: in Clean-up every card in play and in hand goes to the discard pile, and
    /// 5 are drawn; with fewer in the deck, the discard pile is shuffled under it first.
    #[test]
    fn cleanup_discards_hand_and_play_and_draws_five() {
        let mut g = Game::new(&["Smithy"], Rules::default());
        g.hand(P0, &[(id::SMITHY, 1), (id::COPPER, 2), (id::ESTATE, 1)]);
        g.action_phase();
        g.step(g.card(id::SMITHY));
        g.until(P0, Phase::Buy);
        let before = g.s.zones.owned(P0);
        let (hand, play) = (g.s.size(Loc::Hand(P0)), g.s.size(Loc::InPlay(P0)));
        let (deck, discard) = (g.s.size(Loc::Deck(P0)), g.s.size(Loc::Discard(P0)));
        assert_eq!((hand, play, deck, discard), (6, 1, 2, 0), "Smithy drew 3 of the 5 left");
        g.step(Choice::Stop);
        assert_eq!(g.s.turn.player, P1);
        assert_eq!([Loc::Hand(P0), Loc::InPlay(P0)].map(|at| g.s.size(at)), [5, 0]);
        assert_eq!(g.s.size(Loc::Deck(P0)) + g.s.size(Loc::Discard(P0)), 2 + 7 - 5);
        assert_eq!(g.s.zones.owned(P0), before, "nothing gained or lost");
        assert_eq!(g.s.size(Loc::Deck(P0)), 4, "the 2 left, then 5 of the shuffled 7 beneath: 9 - 5");
        assert_eq!(g.s.size(Loc::Discard(P0)), 0);
    }

    /// Dominion2nd p.4, p.6: play stops once the turn that took the last Province is over, not
    /// when the pile runs out; more points wins.
    #[test]
    fn the_game_ends_after_the_turn_that_empties_the_provinces() {
        let mut g = Game::new(&["Market"], Rules::default());
        g.drain(id::PROVINCE, 7);
        g.hand(P0, &[(id::MARKET, 1), (id::GOLD, 4)]);
        g.action_phase();
        g.step(g.card(id::MARKET));
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(TreasureAnswer::PLAY_ALL_MODE));
        g.until(P0, Phase::Buy);
        g.step(g.card(id::PROVINCE));
        assert_eq!(g.s.count(Loc::Supply, g.slot(id::PROVINCE)), 0);
        assert_eq!(g.phase(), Some((P0, Phase::Buy, 0)), "the turn goes on with a Buy left");
        g.step(Choice::Stop);
        let r = g.s.status().over().expect("over once the turn is over");
        assert_eq!((r.vp, r.winner, r.turns), ([9, 3], Some(P0), 1));
    }

    /// Dominion2nd p.6: three empty Supply piles of any kind finish the game once the turn is
    /// over; two do not.
    #[test]
    fn three_empty_supply_piles_end_the_game_and_two_do_not() {
        let mut g = Game::new(&["Village"], Rules::default());
        g.drain(id::CURSE, 10);
        g.drain(id::ESTATE, 8);
        g.drain(id::VILLAGE, 9);
        assert_eq!(g.s.empty_supply_piles(), 2);
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        assert!(g.s.decision().is_some(), "two empty piles: the game goes on");
        g.mv(P1, Move::Gain(g.slot(id::GOLD), GainTo::Hand));
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(TreasureAnswer::PLAY_ALL_MODE));
        g.until(P1, Phase::Buy);
        g.step(g.card(id::VILLAGE));
        assert_eq!(g.s.empty_supply_piles(), 3);
        let r = g.s.status().over().expect("no Buy left, so the turn ended, and the game with it");
        assert_eq!((r.vp, r.winner, r.turns), ([3, 3], None, 2), "a tie on points and turns is shared");
    }

    /// Dominion2nd p.6: points of every card a player has, wherever it is; the most points
    /// win; on a tie the player with fewer turns wins; with equal turns the win is shared.
    #[test]
    fn scoring_and_the_tie_rule() {
        let mut g = Game::new(&["Village"], Rules::default());
        let gain = |g: &mut Game, p, c, to| g.mv(p, Move::Gain(g.slot(c), to));
        gain(&mut g, P0, id::PROVINCE, GainTo::Discard);
        gain(&mut g, P0, id::DUCHY, GainTo::Hand);
        gain(&mut g, P1, id::PROVINCE, GainTo::DeckTop);
        gain(&mut g, P1, id::CURSE, GainTo::Discard);
        let r = score(&g.s);
        assert_eq!((r.vp, r.winner), ([3 + 6 + 3, 3 + 6 - 1], Some(P0)));
        gain(&mut g, P1, id::DUCHY, GainTo::Hand);
        gain(&mut g, P1, id::ESTATE, GainTo::Discard);
        g.s.tokens[0].normal_turns = 2;
        g.s.tokens[1].normal_turns = 1;
        assert_eq!(score(&g.s).vp, [12, 12]);
        assert_eq!(score(&g.s).winner, Some(P1), "tied: fewer turns wins");
        g.s.tokens[1].normal_turns = 2;
        assert_eq!(score(&g.s).winner, None, "tied with equal turns: shared");
        g.s.tokens[0].vp = 1;
        assert_eq!(score(&g.s).winner, Some(P0), "victory tokens count");
    }

    /// Q-0006 (the user's decision): "play all" plays every Treasure in hand marked safe and
    /// leaves the rest. Cursed Gold, which Pooka's kingdom puts in each starting deck, is marked
    /// unsafe.
    #[test]
    fn play_all_plays_exactly_the_treasures_marked_safe() {
        let mut g = Game::new(&["Pooka"], Rules::default());
        g.s.zones.set_supply(g.slot(id::CURSED_GOLD), 1); // for `hand` to give out
        g.hand(P0, &[(id::COPPER, 2), (id::SILVER, 1), (id::GOLD, 1), (id::CURSED_GOLD, 1), (id::ESTATE, 1)]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(TreasureAnswer::PLAY_ALL_MODE));
        assert_eq!(g.counters().2, 7);
        let cursed = g.slot(id::CURSED_GOLD);
        assert_eq!(g.s.size(Loc::Hand(P0)), 2);
        assert_eq!(g.s.count(Loc::Hand(P0), cursed), 1);
        assert_eq!(g.s.legal().as_slice(), [Choice::Stop, Choice::Card(id::CURSED_GOLD)], "no play-all left");
        assert_eq!(g.s.played_this_turn(g.slot(id::COPPER)), 2);
    }

    /// "Play all" stops when its play does not happen. Every in-play record is held busy by hand
    /// (more than any pinned bound allows; the first review of pull request 17 built it), so no
    /// Silver can enter play: `step` returns at the Treasure decision with the hand as it was,
    /// instead of pushing "play all" again without end.
    #[test]
    fn play_all_stops_when_no_in_play_record_is_free() {
        let mut g = Game::new(&["Village"], Rules::default());
        g.hand(P0, &[(id::SILVER, 5)]);
        let (copper, silver) = (g.slot(id::COPPER), g.slot(id::SILVER));
        for i in 0..crate::zones::IN_PLAY_CAP {
            let k = if g.s.count(Loc::Supply, copper) > 0 {
                copper
            } else {
                g.s.kinds.slots().nth(i % 3 + 4).expect("a Victory or Curse pile")
            };
            g.s.zones.set_supply(k, g.s.count(Loc::Supply, k).max(1));
            g.mv(P0, Move::Gain(k, GainTo::Hand));
            let busy = g.s.zones.enter_play(&g.s.kinds, P0, k, Loc::Hand(P0), crate::state::HostSet::EMPTY, &mut g.rng);
            assert!(busy.is_some(), "a free record");
        }
        g.action_phase();
        assert_eq!(g.phase(), Some((P0, Phase::Treasure, 0)));
        g.step(Choice::Mode(TreasureAnswer::PLAY_ALL_MODE));
        assert_eq!(g.phase(), Some((P0, Phase::Treasure, 0)), "step returned");
        assert_eq!((g.s.count(Loc::Hand(P0), silver), g.counters().2), (5, 0), "no Silver played");
    }

    /// Steps `c` on a copy and expects a refusal that leaves the state as it was.
    fn refused(g: &Game, c: Choice) {
        let (mut s, mut rng) = (g.s, g.rng);
        assert_eq!(s.step(c, &mut rng), Err(Illegal::NotOffered(c)), "{c:?}");
        assert_eq!(s, g.s, "{c:?} changed the state");
    }

    /// Steps each choice on a copy and expects it accepted.
    fn accepted(g: &Game, legal: &[Choice]) {
        for &c in legal {
            let (mut s, mut rng) = (g.s, g.rng);
            assert_eq!(s.step(c, &mut rng), Ok(()), "{c:?}");
        }
    }

    /// Acceptance 6, the Action decision: Stop and each Action kind in hand while an Action is
    /// left (Dominion2nd p.4). Treasures, Victory cards, cards not in hand, cards not in the
    /// game and modes are refused.
    #[test]
    fn the_action_decision() {
        let mut g = Game::new(&["Village", "Smithy", "Market"], Rules::default());
        g.hand(P0, &[(id::SMITHY, 1), (id::VILLAGE, 1), (id::COPPER, 2), (id::ESTATE, 1)]);
        g.action_phase();
        let legal = [Choice::Stop, g.card(id::VILLAGE), g.card(id::SMITHY)];
        assert_eq!(g.s.legal().as_slice(), legal);
        for c in [g.card(id::COPPER), g.card(id::ESTATE), g.card(id::MARKET), g.card(id::FESTIVAL), Choice::Mode(0)] {
            refused(&g, c);
        }
        accepted(&g, &legal);
        g.step(g.card(id::SMITHY));
        let mut off = Game::new(&["Village", "Smithy", "Market"], Rules { auto_single: false });
        off.hand(P0, &[(id::SMITHY, 1), (id::COPPER, 4)]);
        off.action_phase();
        off.step(off.card(id::SMITHY));
        assert_eq!(off.s.turn.actions, 0);
        assert_eq!(off.phase(), Some((P0, Phase::Action, 0)), "auto_single off: a one-choice decision is returned");
        assert_eq!(off.s.legal().as_slice(), [Choice::Stop], "no Action left: Stop only");
        refused(&off, off.card(id::VILLAGE));
        assert_eq!(g.phase(), Some((P0, Phase::Treasure, 0)), "auto_single on: the engine took that Stop");
    }

    /// Acceptance 6, the Treasure decision: Stop, "play all" while a safe Treasure is in hand,
    /// and each Treasure kind in hand (Dominion2nd p.5, Q-0006).
    #[test]
    fn the_treasure_decision() {
        let mut g = Game::new(&["Village"], Rules::default());
        g.hand(P0, &[(id::COPPER, 2), (id::SILVER, 1), (id::ESTATE, 1), (id::VILLAGE, 1)]);
        g.action_phase();
        g.until(P0, Phase::Action);
        g.step(Choice::Stop);
        let all = Choice::Mode(TreasureAnswer::PLAY_ALL_MODE);
        let legal = [Choice::Stop, all, g.card(id::COPPER), g.card(id::SILVER)];
        assert_eq!(g.phase(), Some((P0, Phase::Treasure, 0)));
        assert_eq!(g.s.legal().as_slice(), legal);
        for c in [g.card(id::ESTATE), g.card(id::VILLAGE), g.card(id::GOLD), Choice::Mode(1), Choice::Mode(7)] {
            refused(&g, c);
        }
        accepted(&g, &legal);
    }

    /// Acceptance 6, the Buy decision: Stop and each Supply kind with a card left whose cost the
    /// coins cover, while a Buy is left (Dominion2nd p.5).
    #[test]
    fn the_buy_decision() {
        let mut g = Game::new(&["Village", "Market"], Rules::default());
        g.drain(id::VILLAGE, 10);
        g.hand(P0, &[(id::SILVER, 1), (id::COPPER, 1)]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(TreasureAnswer::PLAY_ALL_MODE));
        g.until(P0, Phase::Buy);
        let legal: Vec<Choice> = [Choice::Stop]
            .into_iter()
            .chain([id::COPPER, id::SILVER, id::ESTATE, id::CURSE].map(Choice::Card))
            .collect();
        assert_eq!(g.s.legal().as_slice(), legal);
        for c in [g.card(id::GOLD), g.card(id::MARKET), g.card(id::VILLAGE), g.card(id::SMITHY), Choice::Mode(0)] {
            refused(&g, c);
        }
        accepted(&g, &legal);
        g.step(g.card(id::SILVER));
        assert_eq!(g.phase(), Some((P1, Phase::Treasure, 0)), "no Buy left: the engine took Stop");
    }

    /// Dominion2nd p.5: Actions, Buys and coins left unused are gone when the turn ends. P0
    /// ends with 2 Actions, 3 Buys and at least 10 coins unspent (Market's draw may add a
    /// Treasure); P1's turn starts at 1, 1 and 0.
    #[test]
    fn unused_actions_buys_and_coins_are_gone_at_the_next_turn() {
        let mut g = Game::new(&["Festival", "Market"], Rules::default());
        g.hand(P0, &[(id::FESTIVAL, 1), (id::MARKET, 1), (id::GOLD, 2), (id::COPPER, 1)]);
        g.action_phase();
        g.step(g.card(id::FESTIVAL));
        g.step(g.card(id::MARKET));
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(TreasureAnswer::PLAY_ALL_MODE));
        g.until(P0, Phase::Buy);
        let (actions, buys, coins) = g.counters();
        assert_eq!((actions, buys), (2, 3));
        assert!(coins >= 10, "{coins}");
        g.step(Choice::Stop);
        g.until(P1, Phase::Treasure);
        assert_eq!(g.counters(), (1, 1, 0), "P1 starts with one Action, one Buy and no coins");
    }

    /// Dominion2nd p.5: coins and Buys left after a purchase are gone when the turn ends too. P0
    /// buys a Silver with 9 coins and 3 Buys, keeps 6 coins and 2 Buys unspent, and stops; P1's
    /// turn starts at 1, 1 and 0 (the second review of pull request 16, S1).
    #[test]
    fn coins_and_buys_left_after_a_purchase_are_gone_at_the_next_turn() {
        let mut g = Game::new(&["Festival", "Market"], Rules::default());
        g.hand(P0, &[(id::FESTIVAL, 1), (id::MARKET, 1), (id::GOLD, 3)]);
        g.action_phase();
        g.step(g.card(id::FESTIVAL));
        g.step(g.card(id::MARKET));
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(TreasureAnswer::PLAY_ALL_MODE));
        g.until(P0, Phase::Buy);
        let coins = g.counters().2;
        assert!(coins >= 9, "{coins}");
        g.step(g.card(id::SILVER));
        assert_eq!((g.counters().1, g.counters().2), (2, coins - 3), "a purchase that leaves coins and Buys");
        assert_eq!(g.phase(), Some((P0, Phase::Buy, 0)));
        g.step(Choice::Stop);
        g.until(P1, Phase::Treasure);
        assert_eq!((g.s.turn.player, g.counters()), (P1, (1, 1, 0)));
    }

    /// Dominion2nd p.5, p.6: the game ends once the turn is over, so the turn that takes the last
    /// Province still draws its next hand in Clean-up and runs the end-of-turn window before the
    /// end check: the hand holds 5 cards, nothing is left in play, and no frame of the turn is
    /// left (the second review of pull request 16, S2).
    #[test]
    fn the_turn_that_ends_the_game_draws_its_next_hand_and_runs_the_end_of_turn_window_first() {
        let mut g = Game::new(&["Market"], Rules::default());
        g.drain(id::PROVINCE, 7);
        g.hand(P0, &[(id::GOLD, 4)]);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(TreasureAnswer::PLAY_ALL_MODE));
        g.until(P0, Phase::Buy);
        g.step(g.card(id::PROVINCE));
        assert!(g.s.status().over().is_some());
        assert_eq!([Loc::Hand(P0), Loc::InPlay(P0)].map(|at| g.s.size(at)), [5, 0], "the Clean-up draw ran");
        assert_eq!(g.s.stack.len(), 0, "the end-of-turn window and the turn's end ran: no frame is left");
    }

    /// A game in which every decision of both players has one legal choice: nothing in any hand,
    /// deck or discard pile, and the Copper and Curse piles empty, so no card can be bought. With
    /// `auto_single` the engine would take every decision itself and `step` would never return;
    /// after a turn that returned no decision, the first decision of the next turn is returned
    /// (turn-structure A1). Each `step` returns after two turns, and the game replays from the
    /// same state, chance source and choices to an equal state.
    #[test]
    fn a_game_of_forced_choices_returns_to_the_caller_and_replays() {
        let mut g = Game::new(&["Chapel"], Rules::default());
        g.drain(id::COPPER, 46);
        g.drain(id::CURSE, 10);
        for p in [P0, P1] {
            g.hand(p, &[]);
            while g.s.size(Loc::Deck(p)) > 0 {
                g.mv(p, Move::TrashFromDeck(0));
            }
        }
        assert_eq!(g.phase(), Some((P0, Phase::Treasure, 0)));
        let (start, rng) = (g.s, g.rng);
        let mut choices = Vec::new();
        for _ in 0..20 {
            let turn = g.s.turn.number;
            assert_eq!(g.s.legal().as_slice(), [Choice::Stop], "one legal choice");
            g.step(Choice::Stop);
            choices.push(Choice::Stop);
            assert_eq!(g.phase(), Some((P0, Phase::Action, 0)), "returned at P0's Action decision");
            assert!(g.s.turn.number <= turn + 2, "within two turns");
        }
        assert_eq!(g.s.turn.number, 41);
        let (mut again, mut again_rng) = (start, rng);
        for &c in &choices {
            again.step(c, &mut again_rng).expect("the recorded choice");
        }
        assert_eq!((again, again_rng), (g.s, g.rng));
    }

    /// Dominion2nd p.5: a card may be bought when the coins cover its cost. With 5 coins a
    /// 5-cost card is offered and a 6-cost one is not; with 4 the 5-cost card is not.
    #[test]
    fn a_card_is_bought_with_coins_equal_to_its_cost_and_not_one_less() {
        let buy_with = |hand: &[(CardId, u8)], coins: u16| {
            let mut g = Game::new(&["Market", "Smithy"], Rules::default());
            g.hand(P0, hand);
            g.action_phase();
            g.until(P0, Phase::Treasure);
            g.step(Choice::Mode(TreasureAnswer::PLAY_ALL_MODE));
            g.until(P0, Phase::Buy);
            assert_eq!(g.counters(), (1, 1, coins));
            g
        };
        let g = buy_with(&[(id::SILVER, 2), (id::COPPER, 1)], 5);
        let five = [id::COPPER, id::SILVER, id::ESTATE, id::DUCHY, id::CURSE, id::MARKET, id::SMITHY];
        let legal: Vec<Choice> = [Choice::Stop].into_iter().chain(five.map(Choice::Card)).collect();
        assert_eq!(g.s.legal().as_slice(), legal, "Duchy and Market cost exactly 5");
        refused(&g, g.card(id::GOLD));
        accepted(&g, &[g.card(id::MARKET), g.card(id::DUCHY)]);
        let g = buy_with(&[(id::SILVER, 2)], 4);
        let four = [id::COPPER, id::SILVER, id::ESTATE, id::CURSE, id::SMITHY];
        let legal: Vec<Choice> = [Choice::Stop].into_iter().chain(four.map(Choice::Card)).collect();
        assert_eq!(g.s.legal().as_slice(), legal, "Smithy costs exactly 4");
        for c in [id::MARKET, id::DUCHY] {
            refused(&g, g.card(c));
        }
    }

    /// Dominion2nd p.6: the game ends when the Province pile is empty, not before. A turn that
    /// leaves one Province does not end it; the turn that takes the last one does.
    #[test]
    fn one_province_left_goes_on_and_none_left_ends_the_game() {
        let mut g = Game::new(&["Market"], Rules::default());
        g.drain(id::PROVINCE, 6);
        let buy_province = |g: &mut Game, p: Player| {
            g.until(p, Phase::Treasure);
            g.hand(p, &[(id::GOLD, 3)]);
            g.step(Choice::Mode(TreasureAnswer::PLAY_ALL_MODE));
            g.until(p, Phase::Buy);
            g.step(g.card(id::PROVINCE));
        };
        buy_province(&mut g, P0);
        assert_eq!(g.s.count(Loc::Supply, g.slot(id::PROVINCE)), 1);
        assert_eq!(g.s.status().over(), None, "one Province left: the game goes on");
        assert_eq!(g.s.turn.player, P1);
        buy_province(&mut g, P1);
        assert_eq!(g.s.count(Loc::Supply, g.slot(id::PROVINCE)), 0);
        assert_eq!(g.s.status().over().map(|r| r.turns), Some(2), "no Province left: the game is over");
    }

    /// Dominion2nd p.6: every Supply pile counts toward the three empty piles, the base piles
    /// too. Copper, Curse and Estate run out, and the game ends with that turn.
    #[test]
    fn the_copper_pile_counts_among_the_three_empty_piles() {
        let mut g = Game::new(&["Village"], Rules::default());
        g.drain(id::COPPER, 46);
        g.drain(id::CURSE, 10);
        g.drain(id::ESTATE, 8);
        assert_eq!(g.s.empty_supply_piles(), 3);
        assert_eq!(g.phase(), Some((P0, Phase::Treasure, 0)));
        g.step(Choice::Stop);
        assert!(g.s.status().over().is_some(), "Copper, Curse and Estate empty: the game is over");
    }

    /// Turn-structure step 9: the Night decision is pushed only when a Night kind is in the
    /// game. With `auto_single` off every decision is returned, so after the Buy decision a game
    /// with a Night kind asks P0 for Night and a game without one goes on to P1's turn. Werewolf
    /// is not run by the loop, so these games are built without setup's check, and none is
    /// played.
    #[test]
    fn the_night_decision_appears_only_with_a_night_kind() {
        for (piles, next) in
            [(&[id::WEREWOLF][..], (P0, Phase::Night, 0)), (&[id::VILLAGE][..], (P1, Phase::Action, 0))]
        {
            let mut k = Kingdom::EMPTY;
            for &c in piles {
                k.add_pile(c, piles.len()).expect("room");
            }
            let mut rng = Capped::test(8);
            let s = k.build(Rules { auto_single: false }, &mut rng).expect("built");
            let mut g = Game { s, rng };
            g.until(P0, Phase::Buy);
            g.step(Choice::Stop);
            assert_eq!(g.phase(), Some(next), "{:?}", piles.iter().map(|c| c.name()).collect::<Vec<_>>());
        }
    }

    /// `Legal::write_mask` on each decision kind this engine reaches: over the whole action
    /// space the mask is 1 exactly at the legal choices, the answer path accepts exactly those
    /// indices and a refused one changes nothing, and nothing past the space is written.
    #[test]
    fn the_mask_matches_the_legal_list_and_the_answer_path() {
        let mut g = Game::new(&["Village", "Smithy", "Market"], Rules::default());
        g.hand(P0, &[(id::VILLAGE, 1), (id::SMITHY, 1), (id::SILVER, 1), (id::COPPER, 2)]);
        g.action_phase();
        let mut seen = Vec::new();
        for (choice, phase) in [
            (g.card(id::VILLAGE), Phase::Action),
            (Choice::Stop, Phase::Action),
            (Choice::Mode(TreasureAnswer::PLAY_ALL_MODE), Phase::Treasure),
            (Choice::Stop, Phase::Buy),
        ] {
            assert_eq!(g.phase(), Some((P0, phase, 0)));
            let legal = g.s.legal();
            let mut mask = vec![7u8; Choice::SPACE + 16];
            legal.write_mask(&mut mask);
            assert!(mask[Choice::SPACE..].iter().all(|&m| m == 7), "{phase:?}: written past the space");
            for i in 0..Choice::SPACE {
                let c = Choice::from_index(i as u16).expect("every index below SPACE decodes");
                assert_eq!(mask[i], legal.contains(c) as u8, "{phase:?} index {i} {c:?}");
                let (mut s, mut rng) = (g.s, g.rng);
                let answered = s.step(c, &mut rng);
                assert_eq!(answered.is_ok(), mask[i] == 1, "{phase:?} index {i} {c:?}: {answered:?}");
                if answered.is_err() {
                    assert_eq!(s, g.s, "{phase:?} index {i}: a refused choice changed the state");
                }
            }
            seen.push(phase);
            g.step(choice);
        }
        assert_eq!(seen, [Phase::Action, Phase::Action, Phase::Treasure, Phase::Buy]);
    }

    /// Turn-structure A1 with extra turns. A possessed or Outpost turn is a turn: when one
    /// returns no decision, the first decision of the next turn is returned even with one legal
    /// choice, to that turn's actor. P0 plays Possession; P1's possessed turn has no card and
    /// returns nothing; the first decision of P1's own turn comes back to P1 with Stop alone.
    #[test]
    fn a_turn_after_a_possessed_turn_that_returned_nothing_returns_its_first_decision() {
        let mut g = Game::new(&["Possession", "Village"], Rules::default());
        g.drain(id::COPPER, 46);
        g.drain(id::CURSE, 10);
        for p in [P0, P1] {
            g.hand(p, &[]);
            while g.s.size(Loc::Deck(p)) > 0 {
                g.mv(p, Move::TrashFromDeck(0));
            }
        }
        g.hand(P0, &[(id::VILLAGE, 1), (id::POSSESSION, 1)]);
        g.action_phase();
        g.step(g.card(id::VILLAGE));
        g.step(g.card(id::POSSESSION));
        let d = g.s.decision().expect("returned");
        assert_eq!((g.s.turn.number, g.s.turn.kind, d.actor, d.subject), (3, TurnKind::Normal, P1, P1));
        assert_eq!(g.s.legal().as_slice(), [Choice::Stop], "one legal choice, returned: turn 2 returned nothing");
        g.step(Choice::Stop);
        assert!(g.s.turn.number <= 5, "within two turns");
    }

    /// The same into a possessed turn: P0 plays Possession and Outpost; its Outpost turn holds
    /// three Estates and returns nothing; the first decision of P1's possessed turn comes back
    /// to P0, its actor, with Stop alone.
    #[test]
    fn a_possessed_turn_after_a_turn_that_returned_nothing_returns_its_first_decision_to_the_possessor() {
        let mut g = Game::new(&["Possession", "Outpost", "Village"], Rules::default());
        g.drain(id::COPPER, 46);
        g.drain(id::CURSE, 10);
        for p in [P0, P1] {
            g.hand(p, &[]);
            while g.s.size(Loc::Deck(p)) > 0 {
                g.mv(p, Move::TrashFromDeck(0));
            }
        }
        for _ in 0..3 {
            g.mv(P0, Move::Gain(g.slot(id::ESTATE), GainTo::DeckTop));
        }
        g.hand(P0, &[(id::VILLAGE, 1), (id::POSSESSION, 1), (id::OUTPOST, 1)]);
        g.action_phase();
        g.step(g.card(id::VILLAGE));
        g.step(g.card(id::POSSESSION));
        g.step(g.card(id::OUTPOST));
        let d = g.s.decision().expect("returned");
        assert_eq!((g.s.turn.number, g.s.turn.kind, d.actor, d.subject), (3, TurnKind::Possessed, P0, P1));
        assert_eq!(
            g.s.legal().as_slice(),
            [Choice::Stop],
            "one legal choice, returned: the Outpost turn returned nothing"
        );
    }

    /// The same with an Outpost turn: P0's Outpost turn holds no card and returns nothing; P1's
    /// turn after it returns its first decision with one legal choice.
    #[test]
    fn a_turn_after_an_outpost_turn_that_returned_nothing_returns_its_first_decision() {
        let mut g = Game::new(&["Outpost", "Village"], Rules::default());
        g.drain(id::COPPER, 46);
        g.drain(id::CURSE, 10);
        for p in [P0, P1] {
            g.hand(p, &[]);
            while g.s.size(Loc::Deck(p)) > 0 {
                g.mv(p, Move::TrashFromDeck(0));
            }
        }
        g.hand(P0, &[(id::OUTPOST, 1)]);
        g.action_phase();
        g.step(g.card(id::OUTPOST));
        let d = g.s.decision().expect("returned");
        assert_eq!((g.s.turn.number, d.actor), (3, P1), "the Outpost turn, turn 2, returned nothing");
        assert_eq!(g.s.legal().as_slice(), [Choice::Stop]);
    }

    /// Dominion-Alchemy-Rules p.5 and the 2023 errata: victory tokens a player gets stay with
    /// that player, in a possessed turn too; of the tokens the possessed player would get, only
    /// Debt goes to the possessor. The step alone, in P0's turn and then in P1's turn possessed
    /// by P0; Tomb's games are in `cards/empires/tomb.rs`.
    #[test]
    fn victory_tokens_of_a_possessed_turn_stay_with_the_possessed_player() {
        let mut g = Game::new(&["Possession"], Rules::default());
        let token = Step::Counter(Counter::VpTokens(P1, 2));
        run_step(token, &mut g.s, &mut Steps::new(), &mut g.rng);
        assert_eq!((g.s.tokens[0].vp, g.s.tokens[1].vp), (0, 2), "P0's turn: P1 keeps them");
        g.s.turn.kind = TurnKind::Possessed;
        (g.s.turn.player, g.s.turn.controller) = (P1, P0);
        run_step(token, &mut g.s, &mut Steps::new(), &mut g.rng);
        assert_eq!((g.s.tokens[0].vp, g.s.tokens[1].vp), (0, 4), "P1 possessed by P0: P1 keeps them");
    }

    /// The same to the end of a game: P0 plays Possession, and in P1's possessed turn a step gives
    /// P1 two victory tokens. After the turn P1 holds them, and they
    /// count for P1 when the game ends.
    #[test]
    fn victory_tokens_got_in_a_possessed_turn_count_for_the_possessed_player_at_the_end() {
        let mut g = Game::new(&["Possession", "Village"], Rules::default());
        g.hand(P0, &[(id::POSSESSION, 1)]);
        g.action_phase();
        g.step(g.card(id::POSSESSION));
        g.until(P1, Phase::Treasure);
        assert_eq!((g.s.turn.kind, g.s.decision().map(|d| d.actor)), (TurnKind::Possessed, Some(P0)));
        g.s.stack.push(step(Step::Counter(Counter::VpTokens(P1, 2))));
        g.s.run(&mut g.rng);
        g.drain(id::PROVINCE, 8);
        g.until(P1, Phase::Buy);
        g.step(Choice::Stop);
        let r = g.s.status().over().expect("no Province left: over at the end of the possessed turn");
        assert_eq!((g.s.tokens[0].vp, g.s.tokens[1].vp), (0, 2));
        assert_eq!(r.vp[1] - r.vp[0], 2, "the tokens count for P1, the Estates are equal");
    }

    /// The 2023 errata: what the possessed player would gain, the possessor gains, and the
    /// effect that asked for the gain learns that its player gained nothing (an effect that then
    /// reads the gained card, as Ironworks does, gets nothing). Outside a possessed turn the
    /// step reports the card it gained.
    #[test]
    fn a_gain_redirected_to_the_possessor_tells_the_effect_its_player_gained_nothing() {
        let mut g = Game::new(&["Possession"], Rules::default());
        let silver = g.slot(id::SILVER);
        let gain = Step::Gain { player: P1, card: silver, to: GainTo::Hand, own: true, bought: false };
        let own = run_step(gain, &mut g.s, &mut Steps::new(), &mut g.rng);
        assert_eq!(
            (own, g.s.count(Loc::Hand(P1), silver)),
            (Some(Outcome { moved: 1, card: Some(silver), by: By::gain(P1, false).put(Spot::Hand), play: None }), 1)
        );
        g.s.turn.kind = TurnKind::Possessed;
        (g.s.turn.player, g.s.turn.controller) = (P1, P0);
        let possessed = run_step(gain, &mut g.s, &mut Steps::new(), &mut g.rng);
        assert_eq!(possessed, Some(Outcome::default()), "P1 gained nothing");
        assert_eq!((g.s.count(Loc::Hand(P1), silver), g.s.count(Loc::Discard(P0), silver)), (1, 1));
    }

    /// `listens` with a real listener: a pending Caravan effect waits for the start of its
    /// owner's turn, so that timing listens and the bulk-move timings do not; with no such
    /// entry, the turn-start timing has no listener either.
    #[test]
    fn a_waiting_caravan_listens_at_the_start_of_a_turn_only() {
        let mut g = Game::new(&["Caravan"], Rules::default());
        assert!(!listens(&g.s, When::StartOfTurn));
        g.hand(P0, &[(id::CARAVAN, 1)]);
        g.action_phase();
        g.step(g.card(id::CARAVAN));
        assert!(listens(&g.s, When::StartOfTurn));
        assert!(!listens(&g.s, When::Discard) && !listens(&g.s, When::Trash));
    }

    /// An Action played from the Action decision always finds an in-play record. When every
    /// record is live, `enter_play` settles one that nothing pins; the records pinned are at
    /// most `pinned_bound` less the play that enters, and setup refuses a kingdom whose bound
    /// passes `IN_PLAY_CAP`. This kingdom holds four kinds that pin (Throne Room, Vassal,
    /// Caravan, Outpost), one record a copy: 41 of `IN_PLAY_CAP`. Here every record is live
    /// and none pinned, and the Village is played: in play, its Action used, out of the hand
    /// (Dominion2nd p.8: a played card goes into play).
    #[test]
    fn an_action_played_from_the_decision_always_finds_an_in_play_record() {
        let worst = [
            "Throne Room",
            "Vassal",
            "Caravan",
            "Outpost",
            "Merchant",
            "Moat",
            "Militia",
            "Sentry",
            "Poacher",
            "Market",
        ];
        let k = Kingdom::from_names(&worst, &[]).expect("runs");
        assert_eq!(k.pinned_bound(), 41);
        assert!(k.pinned_bound() < crate::zones::IN_PLAY_CAP);
        let mut g = Game::new(&["Village"], Rules::default());
        g.hand(P0, &[(id::VILLAGE, 1), (id::COPPER, 4)]);
        let silver = g.slot(id::SILVER);
        for i in 0..crate::zones::IN_PLAY_CAP {
            let k = if g.s.count(Loc::Supply, silver) > 0 {
                silver
            } else {
                g.s.kinds.slots().nth(i % 3 + 4).expect("a Victory or Curse pile")
            };
            g.s.zones.set_supply(k, g.s.count(Loc::Supply, k).max(1));
            g.mv(P0, Move::Gain(k, GainTo::Hand));
            let r = g.s.zones.enter_play(&g.s.kinds, P0, k, Loc::Hand(P0), crate::state::HostSet::EMPTY, &mut g.rng);
            g.s.zones.set_busy(r.expect("a free record"), false);
        }
        assert_eq!(g.s.zones.records(crate::state::HostSet::EMPTY), (crate::zones::IN_PLAY_CAP, 0));
        g.action_phase();
        g.step(g.card(id::VILLAGE));
        let village = g.slot(id::VILLAGE);
        assert_eq!((g.s.count(Loc::InPlay(P0), village), g.s.count(Loc::Hand(P0), village)), (1, 0));
        assert_eq!(g.s.turn.actions, 2, "one used, two given");
    }
}

/// Proofs by Kani of the extra-turn queue's own functions over every queue of up to four
/// entries, every pair of turns earned and every previous turn, reachable or not
/// (`docs/design/formal-verification.md`; the skill `verify-turn-sequence`). Queue entries are
/// Outpost and possessed turns: no code puts a normal turn in the queue.
#[cfg(kani)]
mod proofs {
    use super::*;

    fn any_player() -> Player {
        if kani::any() {
            Player::P0
        } else {
            Player::P1
        }
    }

    fn any_extra_turn() -> ExtraTurn {
        let kind = if kani::any() { TurnKind::Outpost } else { TurnKind::Possessed };
        ExtraTurn { player: any_player(), kind }
    }

    fn any_queue() -> ExtraTurns {
        let mut x = ExtraTurns::default();
        let n: u8 = kani::any();
        kani::assume(n <= 4);
        for _ in 0..n {
            x.queue.push(any_extra_turn());
        }
        x.this_turn = ThisTurn { outpost: kani::any(), possessed: kani::any() };
        x.dropped = kani::any();
        x
    }

    /// Every value of the fields of the previous turn that `take` reads.
    fn any_turn() -> Turn {
        let kind = match kani::any::<u8>() % 3 {
            0 => TurnKind::Normal,
            1 => TurnKind::Outpost,
            _ => TurnKind::Possessed,
        };
        Turn { player: any_player(), kind, number: kani::any(), previous_was_mine: kani::any(), ..Turn::default() }
    }

    /// The 2023 limits: the turn before is `who`'s, and the turn is an Outpost turn after two of
    /// `who`'s turns in a row, or a possessed turn after an extra turn of `who`'s. Rows are
    /// counted in the order turns are taken (Q-0017, option A), and a possessed turn is its
    /// possessed player's (Q-0018, option A).
    fn forbidden(prev: &Turn, who: Player, kind: TurnKind) -> bool {
        prev.number > 0
            && prev.player == who
            && match kind {
                TurnKind::Outpost => prev.previous_was_mine,
                TurnKind::Possessed => prev.kind != TurnKind::Normal,
                TurnKind::Normal => false,
            }
    }

    /// The turns earned this turn join the end of the queue, the Outpost turn first, while there
    /// is room; the waiting turns stay as they were; `dropped` rises by exactly the turns that
    /// did not fit; and nothing panics. `dropped` saturates at 255, so it starts below 254.
    #[kani::proof]
    #[kani::unwind(6)]
    fn end_turn_keeps_every_turn_earned_or_counts_it_dropped() {
        let mut x = any_queue();
        kani::assume(x.dropped < u8::MAX - 1);
        let before = x;
        let player = any_player();
        x.end_turn(player);
        let earned = [
            before.this_turn.outpost.then_some(ExtraTurn { player, kind: TurnKind::Outpost }),
            before.this_turn.possessed.then_some(ExtraTurn { player: player.other(), kind: TurnKind::Possessed }),
        ];
        let old = before.queue.as_slice();
        let new = x.queue.as_slice();
        assert!(new.len() <= 4, "never more than four waiting");
        assert!(new.len() >= old.len() && new[..old.len()] == *old, "the waiting turns stay, in order");
        let mut joined = old.len();
        let mut not_fitting = 0;
        for e in earned.into_iter().flatten() {
            if joined < 4 {
                assert!(new.get(joined) == Some(&e), "an earned turn joins the end, the Outpost turn first");
                joined += 1;
            } else {
                not_fitting += 1;
            }
        }
        assert!(new.len() == joined, "nothing else joins");
        assert!(x.dropped - before.dropped == not_fitting, "dropped counts exactly the turns that did not fit");
        assert!(x.this_turn == ThisTurn::default(), "the next turn starts with nothing earned");
    }

    /// `take` never hands out a normal turn or a turn the 2023 limits forbid, nor a turn that
    /// was not waiting; it offers every waiting turn of the previous turn's player before any of
    /// the other player's; what leaves the queue is, kind by kind, the turn taken and the turns
    /// counted as not taken, and only turns the limits forbid leave untaken; the rest keeps its
    /// order; with no turn taken the queue is empty; and nothing panics.
    #[kani::proof]
    #[kani::unwind(6)]
    fn take_hands_out_only_what_the_limits_allow() {
        let mut x = any_queue();
        let prev = any_turn();
        let before = x;
        let (next, not_taken) = x.take(&prev);
        let old = before.queue.as_slice();
        let new = x.queue.as_slice();
        match next {
            Some((who, kind)) => {
                assert!(kind != TurnKind::Normal, "a normal turn from the queue");
                assert!(!forbidden(&prev, who, kind), "a turn the 2023 limits forbid (readings of Q-0017, Q-0018)");
                assert!(old.contains(&ExtraTurn { player: who, kind }), "a turn that was not waiting");
                assert!(
                    who == prev.player || !new.iter().any(|e| e.player == prev.player),
                    "the other player's turn before the previous player's (reading of Q-0011)"
                );
            }
            None => assert!(new.is_empty(), "no turn taken while turns wait"),
        }
        for (i, kind) in [TurnKind::Outpost, TurnKind::Possessed].into_iter().enumerate() {
            let count = |q: &[ExtraTurn]| q.iter().filter(|e| e.kind == kind).count();
            let taken = usize::from(next.is_some_and(|(_, k)| k == kind));
            assert!(count(old) == count(new) + taken + not_taken[i] as usize, "what leaves is taken or counted");
            for who in [Player::P0, Player::P1] {
                let e = ExtraTurn { player: who, kind };
                let of = |q: &[ExtraTurn]| q.iter().filter(|&&f| f == e).count();
                let taken = usize::from(next == Some((who, kind)));
                assert!(
                    of(old) == of(new) + taken || forbidden(&prev, who, kind),
                    "a turn left untaken that was allowed (readings of Q-0017, Q-0018)"
                );
            }
        }
        let mut kept = 0;
        for e in old {
            if kept < new.len() && new[kept] == *e {
                kept += 1;
            }
        }
        assert!(kept == new.len(), "the turns left waiting keep their order");
    }
}

#[cfg(test)]
mod play_in_place {
    use super::{About, EngineFrame, Source, When};
    use crate::decision::Legal;
    use crate::frame::{Frame, Paused, Steps};
    use crate::selfcheck::kit::*;
    use crate::state::State;

    /// A window frame by timing, with the kind it is about and whether that play has a record.
    fn window(s: &State, f: Frame) -> Option<(When, CardId, bool)> {
        let Frame::Engine(EngineFrame::Window(w)) = f else { return None };
        match w.about {
            About::Play(r) => s.zones.find(r).map(|c| (w.when, s.id(c.card()), true)),
            About::InPlace(k) => Some((w.when, s.id(k), false)),
            About::Nothing | About::Moved(_) => None,
        }
    }

    /// Runs the loop frame by frame from P0's Action decision, as `State::run_with` does, giving
    /// `answers` in turn at the decisions, and records every window as it is reached, those that
    /// nothing listens to and that close at once included, until the next Action decision.
    /// `check` sees each window frame.
    fn windows(g: &mut Game, answers: &[Choice], mut check: impl FnMut(&State, Frame)) -> Vec<(When, CardId, bool)> {
        let (mut steps, mut answers, mut seen) = (Steps::new(), answers.iter(), Vec::new());
        loop {
            let top = g.s.stack.pop().expect("a frame");
            if let Some(w) = window(&g.s, top) {
                check(&g.s, top);
                seen.push(w);
            }
            if top.asking(&g.s).is_none() {
                top.proceed(&mut g.s, &mut steps, &mut g.rng);
            } else {
                let mut legal = Legal::EMPTY;
                top.legal(&g.s, &mut legal);
                if !legal.as_slice().is_empty() {
                    let Some(&c) = answers.next() else {
                        g.s.stack.push(top);
                        return seen;
                    };
                    top.answer(&mut g.s, &mut steps, c).expect("a legal answer");
                }
            }
            steps.flush(&mut g.s);
        }
    }

    /// Dominion-Adventures-Rules p.14 and the supplied Band of Misfits page: a card played where
    /// it lies is not in play, so after it resolves no `ActionResolved` window opens for it, and
    /// none for Band of Misfits before its own play ends. Its `Played` window names a play of the
    /// Supply card's kind with no record, so a "when you play" effect sees the Village (no card
    /// setup accepts has such an effect for an Action; Merchant's reads the same `Fired` for a
    /// Silver).
    #[test]
    fn the_inner_play_opens_its_played_window_only() {
        let mut g = Game::new(&["Band of Misfits", "Village", "Merchant"]);
        g.arrange(
            P0,
            &[id::BAND_OF_MISFITS, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
            &[id::COPPER; 6],
            &[],
            &[],
        );
        g.action_phase();
        let merchant = g.slot(id::MERCHANT);
        let mut plays = Vec::new();
        let seen = windows(&mut g, &[card(id::BAND_OF_MISFITS), card(id::VILLAGE)], |s, f| {
            if let Frame::Engine(EngineFrame::Window(w)) = f {
                if let Some(p) = w.fired(s, Source::Card(merchant), None).play {
                    plays.push((w.when, p.owner(), s.id(p.card()), p.in_play()));
                }
            }
        });
        let expected = vec![
            (When::Played, id::BAND_OF_MISFITS, true),
            (When::Played, id::VILLAGE, false),
            (When::ActionResolved, id::BAND_OF_MISFITS, true),
        ];
        assert_eq!(seen, expected);
        assert_eq!(plays[1], (When::Played, P0, id::VILLAGE, false), "the Fired of the inner play");
        assert_eq!((g.asks(), g.actions()), (Some((P0, Asker::Turn(Phase::Action), 0)), 2));
    }

    /// A play of a Supply card runs inside its host's own play, so it leaves the host's record
    /// busy until the host's last play resolves (the `pins(1)` row of Band of Misfits in setup
    /// assumes it). With today's cards: the first Band of Misfits plays the Supply Throne Room,
    /// which plays the second Band of Misfits from the hand twice. Nothing keeps the second one
    /// (the Supply Throne Room is not in play), so its record is busy only by this mark, and both
    /// live records must stay busy at each of its decisions, after an inner Village included.
    /// Settling happens when the record table is full, which no hand reaches, so only the mark itself and
    /// this count show it.
    #[test]
    fn an_inner_play_leaves_its_host_s_record_busy() {
        let mut g = Game::new(&["Band of Misfits", "Throne Room", "Village", "Workshop"]);
        let hand = [id::BAND_OF_MISFITS, id::BAND_OF_MISFITS, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        let records = |g: &Game| g.s.zones.records(g.s.pending.hosts());
        let asked = |g: &Game, by: CardId| assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(by)));
        g.step(card(id::BAND_OF_MISFITS));
        asked(&g, id::BAND_OF_MISFITS);
        assert_eq!(records(&g), (1, 1), "the first Band of Misfits's choice");
        g.step(card(id::THRONE_ROOM));
        asked(&g, id::THRONE_ROOM);
        assert_eq!(records(&g), (1, 1), "the Supply Throne Room's choice");
        g.step(card(id::BAND_OF_MISFITS));
        asked(&g, id::BAND_OF_MISFITS);
        assert_eq!(records(&g), (2, 2), "the second Band of Misfits's first choice");
        g.step(card(id::VILLAGE));
        asked(&g, id::BAND_OF_MISFITS);
        assert_eq!(records(&g), (2, 2), "its second choice, after an inner Village");
        g.step(card(id::WORKSHOP));
        asked(&g, id::WORKSHOP);
        assert_eq!(records(&g), (2, 2), "the inner Workshop's decision");
    }
}

/// The Boon deck's way of receiving a Boon, the step run here by itself, as a card's hook plans
/// it.
#[cfg(test)]
mod boon_tests {
    use super::Step;
    use crate::selfcheck::kit::*;
    use crate::view::{Entry, Watched};

    const NEXT: Step = Step::ReceiveBoon { player: P0, held: None };

    /// Twelve Boons: Druid's three, `deck`, `discard`, and the rest kept in front of P1.
    fn game(deck: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Druid"]);
        g.deal_boons([id::THE_EARTHS_GIFT, id::THE_SKYS_GIFT, id::THE_SUNS_GIFT]);
        g.arrange(P0, &[id::GOLD, id::ESTATE], &[id::COPPER; 12], &[], &[]);
        g.set_boons(deck, discard);
        g
    }

    /// Dominion-Nocturne-Rules p.3: the next Boon is turned over and received, then goes to the
    /// Boon discard pile. An empty deck is the discard pile shuffled, without the Boons kept in
    /// front of a player or beside Druid; both players see which Boon comes.
    #[test]
    fn the_deck_is_the_discard_pile_shuffled_and_nothing_else() {
        let discard = [id::THE_MOUNTAINS_GIFT, id::THE_SWAMPS_GIFT];
        let mut first = std::collections::BTreeSet::new();
        for seed in 0..40 {
            let mut g = game(&[id::THE_SEAS_GIFT], &discard);
            g.rng = crate::selfcheck::Capped::test(seed);
            let (kept, druid) = (g.boons_kept(P1), g.s.fate.druid);
            assert_eq!(kept.len(), 6);
            g.run_steps(&[NEXT]);
            assert_eq!((g.size(Loc::Hand(P0)), g.boon_deck(), g.boon_discard().len()), (3, vec![], 3));
            let mut watched = Watched { inner: g.rng, journal: Default::default() };
            g.s.stack.push(super::step(NEXT));
            g.s.run_with(&mut watched, &mut crate::frame::Steps::new());
            let log = watched.journal.seen_by(P1);
            let Some(&Entry::Received { player: P0, fate: boon }) =
                log.iter().find(|e| matches!(e, Entry::Received { .. }))
            else {
                panic!("a Boon received in P1's log: {log:?}")
            };
            assert!(matches!(log[0], Entry::Fate { .. }), "turned over first: {log:?}");
            assert!(boon == id::THE_SEAS_GIFT || discard.contains(&boon), "{}", boon.name());
            first.insert(boon);
            assert_eq!((g.boon_deck().len(), g.boon_discard()), (2, vec![boon]));
            assert_eq!((g.boons_kept(P1), g.s.fate.druid), (kept, druid));
            for viewer in [P0, P1] {
                let sample = g.s.observe(viewer).determinize(&mut crate::chance::Rng::new(seed));
                assert_eq!(sample.fate, g.s.fate, "{viewer:?} knows which Boon is where");
            }
        }
        assert_eq!(first.len(), 3, "each of the three can come");
    }

    /// A Boon of the kind kept goes in front of its receiver and to the discard pile in the
    /// turn's Clean-up; until then a shuffle leaves it out.
    #[test]
    fn a_kept_boon_stays_in_front_of_its_receiver_until_clean_up() {
        for boon in [id::THE_FIELDS_GIFT, id::THE_FORESTS_GIFT, id::THE_RIVERS_GIFT] {
            let mut g = game(&[boon], &[id::THE_MOUNTAINS_GIFT]);
            g.run_steps(&[NEXT, NEXT]);
            assert_eq!((g.boons_kept(P0), g.boon_deck()), (vec![boon], vec![]));
            assert_eq!(g.boon_discard(), [id::THE_MOUNTAINS_GIFT], "shuffled alone, and received");
            g.next_turn();
            assert_eq!(g.boons_kept(P0), []);
            assert!(g.boon_discard().contains(&boon));
            assert_eq!(g.size(Loc::Hand(P0)), 5 + u16::from(boon == id::THE_RIVERS_GIFT));
        }
    }

    /// Received by a player whose turn it is not, the Boons whose instructions act on the turn in
    /// progress stop the engine by name; another Boon is followed by its receiver.
    #[test]
    fn a_boon_that_acts_on_the_turn_stops_the_engine_out_of_the_receiver_s_turn() {
        const THEIRS: Step = Step::ReceiveBoon { player: P1, held: None };
        for boon in [id::THE_FIELDS_GIFT, id::THE_FORESTS_GIFT, id::THE_RIVERS_GIFT] {
            let mut g = game(&[boon], &[]);
            let stop = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| g.run_steps(&[THEIRS])));
            let message = stop.expect_err("stopped").downcast::<String>().expect("a message");
            assert!(message.contains(boon.name()) && message.contains("whose turn it is not"), "{message}");
        }
        let mut g = Game::new(&["Druid"]);
        g.deal_boons([id::THE_EARTHS_GIFT, id::THE_SKYS_GIFT, id::THE_SUNS_GIFT]);
        g.set_boons(&[id::THE_SEAS_GIFT], &[]);
        g.run_steps(&[THEIRS]);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Hand(P1))), (5, 6));
    }

    /// While a Boon is being followed it is in no pile, and goes to the discard pile after it.
    #[test]
    fn a_boon_being_followed_is_not_in_the_discard_pile_yet() {
        let mut g = game(&[id::THE_FLAMES_GIFT], &[]);
        g.run_steps(&[NEXT]);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::THE_FLAMES_GIFT), 0)));
        assert_eq!((g.boon_deck(), g.boon_discard()), (vec![], vec![]));
        g.step(Choice::Stop);
        assert_eq!(g.boon_discard(), [id::THE_FLAMES_GIFT]);
        assert_eq!(g.size(Loc::Hand(P0)), 2);
    }
}

/// The cards a card looks at lie apart from the deck (`apart`, Q-0141).
#[cfg(test)]
mod looking {
    use super::*;
    use crate::selfcheck::kit::*;

    /// P0 looks at an Estate, a Duchy and a Curse with a Lookout. `under`: the deck below them.
    fn looking(under: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Lookout", "Village"]);
        let top = [&[id::ESTATE, id::DUCHY, id::CURSE], under].concat();
        g.arrange(P0, &[id::LOOKOUT, id::VILLAGE], &top, &[], discard);
        g.action_phase();
        g.play(id::LOOKOUT);
        assert_eq!(g.s.looked(P0), 3);
        g
    }

    /// Runs `st` as another card would inside the Lookout: from a window over its question.
    fn inside(g: &mut Game, st: Step) {
        g.s.stack.push(Frame::Engine(window(When::Trash, P0, About::Nothing)));
        g.run_steps(&[st]);
        assert_eq!((g.asks(), g.s.looked(P0)), (Some((P0, crate::decision::Asker::Card(id::LOOKOUT), 0)), 3), "{st:?}");
    }

    fn deck(g: &Game, n: u8) -> Vec<Option<CardId>> {
        (0..n).map(|i| g.s.known_top(P0, i).map(|k| g.s.id(k))).collect()
    }

    /// Every move of another card takes from under the cards looked at, or puts there, and
    /// leaves them as they were.
    #[test]
    fn the_moves_of_another_card_pass_over_the_cards_looked_at() {
        let [estate, duchy, curse] = [id::ESTATE, id::DUCHY, id::CURSE].map(Some);
        let from: [(fn(Player) -> Step, fn(Player) -> Loc); 6] = [
            (|p| Step::Draw { player: p, left: 2, kind: Drawing::Cards }, Loc::Hand),
            (|p| Step::RevealTop { player: p, n: 2 }, Loc::Aside),
            (|p| Step::TopToHand { player: p }, Loc::Hand),
            (|p| Step::TopToVillage { player: p }, Loc::VillageMat),
            (|p| Step::DiscardFromDeck { player: p, i: 0 }, Loc::Discard),
            (|p| Step::TrashFromDeck { player: p, i: 0 }, |_| Loc::Trash),
        ];
        for (st, to) in from {
            let mut g = looking(&[id::GOLD, id::GOLD, id::SILVER], &[]);
            let (st, to) = (st(P0), to(P0));
            let there = g.count(to, id::GOLD);
            inside(&mut g, st);
            let two = matches!(st, Step::Draw { .. } | Step::RevealTop { .. });
            assert_eq!(g.count(to, id::GOLD) - there, 1 + u8::from(two), "{st:?}");
            assert_eq!(deck(&g, 3), [estate, duchy, curse], "{st:?}");
        }
        let mut g = looking(&[id::GOLD], &[]);
        let village = g.slot(id::VILLAGE);
        inside(&mut g, Step::Topdeck { player: P0, card: village });
        inside(&mut g, Step::Gain { player: P0, card: village, to: GainTo::DeckTop, own: true, bought: false });
        assert_eq!(deck(&g, 5), [estate, duchy, curse, Some(id::VILLAGE), Some(id::VILLAGE)]);
    }

    /// A draw with too few cards under them shuffles the discard pile, without them.
    #[test]
    fn a_draw_past_the_cards_under_them_shuffles_the_discard_pile() {
        let mut g = looking(&[id::GOLD], &[id::SILVER, id::SILVER]);
        inside(&mut g, Step::Draw { player: P0, left: 5, kind: Drawing::Cards });
        assert_eq!([id::GOLD, id::SILVER].map(|c| g.count(Loc::Hand(P0), c)), [1, 2]);
        assert_eq!((g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (3, 0));
        assert_eq!(deck(&g, 3), [id::ESTATE, id::DUCHY, id::CURSE].map(Some));
    }

    /// Once the card is done nothing lies apart: a draw takes what it put back.
    #[test]
    fn the_cards_put_back_are_the_top_of_the_deck_again() {
        let mut g = looking(&[id::GOLD], &[]);
        g.step(card(id::ESTATE));
        assert_eq!(g.s.looked(P0), 2);
        g.step(card(id::DUCHY));
        assert_eq!(g.s.looked(P0), 0);
        g.run_steps(&[Step::Draw { player: P0, left: 1, kind: Drawing::Cards }]);
        assert_eq!(g.count(Loc::Hand(P0), id::CURSE), 1);
    }

    #[test]
    #[should_panic(expected = "a look inside a look")]
    fn a_look_inside_a_look_is_not_built() {
        inside(&mut looking(&[id::GOLD; 3], &[]), Step::Look { player: P0, n: 1 });
    }
}

/// What the listeners that act each time owe an event (`EngineFrame::Marks`), where the frames
/// show it and no accepted card's answer does.
#[cfg(test)]
mod marks_tests {
    use super::{own_trigger, About, EngineFrame, Moved, Step, When, Window};
    use crate::frame::Frame;
    use crate::selfcheck::kit::*;

    /// The windows on the stack, top first, with the marks below each: the card the window is
    /// about, and the copies of the first listener that have not acted on it.
    fn owed(g: &Game) -> Vec<(CardId, u8)> {
        let stack = g.s.stack.as_slice();
        let of = |pair: &[Frame]| match pair {
            [Frame::Engine(EngineFrame::Marks(m)), Frame::Engine(EngineFrame::Window(Window { about: About::Moved(Moved { card, .. }), .. }))] => {
                Some((g.s.id(*card), m.left(0)))
            }
            _ => None,
        };
        stack.windows(2).rev().filter_map(of).collect()
    }

    /// Two copies wait for each card of a hand trashed at once. When the own trigger of a card in a
    /// window below is picked, that window comes on top with its own marks and the one it was
    /// picked in keeps the rest of its own.
    #[test]
    fn the_marks_stay_with_their_window() {
        const PILES: [&str; 4] = ["Collection", "Squire", "Hunting Grounds", "Militia"];
        let mut made = Game::new(&PILES);
        made.arrange(P0, &[id::COLLECTION], &[], &[], &[]);
        made.action_phase();
        made.until(P0, Phase::Treasure);
        made.step(card(id::COLLECTION));
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, &[id::SQUIRE, id::HUNTING_GROUNDS], &[], &[], &[]);
        g.action_phase();
        g.listen(&made, id::COLLECTION, When::Trash);
        g.listen(&made, id::COLLECTION, When::Trash);
        g.run_steps(&[Step::TrashHand { player: P0 }]);
        let [(top, 2), (below, 2)] = owed(&g)[..] else { panic!("{:?}", owed(&g)) };
        assert!([top, below].iter().all(|&c| own_trigger(&g.s, g.slot(c), When::Trash).is_some()));
        g.step(card(id::COLLECTION));
        assert_eq!(owed(&g), [(top, 1), (below, 2)]);
        g.step(card(below));
        while !matches!(g.asks(), Some((_, Asker::Turn(_), _))) {
            let c = g.legal()[0];
            g.step(c);
        }
        assert_eq!(owed(&g), [(below, 2), (top, 1)]);
    }

    /// Each player's listeners have places of their own in the marks: P0's two copies, registered
    /// first, are neither offered nor owed in a window of P1, whose one copy acts once.
    #[test]
    fn the_marks_of_a_window_are_its_player_s() {
        const PILES: [&str; 2] = ["Collection", "Militia"];
        let mut made = Game::new(&PILES);
        made.arrange(P0, &[id::COLLECTION], &[], &[], &[]);
        made.action_phase();
        made.until(P0, Phase::Treasure);
        made.step(card(id::COLLECTION));
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, &[id::MILITIA], &[], &[], &[]);
        g.arrange(P1, &[id::MILITIA], &[], &[], &[]);
        g.action_phase();
        g.listen(&made, id::COLLECTION, When::Trash);
        g.listen(&made, id::COLLECTION, When::Trash);
        let e = g.s.pending.entries()[0];
        g.s.pending.add(P1, e.when, e.policy, None, e.frame);
        g.run_steps(&[Step::TrashHand { player: P1 }]);
        assert_eq!(owed(&g), [(id::MILITIA, 1)]);
        g.step(card(id::COLLECTION));
        assert_eq!(owed(&g), []);
        g.run_steps(&[Step::TrashHand { player: P0 }]);
        assert_eq!(owed(&g), [(id::MILITIA, 2)]);
    }
}

/// A pending effect knows the card whose play registered it (`Fired::me`), and one of this turn alone
/// does not keep it in play (`Plan::once_this_turn_for`).
#[cfg(test)]
mod hanging_tests {
    use super::When;
    use crate::card::{Me, This};
    use crate::selfcheck::kit::*;
    use crate::state::{Policy, Share};
    use crate::turn::{GainTo, Step};

    #[test]
    fn a_choice_of_this_turn_names_its_card_and_does_not_keep_it() {
        let mut g = Game::new(&["Mining Road", "Village"]);
        g.arrange(P0, &[id::MINING_ROAD, id::VILLAGE, id::VILLAGE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        let mut played = g;
        played.play(id::MINING_ROAD);
        let frame = played.s.pending.entries()[0].frame;
        let hosts = [(); 2].map(|()| g.to_play(P0, id::MINING_ROAD));
        let road = g.slot(id::MINING_ROAD);
        let me = |h| Me::new(P0, h, This::InPlay, road);
        for me in [me(hosts[0]), me(hosts[1]).repeated_by(Some(hosts[0]))] {
            g.s.pending.add(P0, When::Gain, Policy::CHOSEN, Some(Share::of(me, None, true)), frame);
        }
        assert_eq!((g.s.pending.len(), g.s.hanging_on(0)), (1, Some(me(hosts[0]))));
        assert_eq!((g.s.pending.named().len(), g.s.pending.hosts().len()), (2, 0));

        let silver = g.slot(id::SILVER);
        let gain = Step::Gain { player: P0, card: silver, to: GainTo::Discard, own: true, bought: false };
        let mut used = g;
        used.run_steps(&[gain]);
        used.step(card(id::MINING_ROAD));
        let second = me(hosts[1]).repeated_by(Some(hosts[0]));
        assert_eq!(used.s.hanging_on(0), Some(second), "the first one's copy is used");

        // The second one hangs on the first too, which repeated its play.
        used.run_steps(&[Step::MoveThis { me: me(hosts[0]), to: Loc::Trash }]);
        assert_eq!((used.s.pending.len(), used.s.hanging_on(0)), (1, None));
        used.next_turn();
        assert_eq!((used.count(Loc::InPlay(P0), id::MINING_ROAD), used.s.pending.len()), (0, 0));
        g.next_turn();
        assert_eq!((g.count(Loc::InPlay(P0), id::MINING_ROAD), g.s.pending.len()), (0, 0));
    }
}
