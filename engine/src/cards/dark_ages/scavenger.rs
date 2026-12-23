//! Two coins; the deck may go into the discard pile; then a card of the discard pile goes onto
//! the deck (Dominion-Rules-DarkAges p.10). The card moved is its owner's to know, as
//! Harbinger's is.

use crate::card::prelude::*;

pub(crate) struct Scavenger;

impl Behavior for Scavenger {
    const ID: CardId = id::SCAVENGER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Scavenger>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.ask(Deck { owner: me.owner() });
    p.then(Search { owner: me.owner() });
}

modes!(
    pub(crate) enum DeckFate {
        Keep,
        Discard,
    }
);

/// Asked only while the deck holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Deck {
    owner: Player,
}

impl Decide<Scavenger> for Deck {
    type Answer = DeckFate;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, _a: DeckFate) -> bool {
        s.size(Loc::Deck(self.owner)) > 0
    }

    fn resume(self, h: Hook<'_, Scavenger>, a: DeckFate) {
        if a == DeckFate::Discard {
            h.plan().deck_to_discard(self.owner);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Search {
    owner: Player,
}

impl Then<Scavenger> for Search {
    fn resume(self, h: Hook<'_, Scavenger>) {
        let mut p = h.plan();
        p.look_discard(self.owner);
        p.ask(FromDiscard { owner: self.owner });
    }
}

/// Required while the discard pile holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FromDiscard {
    owner: Player,
}

impl Decide<Scavenger> for FromDiscard {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Discard(self.owner))
    }

    fn resume(self, h: Hook<'_, Scavenger>, card: Slot) {
        h.plan().discard_to_deck(self.owner, card);
    }
}

frames!(Scavenger => enum Frame {
    ask Deck(Deck),
    then Search(Search),
    ask FromDiscard(FromDiscard),
});
holds!(Deck { owner });
holds!(Search { owner });
holds!(FromDiscard { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const KEEP: Choice = Choice::Mode(0);
    const DISCARD: Choice = Choice::Mode(1);

    #[test]
    fn moves_a_card_onto_the_deck_through_every_host() {
        for &host in Host::of(id::SCAVENGER) {
            let mut g = hosted(host, id::SCAVENGER, &[], &[id::GOLD, id::SILVER]);
            g.step(DISCARD);
            g.step(card(id::GOLD));
            if host.plays() == 2 {
                host.again(&mut g);
                g.step(KEEP);
                g.step(card(id::SILVER));
            }
            assert_eq!(g.coins(), 2 * host.plays(), "{host:?}");
            assert_eq!(u16::from(host.plays()), g.size(Loc::Deck(P0)), "{host:?}");
        }
    }

    /// An empty discard pile is filled by the deck and then searched; with neither there is no
    /// question.
    #[test]
    fn with_an_empty_discard_pile_or_deck() {
        let mut g = Game::new(&["Scavenger"]);
        g.arrange(P0, &[id::SCAVENGER], &[id::GOLD, id::SILVER], &[], &[]);
        g.action_phase();
        g.play(id::SCAVENGER);
        g.step(DISCARD);
        g.refused(Choice::Stop);
        g.step(card(id::GOLD));
        assert_eq!((g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (1, 1));
        let mut g = Game::new(&["Scavenger"]);
        g.arrange(P0, &[id::SCAVENGER], &[], &[], &[]);
        g.action_phase();
        g.play(id::SCAVENGER);
        assert!(g.past_actions() && g.coins() == 2);
    }

    /// Looking through the discard pile and moving a card is P0's alone: the worlds swap a card
    /// P1 has not seen there with one in hand. The deck stays where it is, and the card moved is
    /// the pile's known top.
    #[test]
    fn the_discard_pile_searched_stays_hidden() {
        let w = worlds(&["Scavenger"], id::GOLD, id::SILVER, |g, x, y| {
            let mut pile = vec![x];
            pile.extend([id::COPPER; 6]);
            pile.push(id::ESTATE);
            g.arrange(P0, &[id::SCAVENGER, y], &[id::COPPER], &[], &pile);
            g.hide_discard(P0);
            g.action_phase();
        });
        let mut play = playing(&[id::SCAVENGER, id::ESTATE]);
        alike(P1, w, 1, |g| match g.asks() {
            Some((_, Asker::Card(c), 0)) if c == id::SCAVENGER => KEEP,
            _ => play(g),
        });
    }

    /// The card put on the deck is its owner's to know.
    #[test]
    fn the_card_moved_is_the_owners_to_know() {
        let mut g = Game::new(&["Scavenger"]);
        g.arrange(P0, &[id::SCAVENGER], &[], &[], &[id::GOLD, id::ESTATE]);
        g.action_phase();
        g.play(id::SCAVENGER);
        g.step(card(id::GOLD));
        assert_eq!((g.seen(P0, Loc::Deck(P0), id::GOLD), g.seen(P1, Loc::Deck(P0), id::GOLD)), (1, 0));
    }
}
