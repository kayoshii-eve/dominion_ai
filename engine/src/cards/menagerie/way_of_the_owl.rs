//! A Way. Draws until the hand holds six cards, nothing when it holds as many already
//! (Menagerie rulebook 2025 p.14).

use crate::card::prelude::*;

pub(crate) struct WayOfTheOwl;

impl Behavior for WayOfTheOwl {
    const ID: CardId = id::WAY_OF_THE_OWL;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheOwl>, me: Me) {
    let short = 6u16.saturating_sub(h.hand_size(me.owner()).into());
    if short > 0 {
        h.plan().draw_up(me.owner(), short as u8);
    }
}

frames!(WayOfTheOwl => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const WAY: Choice = Choice::Card(id::WAY_OF_THE_OWL);

    /// A game with this Way alone; P0 holds `hand` over `top`, at the Action phase.
    fn game(piles: &[&str], hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::traits(piles, &["Way of the Owl"], &[]);
        g.arrange(P0, hand, top, discard, &[]);
        g.action_phase();
        g
    }

    #[test]
    fn draws_up_to_six_cards_and_none_from_six() {
        for (held, after) in [(0, 6), (5, 6), (7, 7)] {
            let hand: Vec<CardId> = [id::SMITHY].into_iter().chain(vec![id::ESTATE; held]).collect();
            let mut g = game(&["Smithy"], &hand, &[id::COPPER; 6], &[]);
            g.play(id::SMITHY);
            g.step(WAY);
            assert_eq!(g.size(Loc::Hand(P0)), after, "{held} held");
        }
    }

    #[test]
    fn draws_what_there_is() {
        let mut g = game(&["Smithy"], &[id::SMITHY], &[], &[]);
        let left = g.size(Loc::Deck(P0)) + g.size(Loc::Discard(P0));
        g.play(id::SMITHY);
        g.step(WAY);
        assert_eq!(g.size(Loc::Hand(P0)), left.min(6));
    }

    /// The cards drawn are the owner's to know: the other player cannot tell a Gold in hand and a
    /// Silver drawn from the reverse, through its next turn.
    #[test]
    fn the_other_player_does_not_learn_the_draw() {
        let worlds = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(held, drawn)| {
            let hand = [id::SMITHY, held, held, id::COPPER, id::COPPER];
            let top = [&[drawn, drawn][..], &[id::COPPER; 6]].concat();
            game(&["Smithy"], &hand, &top, &[])
        });
        alike(P1, worlds, 1, playing(&[id::SMITHY, id::WAY_OF_THE_OWL]));
    }
}
