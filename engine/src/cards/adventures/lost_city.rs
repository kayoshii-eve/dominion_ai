//! Played: two cards, two more Actions. Gained, it draws each other player a card
//! (Dominion-Adventures-Rules p.13).

use crate::card::prelude::*;

pub(crate) struct LostCity;

impl Behavior for LostCity {
    const ID: CardId = id::LOST_CITY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, LostCity>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.add_actions(2);
}

fn gained(h: Hook<'_, LostCity>, f: Fired) {
    h.plan().draw(f.player.other(), 1);
}

frames!(LostCity => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Lost City", "Artisan", "Possession", "Village", "Throne Room"];

    fn buying(p1_top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::GOLD, id::SILVER], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[id::COPPER; 5], p1_top, &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        g
    }

    #[test]
    fn lost_city_gives_two_cards_and_two_actions() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::LOST_CITY], &[id::GOLD; 3], &[], &[]);
        g.action_phase();
        g.play(id::LOST_CITY);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.actions()), (2, 2));
    }

    /// Dominion-Adventures-Rules p.13: the other player draws a card, not the one who gains, and
    /// draws nothing with no card to draw.
    #[test]
    fn gained_it_draws_the_other_player_a_card() {
        for n in [2, 0] {
            let mut g = buying(&[id::GOLD; 2][..n]);
            g.step(card(id::LOST_CITY));
            assert_eq!(usize::from(g.count(Loc::Hand(P1), id::GOLD)), n.min(1));
            assert_eq!((g.count(Loc::Discard(P0), id::LOST_CITY), g.count(Loc::Hand(P0), id::GOLD)), (1, 0));
        }
    }

    /// `docs/rules/turn-structure.md` W9: gained to the hand (Artisan), it acts as in the discard
    /// pile, and only once.
    #[test]
    fn gained_to_the_hand_it_acts_once() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::ARTISAN, id::COPPER], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[id::COPPER; 5], &[id::GOLD; 3], &[], &[]);
        g.action_phase();
        g.play(id::ARTISAN);
        g.step(card(id::LOST_CITY));
        assert_eq!((g.count(Loc::Hand(P0), id::LOST_CITY), g.count(Loc::Hand(P1), id::GOLD)), (1, 1));
        g.step(card(id::LOST_CITY));
        assert_eq!((g.count(Loc::Deck(P0), id::LOST_CITY), g.count(Loc::Hand(P1), id::GOLD)), (1, 1));
    }

    /// Dominion-Alchemy-Rules p.5: in a possessed turn the possessor gains the card, so the
    /// possessed player is the other player and draws.
    #[test]
    fn gained_from_a_possessed_turn_it_draws_the_possessed_player_a_card() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION, id::COPPER], &[id::COPPER; 6], &[], &[]);
        g.arrange(P1, &[id::ARTISAN, id::COPPER, id::COPPER], &[id::GOLD; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        let hands = [P0, P1].map(|p| g.size(Loc::Hand(p)));
        g.play(id::ARTISAN);
        g.step(card(id::LOST_CITY));
        assert_eq!([P0, P1].map(|p| g.size(Loc::Hand(p))), [hands[0], hands[1]]);
        assert_eq!((g.count(Loc::Hand(P1), id::GOLD), g.count(Loc::Discard(P0), id::LOST_CITY)), (1, 1));
    }

    /// The one who gained it does not learn the card the other player draws.
    #[test]
    fn the_card_drawn_is_hidden_from_its_gainer() {
        let pair = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::ARTISAN, id::COPPER, id::COPPER], &[id::COPPER; 10], &[], &[]);
            g.arrange(P1, &[x, id::COPPER], &[y, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[], &[]);
            g.action_phase();
        });
        alike(P0, pair, 0, playing(&[id::ARTISAN, id::LOST_CITY]));
    }
}
