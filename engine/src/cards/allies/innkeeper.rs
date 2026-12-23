//! One more Action, then one of three: a card; three cards and then three discards; five cards
//! and then six discards. A hand too short gives up what it has, all at once.

use crate::card::prelude::*;

pub(crate) struct Innkeeper;

impl Behavior for Innkeeper {
    const ID: CardId = id::INNKEEPER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Innkeeper>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.ask(Choose { owner: me.owner() });
}

modes!(
    pub(crate) enum InnkeeperMode {
        One,
        Three,
        Five,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Innkeeper> for Choose {
    type Answer = InnkeeperMode;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Innkeeper>, mode: InnkeeperMode) {
        let owner = self.owner;
        let mut p = h.plan();
        match mode {
            InnkeeperMode::One => {
                p.draw(owner, 1);
            }
            InnkeeperMode::Three => {
                p.draw(owner, 3);
                p.pick(Discard { owner, n: 3 });
            }
            InnkeeperMode::Five => {
                p.draw(owner, 5);
                p.pick(Discard { owner, n: 6 });
            }
        }
    }
}

/// `n` cards of the hand, or all of a shorter one, read after the draw.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
    n: u8,
}

impl Selects<Innkeeper> for Discard {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(self.n.into()) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Innkeeper>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Innkeeper => enum Frame {
    ask Choose(Choose),
    pick Discard(Discard),
});
holds!(Choose { owner });
holds!(Discard { owner, n });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const ONE: Choice = Choice::Mode(0);
    const THREE: Choice = Choice::Mode(1);
    const FIVE: Choice = Choice::Mode(2);

    fn ready(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Innkeeper", "Throne Room", "Overlord", "Band of Misfits"]);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    /// Answers the discards with the first card offered, until the pick closes.
    fn discards(g: &mut Game) {
        while g.asks().is_some_and(|(_, a, step)| a == Asker::Card(id::INNKEEPER) && step == 1) {
            let c = g.legal()[0];
            g.step(c);
        }
    }

    const COPPERS: [CardId; 8] = [id::COPPER; 8];

    #[test]
    fn one_three_or_five() {
        for (mode, hand, discarded) in [(ONE, 2, 0), (THREE, 1, 3), (FIVE, 0, 6)] {
            let mut g = ready(&[id::INNKEEPER, id::ESTATE], &COPPERS, &[]);
            g.play(id::INNKEEPER);
            assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1, 1));
            g.step(mode);
            discards(&mut g);
            assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (hand, discarded), "{mode:?}");
        }
    }

    /// Three discards are exactly three.
    #[test]
    fn the_discards_are_required() {
        let mut g = ready(&[id::INNKEEPER, id::ESTATE, id::GOLD], &COPPERS, &[]);
        g.play(id::INNKEEPER);
        g.step(THREE);
        g.step(card(id::COPPER));
        g.refused(Choice::Stop);
    }

    /// A short deck is topped up by a shuffle; a hand too short is discarded whole.
    #[test]
    fn with_a_short_deck() {
        let mut g = ready(&[id::INNKEEPER], &[id::COPPER], &[id::GOLD]);
        g.play(id::INNKEEPER);
        g.step(FIVE);
        discards(&mut g);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (0, 2));
    }

    #[test]
    fn under_cards_that_play_it() {
        let mut g = ready(&[id::THRONE_ROOM, id::INNKEEPER], &COPPERS, &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::INNKEEPER));
        g.step(ONE);
        g.step(ONE);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (2, 2));
        for host in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[host], &COPPERS, &[]);
            g.play(host);
            g.step(card(id::INNKEEPER));
            g.step(ONE);
            assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1, 1), "{}", host.name());
        }
    }

    /// The cards drawn and discarded in bulk: the other player sees the number and the top card.
    #[test]
    fn the_cards_drawn_and_kept_are_hidden() {
        let w = worlds(&["Innkeeper"], id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::INNKEEPER, x], &[y, id::COPPER, id::COPPER, id::COPPER], &[], &[]);
            g.action_phase();
        });
        let mut play = playing(&[id::INNKEEPER]);
        alike(P1, w, 1, |g| match g.asks() {
            Some((_, Asker::Card(id::INNKEEPER), 0)) => THREE,
            _ => play(g),
        });
    }
}
