//! The player may play an Action card from hand three times (Prosperity-2022 p.5). Each play
//! resolves completely before the next, and King's Court stays in play with a Duration it played.

use crate::card::prelude::*;

pub(crate) struct KingsCourt;

impl Behavior for KingsCourt {
    const ID: CardId = id::KINGS_COURT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for KingsCourt {}

fn play(h: Hook<'_, KingsCourt>, me: Me) {
    h.plan().ask(Choose { me });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<KingsCourt> for Choose {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.me.owner())
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.types_of(card).has(Types::ACTION) && !s.barred(self.me.owner(), card))
    }

    fn resume(self, h: Hook<'_, KingsCourt>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let owner = self.me.owner();
        h.plan().play(owner, card, Loc::Hand(owner), Some(self.me), 3);
    }
}

frames!(KingsCourt => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { me });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 8] =
        ["King's Court", "Village", "Monument", "Wharf", "Royal Carriage", "Possession", "Throne Room", "Island"];

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// Prosperity-2022 p.5: three plays of the one card, using no Action: Village gives three
    /// cards and six Actions. It is optional and offers Actions only.
    #[test]
    fn plays_an_action_three_times() {
        let mut g = ready(&[id::KINGS_COURT, id::VILLAGE, id::SILVER], &[id::COPPER; 3]);
        g.play(id::KINGS_COURT);
        assert_eq!(offered(&g.legal()), [None, Some("Village")]);
        g.step(card(id::VILLAGE));
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::COPPER), g.played(id::VILLAGE)), (6, 3, 3));
        let mut g = ready(&[id::KINGS_COURT, id::VILLAGE], &[id::COPPER; 3]);
        g.play(id::KINGS_COURT);
        g.step(Choice::Stop);
        assert_eq!(g.played(id::VILLAGE), 0);
    }

    /// On itself: three Actions, each played three times, none nine times.
    #[test]
    fn on_itself_plays_up_to_three_actions_three_times_each() {
        let hand = [id::KINGS_COURT, id::KINGS_COURT, id::MONUMENT, id::MONUMENT, id::MONUMENT];
        let mut g = ready(&hand, &[]);
        g.play(id::KINGS_COURT);
        g.step(card(id::KINGS_COURT));
        for _ in 0..3 {
            g.step(card(id::MONUMENT));
        }
        assert_eq!((g.played(id::MONUMENT), g.vp_tokens(), g.coins()), (9, [9, 0], 18));
        let (stack, _, pinned) = g.bounds(&PILES);
        assert!(g.max.stack <= stack && g.max.pinned <= pinned, "{:?}", g.max);
    }

    /// Seaside2nd p.5 as for Throne Room: it stays with a Duration, whose next-turn half runs
    /// three times.
    #[test]
    fn stays_with_a_duration_it_played() {
        let mut g = ready(&[id::KINGS_COURT, id::WHARF], &[id::COPPER; 20]);
        g.play(id::KINGS_COURT);
        g.step(card(id::WHARF));
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::KINGS_COURT), 1);
        g.next_turn();
        assert_eq!((g.buys(), g.size(Loc::Hand(P0))), (4, 11));
    }

    /// A card that leaves play on its first play is still played twice more.
    #[test]
    fn on_a_card_that_leaves_play() {
        let mut g = Game::with(&PILES, crate::state::Rules { auto_single: false }, 17);
        g.arrange(P0, &[id::KINGS_COURT, id::ISLAND, id::ESTATE, id::ESTATE, id::ESTATE], &[], &[], &[]);
        g.action_phase();
        g.play(id::KINGS_COURT);
        g.step(card(id::ISLAND));
        for _ in 0..3 {
            g.step(card(id::ESTATE));
        }
        assert_eq!((g.count(Loc::IslandMat(P0), id::ISLAND), g.played(id::ISLAND)), (1, 3));
        assert_eq!(g.count(Loc::IslandMat(P0), id::ESTATE), 3);
    }

    /// Royal Carriage plays it again: a second choice. Throne Room on it: two choices.
    #[test]
    fn under_royal_carriage_and_throne_room() {
        let mut g = ready(&[id::THRONE_ROOM, id::KINGS_COURT, id::MONUMENT, id::MONUMENT], &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::KINGS_COURT));
        g.step(card(id::MONUMENT));
        g.step(card(id::MONUMENT));
        assert_eq!(g.played(id::MONUMENT), 6);
        let mut g = ready(&[id::KINGS_COURT, id::MONUMENT, id::MONUMENT], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::KINGS_COURT);
        g.step(card(id::MONUMENT));
        // Not on the Monument: on King's Court, which then asks for an Action again.
        for _ in 0..3 {
            g.step(Choice::Stop);
        }
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::MONUMENT));
        assert_eq!(g.played(id::MONUMENT), 6);
    }

    /// In a possessed turn the possessor chooses, and the possessed player keeps the tokens.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.arrange(P1, &[id::KINGS_COURT, id::MONUMENT], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::KINGS_COURT);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::MONUMENT));
        assert_eq!((g.vp_tokens(), g.coins()), ([0, 3], 6));
    }

    /// Declining the Action shows nothing of the hand.
    #[test]
    fn a_declined_action_shows_nothing() {
        // The other card lies unseen in the deck: the Supply is the same in both worlds.
        let seen = |held: CardId, under: CardId| {
            let mut g = ready(&[id::KINGS_COURT, held], &[under]);
            g.play(id::KINGS_COURT);
            g.step(Choice::Stop);
            g.s.observe(P1)
        };
        assert_eq!(seen(id::VILLAGE, id::MONUMENT), seen(id::MONUMENT, id::VILLAGE));
    }
}
