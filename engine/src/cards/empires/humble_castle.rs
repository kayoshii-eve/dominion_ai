//! A coin. Worth one point for each Castle its owner has, itself included
//! (Dominion-Empires-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct HumbleCastle;

impl Behavior for HumbleCastle {
    const ID: CardId = id::HUMBLE_CASTLE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
    const SCORE: Option<ScoreFn> = Some(score);
}

fn play(h: Hook<'_, HumbleCastle>, _me: Me) {
    h.plan().add_coins(1);
}

fn score(s: &State, p: Player) -> i16 {
    s.owned_printed(p, Types::CASTLE) as i16
}

frames!(HumbleCastle => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const ALL: [CardId; 8] = [
        id::HUMBLE_CASTLE,
        id::CRUMBLING_CASTLE,
        id::SMALL_CASTLE,
        id::HAUNTED_CASTLE,
        id::OPULENT_CASTLE,
        id::SPRAWLING_CASTLE,
        id::GRAND_CASTLE,
        id::KINGS_CASTLE,
    ];

    /// Empires p.5: with two players one of each, the cheapest on top. The pile is no Action or
    /// Treasure pile, so it takes no Trait.
    #[test]
    fn eight_castles_lie_from_the_cheapest_down() {
        let g = Game::new(&["Humble Castle"]);
        assert_eq!(g.s.observe(P1).pile(id::GRAND_CASTLE), ALL);
        let k = Kingdom::from_names(&["Humble Castle"], &[]).expect("a kingdom");
        assert!(k.with_trait("Cheap", "Humble Castle").is_err());
    }

    #[test]
    fn a_coin_when_played() {
        let mut g = Game::new(&["Humble Castle"]);
        g.arrange(P0, &[id::HUMBLE_CASTLE], &[], &[], &[]);
        g.until(P0, Phase::Treasure);
        g.play(id::HUMBLE_CASTLE);
        assert_eq!(g.coins(), 1);
    }

    /// Empires p.5: with all eight, Humble is worth 8, King's 16, and the others 1, 2, 2, 3, 4 and 5.
    /// Alone, Humble is worth 1.
    #[test]
    fn what_the_castles_are_worth() {
        for (hand, points) in [(&ALL[..], 8 + 17 + 16), (&ALL[..1], 1), (&ALL[6..], 5 + 4), (&ALL[1..6], 12)] {
            let mut g = Game::new(&["Humble Castle"]);
            g.arrange(P0, hand, &[], &[], &[]);
            assert_eq!(g.vp()[0], points, "{hand:?}");
        }
    }

    const CASTLES: [CardId; 8] = [
        id::HUMBLE_CASTLE,
        id::CRUMBLING_CASTLE,
        id::SMALL_CASTLE,
        id::HAUNTED_CASTLE,
        id::OPULENT_CASTLE,
        id::SPRAWLING_CASTLE,
        id::GRAND_CASTLE,
        id::KINGS_CASTLE,
    ];

    /// P0 has played Possession and P1's turn that it controls has begun, with `castle` on top of
    /// the pile and `hand` in P1's hand.
    fn possessed(hand: &[CardId], castle: CardId) -> Game {
        let mut g = Game::new(&["Humble Castle", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::ESTATE, id::DUCHY, id::COPPER, id::COPPER, id::SILVER], &[], &[]);
        g.arrange(P1, hand, &[id::SILVER; 8], &[], &[]);
        for c in CASTLES.into_iter().take_while(|&c| c != castle) {
            g.drain(c, 1);
        }
        g.action_phase();
        g.play(id::POSSESSION);
        while g.turn().1 != TurnKind::Possessed {
            g.step(Choice::Stop);
        }
        g
    }

    /// Empires p.5 with Alchemy's Possession: a card the possessed player would gain goes to the
    /// possessor, who is the gainer of what the Castle does when gained; a Haunted Castle gained in
    /// another's turn does nothing.
    #[test]
    fn castles_bought_in_a_possessed_turn_are_the_possessor_s() {
        for castle in
            [id::CRUMBLING_CASTLE, id::HAUNTED_CASTLE, id::SPRAWLING_CASTLE, id::GRAND_CASTLE, id::KINGS_CASTLE]
        {
            let mut g = possessed(&[id::GOLD; 4], castle);
            g.until(P1, Phase::Treasure);
            for _ in 0..4 {
                g.play(id::GOLD);
            }
            g.until(P1, Phase::Buy);
            // A second Buy keeps the hand from the Clean-up.
            g.set_buys(2);
            let hand = g.size(Loc::Hand(P1));
            g.step(card(castle));
            if castle == id::SPRAWLING_CASTLE {
                assert_eq!(g.actor(), Some(P0));
                g.step(Choice::Mode(0));
            }
            let got = |p, c| g.count(Loc::Discard(p), c);
            assert_eq!((got(P0, castle), got(P1, castle), g.size(Loc::Hand(P1))), (1, 0, hand), "{}", castle.name());
            let tokens = [P0, P1].map(|p| g.s.observe(P0).vp_tokens(p));
            match castle {
                id::CRUMBLING_CASTLE => assert_eq!((tokens, got(P0, id::SILVER)), ([1, 0], 1)),
                id::HAUNTED_CASTLE => assert_eq!(got(P0, id::GOLD), 0),
                id::SPRAWLING_CASTLE => assert_eq!(got(P0, id::DUCHY), 1),
                // The possessor's hand, drawn at the end of the turn before: an Estate and a Duchy.
                id::GRAND_CASTLE => assert_eq!(tokens, [2, 0]),
                _ => {}
            }
        }
    }

    /// The possessor decides what the possessed player's Castles ask; the Castle a Small Castle
    /// gains is the possessor's.
    #[test]
    fn castles_played_in_a_possessed_turn_are_decided_by_the_possessor() {
        let mut g = possessed(&[id::SMALL_CASTLE, id::OPULENT_CASTLE, id::ESTATE], id::HUMBLE_CASTLE);
        let mut small = g;
        small.play(id::SMALL_CASTLE);
        assert_eq!(small.actor(), Some(P0));
        small.step(Choice::Mode(1));
        let got = [P0, P1].map(|p| small.count(Loc::Discard(p), id::HUMBLE_CASTLE));
        assert_eq!(got, [1, 0]);

        g.play(id::OPULENT_CASTLE);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::ESTATE));
        g.step(Choice::Stop);
        assert_eq!((g.coins(), g.count(Loc::Discard(P1), id::ESTATE)), (2, 1));

        let mut g = possessed(&[id::HUMBLE_CASTLE], id::CRUMBLING_CASTLE);
        g.until(P1, Phase::Treasure);
        g.play(id::HUMBLE_CASTLE);
        assert_eq!(g.coins(), 1);
    }

    /// A Trait goes on an Action or Treasure pile, and the Castles' pile is neither; no Castle can be
    /// the Mouse's card. Small Castle is an Action and no Command, so only its cost of 5 keeps it from
    /// a Band of Misfits and from Inheritance, which takes it once a Highway is in play.
    #[test]
    fn no_trait_nor_mouse_takes_a_castle_and_its_cost_keeps_it_from_inheritance() {
        use crate::setup::Kingdom;
        let traits = Kingdom::from_names(&["Humble Castle"], &["Reckless"])
            .and_then(|k| k.with_trait("Reckless", "Humble Castle"));
        assert!(traits.is_err());
        for castle in ["Humble Castle", "Small Castle", "Bustling Village"] {
            let mouse = Kingdom::from_names(&["Village"], &["Way of the Mouse"]).and_then(|k| k.with_mouse(castle));
            assert!(mouse.is_err(), "{castle}");
        }
        let k = Kingdom::from_names(&["Humble Castle", "Band of Misfits"], &["Inheritance"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::BAND_OF_MISFITS], &[id::SILVER; 5], &[], &[]);
        g.drain(id::HUMBLE_CASTLE, 1);
        g.drain(id::CRUMBLING_CASTLE, 1);
        g.action_phase();
        g.play(id::BAND_OF_MISFITS);
        assert!(!g.legal().contains(&card(id::SMALL_CASTLE)), "it costs as much");
        for highway in [false, true] {
            let k = Kingdom::from_names(&["Humble Castle", "Highway"], &["Inheritance"]).expect("a kingdom");
            let mut g = Game::of(k, Rules::default(), 17);
            g.drain(id::HUMBLE_CASTLE, 1);
            g.drain(id::CRUMBLING_CASTLE, 1);
            g.arrange(P0, &[id::HIGHWAY, id::GOLD, id::GOLD, id::GOLD], &[id::GOLD; 5], &[], &[]);
            g.action_phase();
            if highway {
                g.play(id::HIGHWAY);
            }
            g.until(P0, Phase::Treasure);
            (0..3).for_each(|_| g.play(id::GOLD));
            g.until(P0, Phase::Buy);
            g.step(card(id::INHERITANCE));
            assert_eq!(g.legal().contains(&card(id::SMALL_CASTLE)), highway, "4 coins or less");
        }
    }
}
