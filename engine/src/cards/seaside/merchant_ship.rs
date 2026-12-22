use crate::card::prelude::*;

pub(crate) struct MerchantShip;

impl Behavior for MerchantShip {
    const ID: CardId = id::MERCHANT_SHIP;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, MerchantShip>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.at_next_turn(me, NextTurn);
}

/// `f.player` is the Merchant Ship's owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<MerchantShip> for NextTurn {
    fn resume(self, h: Hook<'_, MerchantShip>, _f: Fired) {
        h.plan().add_coins(2);
    }
}

frames!(MerchantShip => enum Frame {
    later NextTurn(NextTurn),
});
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Merchant Ship", "Throne Room", "Outpost", "Possession"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::with(&PILES, Rules::default(), 17);
        g.arrange(P0, hand, &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g
    }

    fn seen(g: &Game) -> (u16, u8, u16, u8) {
        (g.size(Loc::Hand(P0)), g.actions(), g.coins(), g.buys())
    }

    /// Seaside2nd p.5: now, then again at the start of the owner's next turn; the card stays
    /// in play until that turn's Clean-up.
    #[test]
    fn plain() {
        let mut g = ready(&[id::MERCHANT_SHIP]);
        g.play(id::MERCHANT_SHIP);
        assert_eq!(seen(&g), (0, 0, 2, 1));
        g.next_turn();
        assert_eq!((g.turn().0, g.count(Loc::InPlay(P0), id::MERCHANT_SHIP)), (P1, 1));
        g.next_turn();
        assert_eq!((g.turn().0, seen(&g), g.pending()), (P0, (5, 1, 2, 1), 0));
        assert_eq!(g.count(Loc::InPlay(P0), id::MERCHANT_SHIP), 1);
        g.next_turn();
        assert_eq!((g.count(Loc::InPlay(P0), id::MERCHANT_SHIP), g.count(Loc::Discard(P0), id::MERCHANT_SHIP)), (0, 1));
    }

    /// Seaside2nd p.3: the Throne Room stays with it, and both plays pay next turn.
    #[test]
    fn under_throne_room() {
        let mut g = ready(&[id::THRONE_ROOM, id::MERCHANT_SHIP]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::MERCHANT_SHIP));
        g.next_turn();
        assert_eq!([id::THRONE_ROOM, id::MERCHANT_SHIP].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
        g.next_turn();
        assert_eq!(seen(&g), (5, 1, 4, 1));
    }

    /// The next turn is the owner's next, an Outpost turn too (three cards).
    #[test]
    fn at_the_start_of_an_outpost_turn() {
        let mut g = ready(&[id::MERCHANT_SHIP, id::OUTPOST]);
        g.set_actions(2);
        g.play(id::MERCHANT_SHIP);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().1, seen(&g), g.pending()), (TurnKind::Outpost, (3, 1, 2, 1), 0));
    }

    /// Dominion-Alchemy-Rules p.5: played in a possessed turn, it pays the possessed player at
    /// the start of that player's next turn.
    #[test]
    fn under_possession() {
        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::MERCHANT_SHIP], &[id::COPPER; 14], &[], &[]);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        g.action_phase();
        g.play(id::MERCHANT_SHIP);
        assert_eq!(g.pending(), 1);
        g.next_turn();
        assert_eq!((g.turn(), g.pending()), ((P1, TurnKind::Normal, 3), 0));
    }

    /// The possessor's own effect waits through the turn the possessor controls.
    #[test]
    fn the_possessor_s_effect_does_not_fire_in_the_possessed_turn() {
        let mut g = ready(&[id::MERCHANT_SHIP, id::POSSESSION]);
        g.set_actions(2);
        g.play(id::MERCHANT_SHIP);
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!((g.turn().1, g.pending()), (TurnKind::Possessed, 1));
        g.next_turn();
        assert_eq!((g.turn(), g.pending()), ((P1, TurnKind::Normal, 3), 1));
        g.next_turn();
        assert_eq!((g.turn().0, g.pending()), (P0, 0));
    }

    /// Q-0021: the next turn's coins can pay Debt.
    #[test]
    fn under_debt_the_coins_pay_it() {
        let mut g = ready(&[id::MERCHANT_SHIP]);
        g.play(id::MERCHANT_SHIP);
        g.next_turn();
        g.set_debt(P0, 2);
        g.next_turn();
        g.step(Choice::PAY_DEBT);
        g.step(Choice::PAY_DEBT);
        assert_eq!((g.debt(P0), g.coins()), (0, 0));
    }
}
