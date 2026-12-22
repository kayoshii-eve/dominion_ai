//! Twice over: a card is trashed from hand and one costing exactly a coin more is gained
//! (CornucopiaGuilds-2024 p.7). The second card is chosen after the first gain.

use crate::card::prelude::*;

pub(crate) struct Remake;

impl Behavior for Remake {
    const ID: CardId = id::REMAKE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Remake>, me: Me) {
    let mut p = h.plan();
    p.ask(TrashOne { owner: me.owner() });
    p.ask(TrashOne { owner: me.owner() });
}

/// With an empty hand nothing is trashed and nothing gained.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Remake> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Remake>, card: Slot) {
        let cost = h.state().cost_of(card).plus(1);
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(GainExactly { owner: self.owner, cost });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainExactly {
    owner: Player,
    cost: Cost,
}

impl Decide<Remake> for GainExactly {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card) == self.cost
    }

    fn resume(self, h: Hook<'_, Remake>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Remake => enum Frame {
    ask TrashOne(TrashOne),
    ask GainExactly(GainExactly),
});
holds!(TrashOne { owner });
holds!(GainExactly { owner } cards { cost });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Remake", "Village", "Smithy", "Throne Room", "Royal Carriage", "Familiar"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g
    }

    /// CornucopiaGuilds-2024 p.7: twice, a card for one costing exactly a coin more.
    #[test]
    fn trashes_and_gains_twice() {
        let mut g = ready(&[id::REMAKE, id::ESTATE, id::ESTATE, id::COPPER]);
        g.play(id::REMAKE);
        g.step(card(id::ESTATE));
        assert_eq!(offered(&g.legal()), [Some("Silver"), Some("Village")]);
        g.step(card(id::VILLAGE));
        assert_eq!(g.legal(), [card(id::COPPER), card(id::ESTATE)], "the gain is in the discard pile");
        g.step(card(id::ESTATE));
        g.step(card(id::SILVER));
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.count(Loc::Discard(P0), id::SILVER)), (1, 1));
        assert_eq!(g.size(Loc::Hand(P0)), 1);
    }

    /// With no card a coin dearer the trash stands; a Potion in the cost must be matched.
    #[test]
    fn with_no_card_at_that_cost_it_only_trashes() {
        let mut g = ready(&[id::REMAKE, id::PROVINCE, id::FAMILIAR]);
        let trashed = g.size(Loc::Trash);
        g.play(id::REMAKE);
        g.step(card(id::PROVINCE));
        g.step(card(id::FAMILIAR));
        assert_eq!((g.size(Loc::Trash), g.size(Loc::Discard(P0)), g.size(Loc::Hand(P0))), (trashed + 2, 0, 0));
    }

    #[test]
    fn with_one_card_it_runs_once_and_with_none_not_at_all() {
        let mut g = ready(&[id::REMAKE, id::ESTATE]);
        g.play(id::REMAKE);
        g.step(card(id::ESTATE));
        g.step(card(id::SILVER));
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Discard(P0), id::SILVER)), (0, 1));
        assert_ne!(g.asks().map(|a| a.1), Some(Asker::Card(id::REMAKE)));

        let mut g = ready(&[id::REMAKE]);
        let trashed = g.size(Loc::Trash);
        g.play(id::REMAKE);
        assert_eq!(g.size(Loc::Trash), trashed);
        assert_ne!(g.asks().map(|a| a.1), Some(Asker::Card(id::REMAKE)));
    }

    #[test]
    fn under_throne_room_and_royal_carriage() {
        let mut g = ready(&[id::THRONE_ROOM, id::REMAKE, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::REMAKE));
        for _ in 0..4 {
            g.step(card(id::ESTATE));
            g.step(card(id::SILVER));
        }
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Discard(P0), id::SILVER)), (0, 4));

        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        let hand = [id::REMAKE, id::ESTATE, id::ESTATE, id::ESTATE];
        g.arrange(P0, &hand, &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::REMAKE);
        for _ in 0..2 {
            g.step(card(id::ESTATE));
            g.step(card(id::SILVER));
        }
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::ESTATE));
        g.step(card(id::SILVER));
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Discard(P0), id::SILVER)), (0, 3));
    }

    #[test]
    fn played_where_it_is_not_in_play() {
        let plays = commanded(id::REMAKE, &[id::ESTATE], &[id::COPPER; 6]);
        assert_eq!(plays.len(), 3);
        for (by, mut g) in plays {
            g.step(card(id::SILVER));
            assert_eq!(g.count(Loc::Discard(P0), id::SILVER), 1, "{}", by.name());
        }
    }

    /// The trashed card comes back at the turn's end and the possessor gains.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = possessed(&PILES, &[id::REMAKE, id::ESTATE], &[id::COPPER; 8]);
        g.play(id::REMAKE);
        assert_eq!(g.actor(), Some(P0));
        let before = g.count(Loc::Discard(P0), id::SILVER);
        g.step(card(id::SILVER));
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.count(Loc::Discard(P1), id::SILVER)), (before + 1, 0));
        assert_eq!(g.count(Loc::PossessedTrash(P1), id::ESTATE), 1);
    }

    #[test]
    fn the_cards_kept_are_hidden() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let hand = [id::REMAKE, id::ESTATE, id::COPPER, x, id::COPPER, id::COPPER];
            let mut top = [id::COPPER; 12];
            top[6] = y;
            g.arrange(P0, &hand, &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::REMAKE, id::ESTATE, id::COPPER]));
    }

    /// The trashed card costs what it costs now, not what is printed on it.
    #[test]
    fn a_cheap_card_is_trashed_at_its_cost() {
        let mut g = Game::traits(&["Remake", "Smithy", "Village", "Throne Room"], &["Cheap"], &[("Cheap", "Smithy")]);
        g.ask_everything();
        g.arrange(P0, &[id::REMAKE, id::SMITHY], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::REMAKE);
        g.step(card(id::SMITHY));
        let mut names = offered(&g.legal());
        names.sort();
        assert_eq!(names, [Some("Remake"), Some("Throne Room")]);
    }
}
