//! Two more Actions; then a card of the discard pile is taken into the hand, and only with none to
//! take is a card drawn instead (`docs/rules/cards/renaissance.md`, Mountain Village). The card
//! taken is not revealed: the pile's top stays the same card unless that was the one taken.

use crate::card::prelude::*;

pub(crate) struct MountainVillage;

impl Behavior for MountainVillage {
    const ID: CardId = id::MOUNTAIN_VILLAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, MountainVillage>, me: Me) {
    let none = h.state().size(Loc::Discard(me.owner())) == 0;
    let mut p = h.plan();
    p.add_actions(2);
    if none {
        p.draw(me.owner(), 1);
    } else {
        p.look_discard(me.owner());
        p.ask(FromDiscard { owner: me.owner() });
    }
}

/// Required: a pile with a card in it gives one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FromDiscard {
    owner: Player,
}

impl Decide<MountainVillage> for FromDiscard {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Discard(self.owner))
    }

    fn resume(self, h: Hook<'_, MountainVillage>, card: Slot) {
        h.plan().take_discard(self.owner, card);
    }
}

frames!(MountainVillage => enum Frame {
    ask FromDiscard(FromDiscard),
});
holds!(FromDiscard { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn village(discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Mountain Village"]);
        g.arrange(P0, &[id::MOUNTAIN_VILLAGE], &[id::COPPER; 5], &[], discard);
        g.action_phase();
        g.play(id::MOUNTAIN_VILLAGE);
        g
    }

    /// The card is taken and nothing is drawn, under each way of playing it: a second play finds
    /// the pile as the first left it.
    #[test]
    fn each_way_of_playing_it_takes_from_the_pile() {
        for &host in Host::of(id::MOUNTAIN_VILLAGE) {
            let mut g = hosted(host, id::MOUNTAIN_VILLAGE, &[], &[id::SILVER; 3]);
            host.again(&mut g);
            assert_eq!(g.size(Loc::Hand(P0)), host.plays() as u16, "{host:?}: an empty pile draws");
        }
        let mut g = village(&[id::GOLD, id::ESTATE]);
        assert!(g.legal().len() == 2 && !g.legal().contains(&Choice::Stop), "one must be taken");
        g.step(card(id::GOLD));
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Deck(P0))), (1, 1, 5));
        assert_eq!(g.actions(), 2);
    }

    /// With no card in the discard pile one is drawn, the discard pile empty or not being asked
    /// about; with no card anywhere nothing comes.
    #[test]
    fn with_nothing_to_take_a_card_is_drawn() {
        let g = village(&[]);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (1, 4));
        let mut g = Game::new(&["Mountain Village"]);
        g.arrange(P0, &[id::MOUNTAIN_VILLAGE], &[], &[], &[]);
        g.action_phase();
        g.play(id::MOUNTAIN_VILLAGE);
        assert_eq!(g.size(Loc::Hand(P0)), 0);
    }

    /// One card in the discard pile is one to take: it is taken and none is drawn.
    #[test]
    fn a_pile_of_one_card_draws_nothing() {
        let g = village(&[id::ESTATE]);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::ESTATE), g.size(Loc::Deck(P0))), (1, 1, 5));
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = possessed(&["Mountain Village"], &[id::MOUNTAIN_VILLAGE], &[id::COPPER; 6]);
        g.play(id::MOUNTAIN_VILLAGE);
        assert_eq!(g.size(Loc::Hand(P1)), 1, "no pile to take from");
    }

    /// The other player knows the pile's top and no more: which of two cards under it was taken
    /// is hidden, and so is a top whose kind stays on top.
    #[test]
    fn the_other_player_learns_the_top_of_the_pile_only() {
        let [a, b] = [id::GOLD, id::SILVER].map(|taken| {
            let mut g = village(&[id::GOLD, id::SILVER, id::ESTATE]);
            g.step(card(taken));
            assert_eq!(g.top_of_discard(P0), Some(id::ESTATE));
            g
        });
        assert!(a.s.observe(P1) == b.s.observe(P1) && a.s.observe(P0) != b.s.observe(P0));
        let mut g = village(&[id::GOLD, id::ESTATE]);
        g.step(card(id::ESTATE));
        assert_eq!((g.top_of_discard(P0), g.seen(P1, Loc::Hand(P0), id::ESTATE)), (Some(id::GOLD), 1));
    }

    /// A copy of the top's kind leaves that kind on top, so the other player learns nothing of it.
    #[test]
    fn a_copy_of_the_top_is_taken_unseen() {
        let mut g = village(&[id::GOLD, id::ESTATE, id::ESTATE]);
        assert_eq!(g.top_of_discard(P0), Some(id::ESTATE));
        g.step(card(id::ESTATE));
        assert_eq!((g.top_of_discard(P0), g.seen(P1, Loc::Hand(P0), id::ESTATE)), (Some(id::ESTATE), 0));
        assert_eq!(g.size(Loc::Deck(P0)), 5, "the deck is not touched");
    }

    /// In a possessed turn the pile looked through is the possessed player's, and the card goes
    /// to that hand.
    #[test]
    fn a_possessed_player_takes_from_its_own_pile() {
        let mut g = possessed(&["Mountain Village"], &[id::MOUNTAIN_VILLAGE], &[id::COPPER; 6]);
        g.arrange(P1, &[id::MOUNTAIN_VILLAGE], &[id::COPPER; 6], &[], &[id::SILVER, id::GOLD]);
        g.play(id::MOUNTAIN_VILLAGE);
        g.step(card(id::SILVER));
        assert_eq!((g.count(Loc::Hand(P1), id::SILVER), g.size(Loc::Discard(P1))), (1, 1));
    }
}
