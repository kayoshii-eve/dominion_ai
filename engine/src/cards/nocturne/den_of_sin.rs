//! Played at Night: its player draws two cards at the start of their next turn. It is gained to the
//! hand (Dominion-Nocturne-Rules p.6).

use crate::card::prelude::*;

pub(crate) struct DenOfSin;

impl Behavior for DenOfSin {
    const ID: CardId = id::DEN_OF_SIN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const GAINED_TO: GainTo = GainTo::Hand;
}

fn play(h: Hook<'_, DenOfSin>, me: Me) {
    h.plan().at_next_turn(me, NextTurn);
}

/// `f.player` is the owner of the Den of Sin.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<DenOfSin> for NextTurn {
    fn resume(self, h: Hook<'_, DenOfSin>, f: Fired) {
        h.plan().draw(f.player, 2);
    }
}

frames!(DenOfSin => enum Frame {
    later NextTurn(NextTurn),
});
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::{GainTo, Step};

    const PILES: [&str; 5] = ["Den of Sin", "Artisan", "Groom", "Haggler", "Village"];

    /// Dominion-Nocturne-Rules p.6: two cards at the start of its player's next turn, and it stays
    /// in play until that turn's Clean-up.
    #[test]
    fn it_draws_two_at_the_start_of_the_next_turn() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::DEN_OF_SIN], &[id::COPPER; 5], &[id::SILVER; 9], &[]);
        g.action_phase();
        g.until(P0, Phase::Night);
        g.play(id::DEN_OF_SIN);
        assert_eq!(g.count(Loc::Hand(P0), id::SILVER), 0, "nothing now");
        assert_eq!((g.turn().0, g.count(Loc::InPlay(P0), id::DEN_OF_SIN)), (P1, 1), "no other Night card");
        g.next_turn();
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::SILVER)), (7, 2));
        g.next_turn();
        assert_eq!([Loc::InPlay(P0), Loc::Discard(P0)].map(|at| g.count(at, id::DEN_OF_SIN)), [0, 1]);
    }

    /// The same page: bought, it is in hand for this turn's Night. An effect that names a place puts
    /// it there.
    #[test]
    fn it_is_gained_to_the_hand() {
        let mut g = Game::new(&PILES);
        g.buy_phase(P0, &[id::GOLD, id::GOLD]);
        g.step(card(id::DEN_OF_SIN));
        assert_eq!((g.count(Loc::Hand(P0), id::DEN_OF_SIN), g.size(Loc::Discard(P0))), (1, 0));
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::DEN_OF_SIN), 1);
        g.until(P0, Phase::Night);
        g.play(id::DEN_OF_SIN);
        assert_eq!(g.count(Loc::InPlay(P0), id::DEN_OF_SIN), 1);

        let den = g.slot(id::DEN_OF_SIN);
        for (to, at) in
            [(GainTo::Discard, Loc::Hand(P1)), (GainTo::Hand, Loc::Hand(P1)), (GainTo::DeckTop, Loc::Deck(P1))]
        {
            let mut g = g;
            g.run_steps(&[Step::Gain { player: P1, card: den, to, own: true, bought: false }]);
            assert_eq!(g.count(at, id::DEN_OF_SIN), 1, "{to:?}");
        }
    }

    /// `docs/rules/cards/nocturne.md`: in a possessed turn the possessor gains it to their hand.
    #[test]
    fn in_a_possessed_turn_it_goes_to_the_possessor_s_hand() {
        let mut g = possessed(&["Den of Sin"], &[id::GOLD, id::GOLD], &[]);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P1, Phase::Buy);
        let mine = g.size(Loc::Hand(P0));
        g.step(card(id::DEN_OF_SIN));
        assert_eq!((g.count(Loc::Hand(P0), id::DEN_OF_SIN), g.size(Loc::Hand(P0))), (1, mine + 1));
        assert_eq!([Loc::Hand(P1), Loc::Discard(P0), Loc::Discard(P1)].map(|at| g.count(at, id::DEN_OF_SIN)), [0; 3]);
    }

    /// The cards it draws are their player's to know.
    #[test]
    fn the_draw_shows_nothing() {
        let pair = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let top = [id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER, x, y];
            g.arrange(P0, &[id::DEN_OF_SIN], &top, &[id::COPPER; 6], &[]);
            g.action_phase();
            g.until(P0, Phase::Night);
        });
        alike(P1, pair, 2, |g| {
            let legal = g.legal();
            let den = card(id::DEN_OF_SIN);
            let stop = if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] };
            if legal.contains(&den) && g.turn().2 == 1 {
                den
            } else {
                stop
            }
        });
    }
}
