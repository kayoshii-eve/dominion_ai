//! Three points. Played, Victory cards of the hand may be discarded for two coins each, all of them
//! shown (Dominion-Empires-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct OpulentCastle;

impl Behavior for OpulentCastle {
    const ID: CardId = id::OPULENT_CASTLE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(_s: &State, _p: Player) -> i16 {
    3
}

fn play(h: Hook<'_, OpulentCastle>, me: Me) {
    h.plan().pick(Discard { owner: me.owner() });
}

/// Any number of them, chosen first and discarded together.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
}

impl Selects<OpulentCastle> for Discard {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let held = s.size(Loc::Hand(self.owner)).min(u8::MAX as u16) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: 0, max: held }
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::VICTORY)
    }

    fn take(self, h: Hook<'_, OpulentCastle>, sel: Selection) -> Spent {
        let n = sel.len();
        let mut p = h.plan();
        let spent = p.discard_selected_shown(sel);
        p.add_coins(n.saturating_mul(2));
        spent
    }
}

frames!(OpulentCastle => enum Frame {
    pick Discard(Discard),
});
holds!(Discard { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// 2021 page: any number of Victory cards, each for two coins, all shown; no other card.
    #[test]
    fn victory_cards_of_the_hand_give_two_coins_each_and_are_shown() {
        let mut g = Game::new(&["Humble Castle"]);
        g.arrange(P0, &[id::OPULENT_CASTLE, id::ESTATE, id::DUCHY, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.play(id::OPULENT_CASTLE);
        g.accepted(&[Choice::Stop, card(id::ESTATE), card(id::DUCHY)]);
        let mut none = g;
        none.step(Choice::Stop);
        assert_eq!((none.coins(), none.size(Loc::Discard(P0))), (0, 0));
        g.step(card(id::ESTATE));
        g.step(card(id::DUCHY));
        assert_eq!((g.coins(), g.size(Loc::Hand(P0)), g.known(P1, Loc::Discard(P0))), (4, 1, 2));
    }
}
