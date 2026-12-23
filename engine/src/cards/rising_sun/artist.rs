//! One more Action; then a card for each card name the player has in play exactly once
//! (`docs/rules/cards/rising_sun.md`, Artist).

use core::cell::Cell;

use crate::card::prelude::*;

pub(crate) struct Artist;

impl Behavior for Artist {
    const ID: CardId = id::ARTIST;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// The names are counted once, as the play starts: an Action added draws nothing into play.
fn play(h: Hook<'_, Artist>, me: Me) {
    let s = h.state();
    let at = Loc::InPlay(me.owner());
    let singles = Cell::new(0);
    s.any(at, &|k| {
        singles.set(singles.get() + u8::from(s.count(at, k) == 1));
        false
    });
    let mut p = h.plan();
    p.add_actions(1);
    if singles.get() > 0 {
        p.draw(me.owner(), singles.get());
    }
}

frames!(Artist => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 8] =
        ["Artist", "Throne Room", "Village", "Royal Carriage", "Caravan", "Overlord", "Possession", "Gardens"];
    const DECK: [CardId; 16] = [id::COPPER; 16];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    fn hand(g: &Game) -> u16 {
        g.size(Loc::Hand(P0))
    }

    #[test]
    fn counts_the_names_in_play_exactly_once() {
        let mut g = ready(&[id::ARTIST]);
        g.play(id::ARTIST);
        assert_eq!((hand(&g), g.actions()), (1, 1), "the Artist itself");

        let mut g = ready(&[id::VILLAGE, id::VILLAGE, id::ARTIST]);
        g.play(id::VILLAGE);
        g.play(id::VILLAGE);
        let before = hand(&g);
        g.play(id::ARTIST);
        assert_eq!((hand(&g), g.actions()), (before - 1 + 1, 3), "two Villages count nothing");

        let mut g = ready(&[id::ARTIST, id::ARTIST]);
        g.play(id::ARTIST);
        g.play(id::ARTIST);
        assert_eq!(hand(&g), 1, "two Artists count nothing");
    }

    #[test]
    fn a_duration_from_a_turn_before_counts() {
        let mut g = ready(&[id::CARAVAN]);
        g.play(id::CARAVAN);
        g.next_turn();
        g.next_turn();
        g.arrange(P0, &[id::ARTIST], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::ARTIST);
        assert_eq!(hand(&g), 2);
    }

    #[test]
    fn under_throne_room_and_royal_carriage() {
        let mut g = ready(&[id::THRONE_ROOM, id::ARTIST]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::ARTIST));
        assert_eq!((hand(&g), g.actions()), (4, 2));

        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::ARTIST], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::ARTIST);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(hand(&g), 1 + 2, "the Carriage is called into play and counts");
    }

    #[test]
    fn with_no_cards_to_draw_and_in_a_possessed_turn() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::ARTIST], &[], &[], &[]);
        g.action_phase();
        g.play(id::ARTIST);
        assert_eq!((hand(&g), g.actions()), (0, 1));

        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &DECK, &[], &[]);
        g.arrange(P1, &[id::ARTIST], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::ARTIST);
        assert_eq!(g.size(Loc::Hand(P1)), 1);
    }

    #[test]
    fn the_cards_it_draws_are_hidden() {
        alike(P1, drawing(&PILES, id::ARTIST, 1), 1, playing(&[id::ARTIST]));
        unseen(P1, holding(&PILES, id::ARTIST, 1), &[card(id::ARTIST)]);
    }
}
