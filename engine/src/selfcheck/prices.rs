//! The self-check's record of what each card costs and is at every decision, worked out apart from
//! the engine's two readers (`State::cost_of`, `State::types_of`) from the rule documents
//! (`docs/rules/cards/prosperity.md`, "ターン中に変わるコスト"): the printed cost, a Peddler's own rule, the
//! reductions of the turn by the plays of the public log, and Cheap; the printed types, Charlatan's
//! Curse and Inheritance's Estate. And of what a purchase offers: what the turn's player can pay, and
//! no Grand Market with a Copper in play.
//!
//! The coins a purchase pays are those `cost_of` says, which this record holds to at the decision.

use super::{chooses_way, columns, reckless_pile, tallies, types_in_game};
use crate::decision::{Asker, Choice, Decision, Legal};
use crate::frame::Frame;
use crate::ids::{id, info, CardId, Cost, Slot, Types};
use crate::state::State;
use crate::turn::{Counter, EngineFrame, Flag, Phase, Step};
use crate::view::Entry;
use crate::zones::Loc;

/// The cards that take coins off a cost for the rest of the turn each time their instructions are
/// followed, and how many: off every card, off the Actions.
const CUTS: [(CardId, [u16; 2]); 4] =
    [(id::HIGHWAY, [1, 0]), (id::BRIDGE, [1, 0]), (id::INVENTOR, [1, 0]), (id::QUARRY, [0, 2])];

fn cut(card: CardId) -> Option<[u16; 2]> {
    CUTS.iter().find(|c| c.0 == card).map(|c| c.1)
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct PriceRecord {
    /// What the plays of this turn take off every card, and off an Action besides, those whose
    /// instructions are still to be followed among them.
    by_plays: [u16; 2],
}

impl PriceRecord {
    /// At the start of a game, or in the middle of a hand-built one.
    pub(super) fn of(s: &State) -> PriceRecord {
        PriceRecord { by_plays: [s.turn.cheaper.into(), s.turn.cheaper_actions.into()] }
    }

    fn follows(&mut self, s: &State, card: CardId, sign: i32) {
        let times = 1 + i32::from(reckless_pile(s) == Some(card));
        for (n, each) in self.by_plays.iter_mut().zip(cut(card).unwrap_or_default()) {
            *n = n.saturating_add_signed((sign * times * i32::from(each)) as i16);
        }
    }

    /// A choice in `s`: a play that uses a Way follows none of its card's instructions.
    pub(super) fn see(&mut self, s: &State, c: Choice) {
        if let Some(card) = chooses_way(s).filter(|_| c != Choice::Stop) {
            self.follows(s, s.id(card), -1);
        }
    }

    /// The plays of a step that led to `s`: `log`, of which the first `own` acts came before the turn
    /// that began in the step, if one did (`began`).
    pub(super) fn read(&mut self, s: &State, log: &[Entry], own: usize, began: bool) {
        let log = if began { &log[own.min(log.len())..] } else { log };
        if began {
            self.by_plays = [0; 2];
        }
        for e in log {
            if let Entry::Played { card, .. } = *e {
                self.follows(s, card, 1);
            }
        }
    }

    /// What the plays have taken off so far: less what a play still on the stack has not done yet.
    fn cuts(&self, s: &State) -> [u16; 2] {
        let mut now = self.by_plays;
        let mut waits = |card: Slot, times: u8| {
            for (n, each) in now.iter_mut().zip(cut(s.id(card)).unwrap_or_default()) {
                *n = n.saturating_sub(each * u16::from(times));
            }
        };
        let mut steps = [0u16; 2];
        for f in s.stack.as_slice() {
            match f {
                Frame::Engine(EngineFrame::Playing { me, follow, .. }) => waits(me.card(), *follow),
                Frame::Engine(EngineFrame::ChooseWay(w)) => waits(w.me.card(), w.follow),
                // Each cut a play has still to make is one step, whatever number the step holds.
                Frame::Engine(EngineFrame::Step(Step::Counter(Counter::Cheaper(_)))) => steps[0] += 1,
                Frame::Engine(EngineFrame::Step(Step::Counter(Counter::CheaperActions(_)))) => steps[1] += 2,
                _ => {}
            }
        }
        [now[0].saturating_sub(steps[0]), now[1].saturating_sub(steps[1])]
    }

    /// Whether `s` is in its turn's Buy phase, which begins with the Treasures: the phase that waits at
    /// the bottom of the stack for what is done in it.
    fn buy_phase(s: &State) -> bool {
        matches!(s.stack.as_slice().first(), Some(Frame::Engine(EngineFrame::Treasures(_) | EngineFrame::Buys(_))))
    }

    fn cost(s: &State, k: Slot, types: Types, cuts: [u16; 2], actions: u16) -> Cost {
        let card = s.id(k);
        let printed = info(card).cost.unwrap_or_default();
        let own = if card == id::PEDDLER { 2 * actions } else { 0 };
        let cheap = s.landscapes.traits.as_slice().iter();
        let cheap = cheap.filter(|&&(pile, i)| s.landscape_id(i) == id::CHEAP && pile == columns::heading_slot(s, k));
        let off = own + cuts[0] + if types.has(Types::ACTION) { cuts[1] } else { 0 } + cheap.count() as u16;
        Cost { coins: u16::from(printed.coins).saturating_sub(off) as u8, ..printed }
    }

    /// The types of each kind and its cost in `s`.
    fn all(&self, s: &State) -> Vec<(Slot, Types, Cost)> {
        Self::with(s, self.cuts(s), None)
    }

    /// `all` with these cuts, and without one card of the turn's player's in play, `gone`.
    fn with(s: &State, cuts: [u16; 2], gone: Option<Slot>) -> Vec<(Slot, Types, Cost)> {
        let p = s.turn.player;
        let types = |k: Slot| tallies::types(s, p, s.id(k));
        let in_play = |k: Slot| u16::from(s.count(Loc::InPlay(p), k).saturating_sub((gone == Some(k)).into()));
        let actions = if s.slot_of(id::PEDDLER).is_some() && Self::buy_phase(s) {
            s.kinds.slots().filter(|&k| types(k).has(Types::ACTION)).map(in_play).sum()
        } else {
            0
        };
        s.kinds.slots().map(|k| (k, types(k), Self::cost(s, k, types(k), cuts, actions))).collect()
    }

    /// What is wrong with the types and costs of `s`, at a decision or at the end of the game, when a
    /// card has the types it has in every turn.
    pub(super) fn differs(&self, s: &State) -> Option<String> {
        if s.result.is_some() {
            return s.kinds.slots().find_map(|k| {
                let (has, want) = (s.types_of(k), types_in_game(s, s.id(k)));
                (has != want).then(|| format!("{} is {has:?} at the end, {want:?} by the rules", s.id(k).name()))
            });
        }
        self.all(s).into_iter().find_map(|(k, types, cost)| {
            let (name, is, costs) = (s.id(k).name(), s.types_of(k), s.cost_of(k));
            if is != types {
                return Some(format!("{name} is {is:?}, {types:?} by the rules"));
            }
            (costs != cost).then(|| format!("{name} costs {costs:?} in {:?}, {cost:?} by the plays", s.phase()))
        })
    }

    /// What is wrong with the cards a purchase offers.
    pub(super) fn offered(&self, s: &State, d: Decision, legal: &Legal) -> Option<String> {
        if (d.kind.asker, d.kind.step) != (Asker::Turn(Phase::Buy), 0) {
            return None;
        }
        let t = &s.turn;
        let copper = s.slot_of(id::COPPER).is_some_and(|c| s.count(Loc::InPlay(t.player), c) > 0);
        let may = t.buys > 0 && s.tokens[t.player.index()].debt == 0;
        // Of a pile with an order only the top is sold, which `ColumnRecord` and the Ruins' and the
        // Knights' own records see to: here such a kind may be missing.
        let alone = |k: Slot| s.kinds.slots().filter(|&o| s.pile_of(o) == s.pile_of(k)).count() == 1;
        self.all(s).into_iter().find_map(|(k, types, cost)| {
            let card = s.id(k);
            let paid = u16::from(cost.coins) <= t.coins && (!cost.potion || t.potions > 0);
            let barred = card == id::GRAND_MARKET && copper || types.has(Types::ACTION) && t.has(Flag::NoActionBuys);
            let there = s.in_supply(k) && s.count(Loc::Supply, k) > 0;
            let (has, want) = (legal.as_slice().contains(&Choice::Card(card)), may && there && paid && !barred);
            let wrong = has && !want || want && !has && alone(k);
            wrong.then(|| format!("a purchase offers {}: {has}, {want} by the rules", card.name()))
        })
    }
}

/// The cost of `k` in `s` once `gone` has left the play area of the turn's player: a Peddler costs more
/// then.
pub(super) fn cost_without(s: &State, gone: Slot, k: Slot) -> Cost {
    let cuts = [s.turn.cheaper.into(), s.turn.cheaper_actions.into()];
    PriceRecord::with(s, cuts, Some(gone)).into_iter().find(|c| c.0 == k).map_or(Cost::default(), |c| c.2)
}

/// The state whose costs the end of a step from `before` to `s` is judged by. A step can run on into the
/// next phase or turn, where a Peddler costs something else and the turn's reductions are gone.
pub(super) fn priced<'a>(before: &'a State, s: &'a State) -> &'a State {
    let same = super::turn_goes_on(before, s) && PriceRecord::buy_phase(before) == PriceRecord::buy_phase(s);
    if same {
        s
    } else {
        before
    }
}

#[cfg(test)]
mod tests {
    use super::super::kit::*;
    use super::super::tests::{held, scene};
    use super::PriceRecord;
    use crate::chance::Rng;
    use crate::setup::Kingdom;

    const COPPERS: [CardId; 14] = [id::COPPER; 14];
    const STOP: Choice = Choice::Stop;

    /// P0 at its Action phase with three Actions, `hand`, and `discard` for a Courier to play from.
    fn ready(mut g: Game, hand: &[CardId], discard: &[CardId]) -> Game {
        g.arrange(P0, hand, &COPPERS, &[], discard);
        g.action_phase();
        g.set_actions(3);
        g
    }

    /// A Courier plays a Quarry in the Action phase, where the limits of the Actions that follow read
    /// the lower costs: a Workshop gains a Grand Market of six coins, once by its play, again by a Royal
    /// Carriage, and once by Way of the Mouse; an Overlord plays a King's Court of seven.
    #[test]
    fn a_quarry_of_the_action_phase_reaches_every_play_after_it() {
        let [courier, quarry, workshop] = [id::COURIER, id::QUARRY, id::WORKSHOP].map(card);
        let market = card(id::GRAND_MARKET);
        let piles = ["Courier", "Quarry", "Workshop", "Grand Market", "Royal Carriage"];
        let mut g = ready(Game::new(&piles), &[id::COURIER, id::WORKSHOP], &[id::QUARRY]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        let then = scene(g, &[courier, quarry, STOP, workshop, market, card(id::ROYAL_CARRIAGE), market]);
        assert_eq!(held(&then, Loc::Discard(P0), id::GRAND_MARKET), 2);

        let g = Game::mouse(&["Courier", "Quarry", "Grand Market", "Village"], "Workshop", Rules::default(), 17);
        let g = ready(g, &[id::COURIER, id::VILLAGE], &[id::QUARRY]);
        let script = [courier, STOP, quarry, card(id::VILLAGE), card(id::WAY_OF_THE_MOUSE), market];
        assert_eq!(held(&scene(g, &script), Loc::Discard(P0), id::GRAND_MARKET), 1);

        let g = Game::new(&["Courier", "Quarry", "Overlord", "King's Court", "Peddler"]);
        let g = ready(g, &[id::COURIER, id::OVERLORD, id::PEDDLER], &[id::QUARRY]);
        let peddler = card(id::PEDDLER);
        scene(g, &[courier, quarry, card(id::OVERLORD), card(id::KINGS_COURT), peddler]);
    }

    /// Two Quarries bring a King's Court to three coins, under Inheritance's limit of four.
    #[test]
    fn a_card_is_inherited_at_the_cost_of_the_purchase() {
        let mut g =
            ready(Game::traits(&["Quarry", "King's Court", "Smithy"], &["Inheritance"], &[]), &[id::QUARRY; 2], &[]);
        g.add_coins(5);
        let quarry = card(id::QUARRY);
        let then = scene(g, &[quarry, quarry, card(id::INHERITANCE), card(id::KINGS_COURT)]);
        assert_eq!(then.inherited(P0), crate::state::Heir::Bought(then.slot_of(id::KINGS_COURT)));
    }

    /// Every reduction at once, a Reckless Quarry's four among them, and a Highway played by a Way that
    /// lowers nothing. An Inventor asks before its own cut, and a throned one between its two.
    #[test]
    fn the_reductions_of_a_turn_add_up() {
        let (stop, ox) = (STOP, card(id::WAY_OF_THE_OX));
        let piles = ["Highway", "Bridge", "Inventor", "Quarry", "King's Court", "Throne Room", "Grand Market"];
        let on = [("Cheap", "King's Court"), ("Reckless", "Quarry")];
        let g = Game::traits(&piles, &["Way of the Ox", "Cheap", "Reckless"], &on);
        let hand = [id::HIGHWAY, id::HIGHWAY, id::BRIDGE, id::QUARRY];
        let [highway, bridge, quarry] = [id::HIGHWAY, id::BRIDGE, id::QUARRY].map(card);
        let script = [highway, ox, highway, stop, bridge, stop, quarry, card(id::KINGS_COURT)];
        assert_eq!(held(&scene(ready(g, &hand, &[]), &script), Loc::Discard(P0), id::KINGS_COURT), 1);
        let mut g = ready(Game::new(&piles), &[id::THRONE_ROOM, id::INVENTOR], &[]);
        g.add_coins(2);
        let [throne, inventor, silver, bought] = [id::THRONE_ROOM, id::INVENTOR, id::SILVER, id::QUARRY].map(card);
        scene(g, &[throne, inventor, silver, silver, bought]);
    }

    /// A Peddler trashed in the Buy phase is worth what it costs there, four with two Actions in play: a
    /// Crucible gives four coins, and a Farmland bought trashes it for a Gold. A Salvager of the Action
    /// phase before gives eight.
    #[test]
    fn a_trashed_peddler_is_read_at_its_cost_of_the_moment() {
        let [village, crucible, salvager] = [id::VILLAGE, id::CRUCIBLE, id::SALVAGER].map(card);
        let (peddler, farmland) = (card(id::PEDDLER), card(id::FARMLAND));
        let piles = ["Peddler", "Village", "Crucible", "Farmland", "Salvager"];
        let hand = [id::VILLAGE, id::VILLAGE, id::CRUCIBLE, id::PEDDLER];
        let mut g = ready(Game::new(&piles), &hand, &[]);
        scene(g, &[village, village, crucible, peddler]);
        [village, village, STOP, crucible, peddler].into_iter().for_each(|c| g.step(c));
        assert_eq!(g.coins(), 4);

        let mut g = ready(Game::new(&piles), &[id::VILLAGE, id::VILLAGE, id::PEDDLER], &[]);
        g.add_coins(6);
        let then = scene(g, &[village, village, farmland, peddler]);
        assert_eq!(held(&then, Loc::Discard(P0), id::GOLD), 1);

        let mut g = ready(Game::new(&piles), &[id::VILLAGE, id::VILLAGE, id::SALVAGER, id::PEDDLER], &[]);
        scene(g, &[village, village, salvager, peddler]);
        [village, village, salvager, peddler].into_iter().for_each(|c| g.step(c));
        assert_eq!(g.coins(), 8);
    }

    /// Credit reads the cost in the Buy phase: a Peddler with two Actions in play brings four Debt, and
    /// after a Tiara played a Quarry twice none.
    #[test]
    fn credit_owes_what_the_card_costs_in_the_buy_phase() {
        let [village, tiara, quarry, credit, peddler] =
            [id::VILLAGE, id::TIARA, id::QUARRY, id::CREDIT, id::PEDDLER].map(card);
        for (hand, script, debt) in [
            (vec![id::VILLAGE; 2], vec![village, village, STOP, credit, peddler], 4),
            (
                vec![id::VILLAGE, id::VILLAGE, id::TIARA, id::QUARRY],
                vec![village, village, tiara, quarry, STOP, credit, peddler],
                0,
            ),
        ] {
            let mut g = ready(Game::traits(&["Peddler", "Village", "Quarry", "Tiara"], &["Credit"], &[]), &hand, &[]);
            g.add_coins(2);
            let named: Vec<Choice> = script.iter().copied().filter(|&c| c != STOP).collect();
            scene(g, &named);
            g.set_buys(2);
            script.iter().for_each(|&c| g.step(c));
            assert_eq!((g.debt(P0), g.count(Loc::Discard(P0), id::PEDDLER)), (debt, 1), "{hand:?}");
        }
    }

    /// The first Action of the turn under an Enchantress follows none of its instructions: a Highway
    /// lowers nothing, the next one does, and a Quarry, no Action, always does.
    #[test]
    fn a_highway_an_enchantress_replaces_lowers_nothing() {
        let piles = ["Enchantress", "Highway", "Quarry", "King's Court"];
        let mut g = Game::with(&piles, Rules { auto_single: false }, 17);
        g.arrange(P0, &[id::ENCHANTRESS], &COPPERS, &[], &[]);
        g.arrange(P1, &[id::HIGHWAY, id::HIGHWAY, id::QUARRY, id::GOLD], &COPPERS, &[], &[]);
        let [enchantress, highway, quarry] = [id::ENCHANTRESS, id::HIGHWAY, id::QUARRY].map(card);
        let script = [enchantress, highway, enchantress, highway, quarry, card(id::GOLD), card(id::KINGS_COURT)];
        // Seven less one and two: the four coins buy it.
        assert_eq!(held(&scene(g, &script), Loc::Discard(P1), id::KINGS_COURT), 0, "as turn 2 starts");
        let (_, _, then) = super::super::tests::records_until(g, &script, 3);
        assert_eq!(held(&then.s, Loc::Discard(P1), id::KINGS_COURT), 1);
    }

    /// A step that ends the Action phase or the Buy phase changes what a Peddler costs, and what the step
    /// did is judged at the cost it had: no Action cheaper than the Underling a Barbarian trashed, though
    /// a Peddler is in the Buy phase that follows, and none than a free Peddler bought beside a Haggler,
    /// though it costs eight in the Night that follows.
    #[test]
    fn a_step_into_the_next_phase_is_judged_at_the_costs_of_its_own() {
        let [village, barbarian] = [id::VILLAGE, id::BARBARIAN].map(card);
        let mut g = Game::new(&["Barbarian", "Underling", "Peddler", "Village"]);
        g.arrange(P1, &[], &[id::UNDERLING], &COPPERS, &[]);
        let g = ready(g, &[id::VILLAGE, id::VILLAGE, id::BARBARIAN], &[]);
        assert_eq!(held(&scene(g, &[village, village, barbarian]), Loc::Trash, id::UNDERLING), 1);

        let g = Game::new(&["Haggler", "Peddler", "Village", "Crypt"]);
        let g = ready(g, &[id::VILLAGE, id::VILLAGE, id::VILLAGE, id::HAGGLER, id::CRYPT], &[]);
        let then = scene(g, &[village, village, village, card(id::HAGGLER), card(id::PEDDLER)]);
        assert_eq!(held(&then, Loc::Discard(P0), id::PEDDLER), 1);
    }

    /// A Peddler played in the Buy phase and sent back by Way of the Butterfly is no longer in play when
    /// the card is gained: it costs six with one other Action there, and brings a Bank, not a card of five.
    #[test]
    fn a_peddler_sent_back_is_read_at_its_cost_out_of_play() {
        let [village, toil, peddler, way] = [id::VILLAGE, id::TOIL, id::PEDDLER, id::WAY_OF_THE_BUTTERFLY].map(card);
        for (dear, banks) in [("Bank", 1), ("Moat", 0)] {
            let piles = ["Peddler", "Village", "Laboratory", "Market", dear];
            let g = Game::traits(&piles, &["Toil", "Way of the Butterfly"], &[]);
            let mut g = ready(g, &[id::VILLAGE, id::PEDDLER], &[]);
            g.add_coins(2);
            let then = scene(g, &[village, STOP, toil, peddler, way, Choice::Mode(0)]);
            assert_eq!(held(&then, Loc::Discard(P0), id::BANK), banks);
            assert_eq!(held(&then, Loc::Discard(P0), id::PEDDLER) + held(&then, Loc::Hand(P0), id::PEDDLER), 0);
        }
    }

    /// Curses under the records of what counts, trashes and plays Treasures.
    #[test]
    fn curses_are_treasures_to_every_record() {
        let (all, curse) = (Choice::Mode(0), card(id::CURSE));
        for (by, script) in [
            (id::BANK, vec![curse, curse, card(id::BANK)]),
            (id::MAGNATE, vec![card(id::MAGNATE), all]),
            (id::MINE, vec![card(id::MINE), curse, curse]),
            (id::RABBLE, vec![card(id::RABBLE), all]),
            (id::KINGS_CACHE, vec![card(id::KINGS_CACHE), curse, all]),
            (id::PENDANT, vec![curse, card(id::PENDANT)]),
            (id::ANVIL, vec![card(id::ANVIL), curse, card(id::SILVER)]),
            (id::TIARA, vec![card(id::TIARA), curse, curse]),
            (id::PLAZA, vec![card(id::PLAZA), curse]),
            (id::SCULPTOR, vec![card(id::SCULPTOR), curse]),
            (id::CHARLATAN, vec![card(id::CHARLATAN), all]),
        ] {
            let piles: &[&str] = if by == id::CHARLATAN { &["Charlatan"] } else { &["Charlatan", by.name()] };
            let mut g = Game::new(piles);
            g.arrange(P1, &[id::CURSE], &[&[id::CURSE, id::ESTATE, id::CURSE], &COPPERS[..]].concat(), &[], &[]);
            scene(ready(g, &[by, id::CURSE, id::CURSE], &[]), &script);
        }
    }

    /// The record fails on a reduction that did not come and on one that came twice, for one play, on a
    /// type that is not there, and on a purchase offered or kept back wrongly.
    #[test]
    fn the_price_record_finds_what_differs() {
        let mut g =
            ready(Game::new(&["Quarry", "Village", "Peddler", "Charlatan", "Grand Market"]), &[id::QUARRY], &[]);
        g.until(P0, Phase::Treasure);
        let mut r = PriceRecord::of(&g.s);
        let log = g.logged(card(id::QUARRY));
        let missing = r.differs(&g.s).unwrap_or_default();
        assert!(missing.contains(" costs "), "{missing}");
        r.read(&g.s, &log, 0, false);
        assert_eq!(r.differs(&g.s), None);
        let mut once = g;
        once.s.turn.cheaper_actions = 0;
        assert!(r.differs(&once.s).is_some_and(|e| e.contains("by the plays")));
        once.s.turn.cheaper_actions = 4;
        assert!(r.differs(&once.s).is_some_and(|e| e.contains("by the plays")));

        g.add_coins(8);
        g.until(P0, Phase::Buy);
        let (d, mut legal) = (g.s.decision().expect("a purchase"), g.s.legal());
        assert_eq!(r.offered(&g.s, d, &legal), None);
        let mut coppered = g;
        coppered.to_play(P0, id::COPPER);
        let barred = r.offered(&coppered.s, d, &legal).unwrap_or_default();
        assert!(barred.contains("Grand Market: true, false"), "{barred}");
        legal = coppered.s.legal();
        let kept = r.offered(&g.s, d, &legal).unwrap_or_default();
        assert!(kept.contains("Grand Market: false, true"), "{kept}");
    }

    /// Everything a cost, a type and the bar on a purchase are made of is public: each player's
    /// observation, dealt again at random, gives them all as they are, in both players' turns.
    #[test]
    fn each_player_can_tell_every_cost_and_type() {
        let shown = |g: &Game| {
            for viewer in [P0, P1] {
                for n in 0..3 {
                    let w = g.s.observe(viewer).determinize(&mut Rng::new(n));
                    for k in g.s.kinds.slots() {
                        assert_eq!((w.cost_of(k), w.types_of(k)), (g.s.cost_of(k), g.s.types_of(k)), "{:?}", g.s.id(k));
                    }
                    if g.asks().is_some_and(|a| a.1 == Asker::Turn(Phase::Buy)) {
                        assert!(w.legal().as_slice() == g.s.legal().as_slice(), "the purchases {viewer:?} works out");
                    }
                }
            }
        };
        let k = Kingdom::from_names(&["Quarry", "Peddler", "Charlatan", "Grand Market", "Village"], &["Inheritance"]);
        let mut g = Game::of(k.expect("runs"), Rules::default(), 17);
        g.set_heir(P0, id::VILLAGE);
        for p in [P0, P1] {
            g.arrange(p, &[id::VILLAGE, id::ESTATE, id::QUARRY, id::COPPER, id::CURSE], &COPPERS, &[], &[]);
        }
        g.action_phase();
        for p in [P0, P1] {
            shown(&g);
            g.play(id::VILLAGE);
            if p == P0 {
                g.play(id::ESTATE);
            }
            g.until(p, Phase::Treasure);
            g.set_buys(2);
            for c in [id::QUARRY, id::CURSE, id::COPPER] {
                shown(&g);
                g.step(card(c));
            }
            g.add_coins(8);
            g.until(p, Phase::Buy);
            shown(&g);
            g.refused(card(id::GRAND_MARKET));
            g.next_turn();
        }
    }

    /// Two worlds that differ in one card of P0's hand, the other's card being in the deck, look the same
    /// to P1 until the card is played.
    #[test]
    fn a_hand_tells_nothing_through_a_cost_or_a_purchase() {
        let game = |[held, below]: [CardId; 2]| {
            let mut g = Game::new(&["Quarry", "Peddler", "Charlatan", "Grand Market"]);
            g.ask_everything();
            g.arrange(P0, &[id::SILVER, held], &[], &[&[below], &COPPERS[..]].concat(), &[]);
            g.action_phase();
            g.add_coins(8);
            g.until(P0, Phase::Treasure);
            g
        };
        for (a, b) in [(id::QUARRY, id::ESTATE), (id::CURSE, id::ESTATE), (id::COPPER, id::PEDDLER)] {
            let [mut v, mut w] = [[a, b], [b, a]].map(game);
            assert!(v.s.observe(P1) == w.s.observe(P1) && v.s.observe(P0) != w.s.observe(P0), "{a:?} or {b:?}");
            for g in [&mut v, &mut w] {
                g.step(card(id::SILVER));
            }
            assert!(v.s.observe(P1) == w.s.observe(P1), "after a Silver, {a:?} or {b:?} in hand");
            let mut played = v;
            played.step(card(a));
            assert!(played.s.observe(P1) != w.s.observe(P1), "{a:?} played");
            // Kept in hand it shows by nothing P0 is offered, or buys.
            for g in [&mut v, &mut w] {
                g.until(P0, Phase::Buy);
                g.step(card(id::GRAND_MARKET));
            }
            assert!(v.s.observe(P1) == w.s.observe(P1), "a Grand Market bought with {a:?} or {b:?} in hand");
        }
    }
}
