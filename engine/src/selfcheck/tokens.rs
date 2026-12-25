//! The tokens a player spends or draws through, counted from the choices and the public log,
//! apart from the engine's counters. The Coffers and Villagers each player holds are those given
//! less those spent, and a spent one is a coin or an Action. The -1 Card token lies where Relic put
//! it until its player draws, the -1 coin token where Ball put it until its player gets coins
//! (`docs/rules/cards/renaissance.md`, `adventures.md`).
//!
//! A draw of one card under the -1 Card token draws nothing, and one coin under the -1 coin token
//! gives none: the log shows neither. So this file lists the cards that do either. A token that
//! goes in a step with no draw, no coin and none of those cards is reported, as is one that lasts
//! over a draw, a coin or a card that surely takes it.
//!
//! The other records count the cards and coins a step gives through `cards_due`, `coins_due` and
//! `next_hand`, which take the two tokens off.

use crate::decision::{Asker, Choice, Decision};
use crate::frame::{Auto, Frame};
use crate::ids::{id, info, Artifact, CardId, Player, Types};
use crate::state::{Heir, State};
use crate::turn::{EngineFrame, Flag, Phase, TurnKind};
use crate::view::{Entry, Play, Verb};
use crate::zones::Loc;

use super::{coffers, has_landscape, reckless_pile, OwedRecord, TrashRecord};

/// The cards a play of which draws one card for its player whatever happens.
const DRAWS_ONE: [CardId; 56] = [
    id::BANDIT_CAMP,
    id::PLAZA,
    id::SIR_BAILEY,
    id::RUINED_LIBRARY,
    id::UNDERLING,
    id::SETTLERS,
    id::BUSTLING_VILLAGE,
    id::PATRICIAN,
    id::EMPORIUM,
    id::GOLD_MINE,
    id::PIXIE,
    id::ARTIFICER,
    id::BAKER,
    id::BAZAAR,
    id::BORDER_VILLAGE,
    id::CARAVAN,
    id::CARTOGRAPHER,
    id::CHARIOT_RACE,
    id::CITY,
    id::FAMILIAR,
    id::GUIDE,
    id::HAMLET,
    id::HARBINGER,
    id::HAVEN,
    id::HIDEOUT,
    id::HIGHWAY,
    id::HUNTING_LODGE,
    id::HUNTING_PARTY,
    id::IRONMONGER,
    id::JUNK_DEALER,
    id::MAGPIE,
    id::MARKET,
    id::MARKET_SQUARE,
    id::MERCHANT,
    id::MILL,
    id::MINING_VILLAGE,
    id::OASIS,
    id::POACHER,
    id::PORT,
    id::RATCATCHER,
    id::RATS,
    id::SEA_CHART,
    id::SEER,
    id::SENTRY,
    id::SHOP,
    id::UPGRADE,
    id::VAGRANT,
    id::VILLAGE,
    id::WANDERING_MINSTREL,
    id::WHEELWRIGHT,
    id::WILL_O_WISP,
    id::WISHING_WELL,
    id::WORKERS_VILLAGE,
    id::CAPITAL_CITY,
    id::SNAKE_WITCH,
    id::GROUNDSKEEPER,
];

/// The cards a play of which may draw one card for its player, by what is chosen or counted.
const MAY_DRAW_ONE: [CardId; 18] = [
    id::APPRENTICE,
    id::ARTIST,
    id::CELLAR,
    id::CITY_QUARTER,
    id::CROSSROADS,
    id::GROOM,
    id::INNKEEPER,
    id::IRONWORKS,
    id::MAGNATE,
    id::MARQUIS,
    id::MENAGERIE,
    id::MODIFY,
    id::PAWN,
    id::SCRAP,
    id::STOREROOM,
    id::SWAMP_SHACKS,
    id::TOWN,
    id::MOUNTAIN_VILLAGE,
];

/// The cards a play of which may draw one card for the other player.
const OTHER_DRAWS_ONE: [CardId; 5] = [id::COUNCIL_ROOM, id::LEGIONARY, id::MARGRAVE, id::SOOTHSAYER, id::VAULT];

/// The cards a play of which may give coins, apart from the basic Treasures, which always do.
const GIVES_COINS: [CardId; 91] = [
    id::SPOILS,
    id::SPICES,
    id::PRIEST,
    id::DAME_SYLVIA,
    id::ABANDONED_MINE,
    id::POUCH,
    id::TRACKER,
    id::EMPORIUM,
    id::HUMBLE_CASTLE,
    id::OPULENT_CASTLE,
    id::BARD,
    id::CONCLAVE,
    id::GOAT,
    id::IDOL,
    id::LUCKY_COIN,
    id::PASTURE,
    id::AMULET,
    id::ANVIL,
    id::ARISTOCRAT,
    id::ARTIFICER,
    id::ASTROLABE,
    id::BANK,
    id::BARBARIAN,
    id::BARON,
    id::BAZAAR,
    id::BISHOP,
    id::BRIDGE,
    id::CHARIOT_RACE,
    id::CITY,
    id::COIN_OF_THE_REALM,
    id::COLLECTION,
    id::COUNT,
    id::COURIER,
    id::COURTIER,
    id::CRUCIBLE,
    id::CRYSTAL_BALL,
    id::CURSED_GOLD,
    id::CUTPURSE,
    id::FESTIVAL,
    id::FIGURINE,
    id::FISHING_VILLAGE,
    id::FLAG_BEARER,
    id::FORAGER,
    id::HAGGLER,
    id::HAREM,
    id::HOARD,
    id::IRONMONGER,
    id::IRONWORKS,
    id::JESTER,
    id::JUNK_DEALER,
    id::LEGIONARY,
    id::LIGHTHOUSE,
    id::MARKET,
    id::MERCHANT_SHIP,
    id::MILITIA,
    id::MILL,
    id::MINING_VILLAGE,
    id::MINION,
    id::MISER,
    id::MONEYLENDER,
    id::MONUMENT,
    id::NOMADS,
    id::OASIS,
    id::PADDOCK,
    id::PAWN,
    id::PENDANT,
    id::PHILOSOPHERS_STONE,
    id::POACHER,
    id::POOR_HOUSE,
    id::RELIC,
    id::RICE,
    id::ROPE,
    id::SACRIFICE,
    id::SALVAGER,
    id::SCAVENGER,
    id::SCRAP,
    id::SHOP,
    id::SOUK,
    id::SPICE_MERCHANT,
    id::SQUIRE,
    id::STEWARD,
    id::STOREROOM,
    id::SUPPLIES,
    id::SWINDLER,
    id::TOWN,
    id::TREASURE_TROVE,
    id::VASSAL,
    id::VAULT,
    id::CHANGE,
    id::GALLERIA,
    id::CAPITAL_CITY,
];

/// The Durations whose later effect draws one card, and those whose later effect gives coins.
const DRAWS_ONE_LATER: [CardId; 3] = [id::CARAVAN, id::ROPE, id::GHOST_TOWN];
const GIVES_COINS_LATER: [CardId; 7] =
    [id::RAIDER, id::AMULET, id::ASTROLABE, id::FISHING_VILLAGE, id::MERCHANT_SHIP, id::LIGHTHOUSE, id::SWAMP_HAG];

/// Whether a one-less token lies before its player, as far as the choices and the log tell.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Lies {
    #[default]
    No,
    Yes,
    /// It lay there, and a draw of one card or a coin that it took may have come since. Until the
    /// play is over; then the engine's token says which.
    Maybe,
}

impl Lies {
    fn told(has: bool) -> Lies {
        if has {
            Lies::Yes
        } else {
            Lies::No
        }
    }

    fn may_go(&mut self) {
        if *self == Lies::Yes {
            *self = Lies::Maybe;
        }
    }

    fn fits(self, has: bool) -> bool {
        self == Lies::Maybe || has == (self == Lies::Yes)
    }

    /// The numbers of cards or coins it may take.
    fn takes(self) -> &'static [u16] {
        match self {
            Lies::No => &[0],
            Lies::Yes => &[1],
            Lies::Maybe => &[0, 1],
        }
    }
}

/// Of the `n` coins the turn's player is due in the step from `before`, those the -1 coin token
/// leaves.
pub(super) fn coins_due(before: &State, n: u16) -> u16 {
    n - u16::from(n > 0 && before.has_minus_coin(before.turn.player))
}

/// Of the `n` cards `p` is due to draw in the step from `before`, those the -1 Card token leaves,
/// when the step's log shows `earlier` before them. For draws "up to" a number it takes none.
pub(super) fn cards_due(before: &State, p: Player, earlier: &[Entry], n: u16) -> u16 {
    let drew = |e: &Entry| match *e {
        Entry::Moved { player, verb: Verb::Draw, count, .. } => player == p && count > 0,
        Entry::Played { player, card, .. } => player == p && DRAWS_ONE.contains(&card),
        _ => false,
    };
    n - u16::from(n > 0 && before.has_minus_card(p) && !earlier.iter().any(drew))
}

/// The sizes the next hand of the turn's player can have, with cards enough: what Clean-up draws,
/// less the -1 Card token as it lay then, and `gifts` cards that other effects draw after it.
/// Outpost may have been played in the step from `before` itself.
/// A game with a Flag Bearer allows for the Flag held or not: `OwnedRecord` knows which.
pub(super) fn next_hand(before: &State, token: Lies, gifts: u16) -> Vec<u16> {
    let flags = 0..=u16::from(before.slot_of(id::FLAG_BEARER).is_some());
    flags.flat_map(|flag| hand_sizes(before, token, gifts + flag)).collect()
}

/// `next_hand` with nothing said of the Flag.
pub(super) fn hand_sizes(before: &State, token: Lies, gifts: u16) -> Vec<u16> {
    let usual = u16::from(before.turn.cleanup_draw);
    let can_outpost = before.slot_of(id::OUTPOST).is_some() && !before.turn.has(Flag::OutpostPlayed);
    let outpost = if can_outpost { usual - 2 } else { usual };
    [usual, outpost].iter().flat_map(|n| token.takes().iter().map(move |less| n - less + gifts)).collect()
}

#[derive(Clone, Debug, Default)]
pub(super) struct TokenRecord {
    /// Acting Troupes of the Reckless pile that trashed themselves.
    pub(super) reckless_gone: u64,
    /// The -1 Card token of the player whose Clean-up came last, as it lay when that began.
    pub(super) at_cleanup: Lies,
    coffers: [i64; Player::COUNT],
    villagers: [i64; Player::COUNT],
    favors: [i64; Player::COUNT],
    card: [Lies; Player::COUNT],
    coin: [Lies; Player::COUNT],
    /// A Relic was played at this player, who has not got its token yet.
    attacked: Option<Player>,
    /// The Coffers, Villagers and Favors the latest play of the log gave, which a Way used instead
    /// takes back.
    latest: Option<(Player, [i64; 3])>,
    wrong: Option<String>,
}

/// The Favors each player starts with (`docs/rules/cards/allies.md`), read from the kinds of the game.
fn first_favors(s: &State) -> i64 {
    let liaison = s.kinds.slots().any(|k| info(s.id(k)).types.has(Types::LIAISON));
    match (liaison, s.slot_of(id::IMPORTER)) {
        (false, _) => 0,
        (true, None) => 1,
        (true, Some(_)) => 5,
    }
}

fn to_draw(s: &State, p: Player) -> u16 {
    s.size(Loc::Deck(p)) + s.size(Loc::Discard(p))
}

impl TokenRecord {
    pub(super) fn of(s: &State) -> TokenRecord {
        let start = i64::from(s.slot_of(id::BAKER).is_some());
        TokenRecord {
            coffers: [start; Player::COUNT],
            favors: [first_favors(s); Player::COUNT],
            card: [Player::P0, Player::P1].map(|p| Lies::told(s.has_minus_card(p))),
            coin: [Player::P0, Player::P1].map(|p| Lies::told(s.has_minus_coin(p))),
            ..TokenRecord::default()
        }
    }

    /// A test's own start: `p` holds `n` Coffers.
    #[cfg(test)]
    pub(super) fn hold(&mut self, p: Player, n: i64) {
        self.coffers[p.index()] = n;
    }

    /// Whether a game of `s` can hold a token, and so needs the log's moves.
    pub(super) fn reads_moves(s: &State) -> bool {
        let tokens = [id::BAKER, id::DUCAT, id::RELIC, id::ACTING_TROUPE, id::UNDERLING];
        tokens.into_iter().chain(coffers::CARDS).any(|c| s.slot_of(c).is_some()) || has_landscape(s, id::BALL)
    }

    /// An answer the run loop gave inside the step of the agent's choice.
    pub(super) fn auto(&mut self, a: &Auto) {
        if let Asker::Card(by) = a.decision.kind.asker {
            let (coffers, villagers) = coffers::chosen(a.decision, by, a.choice, a.card, a.turn);
            self.coffers[a.decision.subject.index()] += coffers;
            self.villagers[a.decision.subject.index()] += villagers;
        }
    }

    /// Follows the tokens through the step in which the choice `c` of `d` led from `before` to
    /// `s`, before any other record counts it. `other`: the place in `log` of a play whose
    /// instructions do not run (`replaced`).
    pub(super) fn read(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        log: &[Entry],
        other: Option<usize>,
        trashes: &mut TrashRecord,
        looked_taken: u16,
    ) {
        let turn = before.turn.player;
        let t = turn.index();
        let same_turn = s.turn.number == before.turn.number;
        if c.is_token_move(d.kind) && c != Choice::PAY_DEBT {
            // A token move can leave one other choice, or none: the step then goes on (A1).
            // Where the step went on, a later question can be the same decision again, of another window.
            let stayed = s.decision() == Some(d) && s.stack.as_slice() == before.stack.as_slice();
            self.spent(before, s, c, log.is_empty() && stayed && same_turn);
        }
        if let (Asker::Card(by), Choice::Card(_) | Choice::Mode(_)) = (d.kind.asker, c) {
            let (coffers, villagers) = coffers::chosen(d, by, c, before.named(c), before.turn.kind);
            self.coffers[d.subject.index()] += coffers;
            self.villagers[d.subject.index()] += villagers;
        }
        if let (Asker::Turn(_), 2, Choice::Card(way)) = (d.kind.asker, d.kind.step, c) {
            self.take_back();
            // The Mouse's card is followed in place of the one played, with no play of its own.
            if way == id::WAY_OF_THE_MOUSE {
                if let Some(mouse) = before.mouse_card() {
                    self.gave(s, d.subject, before.id(mouse));
                }
            }
            // The Ways that give coins, and the one that draws one card: the card played with it
            // may do neither of its own.
            if [id::WAY_OF_THE_SHEEP, id::WAY_OF_THE_MONKEY, id::WAY_OF_THE_MULE, id::WAY_OF_THE_SEAL].contains(&way) {
                self.coin[d.subject.index()] = Lies::No;
            }
            if way == id::WAY_OF_THE_PIG || way == id::ENCHANTRESS {
                self.card[d.subject.index()] = Lies::No;
            }
        }
        // A Reaction can still save the victim while it is asked.
        let asked = |p: Player| same_turn && s.decision().is_some_and(|d| d.subject == p);
        if let Some(victim) = self.attacked {
            if c == Choice::Card(id::MOAT) && d.subject == victim {
                self.attacked = None;
            } else if !asked(victim) || log.iter().any(|e| matches!(e, Entry::Played { .. })) {
                self.card[victim.index()] = Lies::Yes;
                self.attacked = None;
            }
        }
        // The cards Catacombs and Raze took from those looked at show as drawn, and are not.
        let takes = (d.kind.asker, d.kind.step, c) == (Asker::Card(id::CATACOMBS), 0, Choice::Mode(0));
        let mut taken = if takes { u16::from(before.looked(d.subject)) } else { looked_taken };
        // The step can stop in the Clean-up, once the next hand is drawn (The River's Gift).
        let ended = !same_turn || s.result.is_some() || s.turn.phase == Phase::Cleanup;
        // Effects that act before the hand goes (Coastal Haven) ask in Clean-up too.
        let to_discard = |f: &Frame| matches!(f, Frame::Engine(EngineFrame::CleanupDiscard));
        let mut cleaned = before.turn.phase == Phase::Cleanup && !before.stack.as_slice().iter().any(to_discard);
        // A card called from the Tavern mat shows as played, and does not follow its instructions.
        let mut called = match (d.kind.asker, d.kind.step, c) {
            (Asker::Turn(_), 1, Choice::Card(card)) => Some(card),
            _ => None,
        };
        for (i, e) in log.iter().enumerate() {
            match *e {
                Entry::Played { card, .. } if called == Some(card) => called = None,
                Entry::Played { player, card, how } => {
                    if how == Play::Aside {
                        self.take_back();
                    }
                    let card = match (card, s.inherited(player)) {
                        (id::ESTATE, Heir::Bought(Some(k))) => s.id(k),
                        _ => card,
                    };
                    self.gave(s, player, card);
                    if other != Some(i) {
                        self.played(before.has_way(), player, card);
                    }
                    let victim = player.other();
                    if card == id::RELIC && !super::shielded(before, victim) {
                        if asked(victim) {
                            self.attacked = Some(victim);
                        } else {
                            self.card[victim.index()] = Lies::Yes;
                        }
                    }
                }
                // Nomads' two coins, in the other player's turn too.
                Entry::Moved {
                    player,
                    verb: Verb::Gain | Verb::Trash | Verb::TrashFromDeck | Verb::TrashTogether,
                    ref cards,
                    ..
                } if player != turn && cards.contains(&id::NOMADS) => {
                    self.coin[player.index()] = Lies::No;
                }
                Entry::Moved { player, verb, count, ref cards, .. } => {
                    let (coffers, villagers) = coffers::moved(before, s, verb, cards);
                    self.coffers[player.index()] += coffers;
                    self.villagers[player.index()] += villagers;
                    match verb {
                        Verb::Draw if player == d.subject && taken > 0 => taken -= count.min(taken),
                        Verb::Draw if count > 0 => {
                            // With nothing in hand or play Clean-up moves no card before its draw.
                            if player == turn && !cleaned && ended {
                                self.begin_cleanup(before, turn);
                                cleaned = true;
                            }
                            self.card[player.index()] = Lies::No;
                        }
                        Verb::Cleanup => {
                            self.begin_cleanup(before, player);
                            cleaned = true;
                        }
                        Verb::Gain if cards.contains(&id::LOST_CITY) => self.card[player.other().index()] = Lies::No,
                        Verb::Trash | Verb::TrashFromDeck | Verb::TrashTogether
                            if [id::RATS, id::OVERGROWN_ESTATE].iter().any(|c| cards.contains(c)) =>
                        {
                            self.card[player.index()] = Lies::No;
                        }
                        // Acting Troupe's trash is no choice.
                        // Neither is Raze's trash of itself, whose choice names no card.
                        Verb::TrashThis if cards.contains(&id::ACTING_TROUPE) || cards.contains(&id::RAZE) => {
                            trashes.by[player.index()] += 1;
                            self.reckless_gone += u64::from(reckless_pile(s).is_some_and(|c| cards.contains(&c)));
                            trashes.possessed += u64::from(before.turn.kind == TurnKind::Possessed && turn == player);
                        }
                        _ => {}
                    }
                }
                Entry::Received { player, fate: id::THE_SEAS_GIFT } => self.card[player.index()] = Lies::No,
                Entry::Received { player, fate: id::THE_FIELDS_GIFT | id::THE_FORESTS_GIFT } => {
                    self.coin[player.index()] = Lies::No;
                }
                Entry::Bought { player, event: id::BALL } => self.coin[player.index()] = Lies::Yes,
                Entry::Bought { player, event: id::DESPERATION } => self.coin[player.index()].may_go(),
                // With one Action in play its draw is of one card.
                Entry::Bought { player, event: id::SEA_TRADE } => self.card[player.index()].may_go(),
                _ => {}
            }
        }
        // A purchase can cost more than the Nomads bought gives back.
        if same_turn && s.turn.coins > before.turn.coins || super::villages::gave(before, s, (d, c), log) > 0 {
            self.coin[t] = Lies::No;
        }
        // A draw of any size that finds no card shows nothing and takes the token (Q-0100).
        for p in [Player::P0, Player::P1] {
            if to_draw(before, p) == 0 || to_draw(s, p) == 0 {
                self.card[p.index()].may_go();
            }
        }
    }

    /// Clean-up of `p` began in the step from `before`: the token as it lay then. With no card
    /// to draw, an earlier draw of the step may have taken it and shown nothing.
    fn begin_cleanup(&mut self, before: &State, p: Player) {
        self.at_cleanup = self.card[p.index()];
        if to_draw(before, p) == 0 {
            self.at_cleanup.may_go();
        }
    }

    /// After `read`: what the Durations gave at a start of turn in the step, by what `owed` holds of
    /// them or by a play in the step itself; and the Key its holder has a coin of. A turn that asked
    /// nothing began and ended in the step, and the turn now open need not be its player's.
    pub(super) fn starts(&mut self, before: &State, s: &State, log: &[Entry], owed: &OwedRecord) {
        if s.turn.number == before.turn.number && before.turn.phase != Phase::Start {
            return;
        }
        let passed = s.turn.number.wrapping_sub(before.turn.number) > 1;
        for p in [Player::P0, Player::P1].into_iter().filter(|&p| passed || p == s.turn.player) {
            let gives = |c: &CardId| {
                owed.owes(p, *c) || log.iter().any(|e| matches!(e, Entry::Played { card, .. } if card == c))
            };
            if DRAWS_ONE_LATER.iter().any(gives) {
                self.card[p.index()].may_go();
            }
            if GIVES_COINS_LATER.iter().any(gives) || s.holder(Artifact::Key) == Some(p) {
                self.coin[p.index()].may_go();
            }
        }
    }

    /// A play of `card` by `p`: what it draws or gives that the log may not show. In a game with a
    /// Way the play may not follow the card.
    fn played(&mut self, way: bool, p: Player, card: CardId) {
        let (i, other) = (p.index(), p.other().index());
        if self.card[i] != Lies::No {
            match DRAWS_ONE.contains(&card) {
                true if !way => self.card[i] = Lies::No,
                one if one || MAY_DRAW_ONE.contains(&card) => self.card[i].may_go(),
                _ => {}
            }
        }
        if self.card[other] != Lies::No && OTHER_DRAWS_ONE.contains(&card) {
            self.card[other].may_go();
        }
        if [id::COPPER, id::SILVER, id::GOLD, id::PLATINUM].contains(&card) {
            self.coin[i] = Lies::No;
        } else if self.coin[i] != Lies::No && GIVES_COINS.contains(&card) {
            self.coin[i].may_go();
        }
    }

    /// The Favors the answer `c` pays the Ally.
    pub(super) fn paid(&mut self, d: Decision, c: Choice) {
        let n = super::favors::paid(d, c);
        self.favors[d.subject.index()] -= i64::from(n);
        // Cave Dwellers draws a card for each, if there is one to draw.
        if n > 0 && (c == Choice::Card(id::CAVE_DWELLERS) || d.kind.asker == Asker::Card(id::CAVE_DWELLERS)) {
            self.card[d.subject.index()].may_go();
        }
    }

    /// The Coffers, Villagers and Favors a play of `card` gives `p`.
    fn gave(&mut self, s: &State, p: Player, card: CardId) {
        self.latest = None;
        let follows = 1 + i64::from(reckless_pile(s) == Some(card));
        let gives = match card {
            id::BAKER | id::DUCAT | id::CANDLESTICK_MAKER => [follows, 0, 0],
            id::BUTCHER | id::VILLAIN => [2 * follows, 0, 0],
            id::ACTING_TROUPE => [0, 4 * follows, 0],
            id::UNDERLING => [0, 0, follows],
            _ => return,
        };
        self.add(p, gives, 1);
        self.latest = Some((p, gives));
    }

    /// A Coffers or a Villager spent: one coin or one Action more, compared when the step did that
    /// `alone`.
    fn spent(&mut self, before: &State, s: &State, c: Choice, alone: bool) {
        let t = before.turn.player.index();
        let (coins, actions) = (before.turn.coins, before.turn.actions);
        let want = if c == Choice::SPEND_COFFERS {
            self.coffers[t] -= 1;
            self.coin[t] = Lies::No;
            (coins + coins_due(before, 1), actions)
        } else {
            self.villagers[t] -= 1;
            (coins, actions + 1)
        };
        let got = (s.turn.coins, s.turn.actions);
        if alone && got != want {
            self.wrong = Some(format!("{c:?} left {got:?} coins and Actions, {want:?} due"));
        }
    }

    /// The first difference after the step from `before` to `s`. `gifts`: the cards other effects
    /// drew for the turn's player after the next hand (The River's Gift, Way of the Squirrel).
    pub(super) fn differs(&mut self, before: &State, s: &State, gifts: u16) -> Option<String> {
        if let Some(wrong) = self.wrong.take() {
            return Some(wrong);
        }
        let turn = before.turn.player;
        let next = s.turn.number.wrapping_sub(before.turn.number);
        if s.result.is_some() || next == 1 && s.turn.player != turn {
            let hand = s.size(Loc::Hand(turn));
            let all = hand + to_draw(s, turn);
            let due = next_hand(before, self.at_cleanup, gifts);
            // A possessed player's trashed cards reach the discard pile after the draws.
            let late = before.turn.kind == TurnKind::Possessed && due.iter().any(|&n| hand < n);
            if !late && !due.iter().any(|&n| hand == n.min(all)) {
                return Some(format!("{turn:?} drew a next hand of {hand} cards, {due:?} due"));
            }
        }
        // A play that has not run out (a Way still asked, a second time to follow) has not given
        // all it gives.
        if s.decision().is_some_and(|d| !matches!(d.kind.asker, Asker::Turn(_)) || d.kind.step != 0) {
            return None;
        }
        for p in [Player::P0, Player::P1] {
            let i = p.index();
            let (coffers, villagers) = (i64::from(s.coffers(p)), i64::from(s.villagers(p)));
            let (card, coin) = (s.has_minus_card(p), s.has_minus_coin(p));
            if i64::from(s.favors(p)) != self.favors[i] {
                return Some(format!("{p:?} holds {} Favors, {} due", s.favors(p), self.favors[i]));
            }
            let counted = (coffers, villagers) == (self.coffers[i], self.villagers[i]);
            if !counted || !self.card[i].fits(card) || !self.coin[i].fits(coin) {
                let has = (coffers, villagers, card, coin);
                let want = (self.coffers[i], self.villagers[i], self.card[i], self.coin[i]);
                return Some(format!("{p:?} holds {has:?} Coffers, Villagers, -1 Card and -1 coin, {want:?} due"));
            }
            (self.card[i], self.coin[i]) = (Lies::told(card), Lies::told(coin));
        }
        None
    }

    fn take_back(&mut self) {
        self.attacked = None;
        if let Some((p, gave)) = self.latest.take() {
            self.add(p, gave, -1);
        }
    }

    fn add(&mut self, p: Player, [coffers, villagers, favors]: [i64; 3], sign: i64) {
        self.coffers[p.index()] += sign * coffers;
        self.villagers[p.index()] += sign * villagers;
        self.favors[p.index()] += sign * favors;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::Impl;
    use crate::frame::Steps;
    use crate::selfcheck::kit::{Game, Rules, P0, P1};
    use crate::selfcheck::Watched;
    use crate::state::Tokens;
    use crate::view::Journal;

    const CARD: u8 = Tokens::MINUS_CARD;
    const COIN: u8 = Tokens::MINUS_COIN;

    /// What the record says of the choices `picks` from `g`, each token as `g` has it at first,
    /// when `spoil` changes the state the last of them leaves.
    fn says(mut g: Game, picks: &[Choice], spoil: fn(&mut Game)) -> String {
        let mut r = TokenRecord { coffers: [P0, P1].map(|p| g.s.coffers(p).into()), ..TokenRecord::of(&g.s) };
        r.villagers = [P0, P1].map(|p| g.s.villagers(p).into());
        for (i, &c) in picks.iter().enumerate() {
            let (before, d) = (g.s, g.s.decision().expect("a decision"));
            let mut watched = Watched { inner: g.rng, journal: Journal::default() };
            g.s.step_with(c, &mut watched, &mut Steps::measuring()).expect("legal");
            g.rng = watched.inner;
            if i + 1 == picks.len() {
                spoil(&mut g);
            }
            let log = watched.journal.in_order_seen_by(P0);
            let other = crate::selfcheck::replaced(&before, &g.s, (d, c), (&log, log.len()));
            r.read(&before, &g.s, d, c, &log, other, &mut TrashRecord::default(), 0);
            if let Some(wrong) = r.differs(&before, &g.s, 0) {
                return wrong;
            }
        }
        String::new()
    }

    fn holding(hand: &[CardId], tokens: (u16, u16, u8), phase: Phase) -> Game {
        let mut g = Game::new(&["Baker", "Relic", "Festival", "Village", "Smithy", "Acting Troupe"]);
        g.arrange(P1, &[id::ESTATE; 5], &[id::COPPER; 5], &[], &[]);
        g.arrange(P0, hand, &[id::COPPER; 12], &[], &[]);
        g.set_tokens(P0, tokens.0, tokens.1, tokens.2);
        g.set_tokens(P1, 0, 0, 0);
        g.until(P0, phase);
        g
    }

    fn marks(g: &mut Game, p: Player, marks: u8) {
        let (coffers, villagers, _) = g.tokens(p);
        g.set_tokens(p, coffers, villagers, marks);
    }

    /// The engine's own step is right; a token not given, given twice or to the wrong player,
    /// spent for nothing, lost for nothing or lasting is reported.
    #[test]
    fn the_token_record_reports_each_difference() {
        type Spoil = fn(&mut Game);
        let play = Choice::Card;
        let (action, treasure) = (Phase::Action, Phase::Treasure);
        let cases: [(&str, Game, Choice, &[Spoil]); 8] = [
            (
                "Baker's Coffers",
                holding(&[id::BAKER], (0, 0, 0), action),
                play(id::BAKER),
                &[
                    |g| g.set_tokens(P0, 0, 0, 0),
                    |g| g.set_tokens(P0, 2, 0, 0),
                    |g| (g.set_tokens(P0, 0, 0, 0), g.set_tokens(P1, 1, 0, 0)).0,
                ],
            ),
            (
                "Acting Troupe's Villagers",
                holding(&[id::ACTING_TROUPE], (0, 0, 0), action),
                play(id::ACTING_TROUPE),
                &[|g| g.set_tokens(P0, 0, 3, 0)],
            ),
            (
                "Relic's token",
                holding(&[id::RELIC], (0, 0, 0), treasure),
                play(id::RELIC),
                &[|g| marks(g, P1, 0), |g| marks(g, P0, CARD)],
            ),
            (
                "a Coffers",
                holding(&[], (2, 0, 0), action),
                Choice::SPEND_COFFERS,
                &[|g| g.s.turn.coins -= 1, |g| g.s.turn.coins += 1, |g| g.set_tokens(P0, 2, 0, 0)],
            ),
            (
                "a Coffers under the coin token",
                holding(&[], (2, 0, COIN), action),
                Choice::SPEND_COFFERS,
                &[|g| g.s.turn.coins += 1, |g| marks(g, P0, COIN)],
            ),
            (
                "the card token over a card that draws none",
                holding(&[id::FESTIVAL], (0, 0, CARD | COIN), action),
                play(id::FESTIVAL),
                &[|g| marks(g, P0, 0), |g| marks(g, P0, CARD | COIN)],
            ),
            (
                "the card token at a draw of one",
                holding(&[id::VILLAGE], (0, 0, CARD), action),
                play(id::VILLAGE),
                &[|g| marks(g, P0, CARD)],
            ),
            (
                "the card token at a draw of three",
                holding(&[id::SMITHY], (0, 0, CARD), action),
                play(id::SMITHY),
                &[|g| marks(g, P0, CARD)],
            ),
        ];
        for (name, g, c, spoils) in cases {
            assert_eq!(says(g, &[c], |_| {}), "", "{name}");
            for (i, &spoil) in spoils.iter().enumerate() {
                assert_ne!(says(g, &[c], spoil), "", "{name}, wrong {i}");
            }
        }
    }

    /// A play that Enchantress takes the instructions of draws the other player no card, so their -1
    /// Card token stays.
    #[test]
    fn a_play_enchantress_replaced_leaves_the_other_player_s_card_token() {
        let mut g = Game::new(&["Enchantress", "Council Room"]);
        g.arrange(P0, &[id::ENCHANTRESS], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::COUNCIL_ROOM], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::ENCHANTRESS);
        g.next_turn();
        g.action_phase();
        g.set_tokens(P0, 0, 0, CARD);
        let picks = [Choice::Card(id::COUNCIL_ROOM)];
        assert_eq!(says(g, &picks, |_| {}), "");
        assert!(says(g, &picks, |g| marks(g, P0, 0)).contains("holds"));
    }

    /// What setup adds: a Bandit Camp's one draw takes the card token, and the coins of a Platinum and
    /// of a Spoils take the coin token.
    #[test]
    fn what_setup_adds_takes_the_tokens() {
        let k = crate::setup::Kingdom::from_names(&["Bandit Camp", "Relic", "Baker"], &[]);
        let k = k.and_then(crate::setup::Kingdom::with_colony).expect("runs");
        let cases = [
            (id::BANDIT_CAMP, CARD, Phase::Action),
            (id::PLATINUM, COIN, Phase::Treasure),
            (id::SPOILS, COIN, Phase::Treasure),
        ];
        for (c, token, phase) in cases {
            let mut g = Game::of(k.clone(), Rules::default(), 17);
            g.arrange(P0, &[c], &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            g.until(P0, phase);
            g.set_tokens(P0, 0, 0, token);
            g.set_tokens(P1, 0, 0, 0);
            assert_eq!(says(g, &[Choice::Card(c)], |_| {}), "", "{}", c.name());
            let kept: fn(&mut Game) = if token == CARD { |g| marks(g, P0, CARD) } else { |g| marks(g, P0, COIN) };
            assert!(says(g, &[Choice::Card(c)], kept).contains("holds"), "{}", c.name());
        }
    }

    /// Werewolf gives no coin; played at Night as Way of the Sheep it does, which takes the coin
    /// token. The turn ends in that step, so no coins are seen to have risen.
    #[test]
    fn the_token_record_sees_way_of_the_sheep_take_the_coin_token() {
        let mut g = Game::traits(&["Baker", "Werewolf"], &["Way of the Sheep"], &[]);
        g.arrange(P0, &[id::WEREWOLF], &[id::COPPER; 12], &[], &[]);
        g.set_tokens(P0, 0, 0, COIN);
        g.set_tokens(P1, 0, 0, 0);
        g.until(P0, Phase::Night);
        let picks = [Choice::Card(id::WEREWOLF), Choice::Card(id::WAY_OF_THE_SHEEP)];
        assert_eq!(says(g, &picks, |_| {}), "");
        assert!(says(g, &picks, |g| marks(g, P0, COIN)).contains("holds"));
    }

    /// A Nomads that Barbarian trashes from the other player's deck pays its owner, whose -1 coin
    /// token takes one coin.
    #[test]
    fn a_nomads_trashed_from_the_deck_takes_the_coin_token() {
        let mut g = Game::new(&["Baker", "Barbarian", "Nomads"]);
        g.arrange(P0, &[id::BARBARIAN], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::ESTATE; 3], &[id::NOMADS, id::COPPER], &[], &[]);
        g.set_tokens(P1, 0, 0, COIN);
        g.action_phase();
        let picks = [Choice::Card(id::BARBARIAN)];
        assert_eq!(says(g, &picks, |_| {}), "");
        assert!(says(g, &picks, |g| marks(g, P1, COIN)).contains("holds"));
    }

    /// The same of a Vassal played as Way of the Mouse, whose two coins the log does not show. The
    /// token of the player who got none is still judged.
    #[test]
    fn a_vassal_played_as_the_turn_ends_takes_the_coin_token() {
        let mut g = Game::mouse(&["Baker", "Werewolf"], "Vassal", Rules::default(), 17);
        g.arrange(P0, &[id::WEREWOLF], &[id::COPPER; 12], &[], &[]);
        g.set_tokens(P0, 0, 0, COIN);
        g.set_tokens(P1, 0, 0, COIN);
        g.until(P0, Phase::Night);
        let picks = [Choice::Card(id::WEREWOLF), Choice::Card(id::WAY_OF_THE_MOUSE)];
        assert_eq!(says(g, &picks, |_| {}), "");
        assert!(says(g, &picks, |g| marks(g, P1, 0)).contains("holds"));
    }

    /// Every card whose file adds coins, or draws one card or a number it works out, is in the
    /// lists above, or here with what else tells the record of it.
    #[test]
    fn every_card_that_gives_coins_or_draws_one_is_listed() {
        // The basic Treasures, Merchant with its Silver, the Ways at their choice, the Boons when
        // received, Desperation when bought, the Key at its holder's start of turn (`starts`).
        let coins = [
            &GIVES_COINS[..],
            &GIVES_COINS_LATER,
            &[id::COPPER, id::SILVER, id::GOLD, id::PLATINUM, id::MERCHANT],
            &[id::WAY_OF_THE_SHEEP, id::WAY_OF_THE_MONKEY, id::WAY_OF_THE_MULE, id::WAY_OF_THE_SEAL],
            &[id::THE_FIELDS_GIFT, id::THE_FORESTS_GIFT, id::DESPERATION, id::KEY],
        ]
        .concat();
        // Overgrown Estate when trashed, Lost City when gained, Sea Trade when bought, the Way at its choice, The Sea's Gift when
        // received, The River's Gift after a next hand that took the token; the next three draw
        // two or more, or none; Cave Dwellers at its payment (`paid`).
        // Enchantress in place of another card's play (`TokenRecord::read`).
        let draws = [
            &DRAWS_ONE[..],
            &MAY_DRAW_ONE,
            &OTHER_DRAWS_ONE,
            &DRAWS_ONE_LATER,
            &[
                id::OVERGROWN_ESTATE,
                id::LOST_CITY,
                id::SEA_TRADE,
                id::WAY_OF_THE_PIG,
                id::THE_SEAS_GIFT,
                id::THE_RIVERS_GIFT,
            ],
            &[id::CATACOMBS, id::MAROON, id::SHEPHERD, id::CAVE_DWELLERS, id::ENCHANTRESS],
        ]
        .concat();
        let sets = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src/cards")).expect("the cards");
        let dirs: Vec<_> = sets.map(|d| d.expect("an entry").path()).filter(|d| d.is_dir()).collect();
        for c in (0..crate::CARD_COUNT as u16).map(CardId).filter(|&c| Impl::of(c).is_some()) {
            let words = c.name().split(|x: char| !x.is_ascii_alphanumeric()).filter(|w| !w.is_empty());
            let file = words.collect::<Vec<_>>().join("_").to_ascii_lowercase() + ".rs";
            let path = dirs.iter().map(|d| d.join(&file)).find(|f| f.exists());
            let text = std::fs::read_to_string(path.expect(&file)).expect("the card's file");
            let code = text.split("#[cfg(test)]").next().expect("a first part");
            assert!(!code.contains("add_coins(") || coins.contains(&c), "{} gives coins", c.name());
            let one = |call: &str| {
                let n = call.split(')').next().and_then(|args| args.rsplit(", ").next());
                !n.is_some_and(|n| n.parse::<u8>().is_ok_and(|n| n > 1))
            };
            // An owner given by a call of its own leaves its number after that call's bracket.
            let calls = code.replace("()", "");
            assert!(!calls.split(".draw(").skip(1).any(one) || draws.contains(&c), "{} draws one", c.name());
        }
    }

    /// Salvager trashes a Rats that draws nothing: its trigger is asked only because of the
    /// Coffers, so spending one lets Salvager's coins come in the same step, which logs nothing,
    /// and the next question is Royal Carriage's window, the same decision again.
    #[test]
    fn a_coffers_spent_where_the_step_goes_on_is_not_compared_alone() {
        let mut g = Game::new(&["Baker", "Salvager", "Royal Carriage", "Rats"]);
        g.arrange(P0, &[id::ROYAL_CARRIAGE, id::SALVAGER, id::RATS], &[], &[], &[]);
        g.set_tokens(P0, 1, 0, 0);
        g.set_tokens(P1, 0, 0, 0);
        g.until(P0, Phase::Action);
        let play = Choice::Card;
        let picks = [play(id::ROYAL_CARRIAGE), play(id::SALVAGER), play(id::RATS), Choice::SPEND_COFFERS];
        assert_eq!(says(g, &picks, |_| {}), "");
    }

    /// Smithy draws from an empty deck and discard pile, which takes the token, and with nothing
    /// to buy the turn ends in that step: the next hand is all five cards.
    #[test]
    fn an_empty_draw_that_ends_the_turn_takes_the_card_token_before_clean_up() {
        let mut g = Game::new(&["Baker", "Smithy"]);
        g.arrange(P0, &[id::SMITHY, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE], &[], &[], &[]);
        g.set_tokens(P0, 0, 0, CARD);
        g.set_tokens(P1, 0, 0, 0);
        g.drain(id::COPPER, 46);
        g.drain(id::CURSE, 10);
        g.until(P0, Phase::Action);
        assert_eq!(says(g, &[Choice::Card(id::SMITHY)], |_| {}), "");
    }

    /// A Pixie trashed for The River's Gift leaves nothing in hand or play, so the Clean-up shows no
    /// card before its draw, and the step stops in it, at the Gift. The token as it lay then is read.
    #[test]
    fn a_clean_up_that_discards_nothing_and_stops_reads_the_card_token() {
        for (mark, hand, at_cleanup) in [(CARD, 4, Lies::Yes), (0, 5, Lies::No)] {
            let mut g = Game::new(&["Pixie", "Relic"]);
            g.arrange(P0, &[id::PIXIE], &[id::COPPER; 12], &[], &[]);
            g.set_boons(&[id::THE_RIVERS_GIFT], &[]);
            // Pixie's own draw takes this one.
            g.set_tokens(P0, 0, 0, CARD);
            g.action_phase();
            g.step(Choice::Card(id::PIXIE));
            g.step(Choice::Card(id::THE_RIVERS_GIFT));
            g.set_tokens(P0, 0, 0, mark);
            g.until(P0, Phase::Buy);
            // The Gift's draw is a question of its own.
            g.ask_everything();
            let at_first = if mark == 0 { Lies::Yes } else { Lies::No };
            let mut r = TokenRecord { at_cleanup: at_first, ..TokenRecord::of(&g.s) };
            let (before, d) = (g.s, g.s.decision().expect("a decision"));
            let mut watched = Watched { inner: g.rng, journal: Journal::default() };
            g.s.step_with(Choice::Stop, &mut watched, &mut Steps::measuring()).expect("legal");
            let log = watched.journal.in_order_seen_by(P0);
            r.read(&before, &g.s, d, Choice::Stop, &log, None, &mut TrashRecord::default(), 0);
            assert_eq!((g.size(Loc::Hand(P0)), g.s.turn.phase, r.at_cleanup), (hand, Phase::Cleanup, at_cleanup));
        }
    }

    /// Relic's Attack reaches a player unless a Lighthouse lies before them.
    #[test]
    fn a_lighthouse_keeps_relics_token_off() {
        let cases: [(CardId, fn(&mut Game)); 2] =
            [(id::LIGHTHOUSE, |g| marks(g, P0, CARD)), (id::FESTIVAL, |g| marks(g, P0, 0))];
        for (theirs, spoil) in cases {
            let start = || {
                let mut g = Game::new(&["Relic", "Lighthouse", "Festival"]);
                g.arrange(P0, &[theirs], &[id::COPPER; 12], &[], &[]);
                g.arrange(P1, &[id::RELIC, id::COPPER], &[id::COPPER; 5], &[], &[]);
                g.action_phase();
                g.play(theirs);
                g.until(P1, Phase::Treasure);
                g
            };
            assert_eq!(says(start(), &[Choice::Card(id::RELIC)], |_| {}), "", "{}", theirs.name());
            assert_ne!(says(start(), &[Choice::Card(id::RELIC)], spoil), "", "{}", theirs.name());
        }
    }

    /// The next hand is one card short under the token, and the token is gone after it.
    #[test]
    fn the_token_record_counts_the_next_hand() {
        let g = holding(&[], (0, 0, CARD), Phase::Buy);
        assert_eq!(says(g, &[Choice::Stop], |_| {}), "");
        assert!(says(g, &[Choice::Stop], |g| marks(g, P0, CARD)).contains("holds"));
        let one_more = |g: &mut Game| g.arrange(P0, &[id::COPPER; 5], &[id::COPPER; 7], &[], &[]);
        assert!(says(g, &[Choice::Stop], one_more).contains("next hand of 5"));
        let none = holding(&[], (0, 0, 0), Phase::Buy);
        let one_less = |g: &mut Game| g.arrange(P0, &[id::COPPER; 4], &[id::COPPER; 8], &[], &[]);
        assert!(says(none, &[Choice::Stop], one_less).contains("next hand of 4"));
    }
}
