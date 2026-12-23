//! A card and an Action, then the deck's top card is shown: a Curse, Ruins, Shelter or Victory
//! card goes to the hand, any other stays (Dominion-Rules-DarkAges p.10).

use crate::card::prelude::*;

pub(crate) struct Vagrant;

impl Behavior for Vagrant {
    const ID: CardId = id::VAGRANT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Vagrant>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.reveal_in_place(me.owner(), 1).after(Shown { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Shown {
    owner: Player,
}

impl After<Vagrant> for Shown {
    fn resume(self, h: Hook<'_, Vagrant>, did: Outcome) {
        let Some(card) = did.card else { return };
        let t = h.state().types_of(card);
        if [Types::CURSE, Types::RUINS, Types::SHELTER, Types::VICTORY].iter().any(|&k| t.has(k)) {
            h.plan().top_to_hand(self.owner);
        }
    }
}

frames!(Vagrant => enum Frame {
    after Shown(Shown),
});
holds!(Shown { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    #[test]
    fn takes_a_victory_card_through_every_host() {
        for &host in Host::of(id::VAGRANT) {
            let top = [id::COPPER, id::ESTATE, id::COPPER, id::CURSE, id::SILVER];
            let mut g = hosted(host, id::VAGRANT, &[], &top);
            host.again(&mut g);
            let took = g.count(Loc::Hand(P0), id::ESTATE) + g.count(Loc::Hand(P0), id::CURSE);
            assert_eq!(u16::from(took), host.plays(), "{host:?}");
        }
    }

    /// Another card stays on top, shown to both; an empty deck shuffles first; with nothing left
    /// there is nothing to show.
    #[test]
    fn leaves_another_card_on_top() {
        let mut g = Game::new(&["Vagrant"]);
        g.arrange(P0, &[id::VAGRANT], &[id::COPPER, id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::VAGRANT);
        assert_eq!((g.seen(P1, Loc::Deck(P0), id::GOLD), g.size(Loc::Hand(P0))), (1, 1));
        g.arrange(P0, &[id::VAGRANT], &[id::COPPER], &[], &[id::ESTATE]);
        g.action_phase();
        g.play(id::VAGRANT);
        assert_eq!((g.count(Loc::Hand(P0), id::ESTATE), g.size(Loc::Discard(P0))), (1, 0));
        g.arrange(P0, &[id::VAGRANT], &[], &[], &[]);
        g.action_phase();
        g.play(id::VAGRANT);
        assert_eq!(g.size(Loc::Hand(P0)), 0);
    }

    /// The card drawn is P0's alone, also after the next one was shown; the card shown and put
    /// back is known to both.
    #[test]
    fn the_card_drawn_stays_hidden() {
        for shown in [id::COPPER, id::ESTATE] {
            let w = worlds(&["Vagrant"], id::GOLD, id::SILVER, |g, x, y| {
                g.arrange(P0, &[id::VAGRANT, id::COPPER], &[x, shown, y, id::COPPER], &[], &[]);
                g.action_phase();
            });
            alike(P1, w, 1, playing(&[id::VAGRANT]));
        }
    }
}
