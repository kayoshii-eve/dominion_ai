//! A Treasure may be discarded; if one is, three cards and an Action (Hinterlands-2022 p.6).
//! The draw follows the discard, so a short deck shuffles the discarded card in.

use crate::card::prelude::*;

pub(crate) struct Stables;

impl Behavior for Stables {
    const ID: CardId = id::STABLES;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Stables>, me: Me) {
    h.plan().ask(DiscardTreasure { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardTreasure {
    owner: Player,
}

impl Decide<Stables> for DiscardTreasure {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.types_of(card).has(Types::TREASURE))
    }

    fn resume(self, h: Hook<'_, Stables>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let mut p = h.plan();
        p.discard(self.owner, card, Loc::Hand(self.owner));
        p.draw(self.owner, 3);
        p.add_actions(1);
    }
}

frames!(Stables => enum Frame {
    ask DiscardTreasure(DiscardTreasure),
});
holds!(DiscardTreasure { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 6] = ["Stables", "Throne Room", "Village", "Overlord", "Royal Carriage", "Band of Misfits"];
    const DECK: [CardId; 8] = [id::DUCHY; 8];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    fn after(g: &Game) -> (u16, u8) {
        (g.size(Loc::Hand(P0)), g.actions())
    }

    #[test]
    fn a_treasure_discarded_draws_three() {
        let mut g = ready(&[id::STABLES, id::COPPER, id::ESTATE]);
        g.play(id::STABLES);
        g.refused(card(id::ESTATE));
        g.step(card(id::COPPER));
        assert_eq!((after(&g), g.count(Loc::Discard(P0), id::COPPER)), ((4, 1), 1));

        let mut g = ready(&[id::STABLES, id::COPPER]);
        g.play(id::STABLES);
        g.step(Choice::Stop);
        assert_eq!(after(&g), (1, 0));
    }

    /// The deck and discard pile are empty: the discarded Copper is shuffled in and drawn.
    #[test]
    fn the_discarded_card_is_drawn_back_from_an_empty_deck() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::STABLES, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.play(id::STABLES);
        g.step(card(id::COPPER));
        assert_eq!((after(&g), g.count(Loc::Hand(P0), id::COPPER)), ((1, 1), 1));
    }

    #[test]
    fn under_cards_that_play_it() {
        let mut g = ready(&[id::THRONE_ROOM, id::STABLES, id::COPPER, id::COPPER]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::STABLES));
        g.step(card(id::COPPER));
        g.step(card(id::COPPER));
        assert_eq!(after(&g), (6, 2));

        let mut g = ready(&[id::OVERLORD, id::COPPER]);
        g.play(id::OVERLORD);
        g.step(card(id::STABLES));
        g.step(card(id::COPPER));
        assert_eq!(after(&g), (3, 1));

        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::STABLES, id::COPPER, id::COPPER], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::STABLES);
        g.step(card(id::COPPER));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::COPPER));
        assert_eq!(after(&g), (6, 2));
    }

    #[test]
    fn with_cheap_under_band_of_misfits_and_an_estate() {
        let mut g = Game::traits(&PILES, &["Inheritance", "Cheap"], &[("Cheap", "Stables")]);
        g.ask_everything();
        let k = g.slot(id::STABLES);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::BAND_OF_MISFITS, id::ESTATE, id::COPPER, id::COPPER], &DECK, &[], &[]);
        g.action_phase();
        g.set_actions(2);
        g.play(id::ESTATE);
        g.step(card(id::COPPER));
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::STABLES));
        g.step(card(id::COPPER));
        assert_eq!(after(&g), (6, 2));
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Stables", "Possession"]);
        g.ask_everything();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::STABLES, id::COPPER], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::STABLES);
        g.step(card(id::COPPER));
        assert_eq!((g.size(Loc::Hand(P1)), g.actions()), (3, 1));
    }

    #[test]
    fn the_cards_drawn_are_hidden_from_the_other_player() {
        alike(P1, drawing(&PILES, id::STABLES, 3), 1, playing(&[id::STABLES, id::COPPER]));
    }

    #[test]
    fn a_declined_discard_shows_nothing_of_the_hand() {
        let [a, b] = worlds(&PILES, id::ESTATE, id::DUCHY, |g, x, y| {
            g.arrange(P0, &[id::STABLES, id::COPPER, x], &[y, id::COPPER], &[], &[]);
            g.action_phase();
        })
        .map(|mut g| {
            g.play(id::STABLES);
            g.step(Choice::Stop);
            g
        });
        assert!(a.s.observe(P1) == b.s.observe(P1), "the hand shows");
    }
}
