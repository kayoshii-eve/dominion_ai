//! A card and an Action; a card may be discarded, and then an Action card costing no more than
//! it is gained (Hinterlands-2022 p.7).

use crate::card::prelude::*;

pub(crate) struct Wheelwright;

impl Behavior for Wheelwright {
    const ID: CardId = id::WHEELWRIGHT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Wheelwright>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.ask(DiscardOne { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardOne {
    owner: Player,
}

impl Decide<Wheelwright> for DiscardOne {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Wheelwright>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let cap = h.state().cost_of(card);
        let mut p = h.plan();
        p.discard(self.owner, card, Loc::Hand(self.owner));
        p.ask(GainAction { owner: self.owner, cap });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainAction {
    owner: Player,
    cap: Cost,
}

impl Decide<Wheelwright> for GainAction {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::ACTION) && s.cost_of(card).le(self.cap)
    }

    fn resume(self, h: Hook<'_, Wheelwright>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Wheelwright => enum Frame {
    ask DiscardOne(DiscardOne),
    ask GainAction(GainAction),
});
holds!(DiscardOne { owner });
holds!(GainAction { owner } cards { cap });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 6] = ["Wheelwright", "Throne Room", "Village", "Overlord", "Royal Carriage", "Band of Misfits"];
    const DECK: [CardId; 14] = [id::COPPER; 14];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    fn gains(g: &mut Game, from: CardId, to: CardId) {
        g.step(card(from));
        g.step(card(to));
    }

    #[test]
    fn a_discard_gains_an_action_costing_no_more() {
        let mut g = ready(&[id::WHEELWRIGHT, id::PROVINCE]);
        g.play(id::WHEELWRIGHT);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (2, 1));
        g.step(card(id::PROVINCE));
        g.refused(card(id::DUCHY));
        g.step(card(id::WHEELWRIGHT));
        assert_eq!(g.count(Loc::Discard(P0), id::WHEELWRIGHT), 1);

        let mut g = ready(&[id::WHEELWRIGHT, id::VILLAGE]);
        g.play(id::WHEELWRIGHT);
        g.step(card(id::VILLAGE));
        g.refused(card(id::THRONE_ROOM));
        g.step(card(id::VILLAGE));
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 2);

        let mut g = ready(&[id::WHEELWRIGHT, id::ESTATE]);
        g.play(id::WHEELWRIGHT);
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (2, 0));
    }

    /// No Action at the cost, or an emptied pile: the discard stays and nothing is gained.
    #[test]
    fn with_nothing_to_gain_or_to_hold() {
        let mut g = ready(&[id::WHEELWRIGHT]);
        g.play(id::WHEELWRIGHT);
        g.step(card(id::COPPER));
        assert!(g.past_actions() || g.asks().is_some_and(|(_, a, _)| a != Asker::Card(id::WHEELWRIGHT)));
        assert_eq!(g.size(Loc::Discard(P0)), 1);

        let mut g = ready(&[id::WHEELWRIGHT, id::VILLAGE]);
        g.drain(id::VILLAGE, 10);
        g.play(id::WHEELWRIGHT);
        g.step(card(id::VILLAGE));
        assert_eq!(g.size(Loc::Discard(P0)), 1);

        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::WHEELWRIGHT], &[], &[], &[]);
        g.action_phase();
        g.play(id::WHEELWRIGHT);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (0, 1));
    }

    #[test]
    fn under_cards_that_play_it() {
        let mut g = ready(&[id::THRONE_ROOM, id::WHEELWRIGHT]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::WHEELWRIGHT));
        g.step(Choice::Stop);
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (2, 2));

        let mut g = ready(&[id::OVERLORD, id::PROVINCE]);
        g.play(id::OVERLORD);
        g.step(card(id::WHEELWRIGHT));
        gains(&mut g, id::PROVINCE, id::VILLAGE);
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 1);

        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::WHEELWRIGHT, id::PROVINCE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::WHEELWRIGHT);
        gains(&mut g, id::PROVINCE, id::VILLAGE);
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::COPPER));
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 1, "the second discard is a Copper");
    }

    #[test]
    fn with_cheap_under_band_of_misfits_and_an_estate() {
        let mut g = Game::traits(&PILES, &["Inheritance", "Cheap"], &[("Cheap", "Wheelwright")]);
        g.ask_everything();
        let k = g.slot(id::WHEELWRIGHT);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::BAND_OF_MISFITS, id::ESTATE, id::PROVINCE, id::PROVINCE], &DECK, &[], &[]);
        g.action_phase();
        g.set_actions(2);
        g.play(id::ESTATE);
        gains(&mut g, id::PROVINCE, id::VILLAGE);
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::WHEELWRIGHT));
        gains(&mut g, id::PROVINCE, id::VILLAGE);
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 2);
    }

    #[test]
    fn in_a_possessed_turn_the_possessor_gains() {
        let mut g = Game::new(&["Wheelwright", "Possession", "Village"]);
        g.ask_everything();
        g.arrange(P0, &[id::POSSESSION], &DECK, &[], &[]);
        g.arrange(P1, &[id::WHEELWRIGHT, id::PROVINCE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::WHEELWRIGHT);
        gains(&mut g, id::PROVINCE, id::VILLAGE);
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.count(Loc::Discard(P1), id::PROVINCE)), (1, 1));
    }

    #[test]
    fn the_card_drawn_is_hidden_from_the_other_player() {
        alike(P1, drawing(&PILES, id::WHEELWRIGHT, 1), 1, playing(&[id::WHEELWRIGHT, id::COPPER]));
    }

    /// Both costs are those of now, after a Highway, and a card without a Potion in its cost gains
    /// none with one.
    #[test]
    fn the_cost_is_that_of_now_potion_and_all() {
        let ready = |hand: &[CardId]| {
            let mut g = Game::new(&["Wheelwright", "Highway", "Village", "Throne Room", "Familiar"]);
            g.ask_everything();
            g.arrange(P0, hand, &DECK, &[], &[]);
            g.action_phase();
            g
        };
        let mut g = ready(&[id::HIGHWAY, id::WHEELWRIGHT, id::VILLAGE]);
        g.play(id::HIGHWAY);
        g.play(id::WHEELWRIGHT);
        g.step(card(id::VILLAGE));
        g.refused(card(id::THRONE_ROOM));
        g.refused(card(id::FAMILIAR));
        g.step(card(id::VILLAGE));
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 2);

        let mut g = ready(&[id::WHEELWRIGHT, id::PROVINCE]);
        g.play(id::WHEELWRIGHT);
        g.step(card(id::PROVINCE));
        g.refused(card(id::FAMILIAR));

        let mut g = ready(&[id::WHEELWRIGHT, id::FAMILIAR]);
        g.play(id::WHEELWRIGHT);
        gains(&mut g, id::FAMILIAR, id::FAMILIAR);
        assert_eq!(g.count(Loc::Discard(P0), id::FAMILIAR), 2);
    }
}
