use crate::card::prelude::*;

pub(crate) struct Festival;

impl Behavior for Festival {
    const ID: CardId = id::FESTIVAL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Festival>, _me: Me) {
    let mut p = h.plan();
    p.add_actions(2);
    p.add_buys(1);
    p.add_coins(2);
}

frames!(Festival => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Dominion2nd p.12: two more Actions, one more Buy and two coins, and no card.
    #[test]
    fn festival_gives_two_actions_a_buy_and_two_coins_and_draws_nothing() {
        let mut g = Game::new(&["Festival"]);
        g.arrange(P0, &[id::FESTIVAL, id::FESTIVAL], &[id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        assert_eq!((g.actions(), g.buys(), g.coins()), (2, 2, 2));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (1, 1));
        g.play(id::FESTIVAL);
        assert_eq!((g.actions(), g.buys(), g.coins()), (3, 3, 4));
    }

    /// Dominion2nd p.5: the coins are spent in the Buy phase like a Treasure's.
    #[test]
    fn festival_coins_buy_a_card() {
        let mut g = Game::new(&["Festival"]);
        g.arrange(P0, &[id::FESTIVAL, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Treasure);
        g.step(card(id::COPPER));
        g.until(P0, Phase::Buy);
        assert!(g.legal().contains(&card(id::SILVER)), "three coins buy a Silver");
    }
}
