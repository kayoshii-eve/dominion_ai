//! An Event: an Action card may be trashed from the hand; one trashed, an Action card costing
//! up to six coins is gained (`docs/rules/cards/empires.md`, Advance).

use crate::card::prelude::*;

pub(crate) struct Advance;

impl Behavior for Advance {
    const ID: CardId = id::ADVANCE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Advance>, buyer: Player) {
    h.plan().ask(TrashAction { buyer });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashAction {
    buyer: Player,
}

impl Decide<Advance> for TrashAction {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.buyer)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::ACTION))
    }

    fn resume(self, h: Hook<'_, Advance>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let mut p = h.plan();
        p.trash(self.buyer, card, Loc::Hand(self.buyer));
        p.ask(GainAction { buyer: self.buyer });
    }
}

/// Required while a pile offers such a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainAction {
    buyer: Player,
}

impl Decide<Advance> for GainAction {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::ACTION) && s.cost_of(card).le(Cost::coins(6))
    }

    fn resume(self, h: Hook<'_, Advance>, card: Slot) {
        h.plan().gain(self.buyer, card, GainTo::Discard);
    }
}

frames!(Advance => enum Frame {
    ask TrashAction(TrashAction),
    ask GainAction(GainAction),
});
holds!(TrashAction { buyer });
holds!(GainAction { buyer });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const EVENT: Choice = Choice::Card(id::ADVANCE);
    const ASKS: Asker = Asker::Card(id::ADVANCE);

    fn game(events: &[&str]) -> Game {
        let k = Kingdom::from_names(&["Village", "Smithy", "Laboratory", "City Quarter", "Possession"], events)
            .expect("a kingdom");
        Game::of(k, Rules { auto_single: false }, 17)
    }

    /// `P0` at its Buy decision holding `held`.
    fn at(held: &[CardId]) -> Game {
        let mut g = game(&["Advance"]);
        g.buy_phase(P0, held);
        g
    }

    #[test]
    fn an_action_trashed_gains_an_action_up_to_six() {
        let mut g = at(&[id::VILLAGE, id::COPPER]);
        g.step(EVENT);
        assert_eq!((g.asks(), g.legal()), (Some((P0, ASKS, 0)), vec![Choice::Stop, card(id::VILLAGE)]));
        g.step(card(id::VILLAGE));
        let offered = g.legal();
        assert!(offered.contains(&card(id::LABORATORY)) && !offered.contains(&card(id::GOLD)));
        assert!(!offered.contains(&card(id::CITY_QUARTER)), "a Debt cost is no cost up to six");
        g.step(card(id::LABORATORY));
        assert_eq!((g.count(Loc::Trash, id::VILLAGE), g.count(Loc::Discard(P0), id::LABORATORY)), (1, 1));
    }

    #[test]
    fn nothing_without_a_trash() {
        for held in [&[id::VILLAGE, id::COPPER][..], &[id::ESTATE, id::COPPER], &[id::COPPER]] {
            let mut g = at(held);
            let before = g;
            g.step(EVENT);
            g.step(Choice::Stop);
            assert_eq!(g.size(Loc::Trash), before.size(Loc::Trash), "{held:?}");
            assert_eq!(g.size(Loc::Discard(P0)), before.size(Loc::Discard(P0)), "{held:?}");
        }
    }

    #[test]
    fn a_refused_trash_asks_for_no_gain() {
        let mut g = at(&[id::VILLAGE, id::COPPER]);
        g.step(EVENT);
        g.step(Choice::Stop);
        assert_ne!(g.asks().map(|a| a.1), Some(ASKS));
    }

    #[test]
    fn an_action_costing_six_is_offered() {
        let k = Kingdom::from_names(&["Village", "Artisan"], &["Advance"]).expect("a kingdom");
        let mut g = Game::of(k, Rules { auto_single: false }, 17);
        g.buy_phase(P0, &[id::VILLAGE, id::COPPER]);
        g.step(EVENT);
        g.step(card(id::VILLAGE));
        assert!(g.legal().contains(&card(id::ARTISAN)));
    }

    #[test]
    fn with_the_pile_empty_the_rest_are_offered() {
        let mut g = at(&[id::VILLAGE, id::COPPER]);
        for pile in [id::VILLAGE, id::SMITHY, id::LABORATORY, id::POSSESSION] {
            g.drain(pile, 10);
        }
        let trashed = g.count(Loc::Trash, id::VILLAGE);
        g.step(EVENT);
        g.step(card(id::VILLAGE));
        let now = (g.count(Loc::Trash, id::VILLAGE), g.asks().map(|a| a.1));
        assert_eq!(now, (trashed + 1, Some(Asker::Turn(Phase::Buy))));
    }

    /// A Buy each, no coins: twice with two Buys.
    #[test]
    fn bought_twice() {
        let k = Kingdom::from_names(&["Festival", "Village"], &["Advance"]).expect("a kingdom");
        let mut g = Game::of(k, Rules { auto_single: false }, 17);
        g.arrange(P0, &[id::FESTIVAL, id::VILLAGE, id::VILLAGE], &[], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Buy);
        let coins = g.coins();
        for _ in 0..2 {
            g.step(EVENT);
            g.step(card(id::VILLAGE));
            g.step(card(id::VILLAGE));
        }
        assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::VILLAGE)), (coins, 2));
    }

    /// The possessed player's Action is set aside and comes back; the possessor gains.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = game(&["Advance"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::VILLAGE], &[id::SILVER; 6], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.until(P1, Phase::Buy);
        g.step(EVENT);
        g.step(card(id::VILLAGE));
        g.step(card(id::SMITHY));
        assert_eq!((g.size(Loc::PossessedTrash(P1)), g.count(Loc::Discard(P0), id::SMITHY)), (1, 1));
    }
}
