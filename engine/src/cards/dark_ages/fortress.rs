//! Played: one card, two more Actions. Trashed, it comes back to its trasher's hand
//! (`docs/rules/cards/dark_ages.md`, Fortress).

use crate::card::prelude::*;

pub(crate) struct Fortress;

impl Behavior for Fortress {
    const ID: CardId = id::FORTRESS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: trashed }];
    const WANTS: Option<WantsFn> = Some(|_, f| f.lies);
}

fn play(h: Hook<'_, Fortress>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(2);
}

/// A possessed player's cards are set aside as they are trashed. That and this return are of one time:
/// the possessor says which comes first, and the other then finds the card gone
/// (`docs/rules/cards/dark_ages.md`, Possession).
fn trashed(h: Hook<'_, Fortress>, f: Fired) {
    let mut p = h.plan();
    if f.set_aside {
        p.ask(Choose { owner: f.player });
    } else {
        p.take_moved(TakeTo::Hand);
    }
}

modes!(
    pub(crate) enum Goes {
        Hand,
        Aside,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Fortress> for Choose {
    type Answer = Goes;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Fortress>, a: Goes) {
        if a == Goes::Hand {
            h.plan().take_moved(TakeTo::Hand);
        }
    }
}

frames!(Fortress => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const FORTRESS: Choice = Choice::Card(id::FORTRESS);
    /// The question of a window in P0's Action phase.
    const WINDOW: Option<(Player, Asker, u8)> = Some((P0, Asker::Turn(Phase::Action), 1));
    const HAND: Choice = Choice::Mode(0);
    const ASIDE: Choice = Choice::Mode(1);

    fn ready(piles: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&[&["Fortress"], piles].concat());
        g.arrange(P0, hand, top, &[id::COPPER; 6], &[]);
        g.action_phase();
        g
    }

    /// Where the Fortresses of `p` are: hand, trash, set aside in a possessed turn, discard pile.
    fn places(g: &Game, p: Player) -> [u8; 4] {
        [Loc::Hand(p), Loc::Trash, Loc::PossessedTrash(p), Loc::Discard(p)].map(|at| g.count(at, id::FORTRESS))
    }

    /// Each way it is played gives one card and two Actions.
    #[test]
    fn played_it_draws_a_card_and_gives_two_actions() {
        let mut g = ready(&[], &[id::FORTRESS], &[id::GOLD]);
        g.play(id::FORTRESS);
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::GOLD)), (2, 1));
        for &host in Host::of(id::FORTRESS) {
            let mut g = hosted(host, id::FORTRESS, &[], &[id::GOLD, id::GOLD]);
            host.again(&mut g);
            assert_eq!(u16::from(g.count(Loc::Hand(P0), id::GOLD)), host.plays(), "{host:?}");
        }
        for (by, g) in commanded(id::FORTRESS, &[], &[id::GOLD]) {
            assert_eq!(g.count(Loc::Hand(P0), id::GOLD), 1, "{by:?}");
        }
    }

    /// Dominion-Rules-DarkAges p.6: it comes back to the hand, in sight of both, and can be played.
    #[test]
    fn trashed_it_comes_back_to_the_hand() {
        for n in [1, 2] {
            let mut hand = vec![id::CHAPEL];
            hand.extend(vec![id::FORTRESS; n]);
            let mut g = ready(&["Chapel"], &hand, &[]);
            g.set_actions(2);
            g.play(id::CHAPEL);
            for _ in 0..n {
                g.step(FORTRESS);
            }
            g.close(id::CHAPEL);
            assert_eq!(places(&g, P0), [n as u8, 0, 0, 0]);
            assert_eq!(usize::from(g.seen(P1, Loc::Hand(P0), id::FORTRESS)), n);
            assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0)));
            assert!(g.legal().contains(&FORTRESS));
        }
    }

    /// The return comes before the next instruction, which finds the card in the hand: a Remake
    /// trashes the same one twice, each time for a card of cost 5.
    #[test]
    fn the_next_instruction_of_the_card_can_trash_it_again() {
        let mut g = ready(&["Remake", "Laboratory"], &[id::REMAKE, id::FORTRESS, id::COPPER], &[]);
        g.play(id::REMAKE);
        for _ in 0..2 {
            g.step(FORTRESS);
            g.step(card(id::LABORATORY));
        }
        assert_eq!((places(&g, P0), g.count(Loc::Discard(P0), id::LABORATORY)), ([1, 0, 0, 0], 2));
    }

    /// It has been trashed all the same: a card that pays by its cost pays, Tomb gives its token,
    /// Market Square and Sewers answer, in any order with the return.
    #[test]
    fn what_hears_a_trash_hears_this_one() {
        let mut g = ready(&["Salvager"], &[id::SALVAGER, id::FORTRESS, id::COPPER], &[]);
        g.play(id::SALVAGER);
        g.step(FORTRESS);
        assert_eq!((g.coins(), places(&g, P0)), (4, [1, 0, 0, 0]));

        for first in [id::FORTRESS, id::MARKET_SQUARE, id::TOMB, id::SEWERS] {
            let mut g = Game::traits(&["Fortress", "Chapel", "Market Square"], &["Tomb", "Sewers"], &[]);
            g.arrange(P0, &[id::CHAPEL, id::FORTRESS, id::MARKET_SQUARE, id::CURSE], &[id::COPPER; 5], &[], &[]);
            g.own(P0, id::SEWERS);
            g.action_phase();
            g.play(id::CHAPEL);
            g.step(FORTRESS);
            g.step(Choice::Stop);
            assert_eq!(g.asks(), WINDOW);
            g.step(card(first));
            while !g.past_actions() {
                let legal = g.legal();
                let pick = [id::CURSE, id::MARKET_SQUARE, id::FORTRESS, id::TOMB, id::SEWERS].map(card);
                let pick = pick.into_iter().find(|c| legal.contains(c)).unwrap_or(legal[0]);
                g.step(pick);
            }
            assert_eq!(places(&g, P0), [1, 0, 0, 0], "{first:?}");
            assert_eq!((g.count(Loc::Trash, id::CURSE), g.vp_tokens()), (1, [2, 0]), "{first:?}");
            assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1, "{first:?}");
        }
    }

    /// Sewers can trash the one that has just come back; its own trash it does not hear.
    #[test]
    fn sewers_trashes_the_one_that_came_back() {
        let mut g = Game::traits(&["Fortress", "Chapel"], &["Sewers", "Tomb"], &[]);
        g.arrange(P0, &[id::CHAPEL, id::FORTRESS], &[id::COPPER; 5], &[], &[]);
        g.own(P0, id::SEWERS);
        g.action_phase();
        g.play(id::CHAPEL);
        g.step(FORTRESS);
        while !g.past_actions() {
            let legal = g.legal();
            g.step(if legal.contains(&FORTRESS) { FORTRESS } else { legal[legal.len() - 1] });
        }
        assert_eq!((places(&g, P0), g.vp_tokens()), ([1, 0, 0, 0], [2, 0]));
    }

    /// Procession trashes it, gains a card that costs one more, and it is in the hand by then.
    #[test]
    fn procession_gains_for_it_and_leaves_it_in_the_hand() {
        let mut g = ready(&["Procession", "Laboratory"], &[id::PROCESSION, id::FORTRESS], &[id::GOLD, id::GOLD]);
        g.play(id::PROCESSION);
        g.step(FORTRESS);
        assert_eq!((places(&g, P0), g.count(Loc::Discard(P0), id::LABORATORY), g.actions()), ([1, 0, 0, 0], 1, 4));
    }

    /// From the deck too: Lookout's trash; a Watchtower's of the one just gained.
    #[test]
    fn it_comes_to_the_hand_from_wherever_it_was_trashed() {
        let mut g = ready(&["Lookout"], &[id::LOOKOUT], &[id::FORTRESS, id::CURSE, id::SILVER]);
        g.play(id::LOOKOUT);
        g.step(FORTRESS);
        assert_eq!((places(&g, P0), g.legal()), ([1, 0, 0, 0], vec![card(id::SILVER), card(id::CURSE)]));

        let mut g = ready(&["Watchtower", "Workshop"], &[id::WORKSHOP, id::WATCHTOWER], &[]);
        g.play(id::WORKSHOP);
        g.step(FORTRESS);
        g.step(card(id::WATCHTOWER));
        g.step(Choice::Mode(0));
        assert_eq!(places(&g, P0), [1, 0, 0, 0]);
    }

    /// Trashed together with a Rats, its player says which acts first.
    #[test]
    fn with_a_rats_it_acts_in_either_order() {
        for first in [id::RATS, id::FORTRESS] {
            let mut g = ready(&["Chapel", "Rats"], &[id::CHAPEL, id::RATS, id::FORTRESS], &[id::GOLD, id::GOLD]);
            g.play(id::CHAPEL);
            g.step(FORTRESS);
            g.step(card(id::RATS));
            assert_eq!((g.asks(), offered(&g.legal())), (WINDOW, vec![Some("Fortress"), Some("Rats")]));
            g.step(card(first));
            assert!(g.past_actions());
            assert_eq!((places(&g, P0), g.count(Loc::Hand(P0), id::GOLD)), ([1, 0, 0, 0], 1));
        }
    }

    /// `docs/rules/cards/dark_ages.md`, Possession: the trash of the possessed player is set aside, and
    /// the possessor says whether it stays there until the turn ends or goes to the hand.
    #[test]
    fn in_a_possessed_turn_the_possessor_says_where_it_goes() {
        for (mode, hand, aside) in [(HAND, 1, 0), (ASIDE, 0, 1)] {
            let mut g = possessed(&["Fortress", "Chapel"], &[id::CHAPEL, id::FORTRESS], &[id::COPPER; 10]);
            g.play(id::CHAPEL);
            g.step(FORTRESS);
            g.close(id::CHAPEL);
            assert_eq!((g.asks(), g.actor()), (Some((P1, Asker::Card(id::FORTRESS), 0)), Some(P0)));
            assert_eq!(g.legal(), [HAND, ASIDE]);
            g.step(mode);
            assert_eq!(places(&g, P1), [hand, 0, aside, 0]);
            g.next_turn();
            assert_eq!(places(&g, P1), [0, 0, 0, 1], "discarded, or given back, as the turn ended");
        }
    }

    /// Two set aside at once: each has its own answer.
    #[test]
    fn each_of_two_trashed_in_a_possessed_turn_has_its_answer() {
        let hand = [id::CHAPEL, id::FORTRESS, id::FORTRESS];
        let mut g = possessed(&["Fortress", "Chapel"], &hand, &[id::COPPER; 10]);
        g.play(id::CHAPEL);
        g.step(FORTRESS);
        g.step(FORTRESS);
        g.close(id::CHAPEL);
        g.step(ASIDE);
        assert_eq!(places(&g, P1), [0, 0, 2, 0]);
        g.step(HAND);
        assert_eq!(places(&g, P1), [1, 0, 1, 0]);
    }

    /// The possessor's own, trashed by the possessed player's Attack, returns without a question.
    #[test]
    fn the_possessors_own_returns_in_a_possessed_turn() {
        let mut g = possessed(&["Fortress", "Swindler"], &[id::SWINDLER], &[id::COPPER; 5]);
        g.arrange(P0, &[id::COPPER; 5], &[id::FORTRESS, id::COPPER], &[], &[]);
        g.play(id::SWINDLER);
        assert_eq!((places(&g, P0), g.asks()), ([1, 0, 0, 0], Some((P1, Asker::Card(id::SWINDLER), 2))));
    }

    /// An Estate borrows what the card under its token does when played, and not what it does when
    /// trashed.
    #[test]
    fn an_estate_that_stands_for_it_stays_in_the_trash() {
        let mut g = Game::inheriting(id::FORTRESS, &[id::ESTATE, id::ESTATE], &[id::GOLD]);
        let trash = g.count(Loc::Trash, id::ESTATE);
        let step =
            crate::turn::Step::Trash { player: P0, card: g.slot(id::ESTATE), from: Loc::Hand(P0), unheard: None };
        g.run_steps(&[step]);
        assert_eq!((g.count(Loc::Trash, id::ESTATE), g.count(Loc::Hand(P0), id::ESTATE)), (trash + 1, 1));
    }
}
