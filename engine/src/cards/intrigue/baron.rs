//! A Buy; an Estate may be discarded for four coins, and without that an Estate is gained.

use crate::card::prelude::*;

pub(crate) struct Baron;

impl Behavior for Baron {
    const ID: CardId = id::BARON;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Baron>, me: Me) {
    let owner = me.owner();
    let s = h.state();
    let holds = s.slot_of(id::ESTATE).is_some_and(|k| s.count(Loc::Hand(owner), k) > 0);
    let mut p = h.plan();
    p.add_buys(1);
    p.ask(Offer { owner, holds });
}

/// Stop discards nothing and gains. `holds`: an Estate was in hand when the card was played,
/// which the +1 Buy before this ask does not change.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Offer {
    owner: Player,
    holds: bool,
}

impl Decide<Baron> for Offer {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, card: Option<Slot>) -> bool {
        card.is_none_or(|k| s.id(k) == id::ESTATE)
    }

    fn resume(self, h: Hook<'_, Baron>, card: Option<Slot>) {
        let estate = h.state().slot_of(id::ESTATE);
        let mut p = h.plan();
        match (card, estate) {
            (Some(card), _) => {
                p.discard(self.owner, card, Loc::Hand(self.owner));
                p.add_coins(4);
            }
            (None, Some(estate)) => {
                p.gain(self.owner, estate, GainTo::Discard);
            }
            (None, None) => {}
        }
    }
}

frames!(Baron => enum Frame {
    ask Offer(Offer),
});
holds!(Offer { owner, holds });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn played(hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Baron"]);
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::BARON);
        g
    }

    /// Four coins for the Estate; kept, one more is gained.
    #[test]
    fn discards_an_estate_or_gains_one() {
        let mut g = played(&[id::BARON, id::ESTATE]);
        g.step(card(id::ESTATE));
        assert_eq!((g.coins(), g.buys(), g.count(Loc::Discard(P0), id::ESTATE)), (4, 2, 1));

        let mut g = played(&[id::BARON, id::ESTATE]);
        g.step(Choice::Stop);
        assert_eq!((g.coins(), g.size(Loc::Hand(P0)), g.count(Loc::Discard(P0), id::ESTATE)), (0, 1, 1));
    }

    /// With no Estate in hand the gain is required, and an empty pile gives nothing.
    #[test]
    fn with_no_estate_in_hand() {
        let g = played(&[id::BARON]);
        assert_eq!((g.buys(), g.count(Loc::Discard(P0), id::ESTATE)), (2, 1));

        let mut g = Game::new(&["Baron"]);
        g.drain(id::ESTATE, 8);
        g.arrange(P0, &[id::BARON], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::BARON);
        assert_eq!((g.buys(), g.size(Loc::Discard(P0))), (2, 0));
    }
}
