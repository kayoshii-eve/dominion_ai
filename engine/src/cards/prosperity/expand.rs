//! Trash a card from hand and gain one costing at most three coins more (Prosperity-2022 p.5).
//! With an empty hand nothing happens.

use crate::card::prelude::*;

pub(crate) struct Expand;

impl Behavior for Expand {
    const ID: CardId = id::EXPAND;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Expand>, me: Me) {
    h.plan().ask(TrashOne { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Expand> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Expand>, card: Slot) {
        let cap = h.state().cost_of(card).plus(3);
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(GainUpTo { owner: self.owner, cap });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
    cap: Cost,
}

impl Decide<Expand> for GainUpTo {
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

    fn resume(self, h: Hook<'_, Expand>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Expand => enum Frame {
    ask TrashOne(TrashOne),
    ask GainUpTo(GainUpTo),
});
holds!(TrashOne { owner });
holds!(GainUpTo { owner } cards { cap });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::state::Rules;

    const PILES: [&str; 5] = ["Expand", "Throne Room", "Royal Carriage", "Possession", "Village"];

    /// Every forced choice is a decision, so each trash and gain shows.
    fn game() -> Game {
        Game::with(&PILES, Rules { auto_single: false }, 17)
    }

    fn ready(hand: &[CardId]) -> Game {
        let mut g = game();
        g.arrange(P0, hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g
    }

    /// Prosperity-2022 p.5: up to three more, the trashed name included, a gain that is required.
    #[test]
    fn trashes_then_gains_up_to_three_more() {
        let mut g = ready(&[id::EXPAND, id::ESTATE]);
        g.play(id::EXPAND);
        let held = g.count(Loc::Trash, id::ESTATE);
        g.step(card(id::ESTATE));
        let legal = g.legal();
        assert!(legal.contains(&card(id::DUCHY)) && legal.contains(&card(id::ESTATE)));
        assert!(!legal.contains(&card(id::GOLD)) && !legal.contains(&Choice::Stop), "{legal:?}");
        g.step(card(id::DUCHY));
        assert_eq!((g.count(Loc::Trash, id::ESTATE) - held, g.count(Loc::Discard(P0), id::DUCHY)), (1, 1));
    }

    /// Twice under Throne Room and Royal Carriage; an empty hand does nothing.
    #[test]
    fn twice_and_with_an_empty_hand() {
        let mut g = ready(&[id::THRONE_ROOM, id::EXPAND, id::COPPER, id::COPPER]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::EXPAND));
        let held = g.count(Loc::Trash, id::COPPER);
        for _ in 0..2 {
            g.step(card(id::COPPER));
            g.step(card(id::ESTATE));
        }
        assert_eq!((g.count(Loc::Trash, id::COPPER) - held, g.count(Loc::Discard(P0), id::ESTATE)), (2, 2));
        let mut g = ready(&[id::EXPAND]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        let held = g.size(Loc::Trash);
        g.play(id::EXPAND);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.size(Loc::Trash), g.size(Loc::Discard(P0))), (held, 0));
    }

    /// With the pile empty the card is not offered; in a possessed turn the possessor chooses,
    /// gains the card, and the trashed one is set aside.
    #[test]
    fn an_empty_pile_and_a_possessed_turn() {
        let mut g = ready(&[id::EXPAND, id::ESTATE]);
        g.drain(id::DUCHY, 8);
        g.play(id::EXPAND);
        g.step(card(id::ESTATE));
        assert!(!g.legal().contains(&card(id::DUCHY)));

        let mut g = game();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.arrange(P1, &[id::EXPAND, id::ESTATE], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::EXPAND);
        g.step(card(id::ESTATE));
        g.step(card(id::DUCHY));
        assert_eq!(g.count(Loc::PossessedTrash(P1), id::ESTATE), 1);
        assert_eq!((g.count(Loc::Discard(P0), id::DUCHY), g.count(Loc::Discard(P1), id::DUCHY)), (1, 0));
    }

    /// The trashed card's Potion and Debt carry over into what may be gained.
    #[test]
    fn a_potion_or_debt_cost_carries_over() {
        let piles = ["Expand", "Familiar", "University", "Overlord", "Village", "Smithy"];
        let offered_after = |trashed: CardId| {
            let mut g = Game::with(&piles, Rules { auto_single: false }, 17);
            g.arrange(P0, &[id::EXPAND, trashed], &[id::COPPER; 5], &[], &[]);
            g.action_phase();
            g.play(id::EXPAND);
            g.step(card(trashed));
            offered(&g.legal()).into_iter().flatten().collect::<Vec<_>>()
        };
        let potion = offered_after(id::FAMILIAR);
        assert!(["Gold", "University", "Familiar"].iter().all(|c| potion.contains(c)), "{potion:?}");
        assert!(!potion.contains(&"Province") && !potion.contains(&"Overlord"), "{potion:?}");
        let debt = offered_after(id::OVERLORD);
        assert!(debt.contains(&"Overlord") && debt.contains(&"Village"), "{debt:?}");
        assert!(!debt.contains(&"Smithy") && !debt.contains(&"University"), "{debt:?}");
    }
}
