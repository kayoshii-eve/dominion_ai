//! A card and two Actions; a card of the hand is trashed, and a Victory card brings a Curse
//! (`docs/rules/cards/renaissance.md`, Hideout).

use crate::card::prelude::*;

pub(crate) struct Hideout;

impl Behavior for Hideout {
    const ID: CardId = id::HIDEOUT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Hideout>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(2);
    p.ask(TrashOne { owner: me.owner() });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Hideout> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Hideout>, card: Slot) {
        let s = h.state();
        let curse = s.types_of(card).has(Types::VICTORY).then(|| s.slot_of(id::CURSE)).flatten();
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        if let Some(curse) = curse {
            p.gain(self.owner, curse, GainTo::Discard);
        }
    }
}

frames!(Hideout => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 6] = ["Hideout", "Throne Room", "Village", "Overlord", "Royal Carriage", "Band of Misfits"];
    const DECK: [CardId; 8] = [id::COPPER; 8];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    fn curses(g: &Game) -> u8 {
        g.count(Loc::Discard(P0), id::CURSE)
    }

    #[test]
    fn a_trashed_victory_card_brings_a_curse() {
        for (c, n) in [(id::ESTATE, 1), (id::PROVINCE, 1), (id::COPPER, 0), (id::CURSE, 0)] {
            let mut g = ready(&[id::HIDEOUT, c]);
            g.play(id::HIDEOUT);
            g.step(card(c));
            assert_eq!((g.actions(), curses(&g), g.size(Loc::Hand(P0))), (2, n, 1), "{}", c.name());
            assert!(g.count(Loc::Trash, c) > 0, "{}", c.name());
        }
    }

    #[test]
    fn with_no_curse_left_and_with_nothing_to_draw_or_hold() {
        let mut g = Game::new(&PILES);
        g.drain(id::CURSE, 10);
        g.arrange(P0, &[id::HIDEOUT, id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::HIDEOUT);
        g.step(card(id::ESTATE));
        assert_eq!((curses(&g), g.count(Loc::Trash, id::ESTATE) > 0), (0, true));

        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, &[id::HIDEOUT], &[], &[], &[]);
        g.action_phase();
        g.play(id::HIDEOUT);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (2, 0));
    }

    #[test]
    fn the_draw_takes_the_shuffled_discard_pile() {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, &[id::HIDEOUT], &[], &[], &[id::ESTATE]);
        g.action_phase();
        g.play(id::HIDEOUT);
        g.step(card(id::ESTATE));
        assert_eq!((curses(&g), g.size(Loc::Hand(P0))), (1, 0));
    }

    #[test]
    fn under_throne_room_overlord_and_band_of_misfits() {
        let mut g = ready(&[id::THRONE_ROOM, id::HIDEOUT, id::ESTATE, id::ESTATE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::HIDEOUT));
        g.step(card(id::ESTATE));
        g.step(card(id::ESTATE));
        assert_eq!((g.actions(), curses(&g)), (4, 2));

        for by in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[by, id::ESTATE]);
            g.play(by);
            g.step(card(id::HIDEOUT));
            g.step(card(id::ESTATE));
            assert_eq!((g.actions(), curses(&g)), (2, 1), "{}", by.name());
        }
    }

    #[test]
    fn replayed_by_royal_carriage_and_played_as_an_estate() {
        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::HIDEOUT, id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::HIDEOUT);
        g.step(card(id::ESTATE));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::COPPER));
        assert_eq!((g.actions(), curses(&g)), (4, 1));

        let mut g = Game::traits(&PILES, &["Inheritance"], &[]);
        g.ask_everything();
        let k = g.slot(id::HIDEOUT);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::ESTATE, id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        g.step(card(id::ESTATE));
        assert_eq!((g.actions(), curses(&g)), (2, 1));
    }

    #[test]
    fn in_a_possessed_turn_the_possessed_player_gets_no_curse() {
        let mut g = Game::new(&["Hideout", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &DECK, &[], &[]);
        g.arrange(P1, &[id::HIDEOUT, id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::HIDEOUT);
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::PossessedTrash(P1), id::ESTATE), g.count(Loc::Discard(P0), id::CURSE)), (1, 1));
        assert_eq!(g.count(Loc::Discard(P1), id::CURSE), 0);
    }

    #[test]
    fn the_draw_is_hidden() {
        alike(P1, drawing(&PILES, id::HIDEOUT, 1), 1, playing(&[id::HIDEOUT]));
        unseen(P1, holding(&PILES, id::HIDEOUT, 1), &[card(id::HIDEOUT), card(id::COPPER)]);
    }
}
