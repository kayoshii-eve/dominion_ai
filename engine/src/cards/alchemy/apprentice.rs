//! An Action; trash a card from hand and draw by its cost (Dominion-Alchemy-Rules p.4).

use crate::card::prelude::*;

pub(crate) struct Apprentice;

impl Behavior for Apprentice {
    const ID: CardId = id::APPRENTICE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Apprentice>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.ask(TrashOne { owner: me.owner() });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Apprentice> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    /// A card a coin of the cost as it is when trashed, two more for a Potion, none for Debt.
    /// What the trash triggers resolves before the draw.
    fn resume(self, h: Hook<'_, Apprentice>, card: Slot) {
        let cost = h.state().cost_of(card);
        let cards = cost.coins + if cost.potion { 2 } else { 0 };
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        if cards > 0 {
            p.draw(self.owner, cards);
        }
    }
}

frames!(Apprentice => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 8] = [
        "Apprentice",
        "Throne Room",
        "Village",
        "Overlord",
        "Transmute",
        "Familiar",
        "Royal Carriage",
        "Band of Misfits",
    ];
    const DECK: [CardId; 14] = [id::COPPER; 14];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    /// The hand after Apprentice trashed `c`, the only other card held.
    fn drawn(g: &mut Game, c: CardId) -> u16 {
        g.play(id::APPRENTICE);
        g.step(card(c));
        g.size(Loc::Hand(P0))
    }

    /// A coin of cost a card, two more for a Potion, none for Debt.
    #[test]
    fn draws_by_the_cost_of_the_trashed_card() {
        for (c, n) in [
            (id::PROVINCE, 8),
            (id::VILLAGE, 3),
            (id::COPPER, 0),
            (id::CURSE, 0),
            (id::TRANSMUTE, 2),
            (id::FAMILIAR, 5),
            (id::OVERLORD, 0),
        ] {
            let mut g = ready(&[id::APPRENTICE, c]);
            assert_eq!(drawn(&mut g, c), n, "{}", c.name());
            assert_eq!((g.actions(), g.count(Loc::Trash, c) > 0), (1, true), "{}", c.name());
        }
    }

    /// An empty hand gets the Action alone; an empty deck and discard pile give no card.
    #[test]
    fn with_an_empty_hand_or_nothing_to_draw() {
        let mut g = ready(&[id::APPRENTICE]);
        g.play(id::APPRENTICE);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (1, 0));

        let mut g = Game::new(&PILES);

        g.ask_everything();
        g.arrange(P0, &[id::APPRENTICE, id::PROVINCE], &[], &[], &[]);
        g.action_phase();
        assert_eq!(drawn(&mut g, id::PROVINCE), 0);
    }

    #[test]
    fn under_throne_room_it_trashes_and_draws_twice() {
        let mut g = ready(&[id::THRONE_ROOM, id::APPRENTICE, id::VILLAGE, id::TRANSMUTE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::APPRENTICE));
        g.step(card(id::VILLAGE));
        g.step(card(id::TRANSMUTE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (5, 2));
    }

    /// Overlord plays it from the Supply (5 coins); a Royal Carriage replays it.
    #[test]
    fn under_overlord_and_royal_carriage() {
        let mut g = ready(&[id::OVERLORD, id::VILLAGE]);
        g.play(id::OVERLORD);
        g.step(card(id::APPRENTICE));
        g.step(card(id::VILLAGE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (3, 1));

        let mut g = Game::new(&PILES);

        g.ask_everything();
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::APPRENTICE, id::VILLAGE, id::TRANSMUTE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::APPRENTICE);
        g.step(card(id::VILLAGE));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::TRANSMUTE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (5, 2));
    }

    /// Cheap takes a coin off the trashed card, and puts Apprentice within Band of Misfits' 4.
    #[test]
    fn with_cheap_the_cost_is_one_less() {
        let mut g = Game::traits(&PILES, &["Cheap"], &[("Cheap", "Village")]);
        g.ask_everything();
        g.arrange(P0, &[id::APPRENTICE, id::VILLAGE], &DECK, &[], &[]);
        g.action_phase();
        assert_eq!(drawn(&mut g, id::VILLAGE), 2);

        let mut g = Game::traits(&PILES, &["Cheap"], &[("Cheap", "Apprentice")]);

        g.ask_everything();
        g.arrange(P0, &[id::BAND_OF_MISFITS, id::VILLAGE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::APPRENTICE));
        g.step(card(id::VILLAGE));
        assert_eq!(g.size(Loc::Hand(P0)), 3);
    }

    /// At 4 coins with Cheap, Inheritance takes it: the Estate is an Apprentice.
    #[test]
    fn an_estate_plays_it_under_inheritance_with_cheap() {
        let mut g = Game::traits(&PILES, &["Inheritance", "Cheap"], &[("Cheap", "Apprentice")]);
        g.ask_everything();
        let k = g.slot(id::APPRENTICE);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::ESTATE, id::FAMILIAR], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        g.step(card(id::FAMILIAR));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (5, 1));
    }

    /// Tomb gives the token as the card is trashed; the draw follows.
    #[test]
    fn with_tomb_a_token_then_the_draw() {
        let mut g = Game::traits(&PILES, &["Tomb"], &[]);
        g.ask_everything();
        g.arrange(P0, &[id::APPRENTICE, id::FAMILIAR], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::APPRENTICE);
        g.step(card(id::FAMILIAR));
        g.step(card(id::TOMB));
        assert_eq!((g.size(Loc::Hand(P0)), g.vp_tokens()), (5, [1, 0]));
    }

    /// In a possessed turn the trashed card is set aside and the draw is the same.
    #[test]
    fn in_a_possessed_turn_it_draws_the_same() {
        let mut g = Game::new(&["Apprentice", "Village", "Possession"]);
        g.ask_everything();
        g.arrange(P0, &[id::POSSESSION], &DECK, &[], &[]);
        g.arrange(P1, &[id::APPRENTICE, id::VILLAGE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::APPRENTICE);
        g.step(card(id::VILLAGE));
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::PossessedTrash(P1), id::VILLAGE)), (3, 1));
    }
}
