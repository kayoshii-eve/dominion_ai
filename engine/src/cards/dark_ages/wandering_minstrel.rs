//! A card and two Actions, then the deck's top three are shown: the Actions go back in an order
//! their owner chooses, then the others are discarded together (Dominion-Rules-DarkAges p.10). The
//! cards are public and their order is not (Q-0072): when two kinds go back, `place_known` makes
//! the other player forget which position holds which.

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

fn is_action(s: &State, owner: Player, i: u8) -> bool {
    s.known_top(owner, i).is_some_and(|c| s.types_of(c).has(Types::ACTION))
}

/// Whether the Actions at positions `from..to`, less one of kind `less`, are of two kinds or more.
fn mixed(s: &State, owner: Player, from: u8, to: u8, mut less: Option<Slot>) -> bool {
    let mut first = None;
    for i in (from..to).filter(|&i| is_action(s, owner, i)) {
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
        let (owner, shown) = (self.owner, did.moved.min(3));
        let choice = mixed(h.state(), owner, 0, shown, None);
        let mut p = h.plan();
        if choice {
            p.ask(Place { owner, at: 0, shown });
        } else {
            p.then(Others { owner, shown });
        }
    }
}

/// Which of the Actions not yet placed goes at position `at` of the `shown` cards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Place {
    owner: Player,
    at: u8,
    shown: u8,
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
        (self.at..self.shown).any(|i| is_action(s, self.owner, i) && s.known_top(self.owner, i) == Some(card))
    }

    fn resume(self, h: Hook<'_, WanderingMinstrel>, card: Slot) {
        let Place { owner, at, shown } = self;
        let again = mixed(h.state(), owner, at, shown, Some(card));
        let mut p = h.plan();
        p.place_known(owner, card, at, shown);
        if again {
            p.ask(Place { at: at + 1, ..self });
        } else {
            p.then(Others { owner, shown });
        }
    }
}

/// The Actions are back in their order; the others of the `shown` cards are discarded. What one of
/// them does when discarded finds the Actions on the deck and no card looked at any more.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Others {
    owner: Player,
    shown: u8,
}

impl Then<WanderingMinstrel> for Others {
    fn resume(self, h: Hook<'_, WanderingMinstrel>) {
        let Others { owner, shown } = self;
        let s = h.state();
        let others = (0..shown).filter(|&i| !is_action(s, owner, i)).fold(0, |bits, i| bits | 1 << i);
        let mut p = h.plan();
        p.put_back(owner);
        if others != 0 {
            p.discard_from_top(owner, others);
        }
    }
}

frames!(WanderingMinstrel => enum Frame {
    after Shown(Shown),
    ask Place(Place),
    then Others(Others),
});
holds!(Shown { owner });
holds!(Place { owner, at, shown });
holds!(Others { owner, shown });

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

    /// The Actions are back before a card discarded is reacted to: the Gold a Watchtower puts on
    /// the deck lies on top of them, in whichever order they went.
    #[test]
    fn the_actions_are_back_before_a_discarded_card_is_reacted_to() {
        for first in [None, Some(id::VILLAGE), Some(id::SMITHY)] {
            let mut g = Game::new(&["Wandering Minstrel", "Tunnel", "Watchtower", "Village", "Smithy"]);
            let other = if first.is_some() { id::SMITHY } else { id::VILLAGE };
            let top = [id::COPPER, id::VILLAGE, id::TUNNEL, other, id::COPPER];
            g.arrange(P0, &[id::WANDERING_MINSTREL, id::WATCHTOWER], &top, &[], &[]);
            g.action_phase();
            g.play(id::WANDERING_MINSTREL);
            if let Some(first) = first {
                assert_eq!(offered(&g.legal()), [Some("Village"), Some("Smithy")]);
                assert_eq!(g.size(Loc::Discard(P0)), 0, "nothing is discarded yet");
                g.step(card(first));
            }
            g.step(card(id::TUNNEL));
            g.step(card(id::WATCHTOWER));
            g.step(Choice::Mode(1));
            let last = if first == Some(id::SMITHY) { id::VILLAGE } else { other };
            assert_eq!(deck(&g, 3), [id::GOLD, first.unwrap_or(id::VILLAGE), last]);
        }
    }
}
