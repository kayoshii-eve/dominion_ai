//! An Ally: as a player discards their hand in Clean-up, each Favor keeps one card of it, beside the
//! next hand of the usual size (Allies-2023 p.9).

use crate::card::prelude::*;

pub(crate) struct CoastalHaven;

impl Behavior for CoastalHaven {
    const ID: CardId = id::COASTAL_HAVEN;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::HandCleanup, live: Live::Table, optional: true, fire }];
    const WANTS: Option<WantsFn> = Some(|s, f| keeps(s, f.player) > 0);
}

/// The most cards `p` can keep.
fn keeps(s: &State, p: Player) -> u8 {
    s.favors(p).min(s.size(Loc::Hand(p))).min(u8::MAX.into()) as u8
}

fn fire(h: Hook<'_, CoastalHaven>, f: Fired) {
    h.plan().pick(Keep { owner: f.player });
}

/// The set and its number are one choice: nothing can happen between the payment and the pick. The
/// other player learns the number from the Favors.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Keep {
    owner: Player,
}

impl Selects<CoastalHaven> for Keep {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.owner), min: 1, max: keeps(s, self.owner) }
    }

    fn take(self, h: Hook<'_, CoastalHaven>, sel: Selection) -> Spent {
        let mut p = h.plan();
        p.spend_favors(self.owner, sel.len());
        p.keep_selected(sel)
    }
}

frames!(CoastalHaven => enum Frame {
    pick Keep(Keep),
});
holds!(Keep { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const HAVEN: Choice = Choice::Card(id::COASTAL_HAVEN);

    fn game(piles: &[&str]) -> Game {
        let k =
            Kingdom::from_names(&[&["Underling"], piles].concat(), &["Coastal Haven"]).expect("cards the loop runs");
        Game::of(k, Rules::default(), 37)
    }

    /// P0 at the question of its Clean-up, with `hand` over Coppers and `favors` Favors.
    fn cleaning(favors: u16, hand: &[CardId]) -> Game {
        let mut g = game(&["Village"]);
        g.arrange(P0, hand, &[id::COPPER; 12], &[], &[]);
        g.set_favors(P0, favors);
        g.action_phase();
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        g
    }

    /// The cards named stay beside five new ones, and the others are discarded.
    #[test]
    fn each_favor_keeps_a_card_beside_the_next_hand() {
        let mut g = cleaning(3, &[id::ESTATE, id::DUCHY, id::PROVINCE]);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Cleanup), 1)));
        g.accepted(&[HAVEN, Choice::Stop]);
        g.step(HAVEN);
        g.refused(Choice::Stop);
        g.step(card(id::ESTATE));
        g.step(card(id::PROVINCE));
        g.step(Choice::Stop);
        let held = [id::ESTATE, id::DUCHY, id::PROVINCE, id::COPPER].map(|c| g.count(Loc::Hand(P0), c));
        assert_eq!((held, g.favors()), ([1, 0, 1, 5], [1, 1]));
        assert_eq!((g.turn().0, g.size(Loc::Discard(P0)), g.top_of_discard(P0)), (P1, 1, Some(id::DUCHY)));
    }

    /// No more cards than are in the hand, and none without a Favor or without a card.
    #[test]
    fn the_favors_and_the_hand_limit_what_is_kept() {
        let mut g = cleaning(9, &[id::ESTATE, id::DUCHY]);
        g.step(HAVEN);
        g.step(card(id::ESTATE));
        g.step(card(id::DUCHY));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)), g.favors()), (7, 0, [7, 1]));
        for (favors, hand) in [(0, &[id::ESTATE][..]), (4, &[])] {
            assert_eq!(cleaning(favors, hand).turn().0, P1, "{favors} {hand:?}");
        }
        let mut g = cleaning(4, &[id::ESTATE, id::DUCHY]);
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::Hand(P0)), g.favors()), (5, [4, 1]));
    }

    /// An Outpost's hand of three has the kept cards beside it.
    #[test]
    fn a_smaller_next_hand_has_them_beside_it() {
        let mut g = game(&["Outpost"]);
        g.arrange(P0, &[id::OUTPOST, id::ESTATE, id::DUCHY], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::OUTPOST);
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        g.step(HAVEN);
        g.step(card(id::DUCHY));
        assert_eq!((g.turn().0, g.turn().1), (P0, TurnKind::Outpost));
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::DUCHY)), (4, 1));
    }

    /// What acts as Clean-up starts comes before the hand is asked about: a card it draws can be kept. No
    /// accepted card acts there yet, so the draw of a Way stands in.
    #[test]
    fn a_card_drawn_as_clean_up_starts_can_be_kept() {
        use crate::cards::menagerie::way_of_the_squirrel::{DrawAtEnd, WayOfTheSquirrel};
        use crate::turn::When;
        let k = Kingdom::from_names(&["Underling"], &["Coastal Haven", "Way of the Squirrel"]);
        let mut g = Game::of(k.expect("cards the loop runs"), Rules::default(), 37);
        g.arrange(P0, &[id::ESTATE], &[id::GOLD, id::SILVER], &[id::COPPER; 10], &[]);
        g.set_favors(P0, 1);
        g.action_phase();
        g.run_plan::<WayOfTheSquirrel>(|mut p| p.this_turn(P0, When::CleanupStart, DrawAtEnd));
        g.until(P0, Phase::Buy);
        assert_eq!(g.size(Loc::Hand(P0)), 1);
        g.step(Choice::Stop);
        g.accepted(&[HAVEN, Choice::Stop]);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (3, 0));
        g.step(HAVEN);
        g.step(card(id::GOLD));
        assert_eq!((g.turn().0, g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Hand(P0))), (P1, 1, 6));
    }

    /// The other player learns how many cards stay and not which, also of a card they had seen; the
    /// possessor of the turn chooses them.
    #[test]
    fn the_other_player_learns_the_number_alone() {
        // Of a Duchy and a Province one is kept; the other goes under an Estate, which is on top.
        let world = |kept: CardId, gone: CardId| {
            (1..200)
                .map(|seed| {
                    let mut g = cleaning(1, &[id::ESTATE, id::DUCHY, id::PROVINCE]);
                    g.rng = crate::selfcheck::Capped::test(seed);
                    g.step(HAVEN);
                    g.step(card(kept));
                    g
                })
                .find(|g| g.top_of_discard(P0) == Some(id::ESTATE) && g.count(Loc::Discard(P0), gone) == 1)
                .expect("the Estate on top")
        };
        let (a, b) = (world(id::DUCHY, id::PROVINCE), world(id::PROVINCE, id::DUCHY));
        assert_eq!([a, b].map(|g| g.size(Loc::Hand(P0))), [6, 6]);
        assert!(a.s.observe(P1) == b.s.observe(P1) && a.s.observe(P0) != b.s.observe(P0));

        let mut g = cleaning(1, &[id::ESTATE, id::DUCHY, id::PROVINCE]);
        g.run_steps(&[crate::turn::Step::RevealHand { player: P0 }]);
        assert_eq!(g.known(P1, Loc::Hand(P0)), 3);
        g.step(HAVEN);
        g.step(card(id::DUCHY));
        assert_eq!(g.known(P1, Loc::Hand(P0)), 0);
    }

    #[test]
    fn in_a_possessed_turn_the_possessor_keeps_cards_for_the_possessed_player() {
        let mut g = game(&["Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::GOLD, id::ESTATE], &[id::COPPER; 10], &[], &[]);
        g.next_turn();
        g.until(P1, Phase::Buy);
        g.step(Choice::Stop);
        assert_eq!((g.asks().map(|a| a.0), g.actor()), (Some(P1), Some(P0)));
        g.step(HAVEN);
        g.step(card(id::ESTATE));
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Hand(P1), id::ESTATE), g.favors()), (6, 1, [1, 0]));
    }
}
