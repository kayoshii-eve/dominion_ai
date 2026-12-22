//! The top four cards are shown; one of each name goes to the hand and the rest are discarded
//! at once (CornucopiaGuilds-2024 p.4).

use crate::card::prelude::*;

pub(crate) struct Carnival;

impl Behavior for Carnival {
    const ID: CardId = id::CARNIVAL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

const SHOWN: u8 = 4;

fn play(h: Hook<'_, Carnival>, me: Me) {
    let owner = me.owner();
    h.plan().reveal_in_place(owner, SHOWN).after(Shown { owner });
}

/// Each shown card leaves the top in its turn: to the hand, or to the open group when its name
/// was taken already.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Shown {
    owner: Player,
}

impl After<Carnival> for Shown {
    fn resume(self, h: Hook<'_, Carnival>, did: Outcome) {
        let owner = self.owner;
        let mut cards = [None; SHOWN as usize];
        for i in 0..did.moved.min(SHOWN) {
            cards[usize::from(i)] = h.state().known_top(owner, i);
        }
        let mut p = h.plan();
        p.put_back(owner);
        for (i, card) in cards.iter().enumerate().filter(|(_, c)| c.is_some()) {
            if cards[..i].contains(card) {
                p.reveal_top(owner, 1);
            } else {
                p.top_to_hand(owner);
            }
        }
        p.discard_aside(owner);
    }
}

frames!(Carnival => enum Frame {
    after Shown(Shown),
});
holds!(Shown { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Carnival", "Throne Room", "Royal Carriage", "Overlord", "Village"];

    fn played(top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::CARNIVAL], top, &[], discard);
        g.action_phase();
        g.play(id::CARNIVAL);
        g
    }

    fn sizes(g: &Game) -> (u16, u16, u16) {
        (g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0)))
    }

    /// CornucopiaGuilds-2024 p.4: one of each name of the top four.
    #[test]
    fn takes_one_of_each_name() {
        let g = played(&[id::COPPER, id::ESTATE, id::COPPER, id::GOLD, id::SILVER], &[]);
        assert_eq!(sizes(&g), (3, 1, 1));
        let held = [id::COPPER, id::ESTATE, id::GOLD].map(|c| g.count(Loc::Hand(P0), c));
        assert_eq!((held, g.count(Loc::Discard(P0), id::COPPER)), ([1, 1, 1], 1));
        assert_eq!(g.known(P1, Loc::Hand(P0)), 3);

        assert_eq!(sizes(&played(&[id::COPPER; 6], &[])), (1, 3, 2));
    }

    #[test]
    fn with_fewer_than_four_cards_and_over_a_shuffle() {
        assert_eq!(sizes(&played(&[id::GOLD, id::SILVER], &[])), (2, 0, 0));
        assert_eq!(sizes(&played(&[], &[])), (0, 0, 0));
        let g = played(&[id::GOLD], &[id::GOLD, id::SILVER]);
        assert_eq!((sizes(&g), g.count(Loc::Discard(P0), id::GOLD)), ((2, 1, 0), 1));
    }

    #[test]
    fn under_throne_room_overlord_and_royal_carriage() {
        let top = [id::COPPER, id::ESTATE, id::COPPER, id::COPPER, id::GOLD, id::GOLD, id::GOLD, id::GOLD];
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::THRONE_ROOM, id::CARNIVAL], &top, &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::CARNIVAL));
        assert_eq!(sizes(&g), (3, 5, 0));

        for (by, g) in commanded(id::CARNIVAL, &[], &top) {
            assert_eq!(sizes(&g), (2, 2, 4), "{}", by.name());
        }

        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::CARNIVAL], &top, &[], &[]);
        g.action_phase();
        g.play(id::CARNIVAL);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(sizes(&g), (3, 5, 0));
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = possessed(&PILES, &[id::CARNIVAL], &[id::GOLD, id::GOLD, id::SILVER, id::ESTATE]);
        g.play(id::CARNIVAL);
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Discard(P1), id::GOLD)), (3, 1));
    }

    #[test]
    fn the_cards_not_shown_are_hidden() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![id::ESTATE, id::DUCHY, id::ESTATE, id::COPPER, x, y];
            top.extend([id::COPPER; 10]);
            g.arrange(P0, &[id::CARNIVAL], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::CARNIVAL]));
    }
}
