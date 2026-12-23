//! Two Actions. Then the hand is shown, and one card is drawn for each Action card in it
//! (`docs/rules/cards/empires.md`, City Quarter). Its cost is Debt alone.

use crate::card::prelude::*;

pub(crate) struct CityQuarter;

impl Behavior for CityQuarter {
    const ID: CardId = id::CITY_QUARTER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// The Actions are counted before the first card is drawn, by the types the cards have now.
fn play(h: Hook<'_, CityQuarter>, me: Me) {
    let owner = me.owner();
    let actions = h.state().count_of(Loc::Hand(owner), Types::ACTION);
    let mut p = h.plan();
    p.add_actions(2);
    p.reveal_hand(owner);
    p.draw(owner, actions.min(u16::from(u8::MAX)) as u8);
}

frames!(CityQuarter => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["City Quarter", "Throne Room", "Royal Carriage", "Village", "Smithy", "Possession"];

    fn ready(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    /// Two Actions, and a card for each Action card held; a drawn Action adds none.
    #[test]
    fn draws_a_card_for_each_action_in_hand() {
        let hand = [id::CITY_QUARTER, id::VILLAGE, id::SMITHY, id::ESTATE, id::COPPER];
        let mut g = ready(&hand, &[id::VILLAGE, id::VILLAGE, id::VILLAGE], &[]);
        g.play(id::CITY_QUARTER);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::VILLAGE)), (2, 6, 3));
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::SMITHY), 1, "the hand was shown");
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::VILLAGE), 1, "what it drew was not");
    }

    /// No Action held draws nothing; with deck and discard pile empty nothing is drawn; a deck
    /// that runs out is shuffled in the middle of the draw.
    #[test]
    fn with_few_cards_it_draws_what_there_is() {
        let mut g = ready(&[id::CITY_QUARTER, id::COPPER], &[id::GOLD], &[]);
        g.play(id::CITY_QUARTER);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (2, 1, 1));

        let mut g = ready(&[id::CITY_QUARTER, id::VILLAGE], &[], &[]);
        g.play(id::CITY_QUARTER);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (2, 1));

        let mut g = ready(&[id::CITY_QUARTER, id::VILLAGE, id::SMITHY], &[id::GOLD], &[id::SILVER, id::SILVER]);
        g.play(id::CITY_QUARTER);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Hand(P0), id::SILVER)), (1, 1));
    }

    /// The second play counts again, the card the first drew included; so does a Royal
    /// Carriage's replay.
    #[test]
    fn each_play_counts_the_hand_again() {
        let top = [id::SMITHY, id::COPPER, id::COPPER, id::COPPER];
        let mut g = ready(&[id::THRONE_ROOM, id::CITY_QUARTER, id::VILLAGE], &top, &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::CITY_QUARTER));
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (4, 4));

        let mut g = ready(&[id::CITY_QUARTER, id::VILLAGE], &top, &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::CITY_QUARTER);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (4, 4));
    }

    /// In a possessed turn the possessed player draws, and the possessor sees it.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::CITY_QUARTER, id::VILLAGE], &[id::GOLD, id::COPPER], &[id::COPPER; 6], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn().1, TurnKind::Possessed);
        g.play(id::CITY_QUARTER);
        assert_eq!((g.actions(), g.seen(P0, Loc::Hand(P1), id::GOLD)), (2, 1));
    }

    /// The hand shown is public; the cards then drawn are their owner's alone. The worlds swap
    /// the card drawn with the one under it, and are read right after the play.
    #[test]
    fn the_cards_drawn_are_hidden_from_the_other_player() {
        let [mut a, mut b] = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![x, y];
            top.extend([id::COPPER; 8]);
            g.arrange(P0, &[id::CITY_QUARTER, id::VILLAGE], &top, &[], &[]);
            g.action_phase();
        });
        a.play(id::CITY_QUARTER);
        b.play(id::CITY_QUARTER);
        assert_ne!(a.count(Loc::Hand(P0), id::GOLD), b.count(Loc::Hand(P0), id::GOLD));
        assert!(a.s.observe(P1) == b.s.observe(P1), "the draw told the worlds apart");
    }
}
