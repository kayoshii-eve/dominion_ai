//! A card, an Action and a coin, then one card discarded, the drawn one allowed
//! (Hinterlands-2022 p.5).

use crate::card::prelude::*;

pub(crate) struct Oasis;

impl Behavior for Oasis {
    const ID: CardId = id::OASIS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Oasis>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_coins(1);
    p.ask(DiscardOne { owner: me.owner() });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardOne {
    owner: Player,
}

impl Decide<Oasis> for DiscardOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Oasis>, card: Slot) {
        h.plan().discard(self.owner, card, Loc::Hand(self.owner));
    }
}

frames!(Oasis => enum Frame {
    ask DiscardOne(DiscardOne),
});
holds!(DiscardOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 6] = ["Oasis", "Throne Room", "Village", "Overlord", "Royal Carriage", "Band of Misfits"];
    const DECK: [CardId; 14] = [id::COPPER; 14];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    fn resources(g: &Game) -> (u8, u16) {
        (g.actions(), g.coins())
    }

    #[test]
    fn draws_then_discards_one() {
        let mut g = ready(&[id::OASIS, id::ESTATE]);
        g.play(id::OASIS);
        assert_eq!(g.size(Loc::Hand(P0)), 2);
        g.step(card(id::COPPER));
        assert_eq!((g.count(Loc::Discard(P0), id::COPPER), resources(&g)), (1, (1, 1)));
    }

    /// With nothing to draw and an empty hand there is no discard.
    #[test]
    fn with_an_empty_deck_and_hand() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::OASIS], &[], &[], &[]);
        g.action_phase();
        g.play(id::OASIS);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)), resources(&g)), (0, 0, (1, 1)));
    }

    #[test]
    fn under_cards_that_play_it() {
        let mut g = ready(&[id::THRONE_ROOM, id::OASIS]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::OASIS));
        g.step(card(id::COPPER));
        g.step(card(id::COPPER));
        assert_eq!(resources(&g), (2, 2));

        for command in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[command]);
            g.play(command);
            g.step(card(id::OASIS));
            g.step(card(id::COPPER));
            assert_eq!(resources(&g), (1, 1), "{}", command.name());
        }

        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::OASIS], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::OASIS);
        g.step(card(id::COPPER));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::COPPER));
        assert_eq!(resources(&g), (2, 2));
    }

    #[test]
    fn by_an_estate_and_by_the_way_of_the_mouse() {
        let mut g = Game::traits(&PILES, &["Inheritance"], &[]);
        g.ask_everything();
        let k = g.slot(id::OASIS);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        g.step(card(id::COPPER));
        assert_eq!(resources(&g), (1, 1));

        let mut g = Game::mouse(&["Village"], "Oasis", Rules::default(), 17);
        g.ask_everything();
        g.arrange(P0, &[id::VILLAGE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        g.step(card(id::COPPER));
        assert_eq!(resources(&g), (1, 1));
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Oasis", "Possession"]);
        g.ask_everything();
        g.arrange(P0, &[id::POSSESSION], &DECK, &[], &[]);
        g.arrange(P1, &[id::OASIS], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::OASIS);
        g.step(card(id::COPPER));
        assert_eq!((g.count(Loc::Discard(P1), id::COPPER), resources(&g)), (1, (1, 1)));
    }

    #[test]
    fn the_card_drawn_is_hidden_from_the_other_player() {
        alike(P1, drawing(&PILES, id::OASIS, 1), 1, playing(&[id::OASIS, id::COPPER]));
    }
}
