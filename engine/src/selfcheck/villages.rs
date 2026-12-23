//! The self-check's record of what the cards of pool 63 give and gain, written out here apart from
//! the cards (`docs/rules/cards/hinterlands.md`, `docs/rules/cards/intrigue.md`): the counters
//! after a play, the coins of Mining Village and Nomads, and which cards Border Village, Farmland
//! and Inn may pick. Bridge's and Highway's cost cut is `TurnCounts`.

use crate::decision::{Asker, Choice, Decision};
use crate::ids::{id, info, CardId, Cost, Types};
use crate::state::State;
use crate::turn::Phase;
use crate::view::{Entry, Verb};
use crate::zones::Loc;

use super::reckless_pile;

/// Cards whose questions end in no coins but those of the card gained or trashed.
const COINLESS: [CardId; 8] =
    [id::BORDER_VILLAGE, id::CHAPEL, id::DEVELOP, id::FARMLAND, id::REMODEL, id::SOUK, id::UPGRADE, id::WORKSHOP];

#[derive(Clone, Debug, Default)]
pub(super) struct VillageRecord {
    /// Border Villages gained and picks made for them, since the last settling.
    gained: u32,
    picked: u32,
    /// The cost Farmland's pick must have, from the trash until the pick.
    two_more: Option<Cost>,
    wrong: Option<String>,
}

impl VillageRecord {
    pub(super) fn reads_moves(s: &State) -> bool {
        [id::BORDER_VILLAGE, id::MINING_VILLAGE, id::NOMADS].iter().any(|&c| s.slot_of(c).is_some())
    }

    /// A choice, the run loop's own too. `s`: the state before the step; `named`: the types and
    /// the cost of the card chosen, when it was asked.
    pub(super) fn see(&mut self, s: &State, d: Decision, c: Choice, named: Option<(Types, Cost)>) {
        let (Asker::Card(by), Choice::Card(card), Some((types, cost))) = (d.kind.asker, c, named) else { return };
        let fits = match (by, d.kind.step) {
            (id::BORDER_VILLAGE, 0) => {
                self.picked += 1;
                s.slot_of(by).is_some_and(|b| cost.lt(s.cost_of(b)))
            }
            (id::FARMLAND, 0) => {
                self.two_more = Some(cost.plus(2));
                true
            }
            (id::FARMLAND, 1) => self.two_more.take() == Some(cost) && card != id::FARMLAND,
            (id::INN, 1) => types.has(Types::ACTION),
            _ => true,
        };
        if !fits && self.wrong.is_none() {
            self.wrong = Some(format!("{} picked {}, which it may not", by.name(), card.name()));
        }
    }

    /// The first difference in the step the agent's choice `c` of `d` made, from `before` to
    /// `s`, showing `log`.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        log: &[Entry],
    ) -> Option<String> {
        if let Some(wrong) = self.wrong.take() {
            return Some(wrong);
        }
        for e in log {
            if let Entry::Moved { verb: Verb::Gain, cards, .. } = e {
                self.gained += cards.iter().filter(|&&c| c == id::BORDER_VILLAGE).count() as u32;
            }
        }
        // A turn that ends the game keeps its number after its Clean-up.
        let same_turn = s.turn.number == before.turn.number && s.turn.phase != Phase::Cleanup;
        if same_turn && s.status().over().is_none() && c != Choice::PAY_DEBT {
            if let Some(wrong) = counters(before, s, d, c, log) {
                return Some(wrong);
            }
        }
        self.required(s)
    }

    /// Both picks are required while a card fits. Read once the turn's own decision is back.
    fn required(&mut self, s: &State) -> Option<String> {
        let settled = s.decision().is_some_and(|d| matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 0);
        if !settled && s.status().over().is_none() {
            return None;
        }
        let (gained, picked) = (std::mem::take(&mut self.gained), std::mem::take(&mut self.picked));
        let two_more = self.two_more.take();
        let pile = |fits: &dyn Fn(Cost, CardId) -> bool| {
            let mut kinds = s.kinds.slots().filter(|&k| s.in_supply(k) && s.count(Loc::Supply, k) > 0);
            kinds.any(|k| fits(s.cost_of(k), s.id(k)))
        };
        if gained > picked {
            let limit = s.slot_of(id::BORDER_VILLAGE).map(|k| s.cost_of(k))?;
            if pile(&|cost, _| cost.lt(limit)) {
                return Some(format!("{gained} Border Villages gained gave {picked} cards"));
            }
        }
        let cost = two_more?;
        pile(&|c, card| c == cost && card != id::FARMLAND).then(|| format!("Farmland gained nothing for {cost:?}"))
    }
}

/// Actions, Buys and coins after a step of one of these cards: a play that asks nothing, the
/// answer of Mining Village, or a gain or trash of Nomads in a step that gives no other coins.
fn counters(before: &State, s: &State, d: Decision, c: Choice, log: &[Entry]) -> Option<String> {
    let coins = i64::from(before.turn.coins);
    let got = i64::from(s.turn.coins);
    if d.kind.asker == Asker::Card(id::MINING_VILLAGE) {
        let trashed = log.iter().any(
            |e| matches!(e, Entry::Moved { verb: Verb::TrashThis, cards, .. } if cards.contains(&id::MINING_VILLAGE)),
        );
        let want = coins + 2 * i64::from(trashed);
        return (got != want).then(|| format!("{got} coins after Mining Village, {want} by the trash"));
    }
    let played = log.iter().any(|e| matches!(e, Entry::Played { .. }));
    let nomads: usize = log
        .iter()
        .filter_map(|e| match e {
            Entry::Moved { player, verb: Verb::Gain | Verb::Trash | Verb::TrashTogether, cards, .. }
                if *player == before.turn.player =>
            {
                Some(cards.iter().filter(|&&c| c == id::NOMADS).count())
            }
            _ => None,
        })
        .sum();
    let paid = match (d.kind.asker, c) {
        (Asker::Turn(Phase::Buy), Choice::Card(card)) if !info(card).types.has(Types::EVENT) => {
            before.slot_of(card).map(|k| i64::from(before.cost_of(k).coins))
        }
        (Asker::Card(by), _) if COINLESS.contains(&by) => Some(0),
        _ => None,
    };
    if let Some(paid) = paid.filter(|_| nomads > 0 && !played) {
        let want = coins - paid + 2 * nomads as i64;
        return (got != want).then(|| format!("{got} coins after {nomads} Nomads gained or trashed, {want} due"));
    }
    plays(before, s, d, c, log)
}

fn plays(before: &State, s: &State, d: Decision, c: Choice, log: &[Entry]) -> Option<String> {
    let Choice::Card(card) = c else { return None };
    let direct = d.kind.asker == Asker::Turn(Phase::Action) && d.kind.step == 0;
    let repeated = matches!(d.kind.asker, Asker::Card(by) if by == id::THRONE_ROOM || by == id::KINGS_COURT);
    let counted = [id::BRIDGE, id::NOMADS, id::SOUK].contains(&card);
    if !(direct || repeated) || !counted || before.has_way() || reckless_pile(before) == Some(card) {
        return None;
    }
    let mut entries = log.iter().filter(|e| matches!(e, Entry::Played { .. })).peekable();
    entries.peek()?;
    let mut n = 0u8;
    for e in entries {
        if !matches!(e, Entry::Played { card: c, .. } if *c == card) {
            return None;
        }
        n += 1;
    }
    // The card left the hand before it counted it.
    let held = i64::from(before.size(Loc::Hand(d.subject))) - 1;
    let [mut coins, mut buys] = [i64::from(before.turn.coins), i64::from(before.turn.buys)];
    for _ in 0..n {
        buys += 1;
        coins = match card {
            x if x == id::BRIDGE => coins + 1,
            x if x == id::NOMADS => coins + 2,
            _ => (coins + 7 - held).max(0),
        };
    }
    let want = [i64::from(before.turn.actions) - i64::from(direct), buys, coins];
    let got = [s.turn.actions.into(), s.turn.buys.into(), i64::from(s.turn.coins)];
    (got != want).then(|| format!("{}: Actions, Buys, coins {got:?}, {want:?} by the card", card.name()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfcheck::kit::{card, Game, P0};

    /// A wrong coin of each kind of step is reported, and the engine's own step is not.
    #[test]
    fn a_wrong_count_is_reported() {
        let check = |g: &mut Game, c: Choice| {
            let (before, d) = (g.s, g.s.decision().expect("a decision"));
            let log = g.logged(c);
            assert_eq!(counters(&before, &g.s, d, c, &log), None);
            let mut wrong = g.s;
            wrong.turn.coins += 1;
            assert!(counters(&before, &wrong, d, c, &log).is_some(), "{c:?}");
        };
        for hand in [id::BRIDGE, id::NOMADS, id::SOUK] {
            let mut g = Game::new(&[hand.name()]);
            g.arrange(P0, &[hand, id::ESTATE], &[], &[], &[]);
            g.action_phase();
            check(&mut g, card(hand));
        }
        let mut g = Game::new(&["Mining Village"]);
        g.arrange(P0, &[id::MINING_VILLAGE], &[id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::MINING_VILLAGE);
        check(&mut g, Choice::Mode(1));
        let mut g = Game::new(&["Nomads"]);
        g.buy_phase(P0, &[id::COPPER]);
        g.add_coins(4);
        g.set_buys(2);
        check(&mut g, card(id::NOMADS));
    }
}
