//! An Event: look through the discard pile and maybe play an Action card from it
//! (`docs/rules/cards/menagerie.md`, March). The play uses no Action. The look is a step: in a
//! possessed turn the possessor sees the pile it chooses from (Dominion-Alchemy-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct March;

impl Behavior for March {
    const ID: CardId = id::MARCH;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

/// Its hooks play a card.
impl PlaysCards for March {}

fn buy(h: Hook<'_, March>, buyer: Player) {
    let mut p = h.plan();
    p.look_discard(buyer);
    p.ask(PlayOne { buyer });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayOne {
    buyer: Player,
}

impl Decide<March> for PlayOne {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Discard(self.buyer))
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::ACTION))
    }

    fn resume(self, h: Hook<'_, March>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().play(self.buyer, card, Loc::Discard(self.buyer), None, 1);
        }
    }
}

frames!(March => enum Frame {
    ask PlayOne(PlayOne),
});
holds!(PlayOne { buyer });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const EVENT: Choice = Choice::Card(id::MARCH);
    const ASKS: Asker = Asker::Card(id::MARCH);
    const PILES: [&str; 4] = ["Village", "Smithy", "Throne Room", "Possession"];
    const THREE: [CardId; 1] = [id::GOLD];

    fn game() -> Game {
        let mut g = Game::traits(&PILES, &["March"], &[]);
        g.ask_everything();
        g
    }

    /// March bought with a Gold over a deck of `top` and a discard pile of `discard`.
    fn marched(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = game();
        let held: Vec<CardId> = THREE.iter().chain(hand).copied().collect();
        g.arrange(P0, &held, top, &[], discard);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        g.step(EVENT);
        g
    }

    #[test]
    fn an_action_from_the_discard_pile() {
        let mut g = marched(&[], &[id::COPPER; 3], &[id::SMITHY, id::ESTATE]);
        assert_eq!((g.asks(), g.legal()), (Some((P0, ASKS, 0)), vec![Choice::Stop, card(id::SMITHY)]));
        g.step(card(id::SMITHY));
        assert_eq!((g.count(Loc::InPlay(P0), id::SMITHY), g.size(Loc::Hand(P0))), (1, 3));
        assert_eq!((g.coins(), g.buys()), (0, 0));
    }

    /// The card left the pile before its draw shuffled the rest.
    #[test]
    fn its_draw_shuffles_the_rest_of_the_pile() {
        let mut g = marched(&[], &[], &[id::SMITHY, id::ESTATE, id::ESTATE]);
        g.step(card(id::SMITHY));
        assert_eq!((g.count(Loc::Hand(P0), id::ESTATE), g.size(Loc::Discard(P0))), (2, 0));
    }

    #[test]
    fn with_no_action_there_nothing_is_played() {
        for discard in [&[][..], &[id::ESTATE, id::COPPER]] {
            let mut g = marched(&[], &[], discard);
            assert_eq!(g.legal(), [Choice::Stop], "{discard:?}");
            g.step(Choice::Stop);
            assert_eq!((g.asks(), g.buys()), (Some((P0, Asker::Turn(Phase::Buy), 0)), 0), "{discard:?}");
        }
    }

    #[test]
    fn a_throne_room_from_the_pile() {
        let mut g = marched(&[id::VILLAGE], &[id::COPPER; 3], &[id::THRONE_ROOM]);
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::VILLAGE));
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (5, 2));
    }

    /// Six coins and a Festival's Buy: twice.
    #[test]
    fn bought_twice_with_exactly_the_money() {
        let mut g = Game::traits(&["Village", "Festival"], &["March"], &[]);
        g.ask_everything();
        let discard = [id::VILLAGE, id::VILLAGE];
        g.arrange(P0, &[id::FESTIVAL, id::GOLD, id::SILVER], &[id::COPPER; 5], &[], &discard);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        for _ in 0..2 {
            g.step(EVENT);
            g.step(card(id::VILLAGE));
        }
        assert_eq!((g.count(Loc::InPlay(P0), id::VILLAGE), g.coins(), g.buys()), (2, 1, 0));
    }

    /// Only the owner looks: two discard piles the other player cannot tell apart read alike
    /// after the same card is played from each.
    #[test]
    fn two_worlds_read_the_look_alike() {
        let worlds = [[id::ESTATE, id::CURSE], [id::CURSE, id::ESTATE]].map(|[held, under]| {
            let mut g = game();
            g.arrange(P0, &[id::GOLD, held], &[id::DUCHY; 3], &[], &[id::VILLAGE, under, id::DUCHY]);
            g.hide_discard(P0);
            g.action_phase();
            g.until(P0, Phase::Treasure);
            g.step(Choice::Mode(0));
            g.until(g.turn().0, Phase::Buy);
            g.step(EVENT);
            g.step(card(id::VILLAGE));
            g
        });
        assert_eq!(worlds[0].s.observe(P1), worlds[1].s.observe(P1));
        assert_ne!(worlds[0].s.observe(P0), worlds[1].s.observe(P0));
    }

    /// The possessor sees the pile it chooses from.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[id::GOLD], &[id::COPPER; 5], &[], &[id::VILLAGE, id::ESTATE]);
        g.hide_discard(P1);
        g.action_phase();
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        g.step(EVENT);
        assert_eq!((g.actor(), g.known(P0, Loc::Discard(P1))), (Some(P0), 2));
        g.step(card(id::VILLAGE));
        assert_eq!((g.count(Loc::InPlay(P1), id::VILLAGE), g.actions()), (1, 3));
    }
}
