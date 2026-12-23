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
    h.plan().ask(Discard { owner: me.owner() });
}

/// One card at a time, because a set discarded together shows only its top card and these are all
/// shown. Stop ends it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
}

impl Decide<OpulentCastle> for Discard {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.types_of(card).has(Types::VICTORY))
    }

    fn resume(self, h: Hook<'_, OpulentCastle>, a: Option<Slot>) {
        if let Some(card) = a {
            let mut p = h.plan();
            p.discard(self.owner, card, Loc::Hand(self.owner));
            p.add_coins(2);
            p.ask(self);
        }
    }
}

frames!(OpulentCastle => enum Frame {
    ask Discard(Discard),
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
        g.step(card(id::DUCHY));
        g.step(card(id::ESTATE));
        assert_eq!((g.coins(), g.size(Loc::Hand(P0)), g.known(P1, Loc::Discard(P0))), (4, 1, 2));
    }
}
