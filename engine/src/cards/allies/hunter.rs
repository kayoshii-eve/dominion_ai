//! One more Action; the top three cards are revealed. An Action, then a Treasure, then a Victory
//! card among them go to the hand, each taken when there is one, and a card of two types once
//! only; the rest are discarded.

use crate::card::prelude::*;

pub(crate) struct Hunter;

impl Behavior for Hunter {
    const ID: CardId = id::HUNTER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// The types taken, in the order they are taken.
const TAKEN: [Types; 3] = [Types::ACTION, Types::TREASURE, Types::VICTORY];

fn play(h: Hook<'_, Hunter>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.reveal_in_place(me.owner(), 3);
    p.then(Next { owner: me.owner(), at: 0, taken: [None; 3] });
}

/// The revealed cards of kind `card` not taken yet.
fn left(s: &State, owner: Player, taken: &[Option<Slot>; 3], card: Slot) -> usize {
    let revealed = (0..s.looked(owner)).filter(|&i| s.known_top(owner, i) == Some(card)).count();
    revealed - taken.iter().filter(|&&t| t == Some(card)).count()
}

fn fits(s: &State, owner: Player, taken: &[Option<Slot>; 3], at: u8, card: Slot) -> bool {
    s.types_of(card).has(TAKEN[usize::from(at)]) && left(s, owner, taken, card) > 0
}

/// The next type that has a card to take is asked for; after the last, the cards move.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Next {
    owner: Player,
    at: u8,
    taken: [Option<Slot>; 3],
}

impl Then<Hunter> for Next {
    fn resume(self, h: Hook<'_, Hunter>) {
        let Next { owner, at, taken } = self;
        let s = h.state();
        let looked = s.looked(owner);
        let cards: Vec<Slot> = (0..looked).filter_map(|i| s.known_top(owner, i)).collect();
        if let Some(at) = (at..3).find(|&at| cards.iter().any(|&c| fits(s, owner, &taken, at, c))) {
            return h.plan().ask(Take { owner, at, taken });
        }
        let mut rest = cards;
        for card in taken.iter().flatten() {
            if let Some(i) = rest.iter().position(|c| c == card) {
                rest.remove(i);
            }
        }
        // The cards taken go on top and to the hand; the rest are then the top ones, discarded at
        // once, so chance picks the one that ends on top (Q-0009).
        let mut p = h.plan();
        for (at, &card) in (0..).zip(taken.iter().flatten()) {
            p.place_known(owner, card, at, looked);
        }
        for _ in taken.iter().flatten() {
            p.top_to_hand(owner);
        }
        if !rest.is_empty() {
            p.discard_top(owner, rest.len() as u8);
        }
    }
}

/// Which revealed card of type `TAKEN[at]` goes to the hand. Required.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Take {
    owner: Player,
    at: u8,
    taken: [Option<Slot>; 3],
}

impl Decide<Hunter> for Take {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::DeckTop(self.owner, 3))
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        fits(s, self.owner, &self.taken, self.at, card)
    }

    fn resume(self, h: Hook<'_, Hunter>, card: Slot) {
        let Take { owner, at, mut taken } = self;
        taken[usize::from(at)] = Some(card);
        h.plan().then(Next { owner, at: at + 1, taken });
    }
}

frames!(Hunter => enum Frame {
    then Next(Next),
    ask Take(Take),
});
holds!(Next { owner, at } cards { taken });
holds!(Take { owner, at } cards { taken });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Hunter", "Throne Room", "Overlord", "Nobles", "Village"];

    fn ready(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    fn takes(g: &mut Game, cards: &[CardId]) {
        for &c in cards {
            g.step(card(c));
        }
    }

    /// One of each type to the hand, the rest discarded; the card below stays.
    #[test]
    fn takes_one_of_each_type() {
        let mut g = ready(&[id::HUNTER], &[id::VILLAGE, id::GOLD, id::DUCHY, id::SILVER], &[]);
        g.play(id::HUNTER);
        assert_eq!(g.actions(), 1);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0))), (3, 0, 1));
        assert_eq!(g.count(Loc::Hand(P0), id::DUCHY), 1);
    }

    /// Two Treasures: the player takes one, and the other goes to the discard pile with the Curse.
    #[test]
    fn a_choice_within_a_type() {
        let mut g = ready(&[id::HUNTER], &[id::COPPER, id::GOLD, id::CURSE], &[]);
        g.play(id::HUNTER);
        g.refused(Choice::Stop);
        g.refused(card(id::CURSE));
        takes(&mut g, &[id::GOLD]);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Discard(P0))), (1, 1, 2));
        assert_eq!(g.seen(P1, Loc::Discard(P0), id::COPPER), 1);
    }

    /// A card of two types is taken once: Nobles as the Action leaves no Victory card, and two
    /// Nobles give both.
    #[test]
    fn a_card_of_two_types_counts_once() {
        let mut g = ready(&[id::HUNTER], &[id::NOBLES, id::CURSE, id::CURSE], &[]);
        g.play(id::HUNTER);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (1, 2));
        let mut g = ready(&[id::HUNTER], &[id::NOBLES, id::NOBLES, id::CURSE], &[]);
        g.play(id::HUNTER);
        assert_eq!((g.count(Loc::Hand(P0), id::NOBLES), g.size(Loc::Discard(P0))), (2, 1));
        let mut g = ready(&[id::HUNTER], &[id::NOBLES, id::VILLAGE, id::ESTATE], &[]);
        g.play(id::HUNTER);
        takes(&mut g, &[id::VILLAGE]);
        takes(&mut g, &[id::ESTATE]);
        assert_eq!((g.count(Loc::Hand(P0), id::VILLAGE), g.count(Loc::Discard(P0), id::NOBLES)), (1, 1));
    }

    /// A short deck is topped up by a shuffle; an empty one reveals nothing.
    #[test]
    fn with_a_short_deck() {
        let mut g = ready(&[id::HUNTER], &[id::GOLD], &[id::CURSE, id::CURSE, id::CURSE]);
        g.play(id::HUNTER);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0))), (1, 2, 1));
        let mut g = ready(&[id::HUNTER], &[], &[]);
        g.play(id::HUNTER);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (1, 0));
    }

    #[test]
    fn under_cards_that_play_it() {
        let top = [id::GOLD, id::CURSE, id::CURSE, id::SILVER, id::CURSE, id::CURSE];
        let mut g = ready(&[id::THRONE_ROOM, id::HUNTER], &top, &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::HUNTER));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)), g.actions()), (2, 4, 2));
        let mut g = ready(&[id::OVERLORD], &[id::GOLD, id::CURSE, id::CURSE], &[]);
        g.play(id::OVERLORD);
        g.step(card(id::HUNTER));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1, 1));
    }

    /// The two left are discarded at once: chance picks the one on top, whatever their order on
    /// the deck.
    #[test]
    fn chance_picks_the_top_of_the_rest() {
        for top in [[id::CURSE, id::COPPER, id::GOLD], [id::COPPER, id::CURSE, id::GOLD]] {
            let mut tops = std::collections::BTreeSet::new();
            for seed in 0..40 {
                let mut g = Game::with(&PILES, Rules::default(), seed);
                g.arrange(P0, &[id::HUNTER], &top, &[], &[]);
                g.action_phase();
                g.play(id::HUNTER);
                takes(&mut g, &[id::GOLD]);
                assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Discard(P0))), (1, 2));
                tops.insert(g.top_of_discard(P0).expect("two discarded").name());
            }
            assert_eq!(tops.len(), 2, "{tops:?}");
        }
    }

    /// The other player sees the cards revealed, wherever they were taken from.
    #[test]
    fn the_cards_below_are_hidden() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::HUNTER], &[id::COPPER, id::CURSE, id::CURSE, x, y], &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::HUNTER]));
    }
}
