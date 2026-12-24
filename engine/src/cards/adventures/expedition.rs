//! An Event: this turn's Clean-up draws two cards more. Each purchase counts, and the two add to
//! Outpost's three (`docs/rules/cards/adventures.md`, Expedition).

use crate::card::prelude::*;

pub(crate) struct Expedition;

impl Behavior for Expedition {
    const ID: CardId = id::EXPEDITION;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Expedition>, _buyer: Player) {
    h.plan().cleanup_draw(2);
}

frames!(Expedition => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const EVENT: Choice = Choice::Card(id::EXPEDITION);

    fn game(piles: &[&str]) -> Game {
        let kingdom = Kingdom::from_names(piles, &["Expedition"]).expect("a kingdom");
        Game::of(kingdom, Rules::default(), 17)
    }

    /// P0 buys it `n` times with `3 * n` coins and `n` Buys exactly.
    fn bought(n: u8) -> Game {
        let mut g = game(&["Festival"]);
        g.arrange(P0, &vec![id::GOLD; usize::from(n)], &[id::SILVER; 12], &[], &[]);
        g.action_phase();
        g.set_buys(n);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.buys()), (3 * u16::from(n), n));
        for _ in 0..n {
            g.step(EVENT);
        }
        g
    }

    #[test]
    fn each_purchase_draws_two_more() {
        for n in [1u8, 2] {
            let mut g = bought(n);
            if g.turn().0 == P0 {
                assert!(g.asks().is_none_or(|a| a.1 != Asker::Turn(Phase::Treasure)), "no Treasure after it");
                g.next_turn();
            }
            assert_eq!(g.size(Loc::Hand(P0)), 5 + 2 * u16::from(n), "{n}");
        }
    }

    /// The draw takes what there is, the discard pile shuffled in.
    #[test]
    fn a_short_deck_is_shuffled_into() {
        let mut g = game(&["Smithy"]);
        g.arrange(P0, &[id::GOLD], &[id::ESTATE; 2], &[], &[id::COPPER; 3]);
        g.action_phase();
        g.step(card(id::GOLD));
        g.step(EVENT);
        if g.turn().0 == P0 {
            g.next_turn();
        }
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0)) + g.size(Loc::Discard(P0))), (6, 0));
    }

    /// Outpost's hand of three is five with it, and the extra turn's own Clean-up draws five.
    #[test]
    fn it_adds_to_outpost() {
        let mut g = game(&["Outpost"]);
        g.arrange(P0, &[id::OUTPOST, id::GOLD], &[id::SILVER; 12], &[], &[]);
        g.action_phase();
        g.play(id::OUTPOST);
        g.step(card(id::GOLD));
        g.step(EVENT);
        if g.turn().1 == TurnKind::Normal {
            g.next_turn();
        }
        assert_eq!((g.turn().1, g.size(Loc::Hand(P0))), (TurnKind::Outpost, 5));
        g.next_turn();
        assert_eq!(g.size(Loc::Hand(P0)), 5);
    }

    /// In a possessed turn the possessed player's next hand is the larger one.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = game(&["Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::GOLD], &[id::COPPER; 12], &[], &[]);
        g.next_turn();
        g.step(card(id::GOLD));
        g.step(EVENT);
        if g.turn().1 == TurnKind::Possessed {
            g.next_turn();
        }
        assert_eq!(g.size(Loc::Hand(P1)), 7);
    }
}
