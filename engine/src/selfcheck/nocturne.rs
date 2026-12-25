//! What the Nocturne cards that play in every phase owe and count, taken from the choices and the
//! public log and compared with what the step left (`docs/rules/cards/nocturne.md`): the Boons
//! turned over and received, Idol's side, Fool's three, Pixie's two, the draws at Cursed
//! Village, Tragic Hero's eight, and Shepherd's two cards for each one discarded.

use super::{cards_due, goes_on_around, mate_left, reckless_pile, Entry, Verb};
use crate::chance::FateDeck;
use crate::decision::{Asker, Choice, Decision};
use crate::frame::Frame;
use crate::ids::{id, info, CardId, Player, StateCard, Types};
use crate::state::State;
use crate::turn::{EngineFrame, Phase, When};
use crate::view::Play;
use crate::zones::Loc;

/// Whether the other player's Enchantress is in play: the Action then does something else.
fn enchanted(s: &State, p: Player) -> bool {
    s.slot_of(id::ENCHANTRESS).is_some_and(|k| s.count(Loc::InPlay(p.other()), k) > 0)
}

/// Whether a Reckless Shop on the stack of `s` has still to draw its card again.
fn shop_again(s: &State) -> bool {
    reckless_pile(s) == Some(id::SHOP)
        && s.stack.as_slice().iter().any(|f| {
            matches!(f, Frame::Engine(EngineFrame::Playing { me, follow, .. }) if *follow > 0 && s.id(me.card()) == id::SHOP)
        })
}

/// Shepherd's draws and what they should have been, when they differ: `owed` by its discards, as
/// far as there were cards at the choice made in `before`: the last of its own, or with `waited` the
/// last in the windows of its discards. Its draws end where the Clean-up or another play begins in
/// `log`. Without a new play only a Reckless Shop around it
/// adds one card, and a First Mate draws up to six.
pub(super) fn wrong_draws(
    before: &State,
    s: &State,
    p: Player,
    owed: u32,
    waited: bool,
    log: &[Entry],
) -> Option<(u32, u32)> {
    let after = |e: &&Entry| !matches!(e, Entry::Played { .. } | Entry::Moved { verb: Verb::Cleanup, .. });
    let moved = |v: Verb| -> u32 {
        log.iter()
            .take_while(after)
            .filter_map(|e| match e {
                Entry::Moved { player, verb, count, .. } if (*player, *verb) == (p, v) => Some(u32::from(*count)),
                _ => None,
            })
            .sum()
    };
    let drawn = moved(Verb::Draw);
    let there = u32::from(before.size(Loc::Deck(p)) + before.size(Loc::Discard(p)));
    // The cards discarded can be drawn too. Once a window asked they are there, and what it brings is.
    let there = if waited {
        // A Market Square that answers goes there itself.
        (there + moved(Verb::Gain) + moved(Verb::Discard)).saturating_sub(moved(Verb::Trash))
    } else {
        there + owed / 2
    };
    let want = u32::from(cards_due(before, p, &[], owed as u16)).min(there);
    let cleaned = log.iter().any(|e| matches!(e, Entry::Moved { verb: Verb::Cleanup, .. }));
    let six = mate_left(before, s) && (cleaned || s.size(Loc::Hand(p)) == 6);
    let right = drawn == want || drawn > want && (shop_again(before) && drawn == want + 1 || six);
    (!right).then_some((drawn, want))
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct NocturneRecord {
    /// Druid's three, whose receipts are `DruidRecord`'s.
    three: Option<[CardId; 3]>,
    /// Boons to be turned over and received from the deck, and those the log has shown.
    turned: [u32; 2],
    received: [u32; 2],
    /// The Boons of the play counted last, taken back when a Way is used instead.
    last: [u32; 2],
    /// Idols put into play in the turn in progress.
    idols: u32,
    lost: Option<Player>,
    /// The card the choice of the step takes from a hand to play it.
    picked: Option<CardId>,
    /// The step's answer trades a Pixie for its Boon.
    pixie: bool,
    /// A Cursed Village played where its own draws could not be counted, until the next decision
    /// of the turn.
    village: Option<Player>,
    /// A Tragic Hero that has to gain, and whether that was counted at its play; if not, the hand
    /// at the next decision of the turn says it.
    hero: Option<(Player, bool)>,
    hero_asked: bool,
    /// The player of the latest play, a Tragic Hero's: what they discard now was in the hand it
    /// drew to.
    discards: Option<Player>,
    /// Cards that left its player's hand since the Tragic Hero was trashed, for a Market Square.
    reacted: u16,
    /// Cards Shepherd's discards owe; and while a window of one asks (a Tunnel's), the windows of a
    /// discard and of a gain that were open under it.
    shepherd: Option<(Player, u32, Option<[usize; 2]>)>,
    wrong: Option<&'static str>,
    /// The Tragic Heroes and Pixies of a Reckless pile that trashed themselves.
    pub(super) reckless_gone: u64,
}

const CARDS: [CardId; 9] = [
    id::BARD,
    id::IDOL,
    id::PIXIE,
    id::FOOL,
    id::CURSED_VILLAGE,
    id::TRAGIC_HERO,
    id::SHEPHERD,
    id::LOST_IN_THE_WOODS,
    id::TRACKER,
];

impl NocturneRecord {
    pub(super) fn of(s: &State) -> Option<NocturneRecord> {
        CARDS.iter().any(|&c| s.slot_of(c).is_some()).then(|| NocturneRecord {
            three: s.fate.druid.map(|three| three.map(|b| b.id())),
            ..NocturneRecord::default()
        })
    }

    /// The Tragic Heroes and Pixies each player trashed, which no choice of the trash names.
    pub(super) fn trashes(&mut self, before: &State, log: &[Entry]) -> [u64; 2] {
        let mut by = [0; 2];
        for e in log {
            if let Entry::Moved { player, verb: Verb::TrashThis, count, cards, .. } = e {
                let own = [id::TRAGIC_HERO, id::PIXIE].into_iter().find(|c| cards.contains(c));
                if let Some(own) = own {
                    by[player.index()] += u64::from(*count);
                    self.reckless_gone += u64::from(reckless_pile(before) == Some(own));
                }
            }
        }
        by
    }

    /// A choice made in `s`; `None` for one the run loop made inside a step.
    pub(super) fn see(&mut self, s: Option<&State>, d: Decision, c: Choice) {
        let p = d.subject;
        if s.is_some() {
            self.pixie = matches!((d.kind.asker, c), (Asker::Card(id::PIXIE), Choice::Card(_)));
        }
        if c.is_token_move(d.kind) {
            return;
        }
        if let (Some(_), Choice::Card(card)) = (s, c) {
            let hand = match (d.kind.asker, d.kind.step) {
                (Asker::Turn(Phase::Action), 0) => true,
                (Asker::Card(by), 0) => [
                    id::THRONE_ROOM,
                    id::KINGS_COURT,
                    id::CROWN,
                    id::PROCESSION,
                    id::SPECIALIST,
                    id::SHOP,
                    id::CONCLAVE,
                ]
                .contains(&by),
                _ => false,
            };
            self.picked = hand.then_some(card);
        }
        match (d.kind.asker, d.kind.step, c) {
            (Asker::Turn(_), 2, Choice::Card(_)) => {
                self.turned[0] -= std::mem::take(&mut self.last[0]);
                self.received[0] -= std::mem::take(&mut self.last[1]);
                (self.village, self.hero) = (None, None);
            }
            (Asker::Card(id::LOST_IN_THE_WOODS), _, Choice::Card(_)) => {
                self.turned[0] += 1;
                self.received[0] += 1;
            }
            (Asker::Card(id::TRAGIC_HERO), _, _) => {
                if s.is_some_and(|s| s.size(Loc::Hand(p)) + self.reacted < 8) {
                    self.wrong = Some("Tragic Hero gained with fewer than eight cards");
                }
                self.hero_asked = true;
            }
            // The trash of the Hero itself wakes Sewers, which takes a card before the Treasure.
            (Asker::Card(id::SEWERS), _, Choice::Card(_)) => self.reacted += 1,
            (Asker::Card(id::SHEPHERD), _, _) => {
                if let Some(s) = s {
                    let n = u32::from(s.selected_count(p)) + u32::from(c != Choice::Stop);
                    self.shepherd = Some((p, 2 * n, None));
                }
            }
            _ => {}
        }
    }

    /// A Cursed Village or a Tragic Hero played, `after` its entry of the log. `counted`: it left
    /// the hand of `before` by the choice of the step, so its own draws are told from that hand and
    /// the cards there were to draw. Else the hand at the next decision of the turn is read, unless
    /// a card around the play has still to draw: then neither a short draw nor a missing gain is
    /// seen.
    fn drawing(&mut self, before: &State, p: Player, card: CardId, after: &[Entry], counted: bool) {
        let around = goes_on_around(before, card);
        if !counted {
            if !around && card == id::CURSED_VILLAGE {
                self.village = Some(p);
            } else if !around {
                self.hero = Some((p, false));
            }
            return;
        }
        let held = before.size(Loc::Hand(p)) - 1;
        let there = before.size(Loc::Deck(p)) + before.size(Loc::Discard(p));
        if card == id::TRAGIC_HERO {
            let passes = 1 + u16::from(reckless_pile(before) == Some(card));
            if held + cards_due(before, p, &[], 3 * passes).min(there) >= 8 {
                self.hero = Some((p, true));
            }
            return;
        }
        let own = there.min(6u16.saturating_sub(held));
        // A card around that draws again with no new play is a Reckless Shop, one card.
        let want = own + u16::from(shop_again(before) && there > own);
        // The log has one entry a card drawn, so the Shop's card is not told from the Village's.
        let drew: u16 = after
            .iter()
            .take_while(|e| matches!(e, Entry::Moved { verb: Verb::Draw | Verb::Shuffle, .. }))
            .map(|e| match e {
                Entry::Moved { player, verb: Verb::Draw, count, .. } if *player == p => *count,
                _ => 0,
            })
            .sum();
        if drew != want {
            self.wrong = Some("the cards drawn at a Cursed Village");
        }
    }

    /// The first difference after the step from `before` to `s`, whose public log is `log`. `other`:
    /// the place in it of a play whose instructions do not run (`replaced`).
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        (log, other): (&[Entry], Option<usize>),
    ) -> Option<String> {
        if s.turn.number != before.turn.number {
            self.idols = 0;
        }
        let (picked, mut first) = (self.picked.take(), true);
        for (i, e) in log.iter().enumerate() {
            match e {
                Entry::Played { player, card, how } => {
                    let of_pick = std::mem::take(&mut first) && *how == Play::Entered && picked == Some(*card);
                    let times = 1 + u32::from(reckless_pile(before) == Some(*card));
                    let (turned, received) = match *card {
                        id::BARD | id::TRACKER => (times, times),
                        id::PIXIE => (times, 0),
                        id::FOOL if self.lost != Some(*player) => (3, 3),
                        // One played again is the same Idol in play.
                        id::IDOL => {
                            self.idols += u32::from(*how == Play::Entered);
                            let odd = u32::from(self.idols % 2 == 1) * times;
                            (odd, odd)
                        }
                        _ => (0, 0),
                    };
                    // Another play before the next check may draw: a hand read then says nothing.
                    self.village = None;
                    self.hero = self.hero.filter(|&(_, counted)| counted);
                    self.turned[0] += turned;
                    self.received[0] += received;
                    self.last = [turned, received];
                    self.discards = (*card == id::TRAGIC_HERO).then_some(*player);
                    if self.discards.is_some() {
                        self.reacted = 0;
                    }
                    if [id::CURSED_VILLAGE, id::TRAGIC_HERO].contains(card) && !enchanted(before, *player) {
                        self.drawing(
                            before,
                            *player,
                            *card,
                            &log[i + 1..],
                            of_pick && !before.has_way() && other != Some(i),
                        );
                    }
                }
                Entry::Moved { verb: Verb::Trash | Verb::TrashThis, cards, .. }
                    if self.pixie && cards.contains(&id::PIXIE) =>
                {
                    self.received[0] += 2;
                }
                Entry::Moved { player, verb: Verb::Discard, count, .. } if self.discards == Some(*player) => {
                    self.reacted += count;
                }
                Entry::State { player, state: StateCard::LostInTheWoods, taken } => {
                    self.lost = taken.then_some(*player);
                }
                Entry::Fate { deck: FateDeck::Boons, .. } => self.turned[1] += 1,
                Entry::Received { fate, .. } if info(*fate).types.has(Types::BOON) => {
                    self.received[1] += u32::from(self.three.is_none_or(|three| !three.contains(fate)));
                }
                _ => {}
            }
        }
        if let Some(wrong) = self.wrong {
            return Some(wrong.to_string());
        }
        if let Some((p, owed, waited)) = self.shepherd {
            let whens = [When::Discard, When::Gain];
            let outer = waited.unwrap_or_else(|| whens.map(|w| super::outer_windows(before, s, w)));
            // A window of its discards opens before its draws. Once they are in the log it is about something
            // later: a Souk gained for the trashed Shepherd.
            let asks = whens.into_iter().zip(outer).any(|(w, n)| super::asks_above(s, w, n));
            let wrong = wrong_draws(before, s, p, owed, waited.is_some(), log);
            if asks && wrong.is_some() {
                self.shepherd = Some((p, owed, Some(outer)));
            } else if s.selected_count(p) == 0 {
                self.shepherd = None;
                if let Some((drawn, want)) = wrong {
                    return Some(format!("Shepherd drew {drawn}, {want} owed by its discards"));
                }
            }
        }
        // March plays in the Buy phase, and the turn can end with no decision of its own after it.
        if s.turn.number != before.turn.number {
            (self.village, self.hero) = (None, None);
        }
        let asks = s.decision().map(|d| (d.kind.asker, d.kind.step));
        if !matches!(asks, None | Some((Asker::Turn(Phase::Action | Phase::Treasure | Phase::Buy | Phase::Night), 0))) {
            // What a trash by Procession sets off can take cards from the hand before the next check.
            let gone = |e: &Entry| matches!(e, Entry::Moved { verb: Verb::TrashThis, cards, .. } if cards.contains(&id::CURSED_VILLAGE));
            self.village.take_if(|_| log.iter().any(gone));
            // A Specialist asks as soon as the play is over, and what the copy it gains brings (a Hex) can
            // take cards from the hand too.
            let over = asks == Some((Asker::Card(id::SPECIALIST), 2));
            return if over { self.village_stopped_short(s) } else { None };
        }
        self.last = [0; 2];
        if self.turned[0] != self.turned[1] || self.received[0] != self.received[1] {
            return Some(format!("Boons turned over (owed, shown) {:?} and received {:?}", self.turned, self.received));
        }
        let same_turn = s.turn.number == before.turn.number && s.result.is_none();
        if let Some(short) = self.village_stopped_short(s).filter(|_| same_turn) {
            return Some(short);
        }
        let treasure = [id::COPPER, id::SILVER, id::GOLD]
            .iter()
            .any(|&c| s.slot_of(c).is_some_and(|k| s.count(Loc::Supply, k) > 0));
        let asked = std::mem::take(&mut self.hero_asked);
        if let Some((p, counted)) = self.hero.take().filter(|_| same_turn && treasure && !asked) {
            if counted || s.size(Loc::Hand(p)) >= 8 {
                return Some(format!("Tragic Hero gained nothing with {} cards in hand", s.size(Loc::Hand(p))));
            }
        }
        None
    }

    /// The latest Cursed Village is over with fewer than six cards in hand and some left to draw.
    fn village_stopped_short(&mut self, s: &State) -> Option<String> {
        let p = self.village.take()?;
        let (hand, left) = (s.size(Loc::Hand(p)), s.size(Loc::Deck(p)) + s.size(Loc::Discard(p)));
        (hand < 6 && left > 0).then(|| format!("{hand} cards in hand after Cursed Village"))
    }
}
