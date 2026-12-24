//! Five points. Gained, it shows its gainer's hand and gives a victory token for each Victory card
//! there and in play (Dominion-Empires-Rules p.5, p.7).

use crate::card::prelude::*;

pub(crate) struct GrandCastle;

impl Behavior for GrandCastle {
    const ID: CardId = id::GRAND_CASTLE;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
    const SCORE: Option<ScoreFn> = Some(score);
}

fn score(_s: &State, _p: Player) -> i16 {
    5
}

fn gained(h: Hook<'_, GrandCastle>, f: Fired) {
    let s = h.state();
    let count = |at| s.count_of(at, Types::VICTORY);
    // A two-player game has far fewer Victory cards than an `i8` counts.
    let n = count(Loc::Hand(f.player)).saturating_add(count(Loc::InPlay(f.player)));
    let mut p = h.plan();
    p.reveal_hand(f.player);
    p.add_vp(f.player, i8::try_from(n).unwrap_or(i8::MAX));
}

frames!(GrandCastle => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Empires p.7: a token for each Victory card of the hand, which is shown, and in play.
    #[test]
    fn a_token_for_each_victory_card_in_hand_and_in_play() {
        let mut g = Game::new(&["Humble Castle"]);
        for c in [id::CRUMBLING_CASTLE, id::SMALL_CASTLE, id::HAUNTED_CASTLE, id::OPULENT_CASTLE, id::SPRAWLING_CASTLE]
        {
            g.drain(c, 1);
        }
        g.buy_phase(P0, &[id::GOLD; 3]);
        g.to_play(P0, id::HUMBLE_CASTLE);
        g.to_hand(P0, id::ESTATE);
        g.to_hand(P0, id::DUCHY);
        // A second Buy keeps the hand from the Clean-up.
        g.set_buys(2);
        g.step(card(id::GRAND_CASTLE));
        let view = g.s.observe(P1);
        assert_eq!((view.vp_tokens(P0), g.known(P1, Loc::Hand(P0))), (3, 2));
    }

    /// The hand is shown; the deck stays unknown to both.
    #[test]
    fn the_other_player_learns_the_hand_and_nothing_of_the_deck() {
        let world = |first: CardId, second: CardId| {
            let mut g = Game::new(&["Humble Castle"]);
            g.arrange(P0, &[id::ESTATE, id::COPPER], &[first, second], &[], &[]);
            for c in [
                id::HUMBLE_CASTLE,
                id::CRUMBLING_CASTLE,
                id::SMALL_CASTLE,
                id::HAUNTED_CASTLE,
                id::OPULENT_CASTLE,
                id::SPRAWLING_CASTLE,
            ] {
                g.drain(c, 1);
            }
            g.buy_phase(P0, &[id::GOLD; 3]);
            g.set_buys(2);
            g.step(card(id::GRAND_CASTLE));
            g
        };
        let (a, b) = (world(id::SILVER, id::DUCHY), world(id::DUCHY, id::SILVER));
        assert_eq!(a.s.observe(P1), b.s.observe(P1));
        assert_eq!(a.known(P1, Loc::Hand(P0)), a.size(Loc::Hand(P0)));
    }
}
