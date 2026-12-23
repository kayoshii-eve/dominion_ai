//! A card and two Actions, then the deck's top three are shown: the Actions go back in an order
//! their owner chooses, the others are discarded (Dominion-Rules-DarkAges p.10). The cards are
//! public and their order is not (Q-0072): when two kinds go back, `place_known` makes the other
//! player forget which position holds which.

use crate::card::prelude::*;

pub(crate) struct WanderingMinstrel;

impl Behavior for WanderingMinstrel {
    const ID: CardId = id::WANDERING_MINSTREL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, WanderingMinstrel>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(2);
    p.reveal_in_place(me.owner(), 3).after(Shown { owner: me.owner() });
}

/// Whether the known cards at positions `from..to`, less one of kind `less`, are of two kinds or
/// more.
fn mixed(s: &State, owner: Player, from: u8, to: u8, mut less: Option<Slot>) -> bool {
    let mut first = None;
    for i in from..to {
        let card = s.known_top(owner, i);
        if card == less {
            less = None;
        } else if first.is_some_and(|f| card != Some(f)) {
            return true;
        } else {
            first = card;
        }
    }
    false
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Shown {
    owner: Player,
}

impl After<WanderingMinstrel> for Shown {
    fn resume(self, h: Hook<'_, WanderingMinstrel>, did: Outcome) {
        let owner = self.owner;
        let (s, shown) = (h.state(), did.moved.min(3) as u8);
        let goes = |&i: &u8| s.known_top(owner, i).is_some_and(|c| !s.types_of(c).has(Types::ACTION));
        let others = (0..shown).filter(goes).fold(0, |bits, i| bits | 1 << i);
        // The Actions as they lie once the others are gone.
        let mut kept = (0..shown).filter(|i| !goes(i)).map(|i| s.known_top(owner, i));
        let first = kept.next();
        let two_kinds = kept.clone().any(|c| Some(c) != first);
        let n = first.map_or(0, |_| 1 + kept.count() as u8);
        let mut p = h.plan();
        if others != 0 {
            p.discard_from_top(owner, others);
        }
        if two_kinds {
            p.ask(Place { owner, at: 0, n });
        }
    }
}

/// Which of the cards not yet placed goes at position `at` of the `n` going back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Place {
    owner: Player,
    at: u8,
    n: u8,
}

impl Decide<WanderingMinstrel> for Place {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::DeckTop(self.owner, 3))
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        (self.at..self.n).any(|i| s.known_top(self.owner, i) == Some(card))
    }

    fn resume(self, h: Hook<'_, WanderingMinstrel>, card: Slot) {
        let again = self.at + 2 < self.n && mixed(h.state(), self.owner, self.at, self.n, Some(card));
        let mut p = h.plan();
        p.place_known(self.owner, card, self.at, self.n);
        if again {
            p.ask(Place { at: self.at + 1, ..self });
        }
    }
}

frames!(WanderingMinstrel => enum Frame {
    after Shown(Shown),
    ask Place(Place),
});
holds!(Shown { owner });
holds!(Place { owner, at, n });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn played(top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Wandering Minstrel", "Village", "Smithy", "Market"]);
        g.arrange(P0, &[id::WANDERING_MINSTREL], top, &[], discard);
        g.action_phase();
        g.play(id::WANDERING_MINSTREL);
        g
    }

    fn deck(g: &Game, n: u8) -> Vec<CardId> {
        (0..n).filter_map(|i| g.s.known_top(P0, i)).map(|s| g.s.id(s)).collect()
    }

    #[test]
    fn puts_the_actions_back_through_every_host() {
        for &host in Host::of(id::WANDERING_MINSTREL) {
            // Under Throne Room the second play draws the card the first put on top.
            let (first, second) = (id::ROYAL_CARRIAGE, id::THRONE_ROOM);
            // A Duchy and not an Estate, which Inheritance makes an Action.
            let top = [id::COPPER, second, first, id::DUCHY, id::COPPER, id::CURSE];
            let mut g = hosted(host, id::WANDERING_MINSTREL, &[], &top);
            g.step(card(first));
            if host.plays() == 2 {
                host.again(&mut g);
                assert_eq!(deck(&g, 1), [second], "{host:?}");
            } else {
                assert_eq!(deck(&g, 2), [first, second], "{host:?}");
                assert_eq!(g.count(Loc::Discard(P0), id::DUCHY), 1);
            }
        }
    }

    /// Three Actions are placed one at a time; two of a kind leave one question.
    #[test]
    fn places_three_actions_in_any_order() {
        let mut g = played(&[id::COPPER, id::VILLAGE, id::SMITHY, id::MARKET], &[]);
        assert_eq!(offered(&g.legal()), [Some("Village"), Some("Smithy"), Some("Market")]);
        g.step(card(id::MARKET));
        g.step(card(id::SMITHY));
        assert_eq!(deck(&g, 3), [id::MARKET, id::SMITHY, id::VILLAGE]);
        let mut g = played(&[id::COPPER, id::VILLAGE, id::VILLAGE, id::SMITHY], &[]);
        g.step(card(id::VILLAGE));
        g.step(card(id::SMITHY));
        assert_eq!(deck(&g, 3), [id::VILLAGE, id::SMITHY, id::VILLAGE]);
    }

    /// Fewer than three cards, a reshuffle, and nothing to put back.
    #[test]
    fn with_a_short_deck() {
        let g = played(&[id::COPPER, id::VILLAGE], &[id::ESTATE]);
        assert_eq!((deck(&g, 1), g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (vec![id::VILLAGE], 1, 1));
        let g = played(&[id::COPPER, id::ESTATE, id::COPPER, id::DUCHY], &[]);
        assert_eq!((g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (0, 3));
        let g = played(&[], &[]);
        assert!(g.size(Loc::Hand(P0)) == 0 && g.actions() == 2);
    }

    /// Q-0072: whatever order is chosen, the other player observes the same, knows no position,
    /// and the owner knows them all.
    #[test]
    fn the_order_put_back_is_hidden_from_the_other_player() {
        let top = [id::COPPER, id::VILLAGE, id::SMITHY, id::ESTATE];
        let [a, b] = [id::VILLAGE, id::SMITHY].map(|first| {
            let mut g = played(&top, &[]);
            g.step(card(first));
            assert_eq!(g.known(P1, Loc::Deck(P0)), 0);
            assert_eq!(g.known(P0, Loc::Deck(P0)), 2);
            g
        });
        assert_eq!(a.s.observe(P1), b.s.observe(P1));
        assert!(a.s.observe(P0) != b.s.observe(P0));
    }

    /// Cards of one kind have one order, so the other player still knows them.
    #[test]
    fn one_kind_put_back_stays_known() {
        let g = played(&[id::COPPER, id::VILLAGE, id::ESTATE, id::VILLAGE], &[]);
        assert_eq!((g.seen(P1, Loc::Deck(P0), id::VILLAGE), g.past_actions()), (2, true));
        assert_eq!(deck(&g, 2), [id::VILLAGE, id::VILLAGE]);
    }

    /// The card drawn and the cards below the three shown stay hidden.
    #[test]
    fn the_cards_not_shown_stay_hidden() {
        let w = worlds(&["Wandering Minstrel", "Village", "Smithy"], id::GOLD, id::SILVER, |g, x, y| {
            let top = [x, id::VILLAGE, id::SMITHY, id::ESTATE, y, id::COPPER];
            g.arrange(P0, &[id::WANDERING_MINSTREL], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::WANDERING_MINSTREL, id::SMITHY]));
    }

    /// Q-0009: the cards discarded go together, so either can end on top.
    #[test]
    fn either_card_discarded_can_be_on_top() {
        let tops: std::collections::BTreeSet<_> = (0..32)
            .map(|seed| {
                let mut g = Game::with(&["Wandering Minstrel", "Village"], Rules::default(), seed);
                let top = [id::COPPER, id::CURSE, id::VILLAGE, id::ESTATE];
                g.arrange(P0, &[id::WANDERING_MINSTREL], &top, &[], &[]);
                g.action_phase();
                g.play(id::WANDERING_MINSTREL);
                assert_eq!((g.known(P1, Loc::Discard(P0)), g.seen(P1, Loc::Deck(P0), id::VILLAGE)), (2, 1));
                g.top_of_discard(P0)
            })
            .collect();
        assert_eq!(tops, [Some(id::CURSE), Some(id::ESTATE)].into());
    }
}
