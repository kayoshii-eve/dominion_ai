use crate::card::prelude::*;

pub(crate) struct Tactician;

impl Behavior for Tactician {
    const ID: CardId = id::TACTICIAN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// With an empty hand it does nothing and registers nothing, so it is discarded at this turn's
/// Clean-up (Seaside2nd p.3, p.6). The whole hand goes at once, picked in the kinds' slot order,
/// which fixes the top of the discard pile (Q-0063).
fn play(h: Hook<'_, Tactician>, me: Me) {
    if h.hand_size(me.owner()) == 0 {
        return;
    }
    let mut p = h.plan();
    p.pick(DiscardHand { owner: me.owner() });
    p.at_next_turn(me, NextTurn);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardHand {
    owner: Player,
}

impl Selects<Tactician> for DiscardHand {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(u8::MAX as u16) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Tactician>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

/// `f.player` is the Tactician's owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Tactician> for NextTurn {
    fn resume(self, h: Hook<'_, Tactician>, f: Fired) {
        let mut p = h.plan();
        p.draw(f.player, 5);
        p.add_actions(1);
        p.add_buys(1);
    }
}

frames!(Tactician => enum Frame {
    pick DiscardHand(DiscardHand),
    later NextTurn(NextTurn),
});
holds!(DiscardHand { owner });
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Tactician", "Throne Room", "Outpost", "Possession", "Village"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::with(&PILES, Rules::default(), 17);
        g.arrange(P0, hand, &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g
    }

    fn seen(g: &Game) -> (u16, u8, u8) {
        (g.size(Loc::Hand(P0)), g.actions(), g.buys())
    }

    /// Seaside2nd p.6: the hand goes, and next turn five more cards, an Action and a Buy.
    #[test]
    fn discards_the_hand_for_five_more_next_turn() {
        let mut g = ready(&[id::TACTICIAN, id::ESTATE, id::DUCHY, id::COPPER]);
        g.play(id::TACTICIAN);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (0, 3));
        g.next_turn();
        g.next_turn();
        assert_eq!((g.turn().0, seen(&g), g.pending()), (P0, (10, 2, 2), 0));
        assert_eq!(g.count(Loc::InPlay(P0), id::TACTICIAN), 1);
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::TACTICIAN), 0);
    }

    /// With no other card it does nothing and leaves play this turn.
    #[test]
    fn with_an_empty_hand_it_owes_nothing() {
        let mut g = ready(&[id::TACTICIAN]);
        g.play(id::TACTICIAN);
        assert_eq!(g.pending(), 0);
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::TACTICIAN), 0);
    }

    /// The page on Tactician: the second play of a Throne Room finds no hand, so one next-turn
    /// half, and the Throne Room stays with it. A second Tactician card of the hand is discarded
    /// by the first.
    #[test]
    fn twice_in_a_turn_owes_once() {
        let mut g = ready(&[id::THRONE_ROOM, id::TACTICIAN, id::TACTICIAN]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::TACTICIAN));
        assert_eq!((g.pending(), g.count(Loc::Discard(P0), id::TACTICIAN)), (1, 1));
        g.next_turn();
        assert_eq!([id::THRONE_ROOM, id::TACTICIAN].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
        g.next_turn();
        assert_eq!(seen(&g), (10, 2, 2));
    }

    /// The page on Tactician: a play that finds a hand again owes a second half. A Royal
    /// Carriage replays it by the Way (Warehouse draws), and a second one by its own
    /// instructions, which discard those cards.
    #[test]
    fn a_replay_that_finds_a_hand_owes_again() {
        let k = ["Tactician", "Royal Carriage"];
        let mut g = Game::mouse(&k, "Village", Rules::default(), 17);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::TACTICIAN, id::COPPER], &[id::GOLD; 18], &[], &[]);
        g.action_phase();
        g.play(id::TACTICIAN);
        g.step(Choice::Stop);
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.pending(), g.count(Loc::Hand(P0), id::GOLD)), (1, 1));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(Choice::Stop);
        assert_eq!(g.size(Loc::Hand(P0)), 0);
        g.next_turn();
        g.next_turn();
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.buys(), g.pending()), (15, 3, 3, 0));
    }

    /// The owner's next turn may be an Outpost turn, and in a possessed turn it belongs to the
    /// possessed player.
    #[test]
    fn in_an_outpost_turn_and_under_possession() {
        let mut g = ready(&[id::VILLAGE, id::OUTPOST, id::TACTICIAN, id::COPPER]);
        g.play(id::VILLAGE);
        g.play(id::OUTPOST);
        g.play(id::TACTICIAN);
        g.next_turn();
        assert_eq!((g.turn().1, seen(&g)), (TurnKind::Outpost, (8, 2, 2)));

        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::TACTICIAN, id::COPPER], &[id::COPPER; 14], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.play(id::TACTICIAN);
        assert_eq!((g.turn().1, g.pending()), (TurnKind::Possessed, 1));
        g.next_turn();
        assert_eq!((g.turn(), g.pending()), ((P1, TurnKind::Normal, 3), 0));
        assert_eq!(g.size(Loc::Hand(P1)), 10);
    }
}
