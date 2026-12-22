//! Two Actions; may gain an Action card costing up to 5 coins and no Potion
//! (Dominion-Alchemy-Rules p.6).

use crate::card::prelude::*;

pub(crate) struct University;

impl Behavior for University {
    const ID: CardId = id::UNIVERSITY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, University>, me: Me) {
    let mut p = h.plan();
    p.add_actions(2);
    p.ask(GainAction { owner: me.owner() });
}

/// Optional. With no card to gain there is no decision (alchemy.md, University).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainAction {
    owner: Player,
}

fn gainable(s: &State, card: Slot) -> bool {
    s.in_supply(card) && s.types_of(card).has(Types::ACTION) && s.cost_of(card).le(Cost::coins(5))
}

impl Decide<University> for GainAction {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.map_or_else(|| s.any(Loc::Supply, &|k| gainable(s, k)), |k| gainable(s, k))
    }

    fn resume(self, h: Hook<'_, University>, a: Option<Slot>) {
        let Some(card) = a else { return };
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(University => enum Frame {
    ask GainAction(GainAction),
});
holds!(GainAction { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 7] =
        ["University", "Throne Room", "Village", "Market", "Gardens", "Familiar", "Royal Carriage"];

    fn ready(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g
    }

    /// Two Actions, and the offer: each Action pile up to 5 coins with no Potion, or nothing.
    /// Neither Familiar nor University (a Potion) nor a card without the Action type.
    #[test]
    fn two_actions_and_an_action_up_to_five() {
        let mut g = ready(&PILES, &[id::UNIVERSITY]);
        g.play(id::UNIVERSITY);
        assert_eq!(g.actions(), 2);
        let want = [None, Some("Throne Room"), Some("Village"), Some("Market"), Some("Royal Carriage")];
        assert_eq!(offered(&g.legal()), want);
        g.step(card(id::MARKET));
        assert_eq!((g.count(Loc::Discard(P0), id::MARKET), g.count(Loc::Supply, id::MARKET)), (1, 9));
    }

    #[test]
    fn the_gain_may_be_declined_and_runs_twice_under_throne_room() {
        let mut g = ready(&PILES, &[id::UNIVERSITY]);
        g.play(id::UNIVERSITY);
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::Discard(P0)), g.actions()), (0, 2));

        let mut g = ready(&PILES, &[id::THRONE_ROOM, id::UNIVERSITY]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::UNIVERSITY));
        g.step(card(id::VILLAGE));
        g.step(card(id::VILLAGE));
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.actions()), (2, 4));
    }

    /// With Inheritance the buyer's Supply Estates are Actions during the buyer's turn.
    #[test]
    fn an_estate_is_gainable_under_inheritance() {
        let mut g = Game::traits(&["University", "Village"], &["Inheritance"], &[]);
        let k = g.slot(id::VILLAGE);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::UNIVERSITY], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::UNIVERSITY);
        assert!(g.legal().contains(&card(id::ESTATE)));
    }

    /// A Royal Carriage replays it: two more Actions and a second gain.
    #[test]
    fn a_called_royal_carriage_replays_it() {
        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::UNIVERSITY], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::UNIVERSITY);
        g.step(card(id::VILLAGE));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::VILLAGE));
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.actions()), (2, 4));
    }

    /// With no card to gain there is no decision, also not one that only declines.
    #[test]
    fn with_nothing_to_gain_there_is_no_decision() {
        for auto_single in [true, false] {
            let mut g = Game::with(&["University", "Village"], Rules { auto_single }, 17);
            g.drain(id::VILLAGE, 10);
            g.arrange(P0, &[id::UNIVERSITY], &[id::COPPER; 8], &[], &[]);
            g.action_phase();
            g.play(id::UNIVERSITY);
            assert_eq!(g.actions(), 2);
            assert!(!matches!(g.asks(), Some((_, Asker::Card(_), _))), "{auto_single}: {:?}", g.asks());
        }
    }

    /// Dominion-Alchemy-Rules p.5: in a possessed turn the possessor gains the card.
    #[test]
    fn in_a_possessed_turn_the_possessor_gains() {
        let mut g = Game::new(&["University", "Village", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::UNIVERSITY], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::UNIVERSITY);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::VILLAGE));
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.count(Loc::Discard(P1), id::VILLAGE)), (1, 0));
    }
}
