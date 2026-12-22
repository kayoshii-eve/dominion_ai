use crate::card::prelude::*;

pub(crate) struct Astrolabe;

/// A Treasure that is a Duration: playing it hosts the next turn's half as an Action Duration
/// does (Seaside2nd p.4). It decides nothing and cannot hurt, so "play all" plays it (Q-0006).
impl Behavior for Astrolabe {
    const ID: CardId = id::ASTROLABE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Astrolabe>, me: Me) {
    let mut p = h.plan();
    p.add_buys(1);
    p.add_coins(1);
    p.at_next_turn(me, NextTurn);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Astrolabe> for NextTurn {
    fn resume(self, h: Hook<'_, Astrolabe>, _f: Fired) {
        let mut p = h.plan();
        p.add_buys(1);
        p.add_coins(1);
    }
}

frames!(Astrolabe => enum Frame {
    later NextTurn(NextTurn),
});
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Astrolabe", "Throne Room", "Outpost", "Possession"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::with(&PILES, Rules::default(), 17);
        g.arrange(P0, hand, &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g
    }

    /// Seaside2nd p.4: a Buy and a coin now and at the start of the next turn; it stays in play
    /// until that turn's Clean-up.
    #[test]
    fn a_treasure_that_pays_again_next_turn() {
        let mut g = ready(&[id::ASTROLABE, id::COPPER]);
        g.play(id::ASTROLABE);
        assert_eq!((g.coins(), g.buys(), g.pending()), (1, 2, 1));
        g.next_turn();
        g.next_turn();
        assert_eq!((g.turn().0, g.coins(), g.buys(), g.pending()), (P0, 1, 2, 0));
        assert_eq!(g.count(Loc::InPlay(P0), id::ASTROLABE), 1);
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P0), id::ASTROLABE), 1);
    }

    /// "Play all" plays it with the Coppers; two plays owe two.
    #[test]
    fn play_all_plays_two_and_both_pay_next_turn() {
        let mut g = ready(&[id::ASTROLABE, id::ASTROLABE, id::COPPER]);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.buys()), (3, 3));
        g.next_turn();
        g.next_turn();
        assert_eq!((g.coins(), g.buys()), (2, 3));
    }

    /// The owner's next turn may be an Outpost turn, and in a possessed turn it belongs to the
    /// possessed player.
    #[test]
    fn in_an_outpost_turn_and_under_possession() {
        let mut g = ready(&[id::OUTPOST, id::ASTROLABE]);
        g.play(id::OUTPOST);
        g.play(id::ASTROLABE);
        g.next_turn();
        assert_eq!((g.turn().1, g.coins(), g.buys(), g.pending()), (TurnKind::Outpost, 1, 2, 0));

        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::ASTROLABE], &[id::COPPER; 14], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.play(id::ASTROLABE);
        g.next_turn();
        assert_eq!((g.turn(), g.coins(), g.pending()), ((P1, TurnKind::Normal, 3), 1, 0));
    }
}
