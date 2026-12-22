use crate::card::prelude::*;

pub(crate) struct FishingVillage;

impl Behavior for FishingVillage {
    const ID: CardId = id::FISHING_VILLAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, FishingVillage>, me: Me) {
    let mut p = h.plan();
    p.add_actions(2);
    p.add_coins(1);
    p.at_next_turn(me, NextTurn);
}

/// `f.player` is the Fishing Village's owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<FishingVillage> for NextTurn {
    fn resume(self, h: Hook<'_, FishingVillage>, _f: Fired) {
        let mut p = h.plan();
        p.add_actions(1);
        p.add_coins(1);
    }
}

frames!(FishingVillage => enum Frame {
    later NextTurn(NextTurn),
});
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Fishing Village", "Throne Room", "Outpost", "Possession"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::with(&PILES, Rules::default(), 17);
        g.arrange(P0, hand, &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g
    }

    fn seen(g: &Game) -> (u16, u8, u16, u8) {
        (g.size(Loc::Hand(P0)), g.actions(), g.coins(), g.buys())
    }

    /// Seaside2nd p.4: now, then again at the start of the owner's next turn; the card stays
    /// in play until that turn's Clean-up.
    #[test]
    fn plain() {
        let mut g = ready(&[id::FISHING_VILLAGE]);
        g.play(id::FISHING_VILLAGE);
        assert_eq!(seen(&g), (0, 2, 1, 1));
        g.next_turn();
        assert_eq!((g.turn().0, g.count(Loc::InPlay(P0), id::FISHING_VILLAGE)), (P1, 1));
        g.next_turn();
        assert_eq!((g.turn().0, seen(&g), g.pending()), (P0, (5, 2, 1, 1), 0));
        assert_eq!(g.count(Loc::InPlay(P0), id::FISHING_VILLAGE), 1);
        g.next_turn();
        assert_eq!(
            (g.count(Loc::InPlay(P0), id::FISHING_VILLAGE), g.count(Loc::Discard(P0), id::FISHING_VILLAGE)),
            (0, 1)
        );
    }

    /// Seaside2nd p.3: the Throne Room stays with it, and both plays pay next turn.
    #[test]
    fn under_throne_room() {
        let mut g = ready(&[id::THRONE_ROOM, id::FISHING_VILLAGE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::FISHING_VILLAGE));
        g.next_turn();
        assert_eq!([id::THRONE_ROOM, id::FISHING_VILLAGE].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
        g.next_turn();
        assert_eq!(seen(&g), (5, 3, 2, 1));
    }

    /// The next turn is the owner's next, an Outpost turn too (three cards).
    #[test]
    fn at_the_start_of_an_outpost_turn() {
        let mut g = ready(&[id::FISHING_VILLAGE, id::OUTPOST]);
        g.set_actions(2);
        g.play(id::FISHING_VILLAGE);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().1, seen(&g), g.pending()), (TurnKind::Outpost, (3, 2, 1, 1), 0));
    }

    /// Dominion-Alchemy-Rules p.5: played in a possessed turn, it pays the possessed player at
    /// the start of that player's next turn.
    #[test]
    fn under_possession() {
        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::FISHING_VILLAGE], &[id::COPPER; 14], &[], &[]);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        g.action_phase();
        g.play(id::FISHING_VILLAGE);
        assert_eq!(g.pending(), 1);
        g.next_turn();
        assert_eq!((g.turn(), g.pending()), ((P1, TurnKind::Normal, 3), 0));
    }

    /// The possessor's own effect waits through the turn the possessor controls.
    #[test]
    fn the_possessor_s_effect_does_not_fire_in_the_possessed_turn() {
        let mut g = ready(&[id::FISHING_VILLAGE, id::POSSESSION]);
        g.set_actions(2);
        g.play(id::FISHING_VILLAGE);
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!((g.turn().1, g.pending()), (TurnKind::Possessed, 1));
        g.next_turn();
        assert_eq!((g.turn(), g.pending()), ((P1, TurnKind::Normal, 3), 1));
        g.next_turn();
        assert_eq!((g.turn().0, g.pending()), (P0, 0));
    }
}
