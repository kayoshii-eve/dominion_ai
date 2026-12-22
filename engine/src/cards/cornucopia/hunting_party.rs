//! A card and an Action, the hand shown; then cards are shown from the deck until one has a
//! name the hand lacks. It goes to the hand and the others are discarded
//! (CornucopiaGuilds-2024 p.6). A card passed over waits in the open group, so a shuffle in the
//! middle does not take it in.

use crate::card::prelude::*;

pub(crate) struct HuntingParty;

impl Behavior for HuntingParty {
    const ID: CardId = id::HUNTING_PARTY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, HuntingParty>, me: Me) {
    let owner = me.owner();
    let mut p = h.plan();
    p.draw(owner, 1);
    p.add_actions(1);
    p.reveal_hand(owner);
    p.reveal_in_place(owner, 1).after(Shown { owner });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Next {
    owner: Player,
}

impl Then<HuntingParty> for Next {
    fn resume(self, h: Hook<'_, HuntingParty>) {
        h.plan().reveal_in_place(self.owner, 1).after(Shown { owner: self.owner });
    }
}

/// When nothing is left to show, the group is discarded and nothing is taken.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Shown {
    owner: Player,
}

impl After<HuntingParty> for Shown {
    fn resume(self, h: Hook<'_, HuntingParty>, did: Outcome) {
        let owner = self.owner;
        let held = did.card.map(|c| h.state().count(Loc::Hand(owner), c) > 0);
        let mut p = h.plan();
        match held {
            Some(false) => {
                p.top_to_hand(owner);
                p.discard_aside(owner);
            }
            Some(true) => {
                p.reveal_top(owner, 1);
                p.then(Next { owner });
            }
            None => {
                p.discard_aside(owner);
            }
        }
    }
}

frames!(HuntingParty => enum Frame {
    then Next(Next),
    after Shown(Shown),
});
holds!(Next { owner });
holds!(Shown { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Hunting Party", "Throne Room", "Royal Carriage", "Overlord", "Village"];

    fn played(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[&[id::HUNTING_PARTY], hand].concat(), top, &[], discard);
        g.action_phase();
        g.play(id::HUNTING_PARTY);
        g
    }

    /// CornucopiaGuilds-2024 p.6: a card and an Action, then the first name the hand lacks.
    #[test]
    fn takes_the_first_name_the_hand_lacks() {
        let top = [id::COPPER, id::ESTATE, id::COPPER, id::GOLD, id::SILVER];
        let g = played(&[id::ESTATE], &top, &[]);
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Hand(P0))), (1, 1, 3));
        assert_eq!((g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0))), (2, 1));
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::ESTATE), 1);
    }

    #[test]
    fn the_card_drawn_counts_as_in_hand() {
        let g = played(&[], &[id::COPPER, id::COPPER, id::GOLD], &[]);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Deck(P0))), (2, 1, 0));
    }

    /// The cards passed over are not shuffled back in; with no fit all of them are discarded.
    #[test]
    fn shuffles_in_the_middle_and_may_find_nothing() {
        let g = played(&[], &[id::COPPER, id::COPPER], &[id::GOLD, id::COPPER]);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.count(Loc::Discard(P0), id::GOLD)), (1, 0));

        let g = played(&[], &[id::COPPER, id::COPPER], &[id::COPPER]);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0))), (1, 2, 0));

        let g = played(&[], &[], &[]);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (0, 1));
    }

    #[test]
    fn under_throne_room_overlord_and_royal_carriage() {
        let top = [id::COPPER, id::COPPER, id::GOLD, id::COPPER, id::SILVER, id::ESTATE];
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::THRONE_ROOM, id::HUNTING_PARTY], &top, &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::HUNTING_PARTY));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (4, 2));

        for (by, g) in commanded(id::HUNTING_PARTY, &[], &[id::COPPER, id::GOLD]) {
            assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.actions()), (1, 1), "{}", by.name());
        }

        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::HUNTING_PARTY], &top, &[], &[]);
        g.action_phase();
        g.play(id::HUNTING_PARTY);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (4, 2));
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = possessed(&PILES, &[id::HUNTING_PARTY], &[id::COPPER, id::GOLD]);
        g.play(id::HUNTING_PARTY);
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Hand(P1), id::GOLD)), (2, 1));
    }

    /// Everything shown is public; the cards under it stay unknown.
    #[test]
    fn the_cards_not_shown_are_hidden() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![id::ESTATE, id::DUCHY, x, y];
            top.extend([id::COPPER; 12]);
            g.arrange(P0, &[id::HUNTING_PARTY], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::HUNTING_PARTY]));
    }
}
