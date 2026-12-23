//! An Event: one more Buy; the top deck card goes to the discard pile, and an Action or a
//! Treasure may be played from there (`docs/rules/cards/menagerie.md`, Gamble). The play uses no
//! Action, and a Treasure is played this way after the purchase too.

use crate::card::prelude::*;

pub(crate) struct Gamble;

impl Behavior for Gamble {
    const ID: CardId = id::GAMBLE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

/// Its hooks play a card.
impl PlaysCards for Gamble {}

fn buy(h: Hook<'_, Gamble>, buyer: Player) {
    let mut p = h.plan();
    p.add_buys(1);
    p.discard_from_deck(buyer, 0).after(Gambled { buyer });
}

/// Receives the discarded card; nothing when the deck and discard pile were both empty.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gambled {
    buyer: Player,
}

impl After<Gamble> for Gambled {
    fn resume(self, h: Hook<'_, Gamble>, did: Outcome) {
        let buyer = self.buyer;
        let playable = |&c: &Slot| {
            let t = h.state().types_of(c);
            t.has(Types::ACTION) || t.has(Types::TREASURE)
        };
        if let Some(card) = did.card.filter(playable) {
            h.plan().ask(PlayIt { buyer, card });
        }
    }
}

/// Picking the card plays it; Stop leaves it in the discard pile.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayIt {
    buyer: Player,
    card: Slot,
}

impl Decide<Gamble> for PlayIt {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Discard(self.buyer))
    }

    fn allows(&self, _s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| c == self.card)
    }

    fn resume(self, h: Hook<'_, Gamble>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().play(self.buyer, card, Loc::DiscardTop(self.buyer), None, 1);
        }
    }
}

frames!(Gamble => enum Frame {
    after Gambled(Gambled),
    ask PlayIt(PlayIt),
});
holds!(Gambled { buyer });
holds!(PlayIt { buyer } cards { card });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const EVENT: Choice = Choice::Card(id::GAMBLE);
    const ASKS: Asker = Asker::Card(id::GAMBLE);
    const PILES: [&str; 4] = ["Village", "Smithy", "Throne Room", "Possession"];

    fn game() -> Game {
        let mut g = Game::traits(&PILES, &["Gamble"], &[]);
        g.ask_everything();
        g
    }

    /// Gamble bought with two coins over a deck of `top` and a discard pile of `discard`.
    fn gambled(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = game();
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        g.step(EVENT);
        g
    }

    #[test]
    fn an_action_turned_up_may_be_played() {
        let mut g = gambled(&[id::SILVER], &[id::SMITHY, id::COPPER, id::COPPER, id::COPPER], &[]);
        assert_eq!((g.asks(), g.buys(), g.coins()), (Some((P0, ASKS, 1)), 1, 0));
        assert_eq!(g.legal(), [Choice::Stop, card(id::SMITHY)]);
        g.step(card(id::SMITHY));
        assert_eq!((g.count(Loc::InPlay(P0), id::SMITHY), g.size(Loc::Hand(P0))), (1, 3));
    }

    #[test]
    fn a_treasure_turned_up_may_be_played_after_the_purchase() {
        let mut g = gambled(&[id::SILVER], &[id::GOLD], &[]);
        g.step(card(id::GOLD));
        assert_eq!((g.coins(), g.count(Loc::InPlay(P0), id::GOLD)), (3, 1));
    }

    #[test]
    fn a_refused_card_and_a_victory_card_stay_in_the_discard_pile() {
        let mut g = gambled(&[id::SILVER], &[id::SMITHY], &[]);
        g.step(Choice::Stop);
        assert_eq!(g.top_of_discard(P0), Some(id::SMITHY));
        let g = gambled(&[id::SILVER], &[id::ESTATE], &[]);
        assert_eq!((g.asks(), g.top_of_discard(P0)), (Some((P0, Asker::Turn(Phase::Buy), 0)), Some(id::ESTATE)));
    }

    #[test]
    fn an_empty_deck_shuffles_and_nothing_at_all_gives_the_buy() {
        let g = gambled(&[id::SILVER], &[], &[id::VILLAGE]);
        assert_eq!((g.asks(), g.size(Loc::Deck(P0))), (Some((P0, ASKS, 1)), 0));
        let g = gambled(&[id::SILVER], &[], &[]);
        assert_eq!((g.asks(), g.buys()), (Some((P0, Asker::Turn(Phase::Buy), 0)), 1));
    }

    #[test]
    fn a_throne_room_turned_up_plays_from_the_hand_twice() {
        let mut g = gambled(&[id::SILVER, id::VILLAGE], &[id::THRONE_ROOM, id::COPPER, id::COPPER], &[]);
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::VILLAGE));
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (5, 2));
    }

    #[test]
    fn bought_twice_with_exactly_the_money() {
        let mut g = gambled(&[id::SILVER, id::SILVER], &[id::ESTATE, id::ESTATE], &[]);
        g.step(EVENT);
        assert_eq!((g.coins(), g.buys(), g.size(Loc::Discard(P0))), (0, 1, 2));
        assert!(!g.legal().contains(&EVENT));
    }

    /// A deck of one card: the other player sees what goes, and reads alike whichever of the two
    /// cards it cannot see is in the hand and which lies in the discard pile.
    #[test]
    fn two_worlds_with_a_deck_of_one_card() {
        let worlds = [[id::ESTATE, id::CURSE], [id::CURSE, id::ESTATE]].map(|[held, under]| {
            let mut g = game();
            g.arrange(P0, &[id::SILVER, held], &[id::SMITHY], &[], &[under, id::DUCHY]);
            g.hide_discard(P0);
            g.action_phase();
            g.until(P0, Phase::Treasure);
            g.step(Choice::Mode(0));
            g.until(g.turn().0, Phase::Buy);
            g.step(EVENT);
            g
        });
        assert_eq!(worlds[0].s.observe(P1), worlds[1].s.observe(P1));
        assert_ne!(worlds[0].s.observe(P0), worlds[1].s.observe(P0));
        for g in &worlds {
            assert_eq!((g.top_of_discard(P0), g.size(Loc::Deck(P0))), (Some(id::SMITHY), 0));
        }
    }

    /// The possessor chooses, and the card is played as the possessed player's.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[id::SILVER], &[id::GOLD], &[], &[]);
        g.action_phase();
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        g.step(EVENT);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::GOLD));
        assert_eq!((g.coins(), g.turn().1), (3, TurnKind::Possessed));
    }
}
