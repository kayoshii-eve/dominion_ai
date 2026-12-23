use crate::card::prelude::*;

pub(crate) struct Enlarge;

impl Behavior for Enlarge {
    const ID: CardId = id::ENLARGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Enlarge>, me: Me) {
    let mut p = h.plan();
    p.ask(TrashNow { owner: me.owner() });
    p.at_next_turn(me, NextTurn);
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashNow {
    owner: Player,
}

impl Decide<Enlarge> for TrashNow {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Enlarge>, card: Slot) {
        trash(h, self.owner, card);
    }
}

/// The same, at the start of the next turn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashLater {
    owner: Player,
}

impl Decide<Enlarge> for TrashLater {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Enlarge>, card: Slot) {
        trash(h, self.owner, card);
    }
}

/// Trashes `card`, with what that triggers, then asks for the gain. The cap is read before the
/// trash step, from the card still in hand.
fn trash(h: Hook<'_, Enlarge>, owner: Player, card: Slot) {
    let cap = h.state().cost_of(card).plus(2);
    let mut p = h.plan();
    p.trash(owner, card, Loc::Hand(owner));
    p.ask(GainUpTo { owner, cap });
}

/// Required while some pile's card costs no more than the cap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
    cap: Cost,
}

impl Decide<Enlarge> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(self.cap)
    }

    fn resume(self, h: Hook<'_, Enlarge>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Enlarge> for NextTurn {
    fn resume(self, h: Hook<'_, Enlarge>, f: Fired) {
        h.plan().ask(TrashLater { owner: f.player });
    }
}

frames!(Enlarge => enum Frame {
    ask TrashNow(TrashNow),
    ask GainUpTo(GainUpTo),
    later NextTurn(NextTurn),
    ask TrashLater(TrashLater),
});
holds!(TrashNow { owner });
holds!(TrashLater { owner });
holds!(GainUpTo { owner } cards { cap });
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Enlarge", "Throne Room", "Village", "Possession"];
    const ASK: Asker = Asker::Card(id::ENLARGE);

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g
    }

    fn to_ask(g: &mut Game) {
        for _ in 0..40 {
            if g.asks().is_some_and(|a| a.1 == ASK) {
                return;
            }
            let legal = g.legal();
            let c = [Choice::Stop, card(id::ENLARGE)].into_iter().find(|c| legal.contains(c));
            g.step(c.unwrap_or(legal[0]));
        }
        panic!("Enlarge never asked");
    }

    /// PL p.4: trash a card and gain one costing up to two more, now and at the start of the
    /// next turn; both required.
    #[test]
    fn trashes_and_gains_now_and_next_turn() {
        // The next hand holds an Estate and Coppers, so the trash is asked.
        let mut g = Game::new(&PILES);
        let mut top = [id::COPPER; 20];
        top[0] = id::ESTATE;
        g.arrange(P0, &[id::ENLARGE, id::ESTATE, id::SILVER], &top, &[], &[]);
        g.action_phase();
        g.play(id::ENLARGE);
        g.refused(Choice::Stop);
        g.step(card(id::ESTATE));
        assert_eq!(g.asks(), Some((P0, ASK, 1)));
        g.refused(card(id::DUCHY));
        g.refused(Choice::Stop);
        g.step(card(id::VILLAGE));
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.pending()), (1, 1));
        to_ask(&mut g);
        assert_eq!((g.turn().0, g.asks().map(|a| a.2)), (P0, Some(3)));
        let trash = g.size(Loc::Trash);
        g.step(card(id::COPPER));
        g.step(card(id::ESTATE));
        assert_eq!(g.size(Loc::Trash), trash + 1);
        assert_eq!(g.count(Loc::InPlay(P0), id::ENLARGE), 1);
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P0), id::ENLARGE), 1);
    }

    /// An empty hand: nothing now, and Enlarge still stays for the next turn.
    #[test]
    fn with_an_empty_hand_it_still_stays_for_next_turn() {
        let mut g = ready(&[id::ENLARGE]);
        g.play(id::ENLARGE);
        assert_eq!(g.pending(), 1);
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::ENLARGE), 1);
        to_ask(&mut g);
        assert_eq!(g.turn().0, P0);
    }

    /// With no card within the cap the trash happens alone.
    #[test]
    fn with_no_card_to_gain_it_only_trashes() {
        let mut g = ready(&[id::ENLARGE, id::COPPER]);
        for (c, n) in [(id::COPPER, 46), (id::CURSE, 10), (id::ESTATE, 8), (id::SILVER, 40)] {
            g.drain(c, n);
        }
        g.drain(id::VILLAGE, 10);
        let trash = g.size(Loc::Trash);
        g.play(id::ENLARGE);
        assert!(!g.asks().is_some_and(|a| a.1 == ASK));
        assert_eq!((g.size(Loc::Trash), g.size(Loc::Discard(P0))), (trash + 1, 0));
    }

    /// Under Throne Room twice each turn, and in a possessed turn the possessor chooses and
    /// gains.
    #[test]
    fn under_throne_room_and_possession() {
        let mut g = Game::new(&PILES);
        let mut top = [id::COPPER; 20];
        (top[0], top[1], top[2]) = (id::ESTATE, id::ESTATE, id::ESTATE);
        g.arrange(P0, &[id::THRONE_ROOM, id::ENLARGE, id::ESTATE, id::ESTATE], &top, &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::ENLARGE));
        g.step(card(id::SILVER));
        g.step(card(id::SILVER));
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.pending()), (2, 1));
        to_ask(&mut g);
        g.step(card(id::COPPER));
        g.step(card(id::ESTATE));
        to_ask(&mut g);
        g.step(card(id::COPPER));
        g.step(card(id::ESTATE));
        assert_eq!([id::THRONE_ROOM, id::ENLARGE].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);

        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[id::ENLARGE, id::ESTATE], &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g.play(id::ENLARGE);
        g.step(card(id::SILVER));
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.count(Loc::Discard(P1), id::SILVER)), (1, 0));
    }
}
