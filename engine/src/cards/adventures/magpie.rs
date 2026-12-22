//! One card, one Action. Then the top deck card is shown to both players: a Treasure goes to the
//! hand, and an Action or a Victory card gains a Magpie. A card that is both does both; any other
//! stays on the deck (Dominion-Adventures-Rules p.13).

use crate::card::prelude::*;

pub(crate) struct Magpie;

impl Behavior for Magpie {
    const ID: CardId = id::MAGPIE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Magpie>, me: Me) {
    let owner = me.owner();
    let mut p = h.plan();
    p.draw(owner, 1);
    p.add_actions(1);
    p.reveal_in_place(owner, 1).after(Shown { owner });
}

/// Receives the shown card; nothing when deck and discard pile were both empty.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Shown {
    owner: Player,
}

impl After<Magpie> for Shown {
    fn resume(self, h: Hook<'_, Magpie>, did: Outcome) {
        let Some(card) = did.card else { return };
        let types = h.state().types_of(card);
        let magpie = h.state().slot_of(id::MAGPIE);
        let mut p = h.plan();
        if types.has(Types::TREASURE) {
            p.top_to_hand(self.owner);
        }
        if types.has(Types::ACTION) || types.has(Types::VICTORY) {
            if let Some(magpie) = magpie {
                p.gain(self.owner, magpie, GainTo::Discard);
            }
        }
    }
}

frames!(Magpie => enum Frame {
    after Shown(Shown),
});
holds!(Shown { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Magpie", "Throne Room", "Possession", "Band of Misfits", "Village"];

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    fn after_play(g: &Game, p: Player) -> (u16, u8, u16) {
        (g.size(Loc::Hand(p)), g.count(Loc::Discard(p), id::MAGPIE), g.size(Loc::Deck(p)))
    }

    /// Dominion-Adventures-Rules p.13: a Treasure to hand; a Victory or an Action card gains a
    /// Magpie and stays; a Curse only stays.
    #[test]
    fn what_each_shown_card_does() {
        for (shown, want) in
            [(id::SILVER, (2, 0, 0)), (id::ESTATE, (1, 1, 1)), (id::VILLAGE, (1, 1, 1)), (id::CURSE, (1, 0, 1))]
        {
            let mut g = ready(&[id::MAGPIE], &[id::COPPER, shown]);
            g.play(id::MAGPIE);
            assert_eq!((after_play(&g, P0), g.actions()), (want, 1), "{}", shown.name());
        }
    }

    /// An empty pile gives nothing; with no card left nothing is shown; an empty deck takes the
    /// discard pile back first.
    #[test]
    fn with_an_empty_pile_no_card_and_a_shuffle() {
        let mut g = ready(&[id::MAGPIE], &[id::COPPER, id::ESTATE]);
        g.drain(id::MAGPIE, 9);
        g.play(id::MAGPIE);
        assert_eq!(after_play(&g, P0), (1, 0, 1));

        let mut g = ready(&[id::MAGPIE], &[]);
        g.play(id::MAGPIE);
        assert_eq!((after_play(&g, P0), g.actions()), ((0, 0, 0), 1));

        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::MAGPIE], &[id::COPPER], &[], &[id::SILVER]);
        g.action_phase();
        g.play(id::MAGPIE);
        assert_eq!(after_play(&g, P0), (2, 0, 0));
    }

    /// Twice under Throne Room. Band of Misfits plays the one in the pile, which gains the next.
    #[test]
    fn under_throne_room_and_band_of_misfits() {
        let mut g = ready(&[id::THRONE_ROOM, id::MAGPIE], &[id::COPPER, id::GOLD, id::SILVER, id::ESTATE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::MAGPIE));
        assert_eq!(after_play(&g, P0), (3, 1, 1));

        let mut g = ready(&[id::BAND_OF_MISFITS], &[id::COPPER, id::ESTATE]);
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::MAGPIE));
        assert_eq!(after_play(&g, P0), (1, 1, 1));
    }

    /// In a possessed turn the Treasure goes to the possessed player's hand and the gained
    /// Magpie to the possessor.
    #[test]
    fn in_a_possessed_turn() {
        for (shown, hand, magpies) in [(id::GOLD, 2, 0), (id::ESTATE, 1, 1)] {
            let mut g = ready(&[id::POSSESSION], &[id::COPPER; 8]);
            g.play(id::POSSESSION);
            g.arrange(P1, &[id::MAGPIE], &[id::COPPER, shown], &[], &[]);
            g.next_turn();
            g.action_phase();
            g.play(id::MAGPIE);
            assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Discard(P0), id::MAGPIE)), (hand, magpies));
        }
    }

    /// The drawn card is its owner's to know.
    #[test]
    fn the_other_player_does_not_learn_the_draw() {
        alike(P1, drawing(&PILES, id::MAGPIE, 1), 1, playing(&[id::MAGPIE]));
    }

    /// A called Royal Carriage draws and shows again (Dominion-Adventures-Rules p.14); an Estate
    /// inherits the Magpie (p.17).
    #[test]
    fn under_royal_carriage_and_inheritance() {
        let top = [id::COPPER, id::SILVER, id::COPPER, id::SILVER];
        let mut g = Game::with_carriage("Magpie", &[id::MAGPIE], &top);
        g.play(id::MAGPIE);
        g.call_carriage();
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (4, 2));

        let mut g = Game::inheriting(id::MAGPIE, &[id::ESTATE], &[id::COPPER, id::ESTATE]);
        g.play(id::ESTATE);
        assert_eq!(after_play(&g, P0), (1, 1, 1));
    }
}
