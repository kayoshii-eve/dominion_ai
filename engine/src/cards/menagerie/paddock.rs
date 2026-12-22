//! Two coins, two Horses, and an Action for each empty Supply pile, counted when it is played
//! (Dominion-Menagerie-Rules p.9). The Horse pile is not in the Supply.

use crate::card::prelude::*;

use super::horse;

pub(crate) struct Paddock;

impl Behavior for Paddock {
    const ID: CardId = id::PADDOCK;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const COMPANIONS: &'static [Companion] = horse::BRINGS;
}

fn play(h: Hook<'_, Paddock>, me: Me) {
    let pile = horse::pile(h.state());
    let empty = h.state().empty_supply_piles();
    let mut p = h.plan();
    p.add_coins(2);
    p.gain(me.owner(), pile, GainTo::Discard);
    p.gain(me.owner(), pile, GainTo::Discard);
    p.add_actions(empty);
}

frames!(Paddock => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Paddock", "Throne Room", "Royal Carriage", "Overlord", "Possession", "Village"];
    const PADDOCK: CardId = id::PADDOCK;

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g
    }

    /// Actions, coins, and the Horses in P0's discard pile.
    fn got(g: &Game) -> (u8, u16, u8) {
        (g.actions(), g.coins(), g.count(Loc::Discard(P0), id::HORSE))
    }

    /// With no empty pile: two coins and two Horses.
    #[test]
    fn plain() {
        let mut g = ready(&[PADDOCK, id::COPPER]);
        g.play(PADDOCK);
        assert_eq!(got(&g), (0, 2, 2));
        assert_eq!(g.count(Loc::Supply, id::HORSE), 28);
    }

    /// Menagerie p.7, p.9: an Action for each empty Supply pile; the emptied Horse pile is none,
    /// and gives no more Horses.
    #[test]
    fn counts_the_empty_supply_piles() {
        let mut g = ready(&[PADDOCK, id::PADDOCK]);
        g.drain(id::VILLAGE, 10);
        g.drain(id::CURSE, 10);
        g.drain(id::HORSE, 29);
        g.play(PADDOCK);
        assert_eq!(got(&g), (2, 2, 1));
        g.play(PADDOCK);
        assert_eq!(got(&g), (3, 4, 1));
    }

    #[test]
    fn under_throne_room_and_royal_carriage() {
        let mut g = ready(&[id::THRONE_ROOM, PADDOCK, id::COPPER]);
        g.drain(id::VILLAGE, 10);
        g.play(id::THRONE_ROOM);
        g.step(card(PADDOCK));
        assert_eq!(got(&g), (2, 4, 4));

        let mut g = ready(&[PADDOCK, id::COPPER]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(PADDOCK);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(got(&g), (0, 4, 4));
    }

    #[test]
    fn where_it_lies_in_the_supply() {
        let mut g = ready(&[id::OVERLORD, id::COPPER]);
        g.play(id::OVERLORD);
        g.step(card(PADDOCK));
        assert_eq!(got(&g), (0, 2, 2));
    }

    /// Dominion-Alchemy-Rules p.5: the Horses go to the possessor, the coins and Actions to the
    /// turn.
    #[test]
    fn under_possession() {
        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[PADDOCK, id::COPPER], &[id::COPPER; 6], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.play(PADDOCK);
        assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::HORSE), g.count(Loc::Discard(P1), id::HORSE)), (2, 2, 0));
    }
}
