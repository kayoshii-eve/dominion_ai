//! One more Action; a card of the hand is trashed, and its types say how many cards are drawn
//! (`docs/rules/cards/rising_sun.md`, Rice Broker).

use crate::card::prelude::*;

pub(crate) struct RiceBroker;

impl Behavior for RiceBroker {
    const ID: CardId = id::RICE_BROKER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, RiceBroker>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.ask(TrashOne { owner: me.owner() });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<RiceBroker> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    /// The types are those at the time of the trash, and what it sets off resolves first. A card
    /// that is both draws twice, the Treasure's cards first.
    fn resume(self, h: Hook<'_, RiceBroker>, card: Slot) {
        let types = h.state().types_of(card);
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        if types.has(Types::TREASURE) {
            p.draw(self.owner, 2);
        }
        if types.has(Types::ACTION) {
            p.draw(self.owner, 5);
        }
    }
}

frames!(RiceBroker => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 7] = ["Rice Broker", "Throne Room", "Village", "Harem", "Overlord", "Royal Carriage", "Rice"];
    const DECK: [CardId; 16] = [id::COPPER; 16];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    /// The hand after Rice Broker trashed `c`, the only other card held.
    fn drawn(g: &mut Game, c: CardId) -> u16 {
        g.play(id::RICE_BROKER);
        g.step(card(c));
        g.size(Loc::Hand(P0))
    }

    #[test]
    fn draws_by_the_types_of_the_trashed_card() {
        for (c, n) in [(id::COPPER, 2), (id::VILLAGE, 5), (id::ESTATE, 0), (id::CURSE, 0), (id::HAREM, 2)] {
            let mut g = ready(&[id::RICE_BROKER, c]);
            assert_eq!(drawn(&mut g, c), n, "{}", c.name());
            assert_eq!(g.actions(), 1, "{}", c.name());
        }
    }

    #[test]
    fn with_an_empty_hand_and_with_nothing_to_draw() {
        let mut g = ready(&[id::RICE_BROKER]);
        g.play(id::RICE_BROKER);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (1, 0));

        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, &[id::RICE_BROKER, id::VILLAGE], &[id::GOLD], &[], &[id::SILVER]);
        g.action_phase();
        assert_eq!(drawn(&mut g, id::VILLAGE), 2, "the deck, then the shuffled discard pile");
    }

    /// Under Inheritance the Estate is an Action for its owner: five cards.
    #[test]
    fn an_inherited_estate_is_an_action() {
        let mut g = Game::traits(&PILES, &["Inheritance"], &[]);
        g.ask_everything();
        let k = g.slot(id::VILLAGE);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::RICE_BROKER, id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        assert_eq!(drawn(&mut g, id::ESTATE), 5);
    }

    #[test]
    fn under_throne_room_overlord_and_royal_carriage() {
        let mut g = ready(&[id::THRONE_ROOM, id::RICE_BROKER, id::COPPER, id::VILLAGE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::RICE_BROKER));
        g.step(card(id::VILLAGE));
        g.step(card(id::COPPER));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (5 - 1 + 2 + 1, 2));

        // Band of Misfits plays only a card that costs less than it, and Rice Broker costs as much.
        let mut g = ready(&[id::OVERLORD, id::VILLAGE]);
        g.play(id::OVERLORD);
        g.step(card(id::RICE_BROKER));
        g.step(card(id::VILLAGE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (5, 1));

        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::RICE_BROKER, id::COPPER, id::VILLAGE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::RICE_BROKER);
        g.step(card(id::COPPER));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::VILLAGE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (7, 2));
    }

    /// A Reckless pile: the instructions are followed twice, a trash and its draws each time.
    #[test]
    fn a_reckless_rice_broker_trashes_and_draws_twice() {
        let mut g = Game::traits(&PILES, &["Reckless"], &[("Reckless", "Rice Broker")]);
        g.ask_everything();
        g.arrange(P0, &[id::RICE_BROKER, id::VILLAGE, id::COPPER], &DECK, &[], &[]);
        g.action_phase();
        assert_eq!(drawn(&mut g, id::VILLAGE), 1 + 5);
        g.step(card(id::COPPER));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (5 + 2, 2));
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Rice Broker", "Village", "Possession"]);
        g.ask_everything();
        g.arrange(P0, &[id::POSSESSION], &DECK, &[], &[]);
        g.arrange(P1, &[id::RICE_BROKER, id::VILLAGE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::RICE_BROKER);
        g.step(card(id::VILLAGE));
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::PossessedTrash(P1), id::VILLAGE)), (5, 1));
    }

    #[test]
    fn the_cards_it_draws_are_hidden() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![y; 2];
            top.extend([id::COPPER; 12]);
            g.arrange(P0, &[id::RICE_BROKER, id::COPPER, x, x], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, |g| match g.asks() {
            Some((_, crate::decision::Asker::Card(id::RICE_BROKER), _)) => card(id::COPPER),
            _ => playing(&[id::RICE_BROKER])(g),
        });

        // A card held that nothing draws: a Treasure's two draws, an Action's five.
        for (trashed, n) in [(id::COPPER, 2), (id::VILLAGE, 5)] {
            let held = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
                let mut top = vec![y; n];
                top.extend([id::COPPER; 12]);
                top.push(y);
                let mut hand = vec![id::RICE_BROKER, trashed];
                hand.extend(vec![x; n + 1]);
                g.arrange(P0, &hand, &top, &[], &[]);
                g.action_phase();
            });
            unseen(P1, held, &[card(id::RICE_BROKER), card(trashed)]);
        }
    }
}
