//! A card and an Action, then a look at the top four: any are discarded together and the rest go
//! back in the player's order (Hinterlands-2022 p.3). A shorter deck is topped up by a shuffle,
//! and with fewer cards in all the effect uses those there are. What is discarded is known by its
//! number and the top card (Q-0009).

use crate::card::prelude::*;

pub(crate) struct Cartographer;

impl Behavior for Cartographer {
    const ID: CardId = id::CARTOGRAPHER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Cartographer>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.look_top(me.owner(), 4);
    p.pick(DiscardLooked { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardLooked {
    owner: Player,
}

impl Selects<Cartographer> for DiscardLooked {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let looked = s.size(Loc::DeckTop(self.owner, 4)) as u8;
        SetSpec { from: Loc::DeckTop(self.owner, 4), min: 0, max: looked }
    }

    fn take(self, h: Hook<'_, Cartographer>, sel: Selection) -> Spent {
        let looked = h.state().size(Loc::DeckTop(self.owner, 4)) as u8;
        let kept = looked.saturating_sub(sel.len());
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        p.then(Arrange { owner: self.owner, at: 0, kept });
        spent
    }
}

/// Fixes the kept cards from the top down: position `at` next, among positions `at..kept`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Arrange {
    owner: Player,
    at: u8,
    kept: u8,
}

impl Then<Cartographer> for Arrange {
    fn resume(self, h: Hook<'_, Cartographer>) {
        if self.at + 1 < self.kept {
            h.plan().ask(Place { owner: self.owner, at: self.at, kept: self.kept });
        }
    }
}

/// Which kind goes at position `at`. One kind left gives one choice, which the engine takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Place {
    owner: Player,
    at: u8,
    kept: u8,
}

impl Decide<Cartographer> for Place {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::DeckTop(self.owner, self.kept))
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        (self.at..self.kept).any(|i| s.known_top(self.owner, i) == Some(card))
    }

    fn resume(self, h: Hook<'_, Cartographer>, card: Slot) {
        let mut p = h.plan();
        p.place_known(self.owner, card, self.at, self.kept);
        p.then(Arrange { owner: self.owner, at: self.at + 1, kept: self.kept });
    }
}

frames!(Cartographer => enum Frame {
    pick DiscardLooked(DiscardLooked),
    then Arrange(Arrange),
    ask Place(Place),
});
holds!(DiscardLooked { owner });
holds!(Arrange { owner, at, kept });
holds!(Place { owner, at, kept });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 6] =
        ["Cartographer", "Throne Room", "Village", "Overlord", "Royal Carriage", "Band of Misfits"];
    const TOP: [CardId; 6] = [id::COPPER, id::ESTATE, id::CURSE, id::SILVER, id::GOLD, id::DUCHY];

    fn ready(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    /// Discards `cards`, named in the order of their kinds, then orders the rest as offered.
    fn discard(g: &mut Game, cards: &[CardId]) {
        for &c in cards {
            g.step(card(c));
        }
        while g.asks().is_some_and(|(_, a, _)| a == Asker::Card(id::CARTOGRAPHER)) {
            let legal = g.legal();
            g.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
        }
    }

    /// The four cards under the first one, in the order of their kinds.
    const ALL: [CardId; 4] = [id::SILVER, id::GOLD, id::ESTATE, id::CURSE];

    fn top(g: &Game, n: u8) -> Vec<CardId> {
        (0..n).filter_map(|i| g.s.known_top(P0, i)).map(|k| g.s.id(k)).collect()
    }

    #[test]
    fn discards_any_and_orders_the_rest() {
        let mut g = ready(&[id::CARTOGRAPHER], &TOP, &[]);
        g.play(id::CARTOGRAPHER);
        assert_eq!((g.count(Loc::Hand(P0), id::COPPER), g.actions()), (1, 1));
        g.step(card(id::CURSE));
        assert_eq!(g.count(Loc::Discard(P0), id::CURSE), 1);
        g.step(card(id::GOLD));
        g.step(card(id::ESTATE));
        assert_eq!(top(&g, 3), [id::GOLD, id::ESTATE, id::SILVER]);
    }

    /// Two cards looked at through a reshuffle of the discard pile; none at all asks nothing.
    #[test]
    fn with_a_short_deck() {
        let mut g = ready(&[id::CARTOGRAPHER], &[id::COPPER, id::ESTATE], &[id::GOLD]);
        g.play(id::CARTOGRAPHER);
        assert_eq!(g.size(Loc::DeckTop(P0, 4)), 2);

        let mut g = ready(&[id::CARTOGRAPHER], &[id::COPPER], &[]);
        g.play(id::CARTOGRAPHER);
        assert!(g.past_actions() || g.asks().is_some_and(|(_, a, _)| a != Asker::Card(id::CARTOGRAPHER)));
    }

    /// After a reshuffle P0 knows of the deck only what it looks at.
    #[test]
    fn looks_at_four_cards() {
        let mut g = ready(&[id::CARTOGRAPHER], &[id::COPPER], &TOP[1..]);
        g.play(id::CARTOGRAPHER);
        assert_eq!(top(&g, 5).len(), 4);
    }

    #[test]
    fn under_cards_that_play_it() {
        let mut g = ready(&[id::THRONE_ROOM, id::CARTOGRAPHER], &TOP, &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::CARTOGRAPHER));
        discard(&mut g, &[]);
        discard(&mut g, &[]);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)), g.actions()), (2, 0, 2));

        let mut g = ready(&[id::OVERLORD], &TOP, &[]);
        g.play(id::OVERLORD);
        g.step(card(id::CARTOGRAPHER));
        discard(&mut g, &ALL);
        assert_eq!((g.size(Loc::Discard(P0)), g.actions()), (4, 1));

        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::CARTOGRAPHER], &TOP, &[], &[]);
        g.action_phase();
        g.play(id::CARTOGRAPHER);
        discard(&mut g, &ALL);
        g.step(card(id::ROYAL_CARRIAGE));
        discard(&mut g, &[]);
        assert_eq!(g.actions(), 2);
    }

    #[test]
    fn with_cheap_under_band_of_misfits_and_an_estate() {
        let mut g = Game::traits(&PILES, &["Inheritance", "Cheap"], &[("Cheap", "Cartographer")]);
        let k = g.slot(id::CARTOGRAPHER);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::BAND_OF_MISFITS, id::ESTATE], &TOP, &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        discard(&mut g, &ALL);
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::CARTOGRAPHER));
        assert_eq!(g.size(Loc::Hand(P0)), 2);
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Cartographer", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::CARTOGRAPHER], &TOP, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::CARTOGRAPHER);
        discard(&mut g, &[id::CURSE]);
        assert_eq!(g.count(Loc::Discard(P1), id::CURSE), 1);
    }

    /// The looked-at cards, the one drawn and the order they go back in are P0's alone.
    #[test]
    fn the_cards_looked_at_and_their_order_are_hidden() {
        for reverse in [false, true] {
            let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
                let mut top = vec![id::COPPER, x, y, id::ESTATE, id::ESTATE];
                top.extend([id::COPPER; 5]);
                top.extend([y, x]);
                g.arrange(P0, &[id::CARTOGRAPHER, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &top, &[], &[]);
                g.action_phase();
            });
            let mut play = playing(&[id::CARTOGRAPHER]);
            alike(P1, w, 1, |g| match g.asks() {
                Some((_, Asker::Card(id::CARTOGRAPHER), 0)) => Choice::Stop,
                Some((_, Asker::Card(id::CARTOGRAPHER), _)) if reverse => *g.legal().last().expect("a kind"),
                Some((_, Asker::Card(id::CARTOGRAPHER), _)) => g.legal()[0],
                _ => play(g),
            });
        }
    }

    #[test]
    fn discards_all_of_a_look_of_three() {
        let mut g = ready(&[id::CARTOGRAPHER], &TOP[..4], &[]);
        g.play(id::CARTOGRAPHER);
        discard(&mut g, &[id::SILVER, id::ESTATE, id::CURSE]);
        assert_eq!((g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0))), (3, 0));
    }

    /// The other player knew the top cards in place: a kept order and two changed ones look alike.
    #[test]
    fn the_order_of_cards_the_other_player_knew_is_hidden() {
        let seen = [[id::SILVER, id::GOLD], [id::GOLD, id::SILVER], [id::ESTATE, id::SILVER]].map(|first| {
            let mut g = ready(&[id::CARTOGRAPHER], &[id::COPPER, id::SILVER, id::GOLD, id::ESTATE, id::CURSE], &[]);
            g.show_top(P0, 5);
            g.play(id::CARTOGRAPHER);
            g.step(Choice::Stop);
            for c in first {
                g.step(card(c));
            }
            discard(&mut g, &[]);
            assert_eq!(top(&g, 2), first);
            g.s.observe(P1)
        });
        assert!(seen[0] == seen[1] && seen[1] == seen[2], "the order shows");
    }
}
