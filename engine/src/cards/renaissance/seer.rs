//! A card and an Action; three cards are revealed, those costing 2 to 4 coins go to the hand and
//! the rest back on the deck in any order (`docs/rules/cards/renaissance.md`, Seer). The order is
//! the owner's secret.

use crate::card::prelude::*;

pub(crate) struct Seer;

impl Behavior for Seer {
    const ID: CardId = id::SEER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

const REVEALED: u8 = 3;

fn play(h: Hook<'_, Seer>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.reveal_in_place(me.owner(), REVEALED);
    p.then(Take { owner: me.owner() });
}

/// A cost of 2 to 4 coins as it is now, with no Potion or Debt.
fn takes(s: &State, card: Slot) -> bool {
    let c = s.cost_of(card);
    !c.potion && c.debt == 0 && (2..=4).contains(&c.coins)
}

/// Whether the cards still looked at from position `at` differ in kind.
fn mixed(s: &State, p: Player, at: u8, n: u8) -> bool {
    (at + 1..n).any(|i| s.known_top(p, i) != s.known_top(p, at))
}

/// Takes the uppermost card in range to the hand, then runs again; with none left, the order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Take {
    owner: Player,
}

impl Then<Seer> for Take {
    fn resume(self, h: Hook<'_, Seer>) {
        let s = h.state();
        let n = s.looked(self.owner);
        let shown = (0..n).filter_map(|i| s.known_top(self.owner, i)).find(|&k| takes(s, k));
        let Some(card) = shown else {
            if mixed(s, self.owner, 0, n) {
                h.plan().ask(Place { owner: self.owner, at: 0, n });
            }
            return;
        };
        let mut p = h.plan();
        p.shown_to_hand(self.owner, card, n);
        p.then(self);
    }
}

/// The card for position `at` of the `n` that go back, asked while those left differ.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Place {
    owner: Player,
    at: u8,
    n: u8,
}

impl Decide<Seer> for Place {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::DeckTop(self.owner, self.n))
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        (self.at..self.n).any(|i| s.known_top(self.owner, i) == Some(card))
    }

    fn resume(self, h: Hook<'_, Seer>, card: Slot) {
        let mut p = h.plan();
        p.place_known(self.owner, card, self.at, self.n);
        p.then(Rest { owner: self.owner, at: self.at + 1, n: self.n });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Rest {
    owner: Player,
    at: u8,
    n: u8,
}

impl Then<Seer> for Rest {
    fn resume(self, h: Hook<'_, Seer>) {
        if mixed(h.state(), self.owner, self.at, self.n) {
            h.plan().ask(Place { owner: self.owner, at: self.at, n: self.n });
        }
    }
}

frames!(Seer => enum Frame {
    then Take(Take),
    ask Place(Place),
    then Rest(Rest),
});
holds!(Take { owner });
holds!(Place { owner, at, n });
holds!(Rest { owner, at, n });

#[cfg(test)]
mod tests {
    use crate::decision::Asker;
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Seer", "Throne Room", "Village", "Overlord", "Royal Carriage", "Possession"];

    fn ready(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    fn top(g: &Game, p: Player, n: u8) -> Vec<CardId> {
        (0..n).filter_map(|i| g.s.known_top(p, i)).map(|k| g.s.id(k)).collect()
    }

    fn hand(g: &Game, cards: &[CardId]) -> Vec<u8> {
        cards.iter().map(|&c| g.count(Loc::Hand(P0), c)).collect()
    }

    /// Cost 2, 3 and 4 go to the hand; 0 and 5 and above stay.
    #[test]
    fn takes_the_cards_of_two_to_four_coins() {
        for (three, taken, left) in [
            ([id::ESTATE, id::SILVER, id::VILLAGE], 3, 0),
            ([id::COPPER, id::DUCHY, id::GOLD], 0, 3),
            ([id::COPPER, id::DUCHY, id::THRONE_ROOM], 1, 2),
        ] {
            let mut top3 = vec![id::CURSE];
            top3.extend(three);
            top3.push(id::PROVINCE);
            let mut g = ready(&[id::SEER], &top3, &[]);
            g.play(id::SEER);
            while g.asks().is_some_and(|(_, a, _)| a == Asker::Card(id::SEER)) {
                let c = g.legal()[0];
                g.step(c);
            }
            assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1 + taken, 1), "{three:?}");
            assert_eq!(g.size(Loc::Deck(P0)), left + 1, "{three:?}");
        }
    }

    /// A card in range below two that are not is taken; the others keep their places in the deck
    /// and are ordered as asked.
    #[test]
    fn takes_a_card_from_under_the_others() {
        let mut g = ready(&[id::SEER], &[id::CURSE, id::COPPER, id::GOLD, id::VILLAGE, id::DUCHY], &[]);
        g.play(id::SEER);
        assert_eq!(hand(&g, &[id::VILLAGE, id::COPPER, id::GOLD]), [1, 0, 0]);
        g.step(card(id::GOLD));
        assert_eq!(top(&g, P0, 2), [id::GOLD, id::COPPER]);
        assert_eq!(g.size(Loc::Deck(P0)), 3);
    }

    /// Alone, or with a card of its own kind, the card left needs no order and stays known.
    #[test]
    fn what_is_left_stays_known_when_no_order_is_open() {
        let mut g = ready(&[id::SEER], &[id::CURSE, id::SILVER, id::GOLD, id::VILLAGE], &[]);
        g.play(id::SEER);
        assert!(g.past_actions() || g.asks().is_some_and(|(_, a, _)| a != Asker::Card(id::SEER)));
        assert_eq!(g.seen(P1, Loc::Deck(P0), id::GOLD), 1);
        assert_eq!(top(&g, P0, 1), [id::GOLD]);

        let mut g = ready(&[id::SEER], &[id::CURSE, id::GOLD, id::GOLD, id::VILLAGE], &[]);
        g.play(id::SEER);
        assert_eq!(g.seen(P1, Loc::Deck(P0), id::GOLD), 2);
        assert_eq!(top(&g, P0, 2), [id::GOLD, id::GOLD]);
    }

    /// Wherever it lay, the other player knows the card that went to the hand, and until the order is
    /// chosen the two left where they were shown.
    #[test]
    fn the_other_player_knows_the_card_taken_and_those_left() {
        let dud = id::CURSE;
        for three in [[id::SILVER, dud, id::DUCHY], [dud, id::SILVER, id::DUCHY], [dud, id::DUCHY, id::SILVER]] {
            let mut g = ready(&[id::SEER], &[id::COPPER, three[0], three[1], three[2], id::PROVINCE], &[]);
            g.play(id::SEER);
            assert_eq!(g.seen(P1, Loc::Hand(P0), id::SILVER), 1, "{three:?}");
            assert_eq!(top(&g, P0, 2), [dud, id::DUCHY]);
            assert_eq!([dud, id::DUCHY].map(|c| g.seen(P1, Loc::Deck(P0), c)), [1, 1], "{three:?}");
            g.step(card(dud));
            assert_eq!([dud, id::DUCHY].map(|c| g.seen(P1, Loc::Deck(P0), c)), [0, 0], "the order is secret");
        }
    }

    /// Worlds that differ in the order of the cards shown are one to the other player once one card
    /// is left: the same cards went to the hand, and the same card lies on top.
    #[test]
    fn the_order_the_cards_lay_in_leaves_no_trace() {
        let of = |three: [CardId; 3]| {
            let mut g = ready(&[id::SEER], &[id::COPPER, three[0], three[1], three[2], id::PROVINCE], &[]);
            g.play(id::SEER);
            assert_eq!(top(&g, P0, 1), [id::CURSE]);
            g.s.observe(P1)
        };
        let (e, v, c) = (id::ESTATE, id::VILLAGE, id::CURSE);
        for three in [[e, c, v], [v, e, c], [v, c, e], [c, e, v], [c, v, e]] {
            assert!(of(three) == of([e, v, c]), "{three:?}");
        }
    }

    #[test]
    fn with_a_short_deck_and_an_empty_one() {
        let mut g = ready(&[id::SEER], &[id::COPPER, id::ESTATE], &[id::VILLAGE, id::GOLD]);
        g.play(id::SEER);
        assert_eq!(hand(&g, &[id::ESTATE, id::VILLAGE]), [1, 1], "shuffled in the middle of the reveal");

        let mut g = ready(&[id::SEER], &[id::COPPER, id::GOLD, id::SILVER], &[]);
        g.play(id::SEER);
        assert_eq!((hand(&g, &[id::COPPER, id::SILVER]), top(&g, P0, 1)), (vec![1, 1], vec![id::GOLD]));
        assert_eq!((g.size(Loc::Deck(P0)), g.seen(P1, Loc::Deck(P0), id::GOLD)), (1, 1), "two were shown");

        let mut g = ready(&[id::SEER], &[id::COPPER], &[]);
        g.play(id::SEER);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0)), g.actions()), (1, 0, 1));

        let mut g = ready(&[id::SEER], &[], &[]);
        g.play(id::SEER);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (0, 1));
    }

    #[test]
    fn under_throne_room_overlord_and_royal_carriage() {
        let cards = [id::CURSE, id::VILLAGE, id::GOLD, id::GOLD, id::CURSE, id::SILVER, id::COPPER, id::COPPER];
        let mut g = ready(&[id::THRONE_ROOM, id::SEER], &cards, &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SEER));
        while g.asks().is_some_and(|(_, a, _)| a == Asker::Card(id::SEER)) {
            let c = g.legal()[0];
            g.step(c);
        }
        assert_eq!((hand(&g, &[id::VILLAGE, id::SILVER]), g.actions()), (vec![1, 1], 2));

        let mut g = ready(&[id::OVERLORD], &cards, &[]);
        g.play(id::OVERLORD);
        g.step(card(id::SEER));
        assert_eq!((hand(&g, &[id::VILLAGE]), g.actions()), (vec![1], 1));

        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::SEER], &cards, &[], &[]);
        g.action_phase();
        g.play(id::SEER);
        g.step(card(id::ROYAL_CARRIAGE));
        while g.asks().is_some_and(|(_, a, _)| a == Asker::Card(id::SEER)) {
            let c = g.legal()[0];
            g.step(c);
        }
        assert_eq!((hand(&g, &[id::VILLAGE, id::SILVER]), g.actions()), (vec![1, 1], 2));
    }

    /// Reckless: the second time draws the card put on top by the first, and shows what is left.
    #[test]
    fn a_reckless_seer_draws_what_it_put_back() {
        let mut g = Game::traits(&["Seer"], &[], &[("Reckless", "Seer")]);
        let cards = [id::COPPER, id::GOLD, id::ESTATE, id::DUCHY, id::SILVER, id::CURSE, id::PROVINCE];
        g.arrange(P0, &[id::SEER], &cards, &[], &[]);
        g.action_phase();
        g.play(id::SEER);
        g.step(card(id::DUCHY));
        assert_eq!((hand(&g, &[id::COPPER, id::ESTATE, id::DUCHY, id::SILVER]), g.actions()), (vec![1; 4], 2));
        g.step(card(id::CURSE));
        assert_eq!(top(&g, P0, 2), [id::CURSE, id::GOLD]);
        assert_eq!(g.size(Loc::Deck(P0)), 3);
    }

    /// Cheap on its pile moves a card out of the range or into it.
    #[test]
    fn the_cost_is_the_current_one() {
        for (pile, taken) in [("Moat", 0), ("Seer", 1)] {
            let c = CardId::by_name(pile).expect("a card");
            let mut g = Game::traits(&["Seer", "Moat"], &[], &[("Cheap", pile)]);
            g.arrange(P0, &[id::SEER], &[id::CURSE, c, id::COPPER, id::COPPER], &[], &[]);
            g.action_phase();
            g.play(id::SEER);
            assert_eq!(hand(&g, &[c]), [taken], "{pile}");
        }
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Seer", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::SEER], &[id::CURSE, id::GOLD, id::DUCHY, id::SILVER, id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::SEER);
        assert_eq!(g.actor(), Some(P0), "the possessor orders them");
        g.step(card(id::DUCHY));
        assert_eq!((g.count(Loc::Hand(P1), id::SILVER), top(&g, P1, 2)), (1, vec![id::DUCHY, id::GOLD]));
    }

    /// The revealed cards are public; which of the two goes on top is not.
    #[test]
    fn what_each_player_knows_of_the_draw_and_the_order() {
        alike(P1, drawing(&PILES, id::SEER, 1), 1, playing(&[id::SEER]));
        let build = || {
            let mut g = Game::new(&PILES);
            g.arrange(P0, &[id::SEER], &[id::CURSE, id::GOLD, id::DUCHY, id::SILVER, id::COPPER], &[], &[]);
            g.action_phase();
            g
        };
        let seen = [id::GOLD, id::DUCHY].map(|first| {
            let mut g = build();
            g.play(id::SEER);
            g.step(card(first));
            assert_eq!(top(&g, P0, 1), [first]);
            g.s.observe(P1)
        });
        assert!(seen[0] == seen[1], "the order shows to the other player");
    }
}
