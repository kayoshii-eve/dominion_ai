//! An Ally: at the start of a player's turn, a Favor discards a card from hand and then draws one, as
//! often as the player pays (Allies-2023 p.9).

use crate::card::prelude::*;

pub(crate) struct CaveDwellers;

impl Behavior for CaveDwellers {
    const ID: CardId = id::CAVE_DWELLERS;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::StartOfTurn, live: Live::Table, optional: true, fire }];
    const WANTS: Option<WantsFn> = Some(|s, f| s.favors(f.player) > 0);
}

fn fire(h: Hook<'_, CaveDwellers>, f: Fired) {
    pay(h, f.player);
}

/// The card is drawn also when there was none to discard. All the repeats are one use of the Ally, with
/// no other effect of the turn's start between two of them (Q-0490).
fn pay(h: Hook<'_, CaveDwellers>, owner: Player) {
    let empty = h.hand_size(owner) == 0;
    let mut p = h.plan();
    p.spend_favors(owner, 1);
    if empty {
        p.draw(owner, 1);
        p.then(More { owner });
    } else {
        p.ask(DiscardOne { owner });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardOne {
    owner: Player,
}

impl Decide<CaveDwellers> for DiscardOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, CaveDwellers>, card: Slot) {
        let mut p = h.plan();
        p.discard(self.owner, card, Loc::Hand(self.owner));
        p.draw(self.owner, 1);
        p.then(More { owner: self.owner });
    }
}

/// Asks for another Favor of a player who has one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct More {
    owner: Player,
}

impl Then<CaveDwellers> for More {
    fn resume(self, h: Hook<'_, CaveDwellers>) {
        if h.state().favors(self.owner) > 0 {
            h.plan().ask(Again { owner: self.owner });
        }
    }
}

modes!(
    pub(crate) enum Repeat {
        SpendAnother,
    }
);

/// Stop ends the use.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Again {
    owner: Player,
}

impl Decide<CaveDwellers> for Again {
    type Answer = Option<Repeat>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, CaveDwellers>, a: Option<Repeat>) {
        if let Some(Repeat::SpendAnother) = a {
            pay(h, self.owner);
        }
    }
}

frames!(CaveDwellers => enum Frame {
    ask DiscardOne(DiscardOne),
    ask Again(Again),
    then More(More),
});
holds!(DiscardOne { owner });
holds!(Again { owner });
holds!(More { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const CAVE: Choice = Choice::Card(id::CAVE_DWELLERS);
    const ANOTHER: Choice = Choice::Mode(0);
    const WINDOW: Option<(Player, Asker, u8)> = Some((P0, Asker::Turn(Phase::Start), 1));
    const DISCARD: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::CAVE_DWELLERS), 0));
    const AGAIN: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::CAVE_DWELLERS), 1));

    fn game(piles: &[&str]) -> Game {
        let k =
            Kingdom::from_names(&[&["Underling"], piles].concat(), &["Cave Dwellers"]).expect("cards the loop runs");
        let mut g = Game::of(k, Rules::default(), 19);
        g.set_favors(P1, 0);
        g
    }

    /// The start of P0's next turn with `favors` Favors and `hand` over `top`.
    fn start(favors: u16, hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = game(&["Village"]);
        g.next_turn();
        g.set_favors(P0, favors);
        g.arrange(P0, hand, top, &[], &[]);
        g.next_turn();
        g
    }

    #[test]
    fn each_favor_discards_a_card_then_draws_one() {
        let mut g = start(2, &[id::ESTATE, id::DUCHY], &[id::GOLD, id::SILVER, id::COPPER]);
        assert_eq!(g.asks(), WINDOW);
        g.accepted(&[CAVE, Choice::Stop]);
        g.step(CAVE);
        assert_eq!((g.asks(), g.favors()), (DISCARD, [1, 0]));
        g.step(card(id::ESTATE));
        assert_eq!((g.asks(), g.count(Loc::Hand(P0), id::GOLD)), (AGAIN, 1));
        g.step(ANOTHER);
        g.step(card(id::GOLD));
        assert_eq!((g.count(Loc::Hand(P0), id::SILVER), g.size(Loc::Discard(P0)), g.favors()), (1, 2, [0, 0]));
        assert_eq!(g.asks().map(|a| a.2), Some(0), "no Favor is left to pay with");
    }

    /// Stop ends the use, and the window does not offer the Ally again in this turn.
    #[test]
    fn a_player_may_pay_less_than_they_have() {
        let mut g = start(3, &[id::ESTATE], &[id::GOLD; 3]);
        g.step(CAVE);
        // The one card of the hand is discarded without a question.
        assert_eq!(g.asks(), AGAIN);
        g.step(Choice::Stop);
        assert_eq!((g.favors(), g.asks().map(|a| a.2)), ([2, 0], Some(0)));
        let mut g = start(3, &[id::ESTATE], &[id::GOLD; 3]);
        g.step(Choice::Stop);
        assert_eq!((g.favors(), g.asks().map(|a| a.2)), ([3, 0], Some(0)));
    }

    #[test]
    fn without_a_favor_nothing_is_asked() {
        assert_eq!(start(0, &[id::ESTATE, id::DUCHY], &[id::GOLD]).asks().map(|a| a.2), Some(0));
    }

    /// With no card to discard one is drawn, and with none to draw the Favor is gone too.
    #[test]
    fn an_empty_hand_draws_and_an_empty_deck_pays() {
        for (top, hand) in [(&[id::GOLD][..], 1), (&[], 0)] {
            let mut g = start(1, &[], top);
            g.step(CAVE);
            assert_eq!((g.size(Loc::Hand(P0)), g.favors()), (hand, [0, 0]));
        }
    }

    /// The card just discarded is in the shuffle its own draw needs.
    #[test]
    fn the_draw_shuffles_the_card_discarded_for_it() {
        let mut g = start(1, &[id::ESTATE, id::DUCHY], &[]);
        g.step(CAVE);
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Hand(P0), id::ESTATE), g.size(Loc::Discard(P0))), (1, 0));
    }

    /// The player orders the Ally and a Caravan; each acts once.
    #[test]
    fn the_player_orders_it_with_a_duration() {
        for caravan_first in [false, true] {
            let mut g = game(&["Caravan"]);
            g.arrange(P0, &[id::CARAVAN], &[id::SILVER; 12], &[], &[]);
            g.action_phase();
            g.play(id::CARAVAN);
            g.next_turn();
            g.arrange(P0, &[id::ESTATE], &[id::GOLD, id::DUCHY, id::COPPER], &[], &[]);
            g.next_turn();
            g.accepted(&[CAVE, card(id::CARAVAN)]);
            if caravan_first {
                g.step(card(id::CARAVAN));
                g.step(CAVE);
                g.step(card(id::GOLD));
            } else {
                g.step(CAVE);
            }
            let hand = [id::ESTATE, id::GOLD, id::DUCHY].map(|c| g.count(Loc::Hand(P0), c));
            assert_eq!(hand, if caravan_first { [1, 0, 1] } else { [0, 1, 1] }, "{caravan_first}");
            assert_eq!((g.favors(), g.asks().map(|a| a.2)), ([0, 0], Some(0)));
        }
    }

    /// A possessed turn starts with the possessed player's Favors, which the possessor spends.
    #[test]
    fn in_a_possessed_turn_the_possessor_spends_the_possessed_player_s_favors() {
        let mut g = game(&["Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::ESTATE, id::DUCHY], &[id::GOLD; 3], &[], &[]);
        g.set_favors(P1, 1);
        g.next_turn();
        assert_eq!((g.turn().1, g.actor()), (TurnKind::Possessed, Some(P0)));
        g.step(CAVE);
        assert_eq!((g.actor(), g.asks().map(|a| a.0)), (Some(P0), Some(P1)));
        g.step(card(id::DUCHY));
        assert_eq!((g.favors(), g.count(Loc::Hand(P1), id::GOLD)), ([1, 0], 1));
    }

    /// P1 sees the card discarded, and neither the one kept nor the one drawn.
    #[test]
    fn the_other_player_sees_the_discard_alone() {
        let world = |kept: CardId, drawn: CardId, deep: CardId| {
            let mut g = start(2, &[id::ESTATE, kept], &[drawn, deep, id::COPPER]);
            g.step(CAVE);
            g.step(card(id::ESTATE));
            g.s
        };
        let (d, g, s) = (id::DUCHY, id::GOLD, id::SILVER);
        let (a, b, c) = (world(d, g, s), world(d, s, g), world(g, d, s));
        assert!(a.observe(P1) == b.observe(P1) && a.observe(P1) == c.observe(P1));
        assert!(a.observe(P0) != b.observe(P0));
        assert_eq!(a.observe(P1).favors(P0), 1);
    }
}
