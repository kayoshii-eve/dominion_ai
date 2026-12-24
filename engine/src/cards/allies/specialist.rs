//! An Action or Treasure of the hand may be played. Once it has resolved, it is played again,
//! wherever it is by then, or a copy of it is gained from the Supply (Allies-2023 p.6).

use crate::card::prelude::*;

pub(crate) struct Specialist;

impl Behavior for Specialist {
    const ID: CardId = id::SPECIALIST;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for Specialist {}

fn play(h: Hook<'_, Specialist>, me: Me) {
    h.plan().ask(Choose { me });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<Specialist> for Choose {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.me.owner())
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.map(|card| s.types_of(card)).is_none_or(|t| t.has(Types::ACTION) || t.has(Types::TREASURE))
    }

    /// One play, which this card does not stay for: only the second one makes it stay.
    fn resume(self, h: Hook<'_, Specialist>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let owner = self.me.owner();
        h.plan().play(owner, card, Loc::Hand(owner), None, 1).after(Played { me: self.me });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Played {
    me: Me,
}

impl After<Specialist> for Played {
    fn resume(self, h: Hook<'_, Specialist>, o: Outcome) {
        if let Some(play) = o.play {
            h.plan().ask(AgainOrCopy { me: self.me, play });
        }
    }
}

modes!(
    pub(crate) enum SpecialistMode {
        Again,
        Copy,
    }
);

/// Both can be chosen whatever is left in the Supply (Allies-2023 p.6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct AgainOrCopy {
    me: Me,
    play: PlayId,
}

impl Decide<Specialist> for AgainOrCopy {
    type Answer = SpecialistMode;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Specialist>, mode: SpecialistMode) {
        let card = self.play.card();
        let there = h.state().in_supply(card);
        let mut p = h.plan();
        match mode {
            SpecialistMode::Again => {
                p.replay(self.play, Some(self.me));
            }
            SpecialistMode::Copy if there => {
                p.gain(self.me.owner(), card, GainTo::Discard);
            }
            SpecialistMode::Copy => {}
        }
    }
}

frames!(Specialist => enum Frame {
    ask Choose(Choose),
    after Played(Played),
    ask AgainOrCopy(AgainOrCopy),
});
holds!(Choose { me });
holds!(Played { me });
holds!(AgainOrCopy { me, play });

/// The card the question of `f` is about: for the self-check's count of plays.
pub(crate) fn asked_about(f: &crate::cards::CardFrame) -> Option<Slot> {
    match f {
        crate::cards::CardFrame::Specialist(Frame::AgainOrCopy(a)) => Some(a.play.card()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 10] = [
        "Specialist",
        "Smithy",
        "Mining Village",
        "Caravan",
        "Royal Carriage",
        "Throne Room",
        "Supplies",
        "Overlord",
        "Village",
        "Possession",
    ];
    const AGAIN: Choice = Choice::Mode(0);
    const COPY: Choice = Choice::Mode(1);

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    fn asks(g: &Game) -> bool {
        g.asks() == Some((P0, Asker::Card(id::SPECIALIST), 2))
    }

    /// Allies-2023 p.6: an Action or a Treasure; once it has resolved, again or a copy.
    #[test]
    fn plays_a_card_then_plays_it_again_or_gains_a_copy() {
        let mut g = ready(&[id::SPECIALIST, id::SMITHY, id::GOLD, id::ESTATE], &[id::COPPER; 6]);
        g.play(id::SPECIALIST);
        let mut names = offered(&g.legal());
        names.sort_unstable();
        assert_eq!(names, [None, Some("Gold"), Some("Smithy")]);
        let mut gold = g;
        gold.step(card(id::GOLD));
        assert!(asks(&gold) && gold.coins() == 3);
        gold.step(AGAIN);
        assert_eq!((gold.coins(), gold.played(id::GOLD)), (6, 2));
        g.step(card(id::SMITHY));
        assert_eq!((g.legal(), g.size(Loc::Hand(P0))), (vec![AGAIN, COPY], 5));
        let mut copy = g;
        copy.step(COPY);
        assert_eq!((copy.top_of_discard(P0), copy.played(id::SMITHY)), (Some(id::SMITHY), 1));
        g.step(AGAIN);
        assert_eq!((g.played(id::SMITHY), g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (2, 8, 0));
    }

    /// Allies-2023 p.6: the second play needs no card in play: a Mining Village that trashed itself,
    /// a Horse gone back to its pile. The log names the second play. Another Mining Village in play
    /// is not taken for it.
    #[test]
    fn plays_again_a_card_that_left_play() {
        use crate::view::{Entry, Play};
        let mut g = ready(&[id::SPECIALIST, id::MINING_VILLAGE], &[id::COPPER; 4]);
        g.to_play(P0, id::MINING_VILLAGE);
        let gone = g.count(Loc::Trash, id::MINING_VILLAGE) + 1;
        g.play(id::SPECIALIST);
        g.step(card(id::MINING_VILLAGE));
        g.step(Choice::Mode(1));
        assert_eq!((asks(&g), g.count(Loc::Trash, id::MINING_VILLAGE)), (true, gone));
        for viewer in [P0, P1] {
            let again =
                |e: &Entry| matches!(e, Entry::Played { card, how: Play::Again, .. } if *card == id::MINING_VILLAGE);
            assert_eq!(g.log_of_choice(AGAIN, viewer).iter().filter(|e| again(e)).count(), 1);
        }
        g.step(AGAIN);
        assert_eq!((g.played(id::MINING_VILLAGE), g.actions(), g.coins()), (2, 4, 2));
        assert_eq!((g.count(Loc::Trash, id::MINING_VILLAGE), g.count(Loc::InPlay(P0), id::MINING_VILLAGE)), (gone, 1));

        let mut g = ready(&[id::SPECIALIST], &[id::COPPER; 4]);
        g.to_hand(P0, id::HORSE);
        g.play(id::SPECIALIST);
        g.step(card(id::HORSE));
        let mut copy = g;
        copy.step(COPY);
        assert_eq!(copy.size(Loc::Discard(P0)), 0, "a Horse is no Supply card");
        g.step(AGAIN);
        assert_eq!((g.played(id::HORSE), g.size(Loc::Hand(P0)), g.actions()), (2, 4, 2));
    }

    /// The copy comes from the Supply only: an empty pile gives nothing, and may be chosen.
    #[test]
    fn an_empty_pile_gives_no_copy() {
        let mut g = ready(&[id::SPECIALIST, id::SMITHY], &[id::COPPER; 3]);
        let left = g.count(Loc::Supply, id::SMITHY);
        g.drain(id::SMITHY, left);
        g.play(id::SPECIALIST);
        g.step(card(id::SMITHY));
        assert_eq!(g.legal(), [AGAIN, COPY]);
        g.step(COPY);
        assert_eq!(g.size(Loc::Discard(P0)), 0);
    }

    /// Allies-2023 p.3: a Duration played twice keeps the Specialist in play until it is done; one
    /// whose copy was gained does not.
    #[test]
    fn stays_in_play_with_a_duration_it_played_twice() {
        for (mode, stays, drawn) in [(AGAIN, 1, 2), (COPY, 0, 1)] {
            let mut g = ready(&[id::SPECIALIST, id::CARAVAN], &[id::COPPER; 9]);
            g.play(id::SPECIALIST);
            g.step(card(id::CARAVAN));
            g.step(mode);
            g.next_turn();
            assert_eq!([id::CARAVAN, id::SPECIALIST].map(|c| g.count(Loc::InPlay(P0), c)), [1, stays]);
            g.until(P0, Phase::Treasure);
            assert_eq!(g.size(Loc::Hand(P0)), 5 + drawn);
        }
    }

    /// The second play resolves with a window of its own: a Royal Carriage may be called after the
    /// first and after the second.
    #[test]
    fn each_of_the_two_plays_can_be_answered_by_a_royal_carriage() {
        let mut g = ready(&[id::SPECIALIST, id::VILLAGE], &[id::COPPER; 9]);
        for _ in 0..2 {
            g.to_mat(P0, id::ROYAL_CARRIAGE);
        }
        g.play(id::SPECIALIST);
        g.step(card(id::VILLAGE));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(Choice::Stop);
        assert!(asks(&g) && g.played(id::VILLAGE) == 2);
        g.step(AGAIN);
        assert_eq!((g.asks(), g.played(id::VILLAGE)), (Some((P0, Asker::Turn(Phase::Action), 1)), 3));
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(g.played(id::VILLAGE), 4);
    }

    /// A Specialist played twice by a Throne Room, each time on a Caravan that a Royal Carriage has
    /// played again before the Specialist does: every card that repeated a Caravan stays with it.
    #[test]
    fn a_specialist_played_twice_stays_for_two_cards_that_carriages_replayed() {
        let mut g = ready(&[id::THRONE_ROOM, id::SPECIALIST, id::CARAVAN, id::CARAVAN], &[id::COPPER; 12]);
        for _ in 0..2 {
            g.to_mat(P0, id::ROYAL_CARRIAGE);
        }
        g.play(id::THRONE_ROOM);
        g.step(card(id::SPECIALIST));
        for left in [1, 0] {
            g.step(card(id::CARAVAN));
            g.step(card(id::ROYAL_CARRIAGE));
            if left > 0 {
                g.step(Choice::Stop);
            }
            assert!(asks(&g), "{:?}", g.asks());
            g.step(AGAIN);
            // The second Carriage is offered after the Caravan's last play and after the Specialist's.
            for _ in 0..2 * left {
                g.step(Choice::Stop);
            }
        }
        assert_eq!(g.played(id::CARAVAN), 6);
        g.next_turn();
        let stay = [id::CARAVAN, id::ROYAL_CARRIAGE, id::SPECIALIST].map(|c| g.count(Loc::InPlay(P0), c));
        assert_eq!(stay, [2, 2, 1]);
        g.until(P0, Phase::Treasure);
        assert_eq!(g.size(Loc::Hand(P0)), 5 + 6);
    }

    /// The cards that play cards inside one another, each keeping its own frames below the next play:
    /// within setup's bounds of the stack and of the pinned records.
    #[test]
    fn a_chain_of_the_cards_that_play_cards_stays_within_the_bounds() {
        let piles = ["Crown", "Procession", "Specialist", "Throne Room", "King's Court", "Smithy", "Crystal Ball"];
        let chain = [id::CROWN, id::PROCESSION, id::SPECIALIST, id::KINGS_COURT, id::THRONE_ROOM, id::SMITHY];
        let mut g = Game::new(&piles);
        g.arrange(P0, &chain, &[id::COPPER; 40], &[], &[]);
        g.action_phase();
        for c in chain {
            g.step(card(c));
        }
        assert_eq!(g.played(id::SMITHY), 2);
        g.next_turn();
        let (stack, _, pinned) = g.bounds(&piles);
        println!("{:?} of {stack} frames and {pinned} pinned records", g.max);
        assert!(g.max.stack <= stack && g.max.pinned <= pinned && g.max.pinned >= 6, "{:?}", g.max);
    }

    /// Played by an Overlord from the Supply, it is not in play: nothing stays for the Caravan it
    /// played twice, whose second play loses what it set up (Q-0020).
    #[test]
    fn from_the_supply_nothing_stays_and_the_second_play_sets_up_nothing() {
        let mut g = ready(&[id::OVERLORD, id::CARAVAN], &[id::COPPER; 9]);
        g.play(id::OVERLORD);
        g.step(card(id::SPECIALIST));
        g.step(card(id::CARAVAN));
        g.step(AGAIN);
        assert_eq!(g.played(id::CARAVAN), 2);
        g.next_turn();
        assert_eq!([id::OVERLORD, id::CARAVAN].map(|c| g.count(Loc::InPlay(P0), c)), [0, 1]);
        g.until(P0, Phase::Treasure);
        assert_eq!(g.size(Loc::Hand(P0)), 6);
    }

    /// A Militia sent back to its pile by a Way in its first play attacks again, by Throne Room or
    /// Specialist: a Moat shown to the second play answers that play.
    #[test]
    fn a_moat_answers_an_attack_whose_card_left_play() {
        for by in [id::THRONE_ROOM, id::SPECIALIST] {
            let piles = ["Specialist", "Militia", "Moat", "Throne Room"];
            let mut g = Game::traits(&piles, &["Way of the Horse"], &[]);
            g.arrange(P0, &[by, id::MILITIA], &[id::COPPER; 4], &[], &[]);
            g.arrange(P1, &[id::MOAT, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE], &[], &[], &[]);
            g.action_phase();
            g.play(by);
            g.step(Choice::Stop);
            g.step(card(id::MILITIA));
            g.step(Choice::Stop);
            g.step(card(id::WAY_OF_THE_HORSE));
            if by == id::SPECIALIST {
                g.step(AGAIN);
            }
            assert_eq!(g.asks(), Some((P1, Asker::Turn(Phase::Action), 1)), "{}", by.name());
            let mut hit = g;
            hit.step(Choice::Stop);
            hit.step(Choice::Stop);
            assert_eq!(hit.asks().map(|a| (a.0, a.1)), Some((P1, Asker::Card(id::MILITIA))), "{}", by.name());
            g.step(card(id::MOAT));
            g.step(Choice::Stop);
            assert_eq!((g.coins(), g.size(Loc::Hand(P1))), (2, 5));
            assert_ne!(g.asks().map(|a| a.0), Some(P1), "{}: {:?}", by.name(), g.asks());
        }
    }

    /// In a possessed turn the possessor answers both questions, and gains the copy.
    #[test]
    fn the_possessor_chooses_and_gains_the_copy() {
        let mut g = ready(&[id::POSSESSION], &[]);
        g.arrange(P1, &[id::SPECIALIST, id::SMITHY], &[id::COPPER; 3], &[], &[]);
        g.play(id::POSSESSION);
        g.until(P1, Phase::Action);
        g.play(id::SPECIALIST);
        g.step(card(id::SMITHY));
        assert_eq!((g.asks().map(|a| a.0), g.actor()), (Some(P1), Some(P0)));
        g.step(COPY);
        assert_eq!((g.top_of_discard(P0), g.size(Loc::Discard(P1))), (Some(id::SMITHY), 0));
    }
}
