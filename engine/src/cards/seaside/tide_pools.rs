use crate::card::prelude::*;

pub(crate) struct TidePools;

impl Behavior for TidePools {
    const ID: CardId = id::TIDE_POOLS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, TidePools>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 3);
    p.add_actions(1);
    p.at_next_turn(me, NextTurn);
}

/// `f.player` is the Tide Pools' owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<TidePools> for NextTurn {
    fn resume(self, h: Hook<'_, TidePools>, f: Fired) {
        h.plan().pick(Discard { owner: f.player });
    }
}

/// Two cards, or the whole hand when it holds fewer, discarded at once (Seaside2nd p.6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
}

impl Selects<TidePools> for Discard {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(2) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, TidePools>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(TidePools => enum Frame {
    later NextTurn(NextTurn),
    pick Discard(Discard),
});
holds!(NextTurn {});
holds!(Discard { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Tide Pools", "Throne Room", "Outpost", "Possession", "Wharf"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::with(&PILES, Rules::default(), 17);
        g.arrange(P0, hand, &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g
    }

    fn discard(g: &mut Game) {
        while g.asks().map(|a| a.1) == Some(Asker::Card(id::TIDE_POOLS)) {
            let c = g.legal()[0];
            g.step(c);
        }
    }

    /// Seaside2nd p.6: three cards and an Action; two discards at the start of the next turn;
    /// it stays in play until that turn's Clean-up.
    #[test]
    fn draws_three_and_discards_two_next_turn() {
        let mut g = ready(&[id::TIDE_POOLS]);
        g.play(id::TIDE_POOLS);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (3, 1));
        g.next_turn();
        g.next_turn();
        discard(&mut g);
        assert_eq!((g.turn().0, g.size(Loc::Hand(P0)), g.pending()), (P0, 3, 0));
        assert_eq!(g.count(Loc::InPlay(P0), id::TIDE_POOLS), 1);
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::TIDE_POOLS), 0);
    }

    /// Under Throne Room four cards go, in two goes, and both stay. The owner orders it with
    /// Wharf's draw.
    #[test]
    fn under_throne_room_and_ordered_with_wharf() {
        let mut g = ready(&[id::THRONE_ROOM, id::TIDE_POOLS, id::WHARF]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::TIDE_POOLS));
        g.set_actions(1);
        g.play(id::WHARF);
        g.next_turn();
        g.next_turn();
        assert_eq!(g.legal(), vec![card(id::TIDE_POOLS), card(id::WHARF)]);
        g.step(card(id::WHARF));
        for _ in 0..2 {
            if g.asks().map(|a| a.1) == Some(Asker::Turn(Phase::Start)) {
                g.step(card(id::TIDE_POOLS));
            }
            discard(&mut g);
        }
        assert_eq!((g.size(Loc::Hand(P0)), g.pending()), (3, 0));
        assert_eq!([id::THRONE_ROOM, id::TIDE_POOLS].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
    }

    /// An Outpost turn's three cards lose two; with one card only that one goes. In a possessed
    /// turn it is the possessed player who discards, at the start of that player's next turn.
    #[test]
    fn in_an_outpost_turn_with_a_small_hand_and_under_possession() {
        let mut g = ready(&[id::TIDE_POOLS, id::OUTPOST]);
        g.play(id::TIDE_POOLS);
        g.play(id::OUTPOST);
        g.next_turn();
        discard(&mut g);
        assert_eq!((g.turn().1, g.size(Loc::Hand(P0)), g.pending()), (TurnKind::Outpost, 1, 0));

        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::TIDE_POOLS], &[], &[], &[]);
        g.action_phase();
        g.play(id::TIDE_POOLS);
        g.next_turn();
        g.arrange(P0, &[id::GOLD], &[], &[], &[]);
        g.next_turn();
        discard(&mut g);
        assert_eq!((g.size(Loc::Hand(P0)), g.pending()), (0, 0));

        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::TIDE_POOLS], &[id::COPPER; 14], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.play(id::TIDE_POOLS);
        assert_eq!((g.turn().1, g.pending()), (TurnKind::Possessed, 1));
        g.next_turn();
        assert_eq!(g.actor(), Some(P1));
        discard(&mut g);
        assert_eq!((g.turn(), g.size(Loc::Hand(P1)), g.pending()), ((P1, TurnKind::Normal, 3), 3, 0));
    }
}
