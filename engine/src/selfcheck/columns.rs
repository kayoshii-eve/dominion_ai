//! The self-check's record of the piles of several kinds: the order of each, kept from the setup
//! the rulebook gives and the public log, never from the engine's column, which it is compared
//! with after every step. With it, what the Supply offers of such a pile, how many Supply piles
//! are empty, and the victory tokens the cards of these piles give when they are gained or trashed.

use crate::decision::{Asker, Choice, Decision, Legal};
use crate::ids::{id, info, CardId, Player, Slot, Types};
use crate::state::State;
use crate::turn::Phase;
use crate::view::{Entry, Play, Verb};
use crate::zones::Loc;

/// Each pile from the top down with two players, written out here apart from setup's table
/// (Dominion-Empires-Rules p.4, p.5).
const COLUMNS: [&[(CardId, u8)]; 3] = [
    &[(id::SETTLERS, 5), (id::BUSTLING_VILLAGE, 5)],
    &[(id::PATRICIAN, 5), (id::EMPORIUM, 5)],
    &[
        (id::HUMBLE_CASTLE, 1),
        (id::CRUMBLING_CASTLE, 1),
        (id::SMALL_CASTLE, 1),
        (id::HAUNTED_CASTLE, 1),
        (id::OPULENT_CASTLE, 1),
        (id::SPRAWLING_CASTLE, 1),
        (id::GRAND_CASTLE, 1),
        (id::KINGS_CASTLE, 1),
    ],
];

/// The card that names the pile of `c`: its first, or `c` itself for a pile of one kind.
pub(super) fn heading(c: CardId) -> CardId {
    COLUMNS.iter().find(|p| p.iter().any(|&(k, _)| k == c)).map_or(c, |p| p[0].0)
}

/// `heading` of a kind of the game, as a kind.
pub(super) fn heading_slot(s: &State, k: Slot) -> Slot {
    s.slot_of(heading(s.id(k))).unwrap_or(k)
}

/// The cards left in the pile that `heading` names, of every kind.
pub(super) fn left_in_pile(s: &State, heading: CardId) -> u16 {
    let kinds = COLUMNS.iter().find(|p| p[0].0 == heading).map_or(vec![heading], |p| p.iter().map(|c| c.0).collect());
    kinds.into_iter().filter_map(|c| s.slot_of(c)).map(|k| u16::from(s.count(Loc::Supply, k))).sum()
}

#[derive(Clone, Debug, Default)]
pub(super) struct ColumnRecord {
    /// The piles of the game, each from the bottom up, with the card that names it.
    piles: Vec<(CardId, Vec<CardId>)>,
    /// Salt the Earth was bought and has not trashed: the next card trashed is the Supply's.
    salted: bool,
    /// Victory tokens the gains and trashes gave.
    pub(super) tokens: [i64; Player::COUNT],
}

impl ColumnRecord {
    /// The record at the start of a game with such a pile; `None` in a game without.
    pub(super) fn of(s: &State) -> Option<ColumnRecord> {
        let mouse = s.landscapes.mouse.map(|m| s.id(m));
        let there = |p: &&&[(CardId, u8)]| s.slot_of(p[0].0).is_some() && mouse != Some(p[0].0);
        let up = |p: &&[(CardId, u8)]| {
            let cards = p.iter().rev().flat_map(|&(c, n)| (0..n).map(move |_| c));
            (p[0].0, cards.collect::<Vec<_>>())
        };
        let piles: Vec<_> = COLUMNS.iter().filter(there).map(up).collect();
        (!piles.is_empty()).then(|| ColumnRecord { piles, ..ColumnRecord::default() })
    }

    fn pile(&mut self, c: CardId) -> Option<&mut Vec<CardId>> {
        self.piles.iter_mut().find(|p| p.0 == heading(c)).map(|p| &mut p.1)
    }

    fn take(&mut self, c: CardId) -> Option<String> {
        let pile = self.pile(c)?;
        if pile.last() == Some(&c) {
            pile.pop();
            return None;
        }
        Some(format!("{} left its pile from under {:?}", c.name(), pile.last().map(|t| t.name())))
    }

    /// What is wrong with the offer of a purchase: a card that lies under another.
    pub(super) fn offered(&self, d: Decision, legal: &Legal) -> Option<String> {
        if (d.kind.asker, d.kind.step) != (Asker::Turn(Phase::Buy), 0) {
            return None;
        }
        let covered = |c: &Choice| match c {
            Choice::Card(c) => self.piles.iter().any(|(h, pile)| *h == heading(*c) && pile.last() != Some(c)),
            _ => false,
        };
        legal.as_slice().iter().find(|c| covered(c)).map(|c| format!("{c:?} is offered from under another card"))
    }

    /// The first difference after the step from `before` to `s`, whose acts are `log`.
    pub(super) fn differs(&mut self, before: &State, s: &State, log: &[Entry]) -> Option<String> {
        // Actions in play at each act: those before the step, those the step played or took out.
        let is_action = |c: CardId| before.slot_of(c).is_some_and(|k| before.types_of(k).has(Types::ACTION));
        let mut actions = [Player::P0, Player::P1].map(|p| i64::from(before.count_of(Loc::InPlay(p), Types::ACTION)));
        let mut wrong = None;
        for (i, e) in log.iter().enumerate() {
            match e {
                Entry::Played { player, card, how: Play::Entered } if is_action(*card) => actions[player.index()] += 1,
                Entry::Bought { event: id::SALT_THE_EARTH, .. } => self.salted = true,
                Entry::Moved { player, verb, cards, .. } => {
                    let p = player.index();
                    match verb {
                        Verb::Gain | Verb::Inherit => {
                            for &c in cards {
                                wrong = wrong.or(self.take(c));
                            }
                        }
                        Verb::Trash if std::mem::take(&mut self.salted) => {
                            for &c in cards {
                                wrong = wrong.or(self.take(c));
                            }
                        }
                        Verb::LeavePlay | Verb::ReturnFromPlay => {
                            for &c in cards {
                                if let Some(pile) = self.pile(c) {
                                    pile.push(c);
                                }
                            }
                        }
                        _ => {}
                    }
                    if matches!(verb, Verb::LeavePlay | Verb::TrashThis) {
                        actions[p] -= cards.iter().filter(|&&c| is_action(c)).count() as i64;
                    }
                    let trashed =
                        matches!(verb, Verb::Trash | Verb::TrashThis | Verb::TrashTogether | Verb::TrashFromDeck);
                    for &c in cards {
                        self.tokens[p] += match c {
                            id::CRUMBLING_CASTLE if trashed || *verb == Verb::Gain => 1,
                            id::EMPORIUM if *verb == Verb::Gain && actions[p] >= 5 => 2,
                            id::GRAND_CASTLE if *verb == Verb::Gain => shown_victories(before, *player, &log[i..]),
                            _ => 0,
                        };
                    }
                }
                _ => {}
            }
        }
        wrong.or_else(|| self.piles_differ(s)).or_else(|| {
            let (has, want) = (usize::from(s.empty_supply_piles()), super::empty_piles(s));
            (has != want).then(|| format!("{has} empty Supply piles, {want} by the cards left"))
        })
    }

    fn piles_differ(&self, s: &State) -> Option<String> {
        self.piles.iter().find_map(|(heading, want)| {
            let names = |cards: &[CardId]| cards.iter().map(|c| c.name()).collect::<Vec<_>>().join(", ");
            let column = s.slot_of(*heading).and_then(|k| s.zones.column(k));
            let has: Vec<CardId> = column.unwrap_or_default().iter().map(|&k| s.id(k)).collect();
            if has != *want {
                return Some(format!("the pile from the bottom up is {}; by the moves {}", names(&has), names(want)));
            }
            let mut kinds = s.kinds.slots().filter(|&k| super::columns::heading(s.id(k)) == *heading);
            let wrong = kinds.find(|&k| s.in_supply(k) != (want.last() == Some(&s.id(k))))?;
            Some(format!("{} is or is not to be had, with {:?} on top", s.id(wrong).name(), want.last()))
        })
    }
}

/// The Victory cards a Grand Castle counts: those of the hand its gainer shows next, and those in
/// play, which no step changes with the gain.
fn shown_victories(before: &State, p: Player, log: &[Entry]) -> i64 {
    let shown = log.iter().find_map(|e| match e {
        Entry::Moved { player, verb: Verb::RevealHand, cards, .. } if *player == p => Some(cards),
        _ => None,
    });
    let hand = shown.map_or(0, |cards| cards.iter().filter(|&&c| info(c).types.has(Types::VICTORY)).count() as i64);
    hand + i64::from(before.count_of(Loc::InPlay(p), Types::VICTORY))
}
