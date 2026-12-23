//! One more Buy; as many cards as the hand holds then, and discards down to ten.

use crate::card::prelude::*;

pub(crate) struct Marquis;

impl Behavior for Marquis {
    const ID: CardId = id::MARQUIS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// The hand is counted with this card already out of it.
fn play(h: Hook<'_, Marquis>, me: Me) {
    let held = h.hand_size(me.owner()).min(u8::MAX.into()) as u8;
    let mut p = h.plan();
    p.add_buys(1);
    p.draw(me.owner(), held);
    p.pick(DownToTen { owner: me.owner() });
}

/// What the hand holds over ten, read after the draw: nothing when the draw fell short.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DownToTen {
    owner: Player,
}

impl Selects<Marquis> for DownToTen {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).saturating_sub(10).min(u8::MAX.into()) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Marquis>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Marquis => enum Frame {
    pick DownToTen(DownToTen),
});
holds!(DownToTen { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Marquis played from a hand of `others` further cards, Estates and Coppers.
    fn played(others: usize, top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Marquis", "Throne Room"]);
        let mut hand = vec![id::MARQUIS];
        hand.extend((0..others).map(|i| if i % 3 == 0 { id::ESTATE } else { id::COPPER }));
        g.arrange(P0, &hand, top, &[], discard);
        g.action_phase();
        g.play(id::MARQUIS);
        g
    }

    fn discards(g: &mut Game) {
        while g.asks().is_some_and(|(_, a, _)| a == Asker::Card(id::MARQUIS)) {
            let c = g.legal()[0];
            g.step(c);
        }
    }

    const COPPERS: [CardId; 20] = [id::COPPER; 20];

    /// Seven others: seven more, then down to ten.
    #[test]
    fn doubles_the_hand_and_discards_down_to_ten() {
        let mut g = played(7, &COPPERS, &[]);
        assert_eq!((g.buys(), g.size(Loc::Hand(P0))), (2, 14));
        g.refused(Choice::Stop);
        discards(&mut g);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (10, 4));
    }

    /// Ten or fewer are kept, and an empty hand draws nothing.
    #[test]
    fn ten_or_fewer_stay() {
        let mut g = played(5, &COPPERS, &[]);
        discards(&mut g);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (10, 0));
        let g = played(0, &COPPERS, &[]);
        assert_eq!((g.buys(), g.size(Loc::Hand(P0))), (2, 0));
    }

    /// A short draw, through a shuffle, still discards down to ten.
    #[test]
    fn with_a_short_deck() {
        let mut g = played(9, &[id::COPPER], &[id::COPPER]);
        discards(&mut g);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (10, 1));
    }

    #[test]
    fn under_throne_room() {
        let mut g = Game::new(&["Marquis", "Throne Room"]);
        g.arrange(P0, &[id::THRONE_ROOM, id::MARQUIS, id::ESTATE, id::ESTATE, id::ESTATE], &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::MARQUIS));
        discards(&mut g);
        assert_eq!((g.buys(), g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (3, 10, 2));
    }

    /// The card drawn is its player's alone.
    #[test]
    fn the_card_drawn_is_hidden() {
        alike(P1, drawing(&["Marquis", "Throne Room"], id::MARQUIS, 1), 0, playing(&[id::MARQUIS]));
    }
}
