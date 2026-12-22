//! A card from hand is trashed and two are gained onto the deck, one costing exactly a coin
//! more and one exactly a coin less, in the order the player chooses; a cost with no card to
//! gain leaves the other (Hinterlands-2022 p.4).

use crate::card::prelude::*;

pub(crate) struct Develop;

impl Behavior for Develop {
    const ID: CardId = id::DEVELOP;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Develop>, me: Me) {
    h.plan().ask(TrashOne { owner: me.owner() });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Develop> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Develop>, card: Slot) {
        let cost = h.state().cost_of(card);
        let more = cost.plus(1);
        let less = cost.coins.checked_sub(1).map(|coins| Cost { coins, ..cost });
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(First { owner: self.owner, more, less });
    }
}

/// The first of the two: of either cost, which fixes the order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct First {
    owner: Player,
    more: Cost,
    less: Option<Cost>,
}

impl Decide<Develop> for First {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        let cost = s.cost_of(card);
        cost == self.more || Some(cost) == self.less
    }

    fn resume(self, h: Hook<'_, Develop>, card: Slot) {
        let cost = h.state().cost_of(card);
        let other = if cost == self.more { self.less } else { Some(self.more) };
        let mut p = h.plan();
        p.gain(self.owner, card, GainTo::DeckTop);
        if let Some(cost) = other {
            p.ask(Second { owner: self.owner, cost });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Second {
    owner: Player,
    cost: Cost,
}

impl Decide<Develop> for Second {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card) == self.cost
    }

    fn resume(self, h: Hook<'_, Develop>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::DeckTop);
    }
}

frames!(Develop => enum Frame {
    ask TrashOne(TrashOne),
    ask First(First),
    ask Second(Second),
});
holds!(TrashOne { owner });
holds!(First { owner } cards { more, less });
holds!(Second { owner } cards { cost });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 7] =
        ["Develop", "Throne Room", "Village", "Overlord", "Royal Carriage", "Band of Misfits", "Workshop"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g
    }

    fn top(g: &Game) -> [Option<CardId>; 2] {
        [0, 1].map(|i| g.s.known_top(P0, i).map(|k| g.s.id(k)))
    }

    /// A Village (3): a card of 4 and the Estate (2), in either order, the later gain on top.
    #[test]
    fn gains_one_more_and_one_less_onto_the_deck_in_the_chosen_order() {
        for (first, second) in [(id::ESTATE, id::OVERLORD), (id::THRONE_ROOM, id::ESTATE)] {
            let mut g = ready(&[id::DEVELOP, id::VILLAGE]);
            g.play(id::DEVELOP);
            g.step(card(id::VILLAGE));
            g.refused(card(id::VILLAGE));
            if first == id::ESTATE {
                g.step(card(id::ESTATE));
                g.step(card(id::THRONE_ROOM));
                assert_eq!(top(&g), [Some(id::THRONE_ROOM), Some(id::ESTATE)]);
            } else {
                g.step(card(first));
                g.step(card(second));
                assert_eq!(top(&g), [Some(second), Some(first)]);
            }
        }
    }

    /// A Curse (0) has no lower cost, and here no card costs 1; an empty hand does nothing.
    #[test]
    fn with_one_cost_missing_or_an_empty_hand() {
        let mut g = ready(&[id::DEVELOP, id::CURSE, id::PROVINCE]);
        g.drain(id::WORKSHOP, 10);
        g.play(id::DEVELOP);
        g.step(card(id::CURSE));
        assert!(g.past_actions() || g.asks().is_some_and(|(_, a, _)| a != Asker::Card(id::DEVELOP)), "no card of 1");

        let mut g = ready(&[id::DEVELOP]);
        g.play(id::DEVELOP);
        assert!(g.asks().is_some_and(|(_, a, _)| a != Asker::Card(id::DEVELOP)), "nothing to trash");
    }

    /// The costs are those of now: after a Highway, and with the Potion of the trashed card.
    #[test]
    fn the_costs_are_those_of_now_potion_and_all() {
        let ready = |hand: &[CardId]| {
            let mut g = Game::new(&["Develop", "Highway", "Village", "Throne Room", "Familiar", "University"]);
            g.ask_everything();
            g.arrange(P0, hand, &[id::COPPER; 5], &[], &[]);
            g.action_phase();
            g
        };
        let mut g = ready(&[id::HIGHWAY, id::DEVELOP, id::VILLAGE]);
        g.play(id::HIGHWAY);
        g.play(id::DEVELOP);
        g.step(card(id::VILLAGE));
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::ESTATE));
        assert_eq!(top(&g), [Some(id::ESTATE), Some(id::THRONE_ROOM)]);

        let mut g = ready(&[id::DEVELOP, id::VILLAGE]);
        g.play(id::DEVELOP);
        g.step(card(id::VILLAGE));
        g.refused(card(id::UNIVERSITY));

        let mut g = ready(&[id::DEVELOP, id::FAMILIAR]);
        g.play(id::DEVELOP);
        g.step(card(id::FAMILIAR));
        g.refused(card(id::ESTATE));
        g.refused(card(id::THRONE_ROOM));
        g.step(card(id::UNIVERSITY));
        assert_eq!(top(&g)[0], Some(id::UNIVERSITY));
    }

    #[test]
    fn under_cards_that_play_it() {
        let mut g = ready(&[id::THRONE_ROOM, id::DEVELOP, id::VILLAGE, id::VILLAGE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::DEVELOP));
        for _ in 0..2 {
            g.step(card(id::VILLAGE));
            g.step(card(id::ESTATE));
            g.step(card(id::THRONE_ROOM));
        }
        assert_eq!(g.size(Loc::Deck(P0)), 9);

        for command in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[command, id::VILLAGE]);
            g.play(command);
            g.step(card(id::DEVELOP));
            g.step(card(id::VILLAGE));
            g.step(card(id::ESTATE));
            g.step(card(id::THRONE_ROOM));
            assert_eq!(top(&g), [Some(id::THRONE_ROOM), Some(id::ESTATE)], "{}", command.name());
        }

        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::DEVELOP, id::VILLAGE, id::VILLAGE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::DEVELOP);
        g.step(card(id::VILLAGE));
        g.step(card(id::ESTATE));
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::VILLAGE));
        g.step(card(id::ESTATE));
        g.step(card(id::THRONE_ROOM));
        assert_eq!(g.size(Loc::Deck(P0)), 9);
    }

    /// An Estate that is a Develop can trash another Estate; with Tomb the token comes first.
    #[test]
    fn by_an_estate_with_tomb() {
        let mut g = Game::traits(&PILES, &["Inheritance", "Tomb"], &[]);
        g.ask_everything();
        let k = g.slot(id::DEVELOP);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::ESTATE, id::VILLAGE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        g.step(card(id::VILLAGE));
        g.step(card(id::TOMB));
        g.step(card(id::ESTATE));
        g.step(card(id::THRONE_ROOM));
        assert_eq!((g.vp_tokens(), g.size(Loc::Deck(P0))), ([1, 0], 7));
    }

    /// The possessor gains both, and the trashed card is set aside.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Develop", "Possession", "Village", "Throne Room"]);
        g.ask_everything();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::DEVELOP, id::VILLAGE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::DEVELOP);
        g.step(card(id::VILLAGE));
        g.step(card(id::ESTATE));
        g.step(card(id::THRONE_ROOM));
        assert_eq!(g.count(Loc::PossessedTrash(P1), id::VILLAGE), 1);
        assert_eq!(g.size(Loc::Deck(P1)), 8);
    }

    #[test]
    fn the_hand_left_is_hidden_from_the_other_player() {
        alike(P1, drawing(&PILES, id::DEVELOP, 1), 1, playing(&[id::DEVELOP, id::COPPER]));
    }
}
