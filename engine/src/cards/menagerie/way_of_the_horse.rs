//! A Way. Two cards and an Action, and the played card goes back to its pile (Menagerie rulebook
//! p.13). A card with no pile, or one not in play as this play left it (a card played where it
//! lies, a second play after it went back), stays where it is and the rest still happens.

use crate::card::prelude::*;

pub(crate) struct WayOfTheHorse;

impl Behavior for WayOfTheHorse {
    const ID: CardId = id::WAY_OF_THE_HORSE;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheHorse>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.add_actions(1);
    p.to_pile(me);
}

frames!(WayOfTheHorse => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::{Kingdom, SetupError};

    const WAY: Choice = Choice::Card(id::WAY_OF_THE_HORSE);
    const PILES: [&str; 6] = ["Smithy", "Throne Room", "Royal Carriage", "Band of Misfits", "Overlord", "Village"];
    const DECK: [CardId; 8] = [id::COPPER; 8];

    fn game(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::traits(piles, &["Way of the Horse"], &[]);
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    /// The cards of `c` in its pile and in P0's play area.
    fn at(g: &Game, c: CardId) -> (u8, u8) {
        (g.count(Loc::Supply, c), g.count(Loc::InPlay(P0), c))
    }

    #[test]
    fn draws_two_gives_an_action_and_returns_the_played_card() {
        let mut g = game(&PILES, &[id::SMITHY]);
        assert_eq!(at(&g, id::SMITHY), (9, 0));
        g.play(id::SMITHY);
        g.step(WAY);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), at(&g, id::SMITHY)), (2, 1, (10, 0)));
    }

    #[test]
    fn an_emptied_pile_takes_the_card_back() {
        let mut g = game(&PILES, &[id::SMITHY]);
        g.drain(id::SMITHY, 9);
        assert_eq!(g.s.empty_supply_piles(), 1);
        g.play(id::SMITHY);
        g.step(WAY);
        assert_eq!((g.s.empty_supply_piles(), at(&g, id::SMITHY)), (0, (1, 0)));
    }

    #[test]
    fn with_a_reshuffle_and_with_nothing_to_draw_the_card_still_goes_back() {
        let mut g = game(&PILES, &[id::SMITHY]);
        g.arrange(P0, &[id::SMITHY], &[id::GOLD], &[], &[id::ESTATE, id::ESTATE]);
        let pile = g.count(Loc::Supply, id::SMITHY);
        g.play(id::SMITHY);
        g.step(WAY);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (1, 2, 1));
        assert_eq!(at(&g, id::SMITHY), (pile + 1, 0));

        let mut g = game(&PILES, &[id::SMITHY]);
        g.arrange(P0, &[id::SMITHY], &[], &[], &[]);
        let pile = g.count(Loc::Supply, id::SMITHY);
        g.play(id::SMITHY);
        g.step(WAY);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), at(&g, id::SMITHY)), (0, 1, (pile + 1, 0)));
    }

    /// The second play of a card that went back returns nothing, though a copy of it is in play,
    /// and still draws.
    #[test]
    fn under_throne_room_the_card_goes_back_once() {
        let mut g = game(&PILES, &[id::SMITHY, id::THRONE_ROOM, id::SMITHY]);
        g.set_actions(2);
        g.play(id::SMITHY);
        g.step(Choice::Stop);
        let pile = g.count(Loc::Supply, id::SMITHY);
        g.play(id::THRONE_ROOM);
        g.step(Choice::Stop);
        g.step(card(id::SMITHY));
        g.step(WAY);
        g.step(WAY);
        assert_eq!((at(&g, id::SMITHY), g.actions()), ((pile + 1, 1), 2));
    }

    #[test]
    fn royal_carriage_is_not_offered_after_the_card_went_back() {
        let mut g = game(&PILES, &[id::SMITHY]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::SMITHY);
        g.step(WAY);
        assert!(!g.legal().contains(&card(id::ROYAL_CARRIAGE)), "{:?}", g.legal());
        assert_eq!(g.count(Loc::Tavern(P0), id::ROYAL_CARRIAGE), 1);
    }

    /// The card a Band of Misfits or an Overlord plays stays where it lies; the Way of their own
    /// play returns them.
    #[test]
    fn a_card_played_where_it_lies_is_not_returned_and_a_command_card_is() {
        for by in [id::BAND_OF_MISFITS, id::OVERLORD] {
            let mut g = game(&PILES, &[by]);
            let (pile, village) = (g.count(Loc::Supply, by), g.count(Loc::Supply, id::VILLAGE));
            g.play(by);
            g.step(Choice::Stop);
            g.step(card(id::VILLAGE));
            g.step(WAY);
            assert_eq!((at(&g, by), g.count(Loc::Supply, id::VILLAGE)), ((pile, 1), village));
            assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (2, 1));

            let mut g = game(&PILES, &[by]);
            let pile = g.count(Loc::Supply, by);
            g.play(by);
            g.step(WAY);
            assert_eq!((at(&g, by), g.size(Loc::Hand(P0))), ((pile + 1, 0), 2));
        }
    }

    /// The Estate is the card played, and goes back to the Estate pile; the card under the token
    /// is offered no Way (Q-0128).
    #[test]
    fn an_inherited_estate_goes_back_to_the_estate_pile() {
        let mut g = Game::traits(&["Smithy"], &["Way of the Horse", "Inheritance"], &[]);
        g.arrange(P0, &[id::GOLD, id::GOLD, id::COPPER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        g.step(card(id::INHERITANCE));
        while g.turn().0 != P0 || g.turn().2 == 1 {
            g.next_turn();
        }
        g.arrange(P0, &[id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        let pile = g.count(Loc::Supply, id::ESTATE);
        g.play(id::ESTATE);
        g.step(WAY);
        assert_eq!((at(&g, id::ESTATE), g.size(Loc::Hand(P0))), ((pile + 1, 0), 2));
    }

    #[test]
    fn a_possessed_player_loses_the_card_to_the_pile() {
        let mut g = game(&["Smithy", "Possession"], &[id::POSSESSION]);
        g.arrange(P1, &[id::SMITHY], &DECK, &[], &[]);
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        let pile = g.count(Loc::Supply, id::SMITHY);
        g.play(id::SMITHY);
        g.step(WAY);
        assert_eq!((g.count(Loc::Supply, id::SMITHY), g.size(Loc::Hand(P1))), (pile + 1, 2));
        assert_eq!(g.count(Loc::PossessedTrash(P1), id::SMITHY), 0);
    }

    /// A card of a kind with no pile stays in play; the draw and the Action are had.
    #[test]
    fn a_card_with_no_pile_stays_where_it_is() {
        let mut g = game(&PILES, &[id::SMITHY]);
        g.unpile(id::SMITHY);
        g.play(id::SMITHY);
        g.step(WAY);
        assert_eq!((at(&g, id::SMITHY).1, g.size(Loc::Hand(P0)), g.actions()), (1, 2, 1));
    }

    /// A Duration card sent back by its only play sets up nothing.
    #[test]
    fn a_duration_that_goes_back_does_nothing_later() {
        let mut g = game(&["Caravan"], &[id::CARAVAN]);
        g.play(id::CARAVAN);
        g.step(WAY);
        assert_eq!((g.count(Loc::InPlay(P0), id::CARAVAN), g.pending()), (0, 0));
    }

    /// Both Ways that send a card back are refused where an earlier play's effect could be left
    /// behind; either half alone is accepted.
    #[test]
    fn setup_refuses_them_with_a_duration_and_a_card_that_plays_it_again() {
        for way in ["Way of the Horse", "Way of the Butterfly"] {
            for again in ["Throne Room", "Royal Carriage", "King's Court"] {
                let k = Kingdom::from_names(&["Caravan", again], &[way]);
                assert!(matches!(k, Err(SetupError::Way { .. })), "{way}, {again}: {k:?}");
                assert!(Kingdom::from_names(&["Smithy", again], &[way]).is_ok(), "{way}, {again}");
            }
            assert!(Kingdom::from_names(&["Caravan", "Smithy"], &[way]).is_ok(), "{way}");
        }
    }

    /// The two cards drawn are known to their owner only; the returned card both see.
    #[test]
    fn the_other_player_sees_the_return_and_nothing_drawn() {
        let [mut a, mut b] = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(x, y)| {
            let mut g = game(&["Smithy"], &[id::SMITHY]);
            g.arrange(P0, &[id::SMITHY], &[x, id::COPPER], &[y, id::COPPER], &[]);
            g.play(id::SMITHY);
            g
        });
        assert!(a.s.observe(P1) == b.s.observe(P1));
        a.step(WAY);
        b.step(WAY);
        assert!(a.s.observe(P0) != b.s.observe(P0), "the worlds differ");
        assert!(a.s.observe(P1) == b.s.observe(P1), "the other player told them apart");
    }
}
