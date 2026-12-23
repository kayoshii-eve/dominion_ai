//! An Event: one card from each Action Supply pile, in an order the buyer picks, one at a time
//! (`docs/rules/cards/menagerie.md`, Populate). A pile's printed types say what pile it is.

use crate::card::prelude::*;

pub(crate) struct Populate;

impl Behavior for Populate {
    const ID: CardId = id::POPULATE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, Populate>, buyer: Player) {
    h.plan().ask(Next { buyer, done: [0; 8] });
}

/// The next pile to gain from. `done` marks, by the slot that names the pile, the piles gained from already; an empty
/// pile offers nothing. Each gain is over before the next pick, so the frames do not grow with
/// the count of piles.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Next {
    buyer: Player,
    done: [u8; 8],
}

impl Decide<Populate> for Next {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        let i = s.pile_of(card).index();
        s.in_supply(card) && s.pile_types(card).has(Types::ACTION) && self.done[i / 8] >> (i % 8) & 1 == 0
    }

    fn resume(self, h: Hook<'_, Populate>, card: Slot) {
        let mut done = self.done;
        let i = h.state().pile_of(card).index();
        done[i / 8] |= 1 << (i % 8);
        let mut p = h.plan();
        p.gain(self.buyer, card, GainTo::Discard);
        p.ask(Next { done, ..self });
    }
}

frames!(Populate => enum Frame {
    ask Next(Next),
});
holds!(Next { buyer } cards { done });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const EVENT: Choice = Choice::Card(id::POPULATE);
    const ASKS: Asker = Asker::Card(id::POPULATE);
    const TEN: [CardId; 4] = [id::GOLD, id::GOLD, id::GOLD, id::COPPER];

    fn game(piles: &[&str]) -> Game {
        let k = Kingdom::from_names(piles, &["Populate"]).expect("a kingdom");
        Game::of(k, Rules { auto_single: false }, 17)
    }

    fn bought(piles: &[&str]) -> Game {
        let mut g = game(piles);
        g.buy_phase(P0, &TEN);
        g.step(EVENT);
        g
    }

    /// Takes the first choice offered until the Buy decision; the piles the Event took.
    fn all(g: &mut Game) -> Vec<Choice> {
        let mut taken = Vec::new();
        for _ in 0..100 {
            if matches!(g.asks(), Some((_, Asker::Turn(Phase::Buy), 0))) {
                return taken;
            }
            let first = g.legal()[0];
            if g.asks().is_some_and(|a| a.1 == ASKS) {
                taken.push(first);
            }
            g.step(first);
        }
        panic!("Populate asks on");
    }

    #[test]
    fn one_from_each_action_pile_in_the_order_picked() {
        let mut g = bought(&["Village", "Gardens", "Smithy", "Moat"]);
        let offered = g.legal();
        let actions = [id::VILLAGE, id::SMITHY, id::MOAT];
        assert!(offered.len() == 3 && actions.iter().all(|&c| offered.contains(&card(c))), "{offered:?}");
        g.step(card(id::SMITHY));
        assert!(!g.legal().contains(&card(id::SMITHY)), "one from each");
        g.step(card(id::MOAT));
        g.step(card(id::VILLAGE));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Buy), 0)));
        assert_eq!(actions.map(|c| g.count(Loc::Discard(P0), c)), [1; 3]);
        assert_eq!(g.top_of_discard(P0), Some(id::VILLAGE));
    }

    #[test]
    fn empty_piles_are_passed_over() {
        let mut g = game(&["Village", "Smithy"]);
        g.buy_phase(P0, &TEN);
        g.drain(id::VILLAGE, 10);
        g.step(EVENT);
        assert_eq!(all(&mut g), [card(id::SMITHY)]);
        let mut g = game(&["Village", "Smithy"]);
        g.buy_phase(P0, &TEN);
        g.drain(id::VILLAGE, 10);
        g.drain(id::SMITHY, 10);
        g.step(EVENT);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Buy), 0)));
    }

    /// Ten Action piles: ten picks, and the frames of the tenth are those of the first.
    #[test]
    fn ten_piles_make_ten_picks_in_no_more_frames() {
        let piles = [
            "Village",
            "Smithy",
            "Moat",
            "Festival",
            "Laboratory",
            "Market",
            "Cellar",
            "Chapel",
            "Workshop",
            "Poacher",
        ];
        let mut g = bought(&piles);
        let first = g.max.stack;
        assert_eq!(all(&mut g).len(), 10);
        let bound = Kingdom::from_names(&piles, &["Populate"]).expect("a kingdom").stack_bound();
        assert!(g.max.stack == first && g.max.stack <= bound, "{} {first} {bound}", g.max.stack);
        assert_eq!(g.size(Loc::Discard(P0)), 10);
    }

    /// The gained Port gains the other Port, Lost City gives the other player a card: each gain
    /// with what acts on it.
    #[test]
    fn each_gain_with_its_own_triggers() {
        let mut g = bought(&["Port", "Lost City"]);
        let held = g.size(Loc::Hand(P1));
        all(&mut g);
        let got = [id::PORT, id::LOST_CITY].map(|c| g.count(Loc::Discard(P0), c));
        assert_eq!((got, g.size(Loc::Hand(P1))), ([2, 1], held + 1));
    }

    #[test]
    fn bought_twice_with_exactly_the_money() {
        let mut g = game(&["Village", "Festival"]);
        let hand = [id::FESTIVAL, id::GOLD, id::GOLD, id::GOLD, id::GOLD, id::GOLD, id::GOLD];
        g.arrange(P0, &hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::FESTIVAL);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(g.turn().0, Phase::Buy);
        for _ in 0..2 {
            g.step(EVENT);
            all(&mut g);
        }
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.coins(), g.buys()), (2, 0, 0));
    }

    #[test]
    fn in_a_possessed_turn_the_possessor_gains() {
        let mut g = game(&["Village", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.buy_phase(P1, &TEN);
        g.step(EVENT);
        all(&mut g);
        assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 1);
        assert_eq!(g.count(Loc::Discard(P1), id::VILLAGE), 0);
    }
}
