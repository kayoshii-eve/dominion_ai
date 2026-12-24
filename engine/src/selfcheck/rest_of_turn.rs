//! The self-check's record of what Change, Credit, Groundskeeper and Galleria count or give, from
//! the rules and apart from the card files (`docs/rules/cards/rising_sun.md`, `allies.md`,
//! `empires.md`): the Debt of Change and Credit, which `DebtRecord` then holds the engine to, the
//! victory tokens of Groundskeeper, compared with the trash record's at the end, and the Buys
//! Galleria adds to a purchase. The other cards of the unit are made of verbs other records judge.

use super::{chooses_way, has_landscape, is_landscape, reckless_pile};
use crate::decision::{Asker, Choice, Decision};
use crate::ids::{id, CardId, Cost, Player, Slot, Types};
use crate::state::State;
use crate::turn::Phase;
use crate::view::{Entry, Verb};

/// The cards with a +Buy of their own at a gain, beside which Galleria's Buys are not judged.
const OTHER_BUYS: [CardId; 3] = [id::FORUM, id::NOMADS, id::CAVALRY];

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct RestRecord {
    /// Victory tokens Groundskeeper owes each player over the game.
    pub(super) tokens: [i64; Player::COUNT],
    /// The Debt the choices of this step give the turn's controller.
    debt: i64,
    turn: u16,
    /// Registrations of Groundskeeper and Galleria in this turn: one a play.
    keepers: i64,
    gallerias: i64,
    /// The latest play, if it was one of those two, which a Way may replace.
    latest: Option<CardId>,
    /// The card Change trashed, until it gains.
    trashed: Option<Slot>,
    /// A purchase while a Galleria counts: the Buys before it and the cards of 3 or 4 gained.
    bought: Option<(i64, i64)>,
}

impl RestRecord {
    pub(super) fn of(s: &State) -> Option<RestRecord> {
        let cards = [id::CHANGE, id::GALLERIA, id::GROUNDSKEEPER].iter().any(|&c| s.slot_of(c).is_some());
        (cards || has_landscape(s, id::CREDIT)).then(RestRecord::default)
    }

    pub(super) fn take_debt(&mut self) -> i64 {
        std::mem::take(&mut self.debt)
    }

    /// A choice, the agent's or the run loop's own, made in `before`.
    pub(super) fn see(&mut self, before: &State, d: Decision, c: Choice) {
        if c != Choice::Stop && chooses_way(before).is_some() {
            if let Some(card) = self.latest.take() {
                let n = 1 + i64::from(reckless_pile(before) == Some(card));
                *self.count_of(card) -= n;
            }
        }
        let (Asker::Card(by), Choice::Card(card)) = (d.kind.asker, c) else { return };
        let Some(k) = before.slot_of(card) else { return };
        let coins = |k: Slot| i64::from(before.cost_of(k).coins);
        match (by, d.kind.step) {
            (id::CHANGE, 1) => self.trashed = Some(k),
            (id::CHANGE, 2) => self.debt += self.trashed.take().map_or(0, |t| coins(k) - coins(t)),
            (id::CREDIT, 0) => self.debt += coins(k),
            _ => {}
        }
    }

    fn count_of(&mut self, card: CardId) -> &mut i64 {
        if card == id::GALLERIA {
            &mut self.gallerias
        } else {
            &mut self.keepers
        }
    }

    /// The first difference after the choice `c` of `d`, made in `before`, led to `s`.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        log: &[Entry],
    ) -> Option<String> {
        if before.turn.number != self.turn {
            let RestRecord { tokens, debt, latest, trashed, .. } = *self;
            *self = RestRecord { tokens, debt, latest, trashed, turn: before.turn.number, ..RestRecord::default() };
        }
        let player = before.turn.player;
        let same_turn = s.turn.number == before.turn.number;
        let buys_card = (d.kind.asker, d.kind.step) == (Asker::Turn(Phase::Buy), 0)
            && matches!(c, Choice::Card(card) if !is_landscape(card));
        if buys_card && self.gallerias > 0 && !OTHER_BUYS.iter().any(|&o| s.slot_of(o).is_some()) {
            self.bought = Some((i64::from(before.turn.buys), 0));
        }
        let mut played = false;
        for e in log {
            match e {
                Entry::Played { player: p, card, .. } => {
                    played = true;
                    self.latest = None;
                    if *p == player && (*card == id::GALLERIA || *card == id::GROUNDSKEEPER) {
                        self.latest = Some(*card);
                        *self.count_of(*card) += 1 + i64::from(reckless_pile(s) == Some(*card));
                    }
                }
                Entry::Moved { player: p, verb: Verb::Gain | Verb::GainFromTrash, cards, .. } if *p == player => {
                    for k in cards.iter().filter_map(|&card| before.slot_of(card)) {
                        if before.types_of(k).has(Types::VICTORY) {
                            self.tokens[player.index()] += self.keepers;
                        }
                        if [Cost::coins(3), Cost::coins(4)].contains(&before.cost_of(k)) {
                            if let Some((_, n)) = &mut self.bought {
                                *n += 1;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        // A card played on the way may bring Buys of its own.
        if !same_turn || played {
            self.bought = None;
        }
        let back = s.decision().is_some_and(|d| (d.kind.asker, d.kind.step) == (Asker::Turn(Phase::Buy), 0));
        let (had, n) = self.bought.filter(|_| back)?;
        self.bought = None;
        let want = had - 1 + self.gallerias * n;
        (i64::from(s.turn.buys) != want).then(|| format!("{} Buys after a purchase, {want} with Galleria's", s.turn.buys))
    }
}
