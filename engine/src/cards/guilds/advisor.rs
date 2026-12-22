//! An Action; the top three cards are shown, the other player picks one to be discarded and the
//! rest go to the hand (CornucopiaGuilds-2024 p.4).

use crate::card::prelude::*;

pub(crate) struct Advisor;

impl Behavior for Advisor {
    const ID: CardId = id::ADVISOR;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

const SHOWN: u8 = 3;

fn play(h: Hook<'_, Advisor>, me: Me) {
    let owner = me.owner();
    let mut p = h.plan();
    p.add_actions(1);
    p.reveal_in_place(owner, SHOWN).after(Shown { owner });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Shown {
    owner: Player,
}

impl After<Advisor> for Shown {
    fn resume(self, h: Hook<'_, Advisor>, did: Outcome) {
        if did.moved > 0 {
            h.plan().ask(DiscardOne { owner: self.owner, shown: did.moved });
        }
    }
}

/// Where the card of kind `card` lies among the top `n` cards of `owner`'s deck.
fn position(s: &State, owner: Player, card: Slot, n: u8) -> Option<u8> {
    (0..n).find(|&i| s.known_top(owner, i) == Some(card))
}

/// `owner` is the Advisor's player; the other player decides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardOne {
    owner: Player,
    shown: u8,
}

impl Decide<Advisor> for DiscardOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner.other()
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::DeckTop(self.owner, self.shown))
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        position(s, self.owner, card, self.shown).is_some()
    }

    fn resume(self, h: Hook<'_, Advisor>, card: Slot) {
        let Some(i) = position(h.state(), self.owner, card, self.shown) else { return };
        let mut p = h.plan();
        p.discard_from_deck(self.owner, i);
        for _ in 1..self.shown {
            p.top_to_hand(self.owner);
        }
    }
}

frames!(Advisor => enum Frame {
    after Shown(Shown),
    ask DiscardOne(DiscardOne),
});
holds!(Shown { owner });
holds!(DiscardOne { owner, shown });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Advisor", "Throne Room", "Royal Carriage", "Village"];

    fn played(top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::ADVISOR], top, &[], discard);
        g.action_phase();
        g.play(id::ADVISOR);
        g
    }

    /// CornucopiaGuilds-2024 p.4: the other player picks the discard of the three shown.
    #[test]
    fn the_other_player_picks_the_discard() {
        let mut g = played(&[id::COPPER, id::GOLD, id::ESTATE, id::SILVER], &[]);
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::ADVISOR), 1)));
        assert_eq!(g.legal(), [card(id::COPPER), card(id::GOLD), card(id::ESTATE)]);
        g.step(card(id::GOLD));
        let held = [id::COPPER, id::ESTATE, id::GOLD].map(|c| g.count(Loc::Hand(P0), c));
        assert_eq!((held, g.count(Loc::Discard(P0), id::GOLD), g.actions()), ([1, 1, 0], 1, 1));
        assert_eq!(g.known(P1, Loc::Hand(P0)), 2);
    }

    #[test]
    fn with_fewer_than_three_cards_and_over_a_shuffle() {
        let g = played(&[id::GOLD], &[]);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Discard(P0), id::GOLD)), (0, 1));
        let g = played(&[], &[]);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (0, 1));
        let mut g = played(&[id::GOLD], &[id::SILVER, id::ESTATE]);
        g.step(card(id::GOLD));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0))), (2, 1, 0));
    }

    #[test]
    fn under_throne_room_and_royal_carriage() {
        let top = [id::COPPER, id::GOLD, id::ESTATE, id::SILVER, id::DUCHY, id::PROVINCE];
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::THRONE_ROOM, id::ADVISOR], &top, &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::ADVISOR));
        g.step(card(id::GOLD));
        g.step(card(id::PROVINCE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (4, 2));

        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::ADVISOR], &top, &[], &[]);
        g.action_phase();
        g.play(id::ADVISOR);
        g.step(card(id::GOLD));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::PROVINCE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (4, 2));
    }

    #[test]
    fn played_where_it_is_not_in_play() {
        let plays = commanded(id::ADVISOR, &[], &[id::COPPER, id::GOLD, id::ESTATE]);
        assert_eq!(plays.len(), 3);
        for (by, mut g) in plays {
            g.step(card(id::GOLD));
            assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (2, 1), "{}", by.name());
        }
    }

    /// The player to the left of a possessed player is the possessor, who picks.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = possessed(&PILES, &[id::ADVISOR], &[id::COPPER, id::GOLD, id::ESTATE]);
        g.play(id::ADVISOR);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::GOLD));
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Discard(P1), id::GOLD)), (2, 1));
    }

    #[test]
    fn the_cards_not_shown_are_hidden() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![id::ESTATE, id::DUCHY, id::COPPER, x, y];
            top.extend([id::COPPER; 10]);
            g.arrange(P0, &[id::ADVISOR], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::ADVISOR, id::ESTATE]));
    }

    /// The other player picks the discard with the hand of Advisor's player still unseen.
    #[test]
    fn the_hand_is_hidden_from_the_player_who_picks() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = [id::COPPER; 16];
            (top[1], top[12]) = (id::ESTATE, y);
            g.arrange(P0, &[id::ADVISOR, x], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 0, playing(&[id::ADVISOR]));
    }
}
