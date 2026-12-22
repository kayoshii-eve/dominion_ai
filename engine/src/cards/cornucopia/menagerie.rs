//! An Action, the hand shown, then three cards when its names all differ and one when they do
//! not (CornucopiaGuilds-2024 p.7). An empty hand has no name twice.

use crate::card::prelude::*;

pub(crate) struct Menagerie;

impl Behavior for Menagerie {
    const ID: CardId = id::MENAGERIE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Menagerie>, me: Me) {
    let owner = me.owner();
    let s = h.state();
    let twice = s.any(Loc::Hand(owner), &|k| s.count(Loc::Hand(owner), k) > 1);
    let mut p = h.plan();
    p.add_actions(1);
    p.reveal_hand(owner);
    p.draw(owner, if twice { 1 } else { 3 });
}

frames!(Menagerie => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Menagerie", "Throne Room", "Royal Carriage", "Village"];
    const DECK: [CardId; 8] = [id::COPPER; 8];

    fn drawn(hand: &[CardId]) -> (u16, u8) {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[&[id::MENAGERIE], hand].concat(), &DECK, &[], &[]);
        g.action_phase();
        g.play(id::MENAGERIE);
        (g.size(Loc::Hand(P0)) - hand.len() as u16, g.actions())
    }

    /// CornucopiaGuilds-2024 p.7: three cards when the names all differ, one when they do not.
    #[test]
    fn three_cards_with_no_name_twice() {
        assert_eq!(drawn(&[id::COPPER, id::SILVER, id::ESTATE]), (3, 1));
        assert_eq!(drawn(&[id::COPPER, id::SILVER, id::COPPER]), (1, 1));
        assert_eq!(drawn(&[]), (3, 1));
    }

    #[test]
    fn shows_the_hand() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::MENAGERIE, id::GOLD, id::SILVER], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::MENAGERIE);
        assert_eq!((g.seen(P1, Loc::Hand(P0), id::GOLD), g.seen(P1, Loc::Hand(P0), id::SILVER)), (1, 1));
    }

    #[test]
    fn shuffles_in_the_middle_and_stops_with_no_cards() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::MENAGERIE], &[id::GOLD], &[], &[id::SILVER]);
        g.action_phase();
        g.play(id::MENAGERIE);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (2, 0));
    }

    /// The second time reads the hand as the first left it.
    #[test]
    fn under_throne_room_and_royal_carriage() {
        let top = [id::GOLD, id::SILVER, id::ESTATE, id::DUCHY];
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::THRONE_ROOM, id::MENAGERIE], &top, &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::MENAGERIE));
        assert_eq!(g.size(Loc::Hand(P0)), 4);

        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::MENAGERIE], &[id::COPPER, id::COPPER, id::COPPER, id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::MENAGERIE);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(g.size(Loc::Hand(P0)), 4);
    }

    #[test]
    fn played_where_it_is_not_in_play() {
        let plays = commanded(id::MENAGERIE, &[id::COPPER], &DECK);
        assert_eq!(plays.len(), 4);
        for (by, g) in plays {
            assert_eq!(g.size(Loc::Hand(P0)), 4, "{}", by.name());
        }
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = possessed(&PILES, &[id::MENAGERIE, id::GOLD], &DECK);
        g.play(id::MENAGERIE);
        assert_eq!(g.size(Loc::Hand(P1)), 4);
    }

    /// The hand is shown before the draw: what is drawn is its owner's to know.
    #[test]
    fn the_draw_is_hidden() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let top = [x, id::DUCHY, id::COPPER, y, id::COPPER, id::COPPER];
            g.arrange(P0, &[id::MENAGERIE, id::COPPER, id::ESTATE], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::MENAGERIE]));
    }
}
