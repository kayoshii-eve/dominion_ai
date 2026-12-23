use crate::card::prelude::*;

pub(crate) struct Maroon;

impl Behavior for Maroon {
    const ID: CardId = id::MAROON;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Maroon>, me: Me) {
    h.plan().ask(TrashOne { owner: me.owner() });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Maroon> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    /// Two cards for each type the trashed card has now; a Trait is no type. The trash, with
    /// what it triggers, comes before the draw.
    fn resume(self, h: Hook<'_, Maroon>, card: Slot) {
        let types = h.state().types_of(card).0.count_ones() as u8;
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.draw(self.owner, 2 * types);
    }
}

frames!(Maroon => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 8] =
        ["Maroon", "Throne Room", "Overlord", "Band of Misfits", "Royal Carriage", "Moat", "Possession", "Rats"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g
    }

    /// PL p.6: two cards for each type of the trashed card.
    #[test]
    fn draws_two_cards_for_each_type() {
        // A Rats draws one more for its own trash (Dominion-Rules-DarkAges p.9).
        for (trashed, drawn) in [(id::ESTATE, 2), (id::MOAT, 4), (id::RATS, 3)] {
            let mut g = ready(&[id::MAROON, trashed]);
            let before = g.count(Loc::Trash, trashed);
            g.play(id::MAROON);
            let after = (g.size(Loc::Hand(P0)), g.count(Loc::Trash, trashed) - before);
            assert_eq!(after, (drawn, 1), "{}", trashed.name());
        }
        let mut g = ready(&[id::MAROON]);
        g.play(id::MAROON);
        assert_eq!(g.size(Loc::Hand(P0)), 0, "no card to trash, none drawn");
    }

    /// Under Throne Room twice, by Band of Misfits and Overlord in place, and as the Estate's
    /// card under Inheritance.
    #[test]
    fn under_throne_room_misfits_overlord_and_inheritance() {
        let mut g = ready(&[id::THRONE_ROOM, id::MAROON, id::MOAT]);
        let trash = g.size(Loc::Trash);
        g.play(id::THRONE_ROOM);
        g.step(card(id::MAROON));
        // One card, then one kind, in hand: the engine takes both trashes.
        assert_eq!((g.size(Loc::Trash) - trash, g.size(Loc::Hand(P0))), (2, 4 - 1 + 2));

        for by in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[by, id::MOAT]);
            let before = g.count(Loc::Trash, id::MOAT);
            g.play(by);
            g.step(card(id::MAROON));
            let after = (g.size(Loc::Hand(P0)), g.count(Loc::Trash, id::MOAT) - before);
            assert_eq!(after, (4, 1), "{}", by.name());
        }

        let mut g = inheriting(&["Maroon"], id::MAROON);
        g.arrange(P0, &[id::ESTATE, id::ESTATE], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        let before = g.count(Loc::Trash, id::ESTATE);
        g.play(id::ESTATE);
        // An Estate in its owner's turn has three types (Inheritance).
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Trash, id::ESTATE) - before), (6, 1));
    }

    /// In a possessed turn the trashed card goes back to its owner at the end of the turn.
    #[test]
    fn in_a_possessed_turn_the_card_comes_back() {
        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[id::MAROON, id::GOLD], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        let trash = g.size(Loc::Trash);
        g.play(id::MAROON);
        assert_eq!((g.actor(), g.size(Loc::Hand(P1)), g.size(Loc::Trash)), (Some(P0), 2, trash));
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P1), id::GOLD), 1);
    }

    /// The cards drawn are the owner's secret: the deck's top card is swapped with one far below.
    #[test]
    fn the_draw_is_hidden_from_the_other_player() {
        let worlds = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = [id::COPPER; 12];
            (top[0], top[11]) = (x, y);
            g.arrange(P0, &[id::MAROON, id::ESTATE], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, worlds, 1, playing(&[id::MAROON]));
    }
}
