//! Two cards of the hand are trashed; two trashed gain a Silver to the hand.

use crate::card::prelude::*;

pub(crate) struct TradingPost;

impl Behavior for TradingPost {
    const ID: CardId = id::TRADING_POST;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, TradingPost>, me: Me) {
    if h.hand_size(me.owner()) > 0 {
        h.plan().pick(TrashTwo { owner: me.owner() });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashTwo {
    owner: Player,
}

impl Selects<TradingPost> for TrashTwo {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(2) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, TradingPost>, sel: Selection) -> Spent {
        let two = sel.len() == 2;
        let silver = h.state().slot_of(id::SILVER);
        let mut p = h.plan();
        let spent = p.trash_selected(sel);
        if let (true, Some(silver)) = (two, silver) {
            p.gain(self.owner, silver, GainTo::Hand);
        }
        spent
    }
}

frames!(TradingPost => enum Frame {
    pick TrashTwo(TrashTwo),
});
holds!(TrashTwo { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn played(hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Trading Post"]);
        g.ask_everything();
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::TRADING_POST);
        g
    }

    /// Two cards trashed give a Silver to the hand; one card gives none.
    #[test]
    fn two_trashed_gain_a_silver_to_hand() {
        let mut g = played(&[id::TRADING_POST, id::ESTATE, id::COPPER, id::GOLD]);
        g.step(card(id::COPPER));
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Hand(P0), id::SILVER), g.size(Loc::Hand(P0))), (1, 2));

        let mut g = played(&[id::TRADING_POST, id::ESTATE]);
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Hand(P0), id::SILVER), g.size(Loc::Hand(P0))), (0, 0));
    }

    /// In a possessed turn the Silver goes to the possessor's discard pile.
    #[test]
    fn in_a_possessed_turn_the_possessor_gets_the_silver() {
        let mut g = Game::new(&["Trading Post", "Possession"]);
        g.ask_everything();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::TRADING_POST, id::COPPER, id::ESTATE], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::TRADING_POST);
        g.step(card(id::COPPER));
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.count(Loc::Hand(P1), id::SILVER)), (1, 0));
    }
}
