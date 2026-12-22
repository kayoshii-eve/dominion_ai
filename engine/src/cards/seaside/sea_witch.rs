use crate::card::prelude::*;

pub(crate) struct SeaWitch;

impl Behavior for SeaWitch {
    const ID: CardId = id::SEA_WITCH;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// The next-turn half is the owner's own, so a reaction to the Attack does not touch it
/// (Seaside2nd p.6).
fn play(h: Hook<'_, SeaWitch>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.attack_others(me, Hit);
    p.at_next_turn(me, NextTurn);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<SeaWitch> for Hit {
    fn hit(self, h: Hook<'_, SeaWitch>, _attacker: Me, victim: Player) {
        if let Some(curse) = h.state().slot_of(id::CURSE) {
            h.plan().gain(victim, curse, GainTo::Discard);
        }
    }
}

/// `f.player` is the Sea Witch's owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<SeaWitch> for NextTurn {
    fn resume(self, h: Hook<'_, SeaWitch>, f: Fired) {
        let mut p = h.plan();
        p.draw(f.player, 2);
        p.pick(Discard { owner: f.player });
    }
}

/// Two cards, or the whole hand when it holds fewer, discarded at once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
}

impl Selects<SeaWitch> for Discard {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(2) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, SeaWitch>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(SeaWitch => enum Frame {
    then Each(EachOther<Hit>),
    later NextTurn(NextTurn),
    pick Discard(Discard),
});
holds!(Hit {});
holds!(NextTurn {});
holds!(Discard { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Sea Witch", "Throne Room", "Outpost", "Possession", "Moat"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::with(&PILES, Rules::default(), 17);
        g.arrange(P0, hand, &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g
    }

    /// Stops at the next decision of `p` in a later turn, discarding the first cards offered.
    fn to_their_turn(g: &mut Game) {
        g.next_turn();
        g.next_turn();
    }

    fn discard_two(g: &mut Game) {
        while g.asks().map(|a| a.1) == Some(Asker::Card(id::SEA_WITCH)) {
            let c = g.legal()[0];
            g.step(c);
        }
    }

    /// Seaside2nd p.6: two cards and a Curse for the other player; next turn two cards and two
    /// discards; the card stays in play until that turn's Clean-up.
    #[test]
    fn plain() {
        let mut g = ready(&[id::SEA_WITCH]);
        g.play(id::SEA_WITCH);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Discard(P1), id::CURSE)), (2, 1));
        to_their_turn(&mut g);
        discard_two(&mut g);
        assert_eq!((g.turn().0, g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)) >= 2, g.pending()), (P0, 5, true, 0));
        assert_eq!(g.count(Loc::InPlay(P0), id::SEA_WITCH), 1);
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::SEA_WITCH), 0);
    }

    /// A Moat keeps the Curse away and leaves the owner's next turn; Throne Room does both
    /// halves twice and stays; the Curse pile empty, it still draws and stays.
    #[test]
    fn under_throne_room_against_a_moat() {
        let mut g = ready(&[id::THRONE_ROOM, id::SEA_WITCH]);
        g.arrange(P1, &[id::MOAT], &[id::COPPER; 6], &[], &[]);
        g.drain(id::CURSE, 10);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SEA_WITCH));
        while g.asks().map(|a| a.0) == Some(P1) {
            let c = g.legal()[0];
            g.step(c);
        }
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Discard(P1), id::CURSE)), (4, 0));
        to_their_turn(&mut g);
        assert_eq!([id::THRONE_ROOM, id::SEA_WITCH].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
        discard_two(&mut g);
        assert_eq!((g.size(Loc::Hand(P0)), g.pending()), (5, 0));
    }

    /// The next turn is the owner's next, an Outpost turn too; in a possessed turn it is the
    /// possessed player's.
    #[test]
    fn in_an_outpost_turn_and_under_possession() {
        let mut g = ready(&[id::SEA_WITCH, id::OUTPOST]);
        g.set_actions(2);
        g.play(id::SEA_WITCH);
        g.play(id::OUTPOST);
        g.next_turn();
        discard_two(&mut g);
        assert_eq!((g.turn().1, g.size(Loc::Hand(P0)), g.pending()), (TurnKind::Outpost, 3, 0));

        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::SEA_WITCH], &[id::COPPER; 14], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.play(id::SEA_WITCH);
        assert_eq!((g.turn().1, g.pending()), (TurnKind::Possessed, 1));
        g.next_turn();
        discard_two(&mut g);
        assert_eq!((g.turn(), g.pending()), ((P1, TurnKind::Normal, 3), 0));
    }
}
