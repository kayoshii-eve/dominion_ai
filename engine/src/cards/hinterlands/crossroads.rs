//! The hand is revealed and a card is drawn for each Victory card in it; the first Crossroads of
//! the turn gives three Actions (Hinterlands-2022 p.4). The count is of plays of the kind, one
//! used by a Way included (Q-0191), so a second Throne Room play gives none.

use crate::card::prelude::*;

pub(crate) struct Crossroads;

impl Behavior for Crossroads {
    const ID: CardId = id::CROSSROADS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Crossroads>, me: Me) {
    let owner = me.owner();
    let s = h.state();
    let victories = s.count_of_type(Loc::Hand(owner), Types::VICTORY);
    // The current play is counted.
    let first = s.played_this_turn(me.card()) <= 1;
    let mut p = h.plan();
    p.reveal_hand(owner);
    p.draw(owner, victories);
    if first {
        p.add_actions(3);
    }
}

frames!(Crossroads => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 6] = ["Crossroads", "Throne Room", "Village", "Overlord", "Royal Carriage", "Band of Misfits"];
    const DECK: [CardId; 14] = [id::COPPER; 14];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    /// A card a Victory card in hand; three Actions the first time only.
    #[test]
    fn draws_by_victory_cards_and_gives_actions_once() {
        let mut g = ready(&[id::CROSSROADS, id::CROSSROADS, id::ESTATE, id::DUCHY, id::CURSE]);
        g.play(id::CROSSROADS);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (6, 3));
        g.play(id::CROSSROADS);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (7, 2));
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::CURSE), 1, "the hand was revealed");

        let mut g = ready(&[id::CROSSROADS, id::COPPER]);
        g.play(id::CROSSROADS);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1, 3));
    }

    /// An empty deck takes the discard pile; with neither, nothing is drawn.
    #[test]
    fn draws_through_a_reshuffle_or_not_at_all() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::CROSSROADS, id::ESTATE, id::DUCHY], &[id::COPPER], &[], &[id::GOLD]);
        g.action_phase();
        g.play(id::CROSSROADS);
        assert_eq!((g.count(Loc::Hand(P0), id::COPPER), g.count(Loc::Hand(P0), id::GOLD)), (1, 1));

        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::CROSSROADS, id::ESTATE], &[], &[], &[]);
        g.action_phase();
        g.play(id::CROSSROADS);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1, 3));
    }

    /// Throne Room and Royal Carriage draw twice and give the Actions once.
    #[test]
    fn a_second_play_gives_no_actions() {
        let mut g = ready(&[id::THRONE_ROOM, id::CROSSROADS, id::ESTATE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::CROSSROADS));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (3, 3));

        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::CROSSROADS, id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::CROSSROADS);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (3, 3));
    }

    /// Played from the Supply by a Command, it is the turn's first Crossroads.
    #[test]
    fn a_command_play_counts() {
        for command in [id::OVERLORD, id::BAND_OF_MISFITS] {
            let mut g = ready(&[command, id::CROSSROADS, id::ESTATE]);
            g.play(command);
            g.step(card(id::CROSSROADS));
            assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (3, 3), "{}", command.name());
            g.play(id::CROSSROADS);
            assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (3, 2), "{}", command.name());
        }
    }

    /// Q-0191: a Crossroads used by the Way counts; the Way's Crossroads is a play of it.
    #[test]
    fn with_way_of_the_mouse() {
        let mut g = Game::mouse(&["Crossroads"], "Village", Rules::default(), 17);
        g.arrange(P0, &[id::CROSSROADS, id::CROSSROADS], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::CROSSROADS);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!(g.actions(), 2);
        g.play(id::CROSSROADS);
        g.step(Choice::Stop);
        assert_eq!(g.actions(), 1);

        let mut g = Game::mouse(&["Village"], "Crossroads", Rules::default(), 17);
        g.arrange(P0, &[id::VILLAGE, id::VILLAGE, id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (3, 3));
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (3, 2));
    }

    /// The Estate that plays it is a Victory card, and so are the Estates held.
    #[test]
    fn an_estate_plays_it_under_inheritance() {
        let mut g = Game::traits(&PILES, &["Inheritance"], &[]);
        g.ask_everything();
        let k = g.slot(id::CROSSROADS);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::ESTATE, id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (2, 3));
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Crossroads", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &DECK, &[], &[]);
        g.arrange(P1, &[id::CROSSROADS, id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::CROSSROADS);
        assert_eq!((g.size(Loc::Hand(P1)), g.actions()), (2, 3));
    }

    /// The hand is shown; the cards drawn after it are P0's alone.
    #[test]
    fn the_cards_drawn_are_hidden_from_the_other_player() {
        // Neither card can be played, and the Copper is what shows on top of the discard pile.
        let w = worlds(&PILES, id::CURSE, id::ESTATE, |g, x, y| {
            let mut top = vec![x];
            top.extend([id::COPPER; 10]);
            top.push(y);
            g.arrange(P0, &[id::CROSSROADS, id::PROVINCE, id::COPPER], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::CROSSROADS]));
    }

    #[test]
    fn draws_one_for_each_of_five_victory_cards() {
        let mut g = Game::new(&["Crossroads"]);
        let hand = [id::CROSSROADS, id::ESTATE, id::ESTATE, id::ESTATE, id::DUCHY, id::PROVINCE];
        g.arrange(P0, &hand, &[id::COPPER; 7], &[], &[]);
        g.action_phase();
        g.play(id::CROSSROADS);
        assert_eq!(g.size(Loc::Hand(P0)), 10);
    }
}
