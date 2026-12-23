//! A card and an Action; then the deck's top card is shown, discarded or left, and each of its
//! types pays: an Action for an Action, a coin for a Treasure, a card for a Victory card
//! (Dominion-Rules-DarkAges p.7).

use crate::card::prelude::*;

pub(crate) struct Ironmonger;

impl Behavior for Ironmonger {
    const ID: CardId = id::IRONMONGER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Ironmonger>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.reveal_in_place(me.owner(), 1).after(Shown { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Shown {
    owner: Player,
}

impl After<Ironmonger> for Shown {
    fn resume(self, h: Hook<'_, Ironmonger>, did: Outcome) {
        if let Some(card) = did.card {
            h.plan().ask(Keep { owner: self.owner, card });
        }
    }
}

modes!(
    pub(crate) enum Fate {
        Back,
        Discard,
    }
);

/// `card` is the card shown, on top of the deck, public.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Keep {
    owner: Player,
    card: Slot,
}

impl Decide<Ironmonger> for Keep {
    type Answer = Fate;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    /// The card pays after the choice, so a Victory card left there is the one drawn.
    fn resume(self, h: Hook<'_, Ironmonger>, a: Fate) {
        let t = h.state().types_of(self.card);
        let mut p = h.plan();
        match a {
            Fate::Back => p.put_back(self.owner),
            Fate::Discard => p.discard_from_deck(self.owner, 0),
        };
        if t.has(Types::ACTION) {
            p.add_actions(1);
        }
        if t.has(Types::TREASURE) {
            p.add_coins(1);
        }
        if t.has(Types::VICTORY) {
            p.draw(self.owner, 1);
        }
    }
}

frames!(Ironmonger => enum Frame {
    after Shown(Shown),
    ask Keep(Keep),
});
holds!(Shown { owner });
holds!(Keep { owner } cards { card });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const BACK: Choice = Choice::Mode(0);
    const DISCARD: Choice = Choice::Mode(1);

    #[test]
    fn pays_for_the_card_shown_through_every_host() {
        for &host in Host::of(id::IRONMONGER) {
            let top = [id::COPPER, id::SILVER, id::COPPER, id::GOLD];
            let mut g = hosted(host, id::IRONMONGER, &[], &top);
            g.step(DISCARD);
            if host.plays() == 2 {
                host.again(&mut g);
                g.step(BACK);
            }
            assert_eq!(g.coins(), host.plays(), "{host:?}");
            assert_eq!(g.count(Loc::Discard(P0), id::SILVER), 1);
        }
    }

    /// A card of two types pays for both; a Victory card left on top is the card drawn; a
    /// discarded one is shuffled back and drawn when the deck is empty.
    #[test]
    fn a_card_of_two_types() {
        let mut g = hosted(Host::Estate, id::IRONMONGER, &[], &[id::COPPER, id::ESTATE, id::GOLD]);
        g.step(BACK);
        assert_eq!((g.count(Loc::Hand(P0), id::ESTATE), g.size(Loc::Hand(P0))), (1, 2), "an Action and a Victory card");
        assert_eq!(g.actions(), 2);
        for fate in [BACK, DISCARD] {
            let mut g = Game::new(&["Ironmonger"]);
            g.arrange(P0, &[id::IRONMONGER], &[id::COPPER, id::ESTATE], &[], &[]);
            g.action_phase();
            g.play(id::IRONMONGER);
            g.step(fate);
            assert_eq!((g.count(Loc::Hand(P0), id::ESTATE), g.size(Loc::Deck(P0))), (1, 0), "{fate:?}");
        }
    }

    #[test]
    fn with_an_empty_deck_it_shows_nothing() {
        let mut g = Game::new(&["Ironmonger"]);
        g.arrange(P0, &[id::IRONMONGER], &[id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::IRONMONGER);
        assert_eq!((g.actions(), g.coins()), (1, 0));
        assert!(g.asks().is_some_and(|a| a.1 != Asker::Card(id::IRONMONGER)));
    }

    /// The card drawn, and the card a Victory card pays, are P0's alone.
    #[test]
    fn the_cards_drawn_stay_hidden() {
        for (shown, fate) in [(id::SILVER, BACK), (id::ESTATE, DISCARD)] {
            let w = worlds(&["Ironmonger"], id::GOLD, id::CURSE, |g, x, y| {
                let top = [x, shown, y, x, y, id::COPPER];
                g.arrange(P0, &[id::IRONMONGER, id::COPPER], &top, &[], &[]);
                g.action_phase();
            });
            let mut play = playing(&[id::IRONMONGER]);
            alike(P1, w, 1, |g| match g.asks() {
                Some((_, Asker::Card(c), _)) if c == id::IRONMONGER => fate,
                _ => play(g),
            });
        }
    }

    /// A Curse pays nothing.
    #[test]
    fn a_card_of_no_type_that_pays() {
        let mut g = Game::new(&["Ironmonger"]);
        g.arrange(P0, &[id::IRONMONGER], &[id::COPPER, id::CURSE, id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::IRONMONGER);
        g.step(DISCARD);
        assert_eq!((g.actions(), g.coins(), g.size(Loc::Hand(P0))), (1, 0, 1));
    }
}
