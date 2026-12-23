//! A card, an Action and a coin. Gained, it gives two victory tokens to a player with five Actions
//! or more in play (Dominion-Empires-Rules p.8).

use crate::card::prelude::*;

pub(crate) struct Emporium;

impl Behavior for Emporium {
    const ID: CardId = id::EMPORIUM;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, Emporium>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_coins(1);
}

fn gained(h: Hook<'_, Emporium>, f: Fired) {
    let actions = h.state().count_of(Loc::InPlay(f.player), Types::ACTION);
    let mut p = h.plan();
    if actions >= 5 {
        p.add_vp(f.player, 2);
    }
}

frames!(Emporium => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    #[test]
    fn a_card_an_action_and_a_coin() {
        let mut g = Game::new(&["Patrician"]);
        g.arrange(P0, &[id::EMPORIUM], &[id::GOLD; 2], &[], &[]);
        g.action_phase();
        g.play(id::EMPORIUM);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.coins()), (1, 1, 1));
    }

    /// Empires p.8: two tokens with five Actions in play, none with four, whatever else is in play.
    #[test]
    fn gained_with_five_actions_in_play_it_gives_two_tokens() {
        for (n, tokens) in [(4, 0), (5, 2)] {
            let mut g = Game::new(&["Patrician", "Village"]);
            g.arrange(P0, &[id::GOLD, id::GOLD], &[], &[], &[]);
            g.drain(id::PATRICIAN, 5);
            g.buy_phase(P0, &[id::GOLD, id::GOLD]);
            for _ in 0..n {
                g.to_play(P0, id::VILLAGE);
            }
            g.step(card(id::EMPORIUM));
            assert_eq!(g.s.observe(P0).vp_tokens(P0), tokens, "{n} Actions in play");
        }
    }
}
