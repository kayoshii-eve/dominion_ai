//! Two coins, then one Gold and one Copper gained to the discard pile, each when its pile holds
//! one (Dominion-Adventures-Rules p.16).

use crate::card::prelude::*;

pub(crate) struct TreasureTrove;

/// "Play all" leaves it in hand: the Copper it gains can hurt its owner (Q-0105).
impl Behavior for TreasureTrove {
    const ID: CardId = id::TREASURE_TROVE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, TreasureTrove>, me: Me) {
    let gains = [id::GOLD, id::COPPER].map(|c| h.state().slot_of(c));
    let mut p = h.plan();
    p.add_coins(2);
    for card in gains.into_iter().flatten() {
        p.gain(me.owner(), card, GainTo::Discard);
    }
}

frames!(TreasureTrove => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 2] = ["Treasure Trove", "Possession"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g
    }

    fn gained(g: &Game, p: Player) -> (u8, u8) {
        (g.count(Loc::Discard(p), id::GOLD), g.count(Loc::Discard(p), id::COPPER))
    }

    /// Dominion-Adventures-Rules p.16: two coins, a Gold and a Copper.
    #[test]
    fn gives_two_coins_a_gold_and_a_copper() {
        let mut g = ready(&[id::TREASURE_TROVE]);
        g.step(card(id::TREASURE_TROVE));
        assert_eq!((g.coins(), gained(&g, P0)), (2, (1, 1)));
    }

    /// An empty pile gives nothing; the other card is still gained.
    #[test]
    fn gains_what_its_piles_still_hold() {
        for (empty, left, got) in [(id::GOLD, 30, (0, 1)), (id::COPPER, 46, (1, 0))] {
            let mut g = ready(&[id::TREASURE_TROVE]);
            g.drain(empty, left);
            g.step(card(id::TREASURE_TROVE));
            assert_eq!((g.coins(), gained(&g, P0)), (2, got), "{}", empty.name());
        }
    }

    /// It can hurt, so "play all" does not offer to play it (Q-0105).
    #[test]
    fn play_all_leaves_it_in_hand() {
        let mut g = ready(&[id::TREASURE_TROVE, id::COPPER]);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.count(Loc::Hand(P0), id::TREASURE_TROVE)), (1, 1));
    }

    /// In a possessed turn both cards go to the possessor, and the coins stay.
    #[test]
    fn in_a_possessed_turn_the_possessor_gains_both() {
        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::TREASURE_TROVE], &[id::ESTATE; 8], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.step(card(id::TREASURE_TROVE));
        assert_eq!((g.turn().1, g.coins(), gained(&g, P0), gained(&g, P1)), (TurnKind::Possessed, 2, (1, 1), (0, 0)));
    }
}
