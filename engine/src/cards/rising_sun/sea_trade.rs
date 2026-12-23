//! An Event: a card is drawn for each Action in play, then up to as many cards of the hand may
//! be trashed (`docs/rules/cards/rising_sun.md`, Sea Trade).

use crate::card::prelude::*;

pub(crate) struct SeaTrade;

impl Behavior for SeaTrade {
    const ID: CardId = id::SEA_TRADE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

/// The Actions are counted at the purchase; fewer cards drawn than that still allows as many
/// to be trashed.
fn buy(h: Hook<'_, SeaTrade>, buyer: Player) {
    let n = h.state().count_of(Loc::InPlay(buyer), Types::ACTION);
    let mut p = h.plan();
    if n > 0 {
        p.draw(buyer, n);
        p.pick(Trash { buyer, n });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trash {
    buyer: Player,
    n: u8,
}

impl Selects<SeaTrade> for Trash {
    fn subject(&self) -> Player {
        self.buyer
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.buyer), min: 0, max: self.n }
    }

    fn take(self, h: Hook<'_, SeaTrade>, sel: Selection) -> Spent {
        h.plan().trash_selected(sel)
    }
}

frames!(SeaTrade => enum Frame {
    pick Trash(Trash),
});
holds!(Trash { buyer, n });

#[cfg(test)]
mod tests {
    use crate::decision::Asker;
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;
    use crate::turn::{Counter, Step};

    const EVENT: Choice = Choice::Card(id::SEA_TRADE);
    const PILES: [&str; 5] = ["Village", "Market", "Caravan", "Rice", "Possession"];

    fn game() -> Game {
        let k = Kingdom::from_names(&PILES, &["Sea Trade", "Tomb"]).expect("a kingdom");
        Game::of(k, Rules::default(), 17)
    }

    /// The Buy decision of P0 after `actions`, with `coppers` Coppers played.
    fn buy_phase(actions: &[CardId], coppers: u8, top: &[CardId]) -> Game {
        let mut g = game();
        let mut hand = actions.to_vec();
        hand.extend(vec![id::COPPER; coppers.into()]);
        hand.push(id::ESTATE);
        g.arrange(P0, &hand, top, &[], &[]);
        g.action_phase();
        for &c in actions {
            g.play(c);
        }
        g.until(P0, Phase::Treasure);
        for _ in 0..coppers {
            g.play(id::COPPER);
        }
        g.until(P0, Phase::Buy);
        g
    }

    /// `buy_phase` with a spare Buy, so that the turn stays open after the purchase.
    fn spare(actions: &[CardId], coppers: u8, top: &[CardId]) -> Game {
        let mut g = buy_phase(actions, coppers, top);
        g.run_steps(&[Step::Counter(Counter::Buys(1))]);
        g
    }

    #[test]
    fn draws_for_the_actions_in_play_and_trashes_up_to_as_many() {
        let top = [id::GOLD, id::SILVER, id::DUCHY, id::CURSE];
        let mut g = spare(&[id::VILLAGE, id::VILLAGE], 4, &top);
        let before = g.size(Loc::Hand(P0));
        g.step(EVENT);
        assert_eq!(g.size(Loc::Hand(P0)), before + 2);
        g.step(card(id::ESTATE));
        g.step(card(id::DUCHY));
        assert_eq!((g.size(Loc::Hand(P0)), g.vp_tokens()), (before, [2, 0]));

        let mut g = spare(&[id::VILLAGE, id::VILLAGE], 4, &top);
        g.step(EVENT);
        g.step(Choice::Stop);
        assert_eq!(g.vp_tokens(), [0, 0], "nothing need be trashed");
    }

    #[test]
    fn with_no_action_in_play_nothing_happens() {
        let mut g = spare(&[], 4, &[id::GOLD]);
        let before = g.size(Loc::Hand(P0));
        g.step(EVENT);
        assert_eq!((g.size(Loc::Hand(P0)), g.buys()), (before, 1));
    }

    #[test]
    fn with_nothing_to_draw_it_still_trashes() {
        let mut g = spare(&[id::VILLAGE], 4, &[id::GOLD]);
        assert_eq!(g.size(Loc::Deck(P0)), 0);
        g.step(EVENT);
        g.step(card(id::ESTATE));
        assert_eq!(g.vp_tokens(), [1, 0]);
    }

    /// Bought twice in a turn with exactly the money and Buys; no Treasure after it.
    #[test]
    fn bought_twice_and_counts_a_duration() {
        let mut g = buy_phase(&[id::MARKET], 7, &[id::COPPER; 6]);
        assert_eq!((g.coins(), g.buys()), (8, 2));
        g.step(EVENT);
        g.step(Choice::Stop);
        g.step(EVENT);
        g.step(Choice::Stop);
        assert_eq!((g.coins(), g.turn().0), (0, P1));

        let mut g = buy_phase(&[id::CARAVAN], 0, &[id::COPPER; 6]);
        g.next_turn();
        g.next_turn();
        g.arrange(P0, &[id::COPPER; 4], &[id::GOLD; 4], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.run_steps(&[Step::Counter(Counter::Buys(1))]);
        let before = g.size(Loc::Hand(P0));
        g.step(EVENT);
        assert_eq!(g.size(Loc::Hand(P0)), before + 1);
    }

    #[test]
    fn in_a_possessed_turn_the_trashed_cards_come_back() {
        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        let hand = [id::VILLAGE, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::ESTATE];
        g.arrange(P1, &hand, &[id::SILVER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::VILLAGE);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.run_steps(&[Step::Counter(Counter::Buys(1))]);
        g.step(EVENT);
        g.step(card(id::ESTATE));
        assert_eq!(g.count(Loc::PossessedTrash(P1), id::ESTATE), 1);
    }

    /// In a kingdom whose Action cards are Druid and the Will-o'-Wisps beside the Supply, all of
    /// them are in play, and one card of each other kind is trashed at once, with Tomb
    /// listening. The other nine piles are no Actions, so the stack this reaches is over what
    /// the bound would be without the Wisps.
    #[test]
    fn the_stack_bound_holds_the_will_o_wisps() {
        let piles =
            ["Gardens", "Duke", "Harem", "Astrolabe", "Philosopher's Stone", "Vineyard", "Anvil", "Bank", "Collection"];
        let mut names = piles.to_vec();
        names.push("Druid");
        let k = Kingdom::from_names(&names, &["Sea Trade", "Tomb"]).expect("a kingdom");
        let mut g = Game::of(k.clone(), Rules::default(), 17);
        g.ask_everything();
        g.arrange(P0, &[], &[], &[], &[]);
        let beside = [id::DRUID, id::WILL_O_WISP];
        let actions: u16 = beside.into_iter().map(|c| g.all_into_play(P0, c)).sum();
        let basics = [id::COPPER, id::SILVER, id::GOLD, id::ESTATE, id::DUCHY, id::PROVINCE, id::CURSE, id::POTION];
        let kinds = piles.iter().map(|&n| CardId::by_name(n).expect("a card")).chain(basics);
        let mut held = 0;
        for c in kinds {
            g.to_hand(P0, c);
            held += 1;
        }
        assert!(held <= actions, "the Event draws for {actions} Actions and trashes {held} cards");
        g.action_phase();
        g.until(P0, Phase::Buy);
        g.run_steps(&[Step::Counter(Counter::Coins(4))]);
        g.step(EVENT);
        let mut trashed = 0;
        while g.asks().map(|a| a.1) == Some(Asker::Card(id::SEA_TRADE)) {
            let pick = g.legal().into_iter().find(|c| matches!(c, Choice::Card(_))).expect("a card to trash");
            g.step(pick);
            trashed += 1;
        }
        assert_eq!(trashed, held);
        assert!(g.max.stack <= k.stack_bound(), "stack {} over {}", g.max.stack, k.stack_bound());
    }

    #[test]
    fn the_cards_drawn_are_hidden() {
        // One swapped card is drawn by the Event, and its partner is held, twice over.
        let w = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(x, y)| {
            let mut g = game();
            let mut top = vec![id::COPPER, y];
            top.extend([id::COPPER; 12]);
            top.push(y);
            let hand = [id::VILLAGE, x, x, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
            g.arrange(P0, &hand, &top, &[], &[]);
            g.action_phase();
            g.play(id::VILLAGE);
            g.until(P0, Phase::Treasure);
            for _ in 0..4 {
                g.play(id::COPPER);
            }
            g.until(P0, Phase::Buy);
            g
        });
        unseen(P1, w, &[EVENT]);
    }
}
