//! Three cards; the other player reveals the top three of their deck, discards the Actions and
//! Treasures, and puts the rest back on top in an order of their choosing (Prosperity-2022 p.6).
//! The other player knows which cards went back and not their order (Q-0072's reading), except
//! when they are all of one kind.

use crate::card::prelude::*;

pub(crate) struct Rabble;

impl Behavior for Rabble {
    const ID: CardId = id::RABBLE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Rabble>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 3);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Rabble> for Hit {
    fn hit(self, h: Hook<'_, Rabble>, _attacker: Me, victim: Player) {
        let mut p = h.plan();
        p.reveal_top(victim, 3);
        p.discard_aside_of(victim, Types::ACTION);
        p.discard_aside_of(victim, Types::TREASURE);
        p.then(PutBack { victim });
    }
}

/// With one kind left there is no order to choose or to hide.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PutBack {
    victim: Player,
}

impl Then<Rabble> for PutBack {
    fn resume(self, h: Hook<'_, Rabble>) {
        let aside = Loc::Aside(self.victim);
        let (one, n) = (h.state().only_kind(aside), h.state().size(aside));
        let mut p = h.plan();
        match one {
            Some(card) => {
                for _ in 0..n {
                    p.aside_to_deck(self.victim, card, true);
                }
            }
            None => p.ask(Place { victim: self.victim }),
        }
    }
}

/// The card that goes onto the deck next: the last one placed is on top. Asked until none is
/// left; one kind left gives one choice, which the engine takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Place {
    victim: Player,
}

impl Decide<Rabble> for Place {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.victim
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Aside(self.victim))
    }

    fn resume(self, h: Hook<'_, Rabble>, card: Slot) {
        let mut p = h.plan();
        p.aside_to_deck(self.victim, card, false);
        p.ask(self);
    }
}

frames!(Rabble => enum Frame {
    then Each(EachOther<Hit>),
    then PutBack(PutBack),
    ask Place(Place),
});
holds!(Hit {});
holds!(PutBack { victim });
holds!(Place { victim });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Rabble", "Throne Room", "Royal Carriage", "Overlord", "Possession", "Moat"];

    fn ready(hand: &[CardId], top: &[CardId], theirs: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, theirs, top, &[], discard);
        g.action_phase();
        g
    }

    /// The top `n` cards of P1's deck as P1 knows them.
    fn top(g: &Game, n: u8) -> Vec<CardId> {
        (0..n).filter_map(|i| g.s.known_top(P1, i)).map(|k| g.s.id(k)).collect()
    }

    /// Prosperity-2022 p.6: Actions and Treasures are discarded; the victim orders the rest,
    /// the last placed on top, and only the victim knows the order.
    #[test]
    fn discards_actions_and_treasures_and_the_victim_orders_the_rest() {
        let mut g = ready(&[id::RABBLE], &[id::ESTATE, id::SILVER, id::DUCHY], &[], &[]);
        g.play(id::RABBLE);
        assert_eq!((g.size(Loc::Hand(P0)), g.asks()), (3, Some((P1, Asker::Card(id::RABBLE), 2))));
        assert_eq!(g.count(Loc::Discard(P1), id::SILVER), 1);
        g.step(card(id::ESTATE));
        assert_eq!(top(&g, 2), [id::DUCHY, id::ESTATE]);
        assert_eq!(g.known(P0, Loc::Deck(P1)), 0);
        assert_eq!(g.size(Loc::Aside(P1)), 0);
    }

    /// Cards of one kind go back with nothing to choose, and the attacker knows them.
    #[test]
    fn one_kind_goes_back_in_the_open() {
        let mut g = ready(&[id::RABBLE], &[id::ESTATE, id::COPPER, id::ESTATE], &[], &[]);
        g.play(id::RABBLE);
        assert_eq!(top(&g, 2), [id::ESTATE, id::ESTATE]);
        assert_eq!(g.seen(P0, Loc::Deck(P1), id::ESTATE), 2);
    }

    /// A short deck is filled by a shuffle beneath it; with fewer cards in all, those there
    /// are.
    #[test]
    fn a_short_deck_shuffles_and_an_empty_one_reveals_nothing() {
        let mut g = ready(&[id::RABBLE], &[id::ESTATE], &[], &[id::COPPER, id::COPPER]);
        g.play(id::RABBLE);
        assert_eq!((g.count(Loc::Discard(P1), id::COPPER), top(&g, 1)), (2, vec![id::ESTATE]));
        let mut g = ready(&[id::RABBLE], &[], &[], &[]);
        g.play(id::RABBLE);
        assert_eq!((g.size(Loc::Deck(P1)), g.size(Loc::Discard(P1)), g.size(Loc::Hand(P0))), (0, 0, 3));
    }

    /// Moat answers it; under Throne Room it attacks twice.
    #[test]
    fn moat_answers_and_throne_room_attacks_twice() {
        let mut g = ready(&[id::RABBLE], &[id::COPPER; 3], &[id::MOAT], &[]);
        g.play(id::RABBLE);
        g.step(card(id::MOAT));
        assert_eq!((g.size(Loc::Deck(P1)), g.size(Loc::Discard(P1))), (3, 0));
        let mut g = ready(&[id::THRONE_ROOM, id::RABBLE], &[id::COPPER; 7], &[], &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::RABBLE));
        assert_eq!((g.size(Loc::Discard(P1)), g.size(Loc::Hand(P0))), (6, 6));
        let mut g = ready(&[id::OVERLORD], &[id::COPPER; 3], &[], &[]);
        g.play(id::OVERLORD);
        g.step(card(id::RABBLE));
        assert_eq!(g.size(Loc::Discard(P1)), 3);
        let mut g = ready(&[id::RABBLE], &[id::COPPER; 7], &[], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::RABBLE);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(g.size(Loc::Discard(P1)), 6);
    }

    /// In a possessed turn the possessor is the victim and orders their own cards.
    #[test]
    fn in_a_possessed_turn_the_possessor_is_attacked() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::ESTATE, id::DUCHY, id::COPPER], &[id::COPPER; 8], &[]);
        g.arrange(P1, &[id::RABBLE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::RABBLE);
        assert_eq!(g.size(Loc::Hand(P1)), 3);
        assert_eq!(g.size(Loc::Aside(P0)), 0);
    }

    /// The attacker tells two worlds apart by nothing but the public reveal: two different
    /// orders of the same cards look the same.
    #[test]
    fn the_attacker_does_not_see_the_order() {
        let build = || {
            let mut g = ready(&[id::RABBLE], &[id::ESTATE, id::PROVINCE, id::DUCHY], &[], &[]);
            g.play(id::RABBLE);
            g
        };
        let (mut a, mut b) = (build(), build());
        for (g, order) in [(&mut a, [id::ESTATE, id::DUCHY]), (&mut b, [id::DUCHY, id::ESTATE])] {
            for c in order {
                g.step(card(c));
            }
        }
        assert_ne!(top(&a, 3), top(&b, 3));
        assert_eq!(a.s.observe(P0), b.s.observe(P0));
    }
}
