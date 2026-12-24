//! An Event: one more Buy; the top five are looked at, three discarded and the rest put back in an
//! order (`docs/rules/cards/adventures.md`, Scouting Party). What is discarded is known by its
//! number and the top card.

use crate::card::prelude::*;

pub(crate) struct ScoutingParty;

impl Behavior for ScoutingParty {
    const ID: CardId = id::SCOUTING_PARTY;
    const BUY: Option<BuyFn<Self>> = Some(buy);
}

fn buy(h: Hook<'_, ScoutingParty>, buyer: Player) {
    let mut p = h.plan();
    p.add_buys(1);
    p.look_top(buyer, 5);
    p.pick(DiscardThree { buyer });
}

/// Three of those looked at, or all of fewer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardThree {
    buyer: Player,
}

impl Selects<ScoutingParty> for DiscardThree {
    fn subject(&self) -> Player {
        self.buyer
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::DeckTop(self.buyer, 5)).min(3) as u8;
        SetSpec { from: Loc::DeckTop(self.buyer, 5), min: n, max: n }
    }

    fn take(self, h: Hook<'_, ScoutingParty>, sel: Selection) -> Spent {
        let looked = h.state().size(Loc::DeckTop(self.buyer, 5)) as u8;
        let kept = looked.saturating_sub(sel.len());
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        p.then(Arrange { buyer: self.buyer, at: 0, kept });
        spent
    }
}

/// Fixes the kept cards from the top down: position `at` next, among positions `at..kept`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Arrange {
    buyer: Player,
    at: u8,
    kept: u8,
}

impl Then<ScoutingParty> for Arrange {
    fn resume(self, h: Hook<'_, ScoutingParty>) {
        if self.at + 1 < self.kept {
            h.plan().ask(Place { buyer: self.buyer, at: self.at, kept: self.kept });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Place {
    buyer: Player,
    at: u8,
    kept: u8,
}

impl Decide<ScoutingParty> for Place {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::DeckTop(self.buyer, self.kept))
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        (self.at..self.kept).any(|i| s.known_top(self.buyer, i) == Some(card))
    }

    fn resume(self, h: Hook<'_, ScoutingParty>, card: Slot) {
        let mut p = h.plan();
        p.place_known(self.buyer, card, self.at, self.kept);
        p.then(Arrange { buyer: self.buyer, at: self.at + 1, kept: self.kept });
    }
}

frames!(ScoutingParty => enum Frame {
    pick DiscardThree(DiscardThree),
    then Arrange(Arrange),
    ask Place(Place),
});
holds!(DiscardThree { buyer });
holds!(Arrange { buyer, at, kept });
holds!(Place { buyer, at, kept });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const EVENT: Choice = Choice::Card(id::SCOUTING_PARTY);

    /// P0 buys it with two coins and one Buy, over `top` and `discard`.
    fn bought(top: &[CardId], discard: &[CardId]) -> Game {
        let kingdom = Kingdom::from_names(&["Village"], &["Scouting Party"]).expect("a kingdom");
        let mut g = Game::of(kingdom, Rules::default(), 17);
        g.arrange(P0, &[id::SILVER], top, &[], discard);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.step(EVENT);
        g
    }

    /// Picks `cards` in the order the engine offers them; a pick with one choice is its own.
    fn pick(g: &mut Game, cards: &[CardId]) {
        let mut left = cards.to_vec();
        while g.asks().is_some_and(|a| a.1 == Asker::Card(id::SCOUTING_PARTY)) {
            let wanted = g.legal().into_iter().find_map(|c| match c {
                Choice::Card(x) => left.iter().position(|&y| y == x).map(|i| (c, i)),
                _ => None,
            });
            let Some((c, i)) = wanted else { break };
            g.step(c);
            left.remove(i);
        }
    }

    /// Discards `cards`, then takes the first order offered.
    fn discard(g: &mut Game, cards: &[CardId]) {
        pick(g, cards);
        while g.asks().is_some_and(|a| a.1 == Asker::Card(id::SCOUTING_PARTY)) {
            g.step(g.legal()[0]);
        }
    }

    const TOP: [CardId; 7] = [id::SILVER, id::GOLD, id::ESTATE, id::CURSE, id::DUCHY, id::COPPER, id::PROVINCE];

    #[test]
    fn three_of_five_go_and_two_are_put_back_in_an_order() {
        let mut g = bought(&TOP, &[]);
        assert_eq!(g.buys(), 1, "the Buy it gave");
        discard(&mut g, &[id::ESTATE, id::CURSE, id::DUCHY]);
        assert_eq!((g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0))), (3, 4));
        assert!(g.known(P0, Loc::Deck(P0)) >= 2 && g.known(P1, Loc::Deck(P0)) == 0);
    }

    /// With five cards in all they are looked at after a shuffle; with three or fewer all go.
    #[test]
    fn a_short_deck() {
        let mut g = bought(&[id::GOLD], &[id::ESTATE; 4]);
        discard(&mut g, &[id::ESTATE; 3]);
        assert_eq!((g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (2, 3));
        let mut g = bought(&[id::GOLD, id::ESTATE], &[]);
        discard(&mut g, &[id::GOLD, id::ESTATE]);
        assert_eq!(g.size(Loc::Deck(P0)), 0);
    }

    /// The other player knows the number discarded and the pile's top, not the cards under it nor
    /// those kept.
    #[test]
    fn the_other_player_learns_the_top_of_the_discard_pile_only() {
        let [a, b] = [(id::ESTATE, id::DUCHY), (id::DUCHY, id::ESTATE)].map(|(x, y)| {
            let mut g = bought(&[x, y, id::GOLD, id::GOLD, id::GOLD], &[]);
            discard(&mut g, &[x, id::GOLD, id::GOLD]);
            g
        });
        assert_eq!(a.top_of_discard(P0), b.top_of_discard(P0), "the public card is the same");
        assert!(a.s.observe(P1) == b.s.observe(P1) && a.s.observe(P0) != b.s.observe(P0));
    }

    #[test]
    fn bought_twice_with_the_buys_and_coins_exactly() {
        let kingdom = Kingdom::from_names(&["Village"], &["Scouting Party"]).expect("a kingdom");
        let mut g = Game::of(kingdom, Rules::default(), 17);
        g.arrange(P0, &[id::SILVER; 2], &TOP, &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.step(EVENT);
        discard(&mut g, &[id::ESTATE, id::CURSE, id::DUCHY]);
        g.step(EVENT);
        discard(&mut g, &[id::SILVER, id::GOLD, id::COPPER]);
        assert_eq!((g.coins(), g.buys()), (0, 1), "the Buy the second gave");
        assert!(g.asks().is_none_or(|a| a.1 != Asker::Turn(Phase::Treasure)), "no Treasure after it");
        // The second look shuffled the first's discards back into the deck.
        assert_eq!((g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (4, 3));
    }

    #[test]
    fn with_no_card_it_gives_its_buy() {
        let g = bought(&[], &[]);
        assert_eq!((g.buys(), g.size(Loc::Discard(P0))), (1, 0));
        assert!(g.asks().is_none_or(|a| a.1 != Asker::Card(id::SCOUTING_PARTY)));
    }

    /// The order the kept cards go back in is the buyer's alone.
    #[test]
    fn the_other_player_does_not_see_the_order() {
        let [a, b] = [id::GOLD, id::SILVER].map(|first| {
            let mut g = bought(&[id::GOLD, id::SILVER, id::ESTATE, id::ESTATE, id::ESTATE], &[]);
            pick(&mut g, &[id::ESTATE; 3]);
            assert!(g.legal().len() == 2, "an order to choose");
            g.step(card(first));
            g
        });
        assert!(a.s.observe(P0) != b.s.observe(P0) && a.s.observe(P1) == b.s.observe(P1));
    }

    /// In a possessed turn the possessed player's cards are looked at, and the possessor learns
    /// them.
    #[test]
    fn in_a_possessed_turn() {
        let kingdom = Kingdom::from_names(&["Possession"], &["Scouting Party"]).expect("a kingdom");
        let mut g = Game::of(kingdom, Rules::default(), 17);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::SILVER], &TOP, &[], &[]);
        g.next_turn();
        g.action_phase();
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.step(EVENT);
        discard(&mut g, &[id::ESTATE, id::CURSE, id::DUCHY]);
        assert_eq!(g.size(Loc::Discard(P1)), 3);
        assert!(g.known(P0, Loc::Deck(P1)) >= 2);
    }
}
