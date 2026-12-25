//! Discarded from play, it may go onto the deck, unless its player gained a Victory card in a Buy
//! phase of the turn (`docs/rules/cards/seaside.md`, Treasury).

use crate::card::prelude::*;

pub(crate) struct Treasury;

impl Behavior for Treasury {
    const ID: CardId = id::TREASURY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::LeavesPlay, live: Live::Moved, optional: true, fire: leaves }];
    const WANTS: Option<WantsFn> = Some(|s, f| f.lies && !s.turn_has(Flag::VictoryGained));
}

fn play(h: Hook<'_, Treasury>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_coins(1);
}

fn leaves(h: Hook<'_, Treasury>, _f: Fired) {
    h.plan().take_moved(TakeTo::DeckTop);
}

frames!(Treasury => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::{Step, When};

    const TREASURY: Choice = Choice::Card(id::TREASURY);
    /// Which card in play is discarded next.
    const NEXT: Option<(Player, Asker, u8)> = Some((P0, Asker::Turn(Phase::Cleanup), 0));
    /// The window of the card that left.
    const LEFT: Option<(Player, Asker, u8)> = Some((P0, Asker::Turn(Phase::Cleanup), 1));

    /// P0's Buy decision with `n` Treasuries played, over Estates.
    fn played(piles: &[&str], n: usize) -> Game {
        let mut g = Game::new(&[&["Treasury"], piles].concat());
        g.arrange(P0, &vec![id::TREASURY; n], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        for _ in 0..n {
            g.play(id::TREASURY);
        }
        g.until(P0, Phase::Buy);
        g.set_buys(3);
        g
    }

    fn in_hand(g: &Game) -> u8 {
        g.count(Loc::Hand(P0), id::TREASURY)
    }

    #[test]
    fn played_it_draws_a_card_with_an_action_and_a_coin() {
        let g = played(&[], 1);
        assert_eq!((g.actions(), g.coins(), g.size(Loc::Hand(P0))), (1, 1, 1));
    }

    /// Discarded in Clean-up it may go onto the deck, before the next hand is drawn, which so has it.
    /// Both players see where it goes.
    #[test]
    fn put_onto_the_deck_it_is_in_the_next_hand() {
        for back in 0..=2 {
            let mut g = played(&[], 2);
            g.step(Choice::Stop);
            for i in 0..2 {
                assert_eq!((g.asks(), offered(&g.legal())), (NEXT, vec![None, Some("Treasury")]), "{i}");
                g.step(TREASURY);
                assert_eq!((g.asks(), offered(&g.legal())), (LEFT, vec![None, Some("Treasury")]));
                assert_eq!(g.count(Loc::InPlay(P0), id::TREASURY), 1 - i, "each is discarded alone");
                let mut left = g;
                left.step(if i < back { TREASURY } else { Choice::Stop });
                g = left;
            }
            assert_eq!((g.turn().0, in_hand(&g), g.size(Loc::Hand(P0))), (P1, back, 5));
            assert_eq!(g.count(Loc::Discard(P0), id::TREASURY), 2 - back);
            assert_eq!(g.seen(P1, Loc::Hand(P0), id::TREASURY), back);
        }
    }

    /// The rest at once, with no more questions.
    #[test]
    fn its_player_may_leave_them_all() {
        let mut g = played(&[], 2);
        g.step(Choice::Stop);
        g.step(Choice::Stop);
        assert_eq!((g.turn().0, in_hand(&g), g.count(Loc::Discard(P0), id::TREASURY)), (P1, 0, 2));
    }

    /// Seaside2nd p.6 with the April 2026 erratum: a Victory card gained in any Buy phase of the turn
    /// forbids it, one gained in the Action phase does not; nor does another card.
    #[test]
    fn a_victory_card_of_a_buy_phase_forbids_it() {
        let mut asked = Vec::new();
        for bought in [None, Some(id::SILVER), Some(id::ESTATE)] {
            let mut g = played(&[], 1);
            g.add_coins(5);
            if let Some(c) = bought {
                g.step(card(c));
            }
            g.step(Choice::Stop);
            asked.push(g.asks() == NEXT);
        }
        assert_eq!(asked, [true, true, false]);

        // In the first of two Buy phases.
        let mut g = played(&["Villa"], 1);
        g.add_coins(9);
        g.step(card(id::ESTATE));
        g.step(card(id::VILLA));
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        assert_eq!(g.turn().0, P1);

        // In the Action phase that a Villa brought back, and before it.
        let mut g = played(&["Villa", "Workshop"], 1);
        g.add_coins(9);
        g.to_hand(P0, id::WORKSHOP);
        g.step(card(id::VILLA));
        g.play(id::WORKSHOP);
        g.step(card(id::ESTATE));
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        assert_eq!(g.asks(), NEXT);
    }

    /// The next turn starts free of it.
    #[test]
    fn the_victory_card_counts_for_its_turn_alone() {
        let mut g = played(&[], 1);
        g.add_coins(5);
        g.step(card(id::ESTATE));
        g.next_turn();
        g.next_turn();
        g.arrange(P0, &[id::TREASURY], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::TREASURY);
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        assert_eq!(g.asks(), NEXT);
    }

    /// What the possessed player buys the possessor gains, so it forbids nothing. The possessor
    /// decides, over the possessed player's own deck.
    #[test]
    fn in_a_possessed_turn_the_possessors_gain_forbids_nothing() {
        let mut g = possessed(&["Treasury"], &[id::TREASURY], &[id::COPPER; 10]);
        g.play(id::TREASURY);
        g.until(P1, Phase::Buy);
        g.set_buys(2);
        g.add_coins(5);
        g.step(card(id::ESTATE));
        g.step(Choice::Stop);
        assert_eq!((g.asks(), g.actor()), (Some((P1, Asker::Turn(Phase::Cleanup), 0)), Some(P0)));
        g.step(TREASURY);
        g.step(TREASURY);
        assert_eq!(g.count(Loc::Hand(P1), id::TREASURY), 1);
    }

    /// Played twice it is still one card that leaves play; played by an Overlord it lies in the Supply,
    /// and the Overlord that leaves play is no Treasury.
    #[test]
    fn one_card_in_play_is_asked_about_once_and_an_overlord_never() {
        let mut g = Game::new(&["Treasury", "Throne Room"]);
        g.arrange(P0, &[id::THRONE_ROOM, id::TREASURY], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(TREASURY);
        assert_eq!((g.actions(), g.coins()), (2, 2));
        g.until(P0, Phase::Buy);
        g.set_buys(3);
        g.step(Choice::Stop);
        assert_eq!((g.asks(), offered(&g.legal())), (NEXT, vec![None, Some("Treasury")]));
        g.step(TREASURY);
        g.step(TREASURY);
        assert_eq!((g.turn().0, in_hand(&g)), (P1, 1));

        let mut g = Game::new(&["Treasury", "Overlord"]);
        g.arrange(P0, &[id::OVERLORD], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::OVERLORD);
        assert_eq!((g.actions(), g.coins()), (1, 1));
        g.until(P0, Phase::Buy);
        g.set_buys(3);
        g.step(Choice::Stop);
        assert_eq!(g.turn().0, P1);
    }

    /// It is the card in play that is discarded, whatever its play did.
    #[test]
    fn played_as_a_way_it_may_go_back_too() {
        let mut g = Game::traits(&["Treasury"], &["Way of the Ox"], &[]);
        g.arrange(P0, &[id::TREASURY], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::TREASURY);
        g.step(card(id::WAY_OF_THE_OX));
        assert_eq!(g.coins(), 0);
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        g.step(TREASURY);
        g.step(TREASURY);
        assert_eq!(in_hand(&g), 1);
    }

    /// Reckless (`docs/rules/cards/plunder.md`): put onto the deck first it is not there to go back to
    /// its pile; left in the discard pile it goes there, and it was never on top of what is left.
    #[test]
    fn of_a_reckless_pile_it_goes_back_there_unless_it_is_taken() {
        for back in [false, true] {
            let mut g = Game::traits(&["Treasury"], &[], &[("Reckless", "Treasury")]);
            g.arrange(P0, &[id::TREASURY, id::TREASURY], &[id::COPPER; 10], &[], &[]);
            g.action_phase();
            let pile = g.count(Loc::Supply, id::TREASURY);
            g.play(id::TREASURY);
            g.play(id::TREASURY);
            g.until(P0, Phase::Buy);
            g.step(Choice::Stop);
            g.step(TREASURY);
            assert_eq!((g.asks(), g.count(Loc::Discard(P0), id::TREASURY)), (LEFT, 1));
            g.step(if back { TREASURY } else { Choice::Stop });
            assert_eq!(g.asks(), NEXT);
            assert_eq!(g.count(Loc::Discard(P0), id::TREASURY), 0);
            assert_eq!(g.count(Loc::Supply, id::TREASURY), pile + u8::from(!back));
            g.step(Choice::Stop);
            assert_eq!((in_hand(&g), g.count(Loc::Supply, id::TREASURY)), (u8::from(back), pile + 2 - u8::from(back)));
        }
    }

    /// The same step before Clean-up: a Reckless card discarded from play goes to its pile, and one
    /// that something keeps in play is not the one discarded.
    #[test]
    fn a_card_discarded_from_play_in_the_middle_of_a_turn() {
        let mut g = Game::traits(&["Smithy"], &[], &[("Reckless", "Smithy")]);
        g.arrange(P0, &[id::SMITHY], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        let (pile, smithy) = (g.count(Loc::Supply, id::SMITHY), g.slot(id::SMITHY));
        g.play(id::SMITHY);
        g.run_steps(&[Step::Discard { player: P0, card: smithy, from: Loc::InPlay(P0) }]);
        assert_eq!((g.size(Loc::InPlay(P0)), g.size(Loc::Discard(P0))), (0, 0));
        assert_eq!(g.count(Loc::Supply, id::SMITHY), pile + 1);

        let mut g = Game::new(&["Caravan"]);
        g.arrange(P0, &[id::CARAVAN], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::CARAVAN);
        let caravan = Step::Discard { player: P0, card: g.slot(id::CARAVAN), from: Loc::InPlay(P0) };
        g.run_steps(&[caravan]);
        assert_eq!((g.size(Loc::InPlay(P0)), g.size(Loc::Discard(P0))), (1, 0));
        g.to_play(P0, id::CARAVAN);
        g.run_steps(&[caravan]);
        assert_eq!((g.size(Loc::InPlay(P0)), g.size(Loc::Discard(P0))), (1, 1));
        g.next_turn();
        assert_eq!((g.size(Loc::InPlay(P0)), g.pending()), (1, 1), "the one that waits is the one left");
    }

    /// An effect of the turn hears each card that leaves and none that stays: of two Caravans the one
    /// of the turn before. What must act keeps Stop away.
    #[test]
    fn an_effect_of_the_turn_hears_the_copy_that_leaves() {
        let piles = ["Treasury", "Caravan", "Collection"];
        let mut from = Game::new(&piles);
        from.arrange(P0, &[id::COLLECTION], &[id::COPPER; 5], &[], &[]);
        from.action_phase();
        from.until(P0, Phase::Treasure);
        from.play(id::COLLECTION);

        let mut g = Game::new(&piles);
        g.arrange(P0, &[id::CARAVAN], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::CARAVAN);
        g.to_play(P0, id::CARAVAN);
        g.until(P0, Phase::Buy);
        g.listen(&from, id::COLLECTION, When::LeavesPlay);
        g.ask_everything();
        g.step(Choice::Stop);
        assert_eq!((g.asks(), offered(&g.legal())), (NEXT, vec![Some("Caravan")]));
        g.step(card(id::CARAVAN));
        assert_eq!((g.asks(), offered(&g.legal())), (LEFT, vec![Some("Collection")]));
        g.step(card(id::COLLECTION));
        assert_eq!((g.vp_tokens(), g.turn().0, g.count(Loc::InPlay(P0), id::CARAVAN)), ([1, 0], P1, 1));
    }

    /// W2 of the hidden cards: what P0 holds does not show in the order its cards leave play.
    #[test]
    fn the_order_the_cards_leave_play_in_tells_nothing_of_the_hand() {
        let [mut a, mut b] = worlds(&["Treasury"], id::ESTATE, id::DUCHY, |g, x, y| {
            g.arrange(P0, &[id::TREASURY, id::TREASURY, x], &[id::COPPER, id::COPPER, y], &[id::COPPER; 6], &[]);
            g.action_phase();
        });
        let stop = Choice::Stop;
        for (n, c) in [TREASURY, TREASURY, stop, stop, TREASURY, TREASURY, TREASURY].into_iter().enumerate() {
            assert_eq!((a.asks(), a.legal()), (b.asks(), b.legal()), "{n}");
            assert!(a.s.observe(P1) == b.s.observe(P1), "P1 told the worlds apart at decision {n}: {:?}", a.asks());
            a.step(c);
            b.step(c);
        }
        assert_eq!(a.asks(), LEFT, "the second one's window");
        assert!(a.s.observe(P1) == b.s.observe(P1));
        assert!(a.s.observe(P0) != b.s.observe(P0));
    }
}
