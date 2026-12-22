//! One card and two Actions; then the player may discard their hand, the card drawn included,
//! and draw five (Dominion-Menagerie-Rules p.9). The hand goes at once (Q-0009). Offered with an
//! empty hand too.

use crate::card::prelude::*;

pub(crate) struct HuntingLodge;

impl Behavior for HuntingLodge {
    const ID: CardId = id::HUNTING_LODGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, HuntingLodge>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(2);
    p.ask(Offer { owner: me.owner() });
}

modes!(
    pub(crate) enum NewHand {
        Draw,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Offer {
    owner: Player,
}

impl Decide<HuntingLodge> for Offer {
    type Answer = Option<NewHand>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, HuntingLodge>, a: Option<NewHand>) {
        if a.is_none() {
            return;
        }
        let held = h.hand_size(self.owner);
        let mut p = h.plan();
        if held > 0 {
            p.pick(DiscardHand { owner: self.owner });
        }
        p.draw(self.owner, 5);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardHand {
    owner: Player,
}

impl Selects<HuntingLodge> for DiscardHand {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(u8::MAX as u16) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, HuntingLodge>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(HuntingLodge => enum Frame {
    ask Offer(Offer),
    pick DiscardHand(DiscardHand),
});
holds!(Offer { owner });
holds!(DiscardHand { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Hunting Lodge", "Throne Room", "Royal Carriage", "Overlord", "Possession", "Village"];
    const LODGE: CardId = id::HUNTING_LODGE;
    const YES: Choice = Choice::Mode(0);

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    fn got(g: &Game) -> (u8, u16, u16) {
        (g.actions(), g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)))
    }

    /// Menagerie p.9: kept, the hand stays; taken, the whole hand, the drawn card too, is
    /// discarded and five are drawn.
    #[test]
    fn keep_or_discard_the_hand() {
        let mut g =
            ready(&[LODGE, id::ESTATE, id::ESTATE], &[id::DUCHY, id::GOLD, id::GOLD, id::GOLD, id::GOLD, id::GOLD]);
        g.play(LODGE);
        assert_eq!(g.legal(), [Choice::Stop, YES]);
        let mut kept = g;
        kept.step(Choice::Stop);
        assert_eq!(got(&kept), (2, 3, 0));
        g.step(YES);
        assert_eq!(got(&g), (2, 5, 3));
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Discard(P0), id::DUCHY)), (5, 1));
    }

    /// An empty hand may still take five.
    #[test]
    fn with_an_empty_hand() {
        let mut g = ready(&[LODGE], &[]);
        g.play(LODGE);
        assert_eq!(g.legal(), [Choice::Stop, YES]);
        g.step(YES);
        assert_eq!(got(&g), (2, 0, 0));
    }

    /// Dominion2nd p.8: the discarded hand can be shuffled back and drawn.
    #[test]
    fn the_discarded_cards_can_come_back() {
        let mut g = ready(&[LODGE, id::ESTATE, id::ESTATE], &[id::DUCHY, id::GOLD]);
        g.play(LODGE);
        g.step(YES);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::GOLD)), (4, 1));
        assert_eq!(g.count(Loc::Hand(P0), id::ESTATE), 2);
    }

    #[test]
    fn under_throne_room_and_royal_carriage() {
        let top = [id::GOLD; 20];
        let mut g = ready(&[id::THRONE_ROOM, LODGE, id::ESTATE], &top);
        g.play(id::THRONE_ROOM);
        g.step(card(LODGE));
        g.step(YES);
        g.step(Choice::Stop);
        assert_eq!(got(&g), (4, 6, 2));

        let mut g = ready(&[LODGE, id::ESTATE], &top);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(LODGE);
        g.step(Choice::Stop);
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(Choice::Stop);
        assert_eq!(got(&g), (4, 3, 0));
    }

    /// Overlord plays it where it lies (Q-0007).
    #[test]
    fn where_it_lies_in_the_supply() {
        let mut g = ready(&[id::OVERLORD], &[id::GOLD; 8]);
        g.play(id::OVERLORD);
        g.step(card(LODGE));
        g.step(YES);
        assert_eq!(got(&g), (2, 5, 1));
    }

    /// Dominion-Alchemy-Rules p.5: the possessor chooses for the possessed player.
    #[test]
    fn under_possession() {
        let mut g = ready(&[id::POSSESSION], &[id::COPPER; 6]);
        g.play(id::POSSESSION);
        g.arrange(P1, &[LODGE, id::ESTATE], &[id::COPPER; 12], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.play(LODGE);
        assert_eq!(g.actor(), Some(P0));
        g.step(YES);
        assert_eq!(g.size(Loc::Hand(P1)), 5);
    }

    /// Q-0009: the other player learns the number discarded and the card on top, not the rest;
    /// the draws are hidden.
    #[test]
    fn what_the_other_player_learns() {
        let worlds = worlds(&PILES, id::DUCHY, id::PROVINCE, |g, x, y| {
            let top = [id::COPPER, x, id::COPPER, id::COPPER, id::COPPER, id::COPPER, y, id::COPPER];
            g.arrange(P0, &[LODGE, id::ESTATE, id::ESTATE], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, worlds, 1, |g| {
            let legal = g.legal();
            if legal.contains(&YES) {
                YES
            } else if legal.contains(&card(LODGE)) {
                card(LODGE)
            } else if legal.contains(&Choice::Stop) {
                Choice::Stop
            } else {
                legal[0]
            }
        });
    }
}
