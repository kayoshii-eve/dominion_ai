//! The top five cards are looked at, up to two of them are trashed together, and the rest go back
//! in the player's order.

use crate::card::prelude::*;

pub(crate) struct Sentinel;

impl Behavior for Sentinel {
    const ID: CardId = id::SENTINEL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Sentinel>, me: Me) {
    let mut p = h.plan();
    p.look_top(me.owner(), 5);
    p.pick(TrashLooked { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashLooked {
    owner: Player,
}

impl Selects<Sentinel> for TrashLooked {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let looked = s.size(Loc::DeckTop(self.owner, 5)) as u8;
        SetSpec { from: Loc::DeckTop(self.owner, 5), min: 0, max: looked.min(2) }
    }

    fn take(self, h: Hook<'_, Sentinel>, sel: Selection) -> Spent {
        let looked = h.state().size(Loc::DeckTop(self.owner, 5)) as u8;
        let kept = looked.saturating_sub(sel.len());
        let mut p = h.plan();
        let spent = p.trash_selected(sel);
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

impl Then<Sentinel> for Arrange {
    fn resume(self, h: Hook<'_, Sentinel>) {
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

impl Decide<Sentinel> for Place {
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

    fn resume(self, h: Hook<'_, Sentinel>, card: Slot) {
        let mut p = h.plan();
        p.place_known(self.owner, card, self.at, self.kept);
        p.then(Arrange { owner: self.owner, at: self.at + 1, kept: self.kept });
    }
}

frames!(Sentinel => enum Frame {
    pick TrashLooked(TrashLooked),
    then Arrange(Arrange),
    ask Place(Place),
});
holds!(TrashLooked { owner });
holds!(Arrange { owner, at, kept });
holds!(Place { owner, at, kept });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Sentinel", "Throne Room", "Overlord", "Band of Misfits", "Village", "Rats"];
    const TOP: [CardId; 6] = [id::COPPER, id::ESTATE, id::CURSE, id::SILVER, id::GOLD, id::DUCHY];

    fn ready(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    /// Trashes `cards`, named in the order of their kinds, then orders the rest as offered.
    fn trash(g: &mut Game, cards: &[CardId]) {
        for &c in cards {
            g.step(card(c));
        }
        while g.asks().is_some_and(|(_, a, _)| a == Asker::Card(id::SENTINEL)) {
            let legal = g.legal();
            g.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
        }
    }

    fn top(g: &Game, n: u8) -> Vec<CardId> {
        (0..n).filter_map(|i| g.s.known_top(P0, i)).map(|k| g.s.id(k)).collect()
    }

    /// Five are looked at, two at most are trashed, and the other three go back.
    #[test]
    fn trashes_up_to_two_and_orders_the_rest() {
        let mut g = ready(&[id::SENTINEL], &TOP, &[]);
        g.play(id::SENTINEL);
        assert_eq!(g.size(Loc::DeckTop(P0, 5)), 5);
        let trashed = |g: &Game| (g.count(Loc::Trash, id::ESTATE), g.count(Loc::Trash, id::CURSE));
        let (estates, curses) = trashed(&g);
        g.step(card(id::ESTATE));
        g.step(card(id::CURSE));
        assert_eq!(trashed(&g), (estates + 1, curses + 1));
        g.step(card(id::GOLD));
        g.step(card(id::SILVER));
        assert_eq!(top(&g, 3), [id::GOLD, id::SILVER, id::COPPER]);
        assert_eq!(g.size(Loc::Deck(P0)), 4);
    }

    /// Trashing none is allowed, and a third card is not offered.
    #[test]
    fn may_trash_none() {
        let mut g = ready(&[id::SENTINEL], &TOP, &[]);
        g.play(id::SENTINEL);
        trash(&mut g, &[]);
        assert_eq!((g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (6, 0));
    }

    /// A trashed Rats draws from below the cards still looked at.
    #[test]
    fn a_trash_that_draws_takes_from_below() {
        let mut g = ready(&[id::SENTINEL], &[id::RATS, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::GOLD], &[]);
        g.play(id::SENTINEL);
        g.step(card(id::RATS));
        trash(&mut g, &[]);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Deck(P0))), (1, 4));
    }

    #[test]
    fn with_a_short_deck() {
        let mut g = ready(&[id::SENTINEL], &[id::COPPER], &[id::ESTATE, id::CURSE]);
        g.play(id::SENTINEL);
        assert_eq!(g.size(Loc::DeckTop(P0, 5)), 3);
        trash(&mut g, &[id::ESTATE, id::CURSE]);
        assert_eq!(g.size(Loc::Deck(P0)), 1);
        let mut g = ready(&[id::SENTINEL], &[], &[]);
        g.play(id::SENTINEL);
        assert!(g.asks().is_none_or(|(_, a, _)| a != Asker::Card(id::SENTINEL)));
    }

    #[test]
    fn under_cards_that_play_it() {
        let mut g = ready(&[id::THRONE_ROOM, id::SENTINEL], &TOP, &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SENTINEL));
        g.step(card(id::ESTATE));
        g.step(card(id::CURSE));
        trash(&mut g, &[]);
        assert_eq!(g.size(Loc::Deck(P0)), 4);
        for host in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[host], &TOP, &[]);
            g.play(host);
            g.step(card(id::SENTINEL));
            let estates = g.count(Loc::Trash, id::ESTATE);
            trash(&mut g, &[id::ESTATE]);
            assert_eq!(g.count(Loc::Trash, id::ESTATE), estates + 1, "{}", host.name());
        }
    }

    #[test]
    fn under_the_mouse_and_an_estate() {
        let mut g = Game::mouse(&["Village"], "Sentinel", Rules::default(), 17);
        g.arrange(P0, &[id::VILLAGE], &TOP, &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(Choice::Card(id::WAY_OF_THE_MOUSE));
        assert_eq!(g.size(Loc::DeckTop(P0, 5)), 5);
        let mut g = Game::traits(&["Sentinel"], &["Inheritance"], &[]);
        let k = g.slot(id::SENTINEL);
        g.run_steps(&[crate::turn::Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::ESTATE], &TOP, &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        let estates = g.count(Loc::Trash, id::ESTATE);
        trash(&mut g, &[id::ESTATE]);
        assert_eq!(g.count(Loc::Trash, id::ESTATE), estates + 1);
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Sentinel", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::SENTINEL], &TOP, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::SENTINEL);
        assert_eq!(g.actor(), Some(P0));
        trash(&mut g, &[id::CURSE]);
        assert_eq!(g.size(Loc::Deck(P1)), 5);
    }

    /// The cards looked at and their order are P0's alone.
    #[test]
    fn the_cards_looked_at_and_their_order_are_hidden() {
        for reverse in [false, true] {
            let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
                let mut top = vec![x, y, id::ESTATE, id::ESTATE, id::COPPER];
                top.extend([id::COPPER; 5]);
                top.extend([y, x]);
                g.arrange(P0, &[id::SENTINEL], &top, &[], &[]);
                g.action_phase();
            });
            let mut play = playing(&[id::SENTINEL]);
            alike(P1, w, 1, |g| match g.asks() {
                Some((_, Asker::Card(id::SENTINEL), 0)) => Choice::Stop,
                Some((_, Asker::Card(id::SENTINEL), _)) if reverse => *g.legal().last().expect("a kind"),
                Some((_, Asker::Card(id::SENTINEL), _)) => g.legal()[0],
                _ => play(g),
            });
        }
    }

    /// The other player saw the five top cards: after any order of the four kept, the one they
    /// started in too, those marks are gone.
    #[test]
    fn the_other_player_s_marks_go_whatever_the_order() {
        let top = [id::COPPER, id::ESTATE, id::CURSE, id::SILVER, id::GOLD, id::DUCHY];
        for order in [[id::COPPER, id::ESTATE, id::CURSE, id::SILVER], [id::GOLD, id::SILVER, id::CURSE, id::ESTATE]] {
            let mut g = Game::new(&PILES);
            g.arrange(P0, &[id::SENTINEL], &top, &[], &[]);
            g.show_top(P0, 5);
            g.action_phase();
            g.play(id::SENTINEL);
            g.step(Choice::Stop);
            for c in order {
                g.step(card(c));
            }
            let seen = g.s.observe(P1);
            for i in 0..5 {
                assert!(!matches!(seen.deck_position(P0, i), Some(crate::observe::Position::Known(_))), "{i}");
            }
        }
    }
}
