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
        p.discard_aside_of(victim, Types::ACTION.with(Types::TREASURE));
        p.then(PutBack { victim });
    }
}

/// With one kind left there is no order to choose or to hide, and the cards go back in the open.
/// Else they lie face up while the top card is chosen (`Place` at 0), so the attacker sees them
/// for as long as the victim decides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PutBack {
    victim: Player,
}

impl Then<Rabble> for PutBack {
    fn resume(self, h: Hook<'_, Rabble>) {
        let aside = Loc::Aside(self.victim);
        let shown = h.state().only_kind(aside).is_some();
        let cards = h.state().cards_in(aside);
        let kept = cards.len() as u8;
        let mut p = h.plan();
        if shown {
            for card in cards {
                p.aside_to_deck(self.victim, card, true);
            }
        } else {
            p.ask(Place { victim: self.victim, at: 0, kept });
        }
    }
}

/// Fixes the cards put back from the second down: position `at` next, among positions `at..kept`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Arrange {
    victim: Player,
    at: u8,
    kept: u8,
}

impl Then<Rabble> for Arrange {
    fn resume(self, h: Hook<'_, Rabble>) {
        if self.at + 1 < self.kept {
            h.plan().ask(Place { victim: self.victim, at: self.at, kept: self.kept });
        }
    }
}

/// Which kind goes at position `at`, 0 being the top. One kind left gives one choice, which the
/// engine takes. The answer for the top sends every card back hidden at once, the chosen one last:
/// a group that shrank pick by pick would show the attacker which card went first. No frame can
/// hold a card the attacker may not know, so the later picks are made among the cards on the deck.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Place {
    victim: Player,
    at: u8,
    kept: u8,
}

impl Decide<Rabble> for Place {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.victim
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(match self.at {
            0 => Loc::Aside(self.victim),
            _ => Loc::DeckTop(self.victim, self.kept),
        })
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        self.at == 0 || (self.at..self.kept).any(|i| s.known_top(self.victim, i) == Some(card))
    }

    fn resume(self, h: Hook<'_, Rabble>, card: Slot) {
        let mut rest = if self.at == 0 { h.state().cards_in(Loc::Aside(self.victim)) } else { Vec::new() };
        let mut p = h.plan();
        if self.at == 0 {
            if let Some(i) = rest.iter().position(|&c| c == card) {
                rest.remove(i);
            }
            for other in rest {
                p.aside_to_deck(self.victim, other, false);
            }
            p.aside_to_deck(self.victim, card, false);
        } else {
            p.place_known(self.victim, card, self.at, self.kept);
        }
        p.then(Arrange { victim: self.victim, at: self.at + 1, kept: self.kept });
    }
}

frames!(Rabble => enum Frame {
    then Each(EachOther<Hit>),
    then PutBack(PutBack),
    ask Place(Place),
    then Arrange(Arrange),
});
holds!(Hit {});
holds!(PutBack { victim });
holds!(Arrange { victim, at, kept });
holds!(Place { victim, at, kept });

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
    /// the first placed on top, and only the victim knows the order.
    #[test]
    fn discards_actions_and_treasures_and_the_victim_orders_the_rest() {
        let mut g = ready(&[id::RABBLE], &[id::ESTATE, id::SILVER, id::DUCHY], &[], &[]);
        g.play(id::RABBLE);
        assert_eq!((g.size(Loc::Hand(P0)), g.asks()), (3, Some((P1, Asker::Card(id::RABBLE), 2))));
        assert_eq!(g.count(Loc::Discard(P1), id::SILVER), 1);
        g.step(card(id::DUCHY));
        assert_eq!(top(&g, 2), [id::DUCHY, id::ESTATE]);
        assert_eq!(g.known(P0, Loc::Deck(P1)), 0);
        assert_eq!(g.size(Loc::Aside(P1)), 0);

        let mut g = ready(&[id::RABBLE], &[id::THRONE_ROOM, id::ESTATE, id::SILVER], &[], &[]);
        g.play(id::RABBLE);
        assert_eq!((g.count(Loc::Discard(P1), id::THRONE_ROOM), g.count(Loc::Discard(P1), id::SILVER)), (1, 1));
        assert_eq!((g.size(Loc::Discard(P1)), top(&g, 1)), (2, vec![id::ESTATE]));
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
        let c = id::COPPER;
        // Five go to P0's hand in Clean-up; the three under them are revealed.
        g.arrange(P0, &[id::POSSESSION], &[c, c, c, c, c, id::ESTATE, id::DUCHY, c], &[], &[]);
        g.arrange(P1, &[id::RABBLE], &[c; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::RABBLE);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::RABBLE), 2)));
        g.step(card(id::DUCHY));
        assert_eq!(g.s.known_top(P0, 0).map(|k| g.s.id(k)), Some(id::DUCHY));
        assert_eq!(g.s.known_top(P0, 1).map(|k| g.s.id(k)), Some(id::ESTATE));
        assert_eq!(g.known(P1, Loc::Deck(P0)), 0);
    }

    /// While the victim chooses the top card, the revealed cards lie where the attacker sees
    /// them.
    #[test]
    fn the_attacker_sees_the_revealed_cards_while_the_top_is_chosen() {
        let reveal = |third, fourth| {
            let mut g = ready(&[id::RABBLE], &[id::ESTATE, id::PROVINCE, third, fourth], &[], &[]);
            g.play(id::RABBLE);
            g
        };
        let (a, b) = (reveal(id::DUCHY, id::CURSE), reveal(id::CURSE, id::DUCHY));
        assert_eq!((a.size(Loc::Aside(P1)), b.size(Loc::Aside(P1))), (3, 3));
        assert_ne!(a.s.observe(P0), b.s.observe(P0));
    }

    /// The attacker tells two worlds apart by nothing but the public reveal, after every pick:
    /// two different orders of the same cards look the same throughout.
    #[test]
    fn the_attacker_does_not_see_the_order() {
        let build = || {
            let mut g = ready(&[id::RABBLE], &[id::ESTATE, id::PROVINCE, id::DUCHY], &[], &[]);
            g.play(id::RABBLE);
            g
        };
        let (mut a, mut b) = (build(), build());
        let picks = [[id::ESTATE, id::DUCHY], [id::PROVINCE, id::ESTATE]];
        for i in 0..2 {
            a.step(card(picks[0][i]));
            b.step(card(picks[1][i]));
            assert_eq!(a.s.observe(P0), b.s.observe(P0), "after pick {i}");
        }
        assert_ne!(top(&a, 3), top(&b, 3));
    }
}
