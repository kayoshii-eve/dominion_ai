use crate::card::prelude::*;

pub(crate) struct Market;

impl Behavior for Market {
    const ID: CardId = id::MARKET;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Market>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_buys(1);
    p.add_coins(1);
}

frames!(Market => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Dominion2nd p.13: one card, one more Action, one coin and one more Buy.
    #[test]
    fn market_draws_one_and_gives_an_action_a_coin_and_a_buy() {
        let mut g = Game::new(&["Market"]);
        g.arrange(P0, &[id::MARKET, id::MARKET], &[id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::MARKET);
        assert_eq!((g.actions(), g.coins(), g.buys()), (1, 1, 2));
        assert_eq!(g.count(Loc::Hand(P0), id::GOLD), 1);
    }

    /// Dominion2nd p.8: nothing to draw; the counters still come.
    #[test]
    fn market_with_nothing_to_draw_gives_its_counters() {
        let mut g = Game::new(&["Market"]);
        g.arrange(P0, &[id::MARKET], &[], &[], &[]);
        g.action_phase();
        g.play(id::MARKET);
        assert_eq!((g.actions(), g.coins(), g.buys(), g.size(Loc::Hand(P0))), (1, 1, 2, 0));
    }

    /// Dominion2nd p.8, p.13: the card Market draws is seen by P0 alone. The worlds swap a
    /// card in P0's hand with the one on top of its deck; P1 cannot tell them apart through
    /// P1's next decision.
    #[test]
    fn the_card_market_draws_is_hidden_from_the_other_player() {
        alike(P1, drawing(&["Market"], id::MARKET, 1), 1, playing(&[id::MARKET]));
    }
}
