//! A card and an Action; two cards may be discarded for two coins. Worth one point. With one
//! card in hand it may be discarded, and gives no coins.

use crate::card::prelude::*;

pub(crate) struct Mill;

impl Behavior for Mill {
    const ID: CardId = id::MILL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(_s: &State, _p: Player) -> i16 {
    1
}

fn play(h: Hook<'_, Mill>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.ask(Offer { owner: me.owner() });
}

modes!(
    pub(crate) enum Accept {
        DiscardTwo,
    }
);

/// Stop declines. Not offered an empty hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Offer {
    owner: Player,
}

impl Decide<Mill> for Offer {
    type Answer = Option<Accept>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: Option<Accept>) -> bool {
        a.is_none() || s.size(Loc::Hand(self.owner)) > 0
    }

    fn resume(self, h: Hook<'_, Mill>, a: Option<Accept>) {
        if a.is_some() {
            h.plan().pick(DiscardTwo { owner: self.owner });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardTwo {
    owner: Player,
}

impl Selects<Mill> for DiscardTwo {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(2) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Mill>, sel: Selection) -> Spent {
        let two = sel.len() == 2;
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        if two {
            p.add_coins(2);
        }
        spent
    }
}

frames!(Mill => enum Frame {
    ask Offer(Offer),
    pick DiscardTwo(DiscardTwo),
});
holds!(Offer { owner });
holds!(DiscardTwo { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 1] = ["Mill"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, &[id::ESTATE; 6], &[], &[]);
        g.action_phase();
        g.play(id::MILL);
        g
    }

    /// A card and an Action; two discards give two coins, declining gives none.
    #[test]
    fn two_discards_give_two_coins() {
        let mut g = ready(&[id::MILL, id::COPPER]);
        g.step(Choice::Mode(0));
        g.step(card(id::COPPER));
        g.step(card(id::ESTATE));
        assert_eq!((g.coins(), g.actions(), g.size(Loc::Hand(P0))), (2, 1, 0));

        let mut g = ready(&[id::MILL, id::COPPER]);
        g.step(Choice::Stop);
        assert_eq!((g.coins(), g.size(Loc::Hand(P0))), (0, 2));
    }

    /// With one card after the draw, that card is discarded and no coins come.
    #[test]
    fn discarding_the_only_card_gives_no_coins() {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, &[id::MILL, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.play(id::MILL);
        g.step(Choice::Mode(0));
        g.step(card(id::COPPER));
        assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::COPPER)), (0, 1));
    }

    /// An empty hand is not offered the discard.
    #[test]
    fn one_card_gives_no_coins() {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, &[id::MILL], &[], &[], &[]);
        g.action_phase();
        g.play(id::MILL);
        assert!(!g.legal().contains(&Choice::Mode(0)));
    }
}
