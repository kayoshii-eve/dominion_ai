//! Four coins, then the hand is shown and each Treasure in it takes one away, never under 0
//! (Dominion-Rules-DarkAges p.8).

use crate::card::prelude::*;

pub(crate) struct PoorHouse;

impl Behavior for PoorHouse {
    const ID: CardId = id::POOR_HOUSE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, PoorHouse>, me: Me) {
    let mut p = h.plan();
    p.add_coins(4);
    p.reveal_hand(me.owner());
    p.then(Treasures { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Treasures {
    owner: Player,
}

impl Then<PoorHouse> for Treasures {
    fn resume(self, h: Hook<'_, PoorHouse>) {
        let (s, hand) = (h.state(), Loc::Hand(self.owner));
        let mut n = 0u8;
        s.each_kind(hand, &mut |k| {
            if s.types_of(k).has(Types::TREASURE) {
                n = n.saturating_add(s.count(hand, k));
            }
        });
        h.plan().lose_coins(n);
    }
}

frames!(PoorHouse => enum Frame {
    then Treasures(Treasures),
});
holds!(Treasures { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Each play adds 4 and takes 1 for each Treasure.
    #[test]
    fn four_less_the_treasures_in_hand_through_every_host() {
        for &host in Host::of(id::POOR_HOUSE) {
            let mut g = hosted(host, id::POOR_HOUSE, &[id::COPPER, id::SILVER, id::ESTATE], &[]);
            host.again(&mut g);
            assert_eq!(g.coins(), 2 * host.plays(), "{host:?}");
            assert_eq!(g.known(P1, Loc::Hand(P0)), g.size(Loc::Hand(P0)), "the hand was shown");
        }
    }

    /// More Treasures than 4 stop at 0, and coins from before are taken too.
    #[test]
    fn never_under_zero() {
        for (before, left) in [(false, 0), (true, 0)] {
            let mut g = Game::new(&["Poor House", "Festival"]);
            let mut hand = vec![id::FESTIVAL, id::POOR_HOUSE];
            hand.extend([id::COPPER; 7]);
            g.arrange(P0, &hand, &[], &[], &[]);
            g.action_phase();
            if before {
                g.play(id::FESTIVAL);
            }
            g.play(id::POOR_HOUSE);
            assert_eq!(g.coins(), left);
        }
        let mut g = Game::new(&["Poor House"]);
        g.arrange(P0, &[id::POOR_HOUSE], &[], &[], &[]);
        g.action_phase();
        g.play(id::POOR_HOUSE);
        assert_eq!(g.coins(), 4);
    }

    /// Only the hand is shown: the worlds swap two deck cards nobody has seen.
    #[test]
    fn the_deck_stays_hidden() {
        let w = worlds(&["Poor House"], id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::POOR_HOUSE, id::COPPER], &[x, id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::POOR_HOUSE]));
    }
}
