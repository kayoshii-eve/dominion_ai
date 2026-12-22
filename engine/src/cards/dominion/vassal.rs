//! Two coins; the top deck card goes face up to the discard pile, and when that card is an Action the
//! player may play it from there. That play uses no Action, and Vassal does not stay in play
//! for it (Dominion2nd p.14). The card played is the one on top of the discard pile, so it leaves a
//! new top there, drawn by chance from the rest, also when the pile holds another of its kind
//! (`Loc::DiscardTop`).

use crate::card::prelude::*;

pub(crate) struct Vassal;

impl Behavior for Vassal {
    const ID: CardId = id::VASSAL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for Vassal {}

fn play(h: Hook<'_, Vassal>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.discard_from_deck(me.owner(), 0).after(Flipped { owner: me.owner() });
}

/// Receives the discarded card; nothing when the deck and discard pile were both empty.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Flipped {
    owner: Player,
}

impl After<Vassal> for Flipped {
    fn resume(self, h: Hook<'_, Vassal>, did: Outcome) {
        let owner = self.owner;
        let action = did.card.filter(|&c| h.state().types_of(c).has(Types::ACTION));
        if let Some(card) = action {
            h.plan().ask(PlayIt { owner, card });
        }
    }
}

/// Picking the card plays it; Stop leaves it in the discard pile.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayIt {
    owner: Player,
    card: Slot,
}

impl Decide<Vassal> for PlayIt {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Discard(self.owner))
    }

    fn allows(&self, _s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| c == self.card)
    }

    fn resume(self, h: Hook<'_, Vassal>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().play(self.owner, card, Loc::DiscardTop(self.owner), None, 1);
        }
    }
}

frames!(Vassal => enum Frame {
    after Flipped(Flipped),
    ask PlayIt(PlayIt),
});
holds!(Flipped { owner });
holds!(PlayIt { owner } cards { card });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn vassal_played(top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Vassal", "Village", "Smithy"]);
        g.arrange(P0, &[id::VASSAL], top, &[], discard);
        g.action_phase();
        g.play(id::VASSAL);
        g
    }

    /// Dominion2nd p.14: two coins; the top card goes face up to the discard pile; an Action may
    /// then be played from there, using no Action and following its instructions.
    #[test]
    fn vassal_turns_up_an_action_and_plays_it() {
        let mut g = vassal_played(&[id::VILLAGE, id::GOLD], &[id::SMITHY]);
        assert_eq!(g.coins(), 2);
        assert_eq!((g.top_of_discard(P0), g.seen(P1, Loc::Discard(P0), id::VILLAGE)), (Some(id::VILLAGE), 1));
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::VASSAL), 1)));
        assert_eq!(offered(&g.legal()), [None, Some("Village")]);
        for c in [card(id::SMITHY), card(id::GOLD), card(id::VASSAL), Choice::Mode(0)] {
            g.refused(c);
        }
        g.step(card(id::VILLAGE));
        assert_eq!((g.count(Loc::InPlay(P0), id::VILLAGE), g.count(Loc::Discard(P0), id::VILLAGE)), (1, 0));
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::GOLD)), (2, 1), "no Action used; Village drew");
    }

    /// The card played is the one on top, so the cards under it show, a Gold among them for some
    /// seed, though another Village lies in the pile.
    #[test]
    fn vassal_plays_the_card_on_top_and_not_its_twin_under_it() {
        let tops = (0..20).map(|seed| {
            let mut g = vassal_played(&[id::VILLAGE, id::COPPER], &[id::VILLAGE, id::GOLD]);
            g.rng = crate::selfcheck::Capped::new(seed, 1_000);
            g.step(card(id::VILLAGE));
            assert_eq!(g.count(Loc::Discard(P0), id::VILLAGE), 1);
            g.top_of_discard(P0)
        });
        let tops: std::collections::BTreeSet<_> = tops.collect();
        assert_eq!(tops, [Some(id::GOLD), Some(id::VILLAGE)].into());
    }

    /// Dominion2nd p.14: playing it is optional; Stop leaves it in the discard pile.
    #[test]
    fn vassal_may_leave_the_action_in_the_discard_pile() {
        let mut g = vassal_played(&[id::SMITHY], &[]);
        g.step(Choice::Stop);
        assert_eq!((g.count(Loc::Discard(P0), id::SMITHY), g.size(Loc::InPlay(P0))), (1, 1));
    }

    /// A card that is no Action is discarded and asks nothing.
    #[test]
    fn vassal_turns_up_a_non_action_and_only_discards_it() {
        let g = vassal_played(&[id::GOLD], &[]);
        assert!(g.past_actions());
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.coins()), (1, 2));
    }

    /// Dominion2nd p.8: an empty deck shuffles the discard pile first; with nothing in either,
    /// nothing is turned up.
    #[test]
    fn vassal_shuffles_for_its_card_and_turns_up_nothing_from_nothing() {
        let g = vassal_played(&[], &[id::GOLD]);
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.size(Loc::Deck(P0))), (1, 0));
        let g = vassal_played(&[], &[]);
        assert_eq!((g.size(Loc::Discard(P0)), g.coins()), (0, 2));
    }

    /// Dominion2nd p.14: a Vassal turned up and played turns up a card in turn.
    #[test]
    fn vassal_plays_a_vassal_it_turns_up() {
        let mut g = vassal_played(&[id::VASSAL, id::GOLD], &[]);
        g.step(card(id::VASSAL));
        assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::GOLD), g.size(Loc::InPlay(P0))), (4, 1, 2));
    }
}
