//! A card, an Action and a coin, then a card in hand goes to the trash (Dominion-Rules-DarkAges
//! p.7).

use crate::card::prelude::*;

pub(crate) struct JunkDealer;

impl Behavior for JunkDealer {
    const ID: CardId = id::JUNK_DEALER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, JunkDealer>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_coins(1);
    p.ask(TrashOne { owner: me.owner() });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<JunkDealer> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, JunkDealer>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Hand(self.owner));
    }
}

frames!(JunkDealer => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Through every way its cost allows: a card drawn, then a card trashed, an Action and a coin
    /// each time.
    #[test]
    fn draws_then_trashes_through_every_host() {
        for &host in Host::of(id::JUNK_DEALER) {
            let mut g = hosted(host, id::JUNK_DEALER, &[id::ESTATE], &[id::DUCHY, id::CURSE]);
            let trash = g.count(Loc::Trash, id::ESTATE) + g.count(Loc::Trash, id::DUCHY);
            g.step(card(id::ESTATE));
            if host.plays() == 2 {
                host.again(&mut g);
                g.step(card(id::DUCHY));
            }
            let trashed = g.count(Loc::Trash, id::ESTATE) + g.count(Loc::Trash, id::DUCHY) - trash;
            assert_eq!((u16::from(trashed), g.coins()), (host.plays(), host.plays()), "{host:?}");
            assert_eq!(g.size(Loc::Hand(P0)), 1);
        }
    }

    /// The draw comes first, so an empty hand trashes the card drawn, the only one; with nothing
    /// to draw either, it asks nothing.
    #[test]
    fn with_an_empty_hand_and_an_empty_deck() {
        let mut g = Game::new(&["Junk Dealer"]);
        g.arrange(P0, &[id::JUNK_DEALER], &[id::ESTATE], &[], &[]);
        g.action_phase();
        g.play(id::JUNK_DEALER);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Trash, id::ESTATE)), (0, 4));
        g.arrange(P0, &[id::JUNK_DEALER], &[], &[], &[]);
        g.action_phase();
        g.play(id::JUNK_DEALER);
        assert_eq!((g.coins(), g.size(Loc::Hand(P0))), (2, 0));
    }

    #[test]
    fn the_card_drawn_stays_hidden() {
        alike(P1, drawing(&["Junk Dealer"], id::JUNK_DEALER, 1), 1, playing(&[id::JUNK_DEALER]));
    }
}
