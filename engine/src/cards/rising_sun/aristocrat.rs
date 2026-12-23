//! One of four effects by the number of Aristocrats the player has in play
//! (`docs/rules/cards/rising_sun.md`, Aristocrat).

use crate::card::prelude::*;

pub(crate) struct Aristocrat;

impl Behavior for Aristocrat {
    const ID: CardId = id::ARISTOCRAT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// A card played where it lies is not in play, so it counts nothing of its own.
fn play(h: Hook<'_, Aristocrat>, me: Me) {
    let n = h.state().count(Loc::InPlay(me.owner()), me.card());
    let mut p = h.plan();
    match n {
        1 | 5 => {
            p.add_actions(3);
        }
        2 | 6 => {
            p.draw(me.owner(), 3);
        }
        3 | 7 => {
            p.add_coins(3);
        }
        4 | 8 => {
            p.add_buys(3);
        }
        _ => {}
    }
}

frames!(Aristocrat => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::{Counter, Step};

    const PILES: [&str; 6] = ["Aristocrat", "Throne Room", "Village", "Overlord", "Royal Carriage", "Band of Misfits"];
    const DECK: [CardId; 12] = [id::COPPER; 12];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    /// Actions, cards in hand, coins, Buys.
    fn state(g: &Game) -> (u8, u16, u16, u8) {
        (g.actions(), g.size(Loc::Hand(P0)), g.coins(), g.buys())
    }

    #[test]
    fn the_effect_follows_the_number_in_play() {
        let mut g = ready(&[id::ARISTOCRAT; 9]);
        g.run_steps(&[Step::Counter(Counter::Actions(9))]);
        let mut after = Vec::new();
        for _ in 0..9 {
            g.play(id::ARISTOCRAT);
            after.push(state(&g));
        }
        let first = [(12, 8, 0, 1), (11, 10, 0, 1), (10, 9, 3, 1), (9, 8, 3, 4), (11, 7, 3, 4)];
        assert_eq!(after[..5], first);
        // 6 to 8 give what 2 to 4 gave; 9 gives nothing.
        assert_eq!(after[5..], [(10, 9, 3, 4), (9, 8, 6, 4), (8, 7, 6, 7), (7, 6, 6, 7)]);
    }

    #[test]
    fn under_throne_room_the_same_number_twice() {
        let mut g = ready(&[id::THRONE_ROOM, id::ARISTOCRAT]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::ARISTOCRAT));
        assert_eq!(g.actions(), 6);
    }

    #[test]
    fn replayed_by_royal_carriage() {
        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::ARISTOCRAT], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::ARISTOCRAT);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(g.actions(), 6);
    }

    /// A card played where it lies counts only the Aristocrats in play.
    #[test]
    fn from_the_supply_it_counts_the_cards_in_play() {
        for by in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[by]);
            g.play(by);
            g.step(card(id::ARISTOCRAT));
            assert_eq!(state(&g), (0, 0, 0, 1), "{}", by.name());
        }
        let mut g = ready(&[id::ARISTOCRAT, id::OVERLORD]);
        g.play(id::ARISTOCRAT);
        g.play(id::OVERLORD);
        g.step(card(id::ARISTOCRAT));
        assert_eq!(state(&g), (5, 0, 0, 1), "the one in play counts for the second play too");
    }

    #[test]
    fn as_an_estate_and_as_the_mouse_s_card() {
        let mut g = Game::traits(&PILES, &["Inheritance"], &[]);
        let k = g.slot(id::ARISTOCRAT);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::ARISTOCRAT, id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::ARISTOCRAT);
        g.play(id::ESTATE);
        assert_eq!(g.actions(), 5, "the Estate is no Aristocrat in play");

        let mut g = Game::mouse(&["Village"], "Aristocrat", Rules::default(), 17);
        g.arrange(P0, &[id::VILLAGE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!(state(&g), (0, 0, 0, 1), "the card set aside is not in play");
    }

    #[test]
    fn with_an_empty_deck_it_draws_from_the_discard_pile() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::ARISTOCRAT; 2], &[id::COPPER], &[], &[id::GOLD, id::SILVER]);
        g.action_phase();
        g.play(id::ARISTOCRAT);
        g.play(id::ARISTOCRAT);
        assert_eq!(g.size(Loc::Hand(P0)), 3);
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Aristocrat", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &DECK, &[], &[]);
        g.arrange(P1, &[id::ARISTOCRAT], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::ARISTOCRAT);
        assert_eq!(g.actions(), 3);
    }

    #[test]
    fn the_cards_it_draws_are_hidden() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![y; 3];
            top.extend([id::COPPER; 12]);
            g.arrange(P0, &[id::ARISTOCRAT, id::ARISTOCRAT, x, x, x], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::ARISTOCRAT]));

        let held = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![y; 3];
            top.extend([id::COPPER; 12]);
            top.push(y);
            g.arrange(P0, &[id::ARISTOCRAT, id::ARISTOCRAT, x, x, x, x], &top, &[], &[]);
            g.action_phase();
        });
        unseen(P1, held, &[card(id::ARISTOCRAT), card(id::ARISTOCRAT)]);
    }
}
