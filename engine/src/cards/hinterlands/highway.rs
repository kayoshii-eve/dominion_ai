//! A card and an Action; for the rest of the turn every card costs a coin less, never below 0
//! (Hinterlands-2022 p.5). Each play counts, not each copy in play.

use crate::card::prelude::*;

pub(crate) struct Highway;

impl Behavior for Highway {
    const ID: CardId = id::HIGHWAY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Highway>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.lower_costs(1);
}

frames!(Highway => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 8] = [
        "Highway",
        "Throne Room",
        "Village",
        "Overlord",
        "Royal Carriage",
        "Band of Misfits",
        "Develop",
        "Wheelwright",
    ];
    const DECK: [CardId; 8] = [id::COPPER; 8];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    fn cost(g: &Game, c: CardId) -> u8 {
        g.s.cost_of(g.slot(c)).coins
    }

    /// Every card costs a coin less, in the Supply and in hand, and a Copper stays at 0. With
    /// Develop, a trashed Copper gains an Estate, which then costs one more (p.5).
    #[test]
    fn lowers_every_cost_for_the_turn() {
        let mut g = ready(&[id::HIGHWAY, id::DEVELOP, id::COPPER]);
        g.play(id::HIGHWAY);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (3, 1));
        assert_eq!([id::PROVINCE, id::ESTATE, id::COPPER].map(|c| cost(&g, c)), [7, 1, 0]);
        g.play(id::DEVELOP);
        g.step(card(id::COPPER));
        g.step(card(id::ESTATE));
        assert_eq!(g.count(Loc::DeckTop(P0, 1), id::ESTATE), 1);
        g.next_turn();
        assert_eq!(cost(&g, id::PROVINCE), 8, "gone with the turn");
    }

    #[test]
    fn each_play_counts() {
        let mut g = ready(&[id::THRONE_ROOM, id::HIGHWAY]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::HIGHWAY));
        assert_eq!((cost(&g, id::PROVINCE), g.actions()), (6, 2));

        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::HIGHWAY], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::HIGHWAY);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(cost(&g, id::PROVINCE), 6);

        let mut g = ready(&[id::OVERLORD]);
        g.play(id::OVERLORD);
        g.step(card(id::HIGHWAY));
        assert_eq!(cost(&g, id::PROVINCE), 7);
    }

    /// With Highway in the kingdom Inheritance can take a card above 4 coins, so setup's bounds
    /// count it; the Estate then lowers costs too.
    #[test]
    fn an_estate_plays_it_under_inheritance() {
        let mut g = Game::traits(&PILES, &["Inheritance", "Cheap"], &[("Cheap", "Highway")]);
        g.ask_everything();
        let k = g.slot(id::HIGHWAY);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        assert_eq!(cost(&g, id::PROVINCE), 7);
    }

    #[test]
    fn with_nothing_to_draw_and_in_a_possessed_turn() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::HIGHWAY], &[], &[], &[]);
        g.action_phase();
        g.play(id::HIGHWAY);
        assert_eq!((g.size(Loc::Hand(P0)), cost(&g, id::DUCHY)), (0, 4));

        let mut g = Game::new(&["Highway", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &DECK, &[], &[]);
        g.arrange(P1, &[id::HIGHWAY], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(cost(&g, id::PROVINCE), 8);
        g.play(id::HIGHWAY);
        assert_eq!(cost(&g, id::PROVINCE), 7);
    }

    #[test]
    fn the_card_drawn_is_hidden_from_the_other_player() {
        alike(P1, drawing(&PILES, id::HIGHWAY, 1), 1, playing(&[id::HIGHWAY, id::COPPER]));
    }
}
