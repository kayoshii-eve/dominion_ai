//! A card of the hand is trashed, and then one of two is picked: a card and an Action, or the
//! gain of a card costing up to two more than the trashed one. With an empty hand nothing is
//! trashed and the gain gives nothing.

use crate::card::prelude::*;

pub(crate) struct Modify;

impl Behavior for Modify {
    const ID: CardId = id::MODIFY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// The choice comes after the trash and what it sets off; with no card to trash it is asked at once.
fn play(h: Hook<'_, Modify>, me: Me) {
    let owner = me.owner();
    let held = h.hand_size(owner);
    let mut p = h.plan();
    match held {
        0 => p.ask(Choose { owner, trashed: None }),
        _ => p.ask(TrashOne { owner }),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Modify> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Modify>, card: Slot) {
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(Choose { owner: self.owner, trashed: Some(card) });
    }
}

modes!(
    pub(crate) enum ModifyMode {
        Cards,
        Gain,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
    trashed: Option<Slot>,
}

impl Decide<Modify> for Choose {
    type Answer = ModifyMode;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Modify>, mode: ModifyMode) {
        let Choose { owner, trashed } = self;
        let cap = trashed.map(|c| h.state().cost_of(c).plus(2));
        let mut p = h.plan();
        match (mode, cap) {
            (ModifyMode::Cards, _) => {
                p.draw(owner, 1);
                p.add_actions(1);
            }
            (ModifyMode::Gain, Some(cap)) => p.ask(GainUpTo { owner, cap }),
            (ModifyMode::Gain, None) => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
    cap: Cost,
}

impl Decide<Modify> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(self.cap)
    }

    fn resume(self, h: Hook<'_, Modify>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Modify => enum Frame {
    ask TrashOne(TrashOne),
    ask Choose(Choose),
    ask GainUpTo(GainUpTo),
});
holds!(TrashOne { owner });
holds!(Choose { owner } cards { trashed });
holds!(GainUpTo { owner } cards { cap });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const CARDS: Choice = Choice::Mode(0);
    const GAIN: Choice = Choice::Mode(1);
    const PILES: [&str; 7] = ["Modify", "Throne Room", "Overlord", "Transmute", "Familiar", "Possession", "Sentinel"];

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// The trash comes first; then a card and an Action, or a card up to two more.
    #[test]
    fn trashes_then_chooses() {
        let mut g = ready(&[id::MODIFY, id::ESTATE], &[id::GOLD]);
        g.play(id::MODIFY);
        let estates = g.count(Loc::Trash, id::ESTATE);
        g.step(card(id::ESTATE));
        assert_eq!(g.count(Loc::Trash, id::ESTATE), estates + 1);
        g.step(CARDS);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.actions()), (1, 1));

        let mut g = ready(&[id::MODIFY, id::ESTATE], &[id::GOLD]);
        g.play(id::MODIFY);
        g.step(card(id::ESTATE));
        g.step(GAIN);
        g.refused(card(id::DUCHY));
        g.step(card(id::SENTINEL));
        assert_eq!((g.count(Loc::Discard(P0), id::SENTINEL), g.size(Loc::Hand(P0))), (1, 0));
    }

    /// A Potion in the cost allows a card with a Potion, up to the coins.
    #[test]
    fn with_a_potion_cost() {
        let mut g = ready(&[id::MODIFY, id::TRANSMUTE], &[]);
        g.play(id::MODIFY);
        g.step(card(id::TRANSMUTE));
        g.step(GAIN);
        g.refused(card(id::FAMILIAR));
        g.refused(card(id::SENTINEL));
        g.step(card(id::TRANSMUTE));
        assert_eq!(g.count(Loc::Discard(P0), id::TRANSMUTE), 1);
    }

    /// An empty hand may still draw; the gain gives nothing.
    #[test]
    fn with_an_empty_hand() {
        let mut g = ready(&[id::MODIFY], &[id::GOLD]);
        g.play(id::MODIFY);
        g.step(CARDS);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1, 1));
        let mut g = ready(&[id::MODIFY], &[id::GOLD]);
        g.play(id::MODIFY);
        g.step(GAIN);
        assert_eq!((g.size(Loc::Discard(P0)), g.size(Loc::Hand(P0))), (0, 0));
    }

    #[test]
    fn under_cards_that_play_it() {
        let mut g = ready(&[id::THRONE_ROOM, id::MODIFY, id::ESTATE, id::COPPER], &[id::GOLD]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::MODIFY));
        g.step(card(id::ESTATE));
        g.step(CARDS);
        g.step(card(id::COPPER));
        g.step(GAIN);
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Discard(P0), id::ESTATE), g.count(Loc::Hand(P0), id::GOLD)), (1, 1));
        let mut g = ready(&[id::OVERLORD, id::ESTATE], &[id::GOLD]);
        g.play(id::OVERLORD);
        g.step(card(id::MODIFY));
        g.step(card(id::ESTATE));
        g.step(CARDS);
        assert_eq!(g.count(Loc::Hand(P0), id::GOLD), 1);
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&["Modify", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::MODIFY, id::ESTATE], &[id::GOLD, id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::MODIFY);
        assert_eq!(g.actor(), Some(P0));
        g.step(GAIN);
        g.step(card(id::SILVER));
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.size(Loc::Discard(P1))), (1, 0));
    }

    /// The card drawn is its player's alone.
    #[test]
    fn the_card_drawn_is_hidden() {
        alike(P1, drawing(&PILES, id::MODIFY, 1), 0, playing(&[id::MODIFY]));
    }
}
