//! A Landmark. Each time a player trashes a card, that player takes one victory token, on any
//! player's turn and for any card trashed (Dominion-Empires-Rules p.14).

use crate::card::prelude::*;

pub(crate) struct Tomb;

impl Behavior for Tomb {
    const ID: CardId = id::TOMB;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Table, optional: false, fire }];
}

fn fire(h: Hook<'_, Tomb>, f: Fired) {
    h.plan().add_vp(f.player, 1);
}

frames!(Tomb => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::chance::Rng;
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;
    use crate::turn::Step;

    const COPPERS: [CardId; 12] = [id::COPPER; 12];

    fn game(piles: &[&str], landscapes: &[&str], rules: Rules) -> Game {
        let all = [&["Tomb"], landscapes].concat();
        Game::of(Kingdom::from_names(piles, &all).expect("cards the loop runs"), rules, 17)
    }

    /// Tomb in a kingdom of `piles`: P0 holds `hand` over Coppers, at its Action decision.
    fn with(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = game(piles, &[], Rules::default());
        g.arrange(P0, hand, &COPPERS, &[], &[]);
        g.action_phase();
        g
    }

    /// Dominion-Empires-Rules p.14 and Dominion-Rules-DarkAges p.6: four cards trashed at once
    /// are four tokens, two of one kind and two of others; no answer is asked for them.
    #[test]
    fn chapel_gives_a_token_for_each_of_four_cards() {
        let hand = [id::CHAPEL, id::COPPER, id::COPPER, id::ESTATE, id::SILVER];
        let mut g = with(&["Chapel"], &hand);
        let trash = g.size(Loc::Trash);
        g.play(id::CHAPEL);
        for c in [id::COPPER, id::COPPER, id::SILVER] {
            g.step(card(c));
            assert_eq!(g.vp_tokens(), [0, 0], "nothing is trashed before the set is full");
        }
        g.step(card(id::ESTATE));
        assert_eq!((g.vp_tokens(), g.size(Loc::Trash)), ([4, 0], trash + 4));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Buy), 0)));
        let points = g.vp();
        assert_eq!(points[0], 4, "the tokens are points: P0 has no Victory card left");
        // Four windows wait on the stack, and the one that fires stands above its token's step.
        let bound = Kingdom::from_names(&["Chapel"], &["Tomb"]).expect("runs").stack_bound();
        assert_eq!((g.max.stack, bound), (7, 7), "the stack bound is reached");
    }

    /// All the cards are in the trash before the first token is given: with single answers
    /// returned, each of the three windows is a decision with Tomb as its one answer, no Stop,
    /// and the trash holds the three cards at the first.
    #[test]
    fn every_card_moves_first_then_each_has_its_own_window() {
        let mut g = game(&["Chapel"], &[], Rules { auto_single: false });
        let hand = [id::CHAPEL, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE];
        g.arrange(P0, &hand, &COPPERS, &[], &[]);
        g.action_phase();
        let trash = g.size(Loc::Trash);
        g.play(id::CHAPEL);
        for c in [id::COPPER, id::COPPER, id::ESTATE] {
            g.step(card(c));
        }
        g.step(Choice::Stop);
        for n in 0..3 {
            assert_eq!((g.vp_tokens(), g.size(Loc::Trash)), ([n, 0], trash + 3));
            assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 1)));
            assert_eq!(g.legal(), [card(id::TOMB)], "mandatory");
            for viewer in [P0, P1] {
                let o = g.s.observe(viewer);
                assert!(o.determinize(&mut Rng::new(3)).observe(viewer) == o);
            }
            g.step(card(id::TOMB));
        }
        assert_eq!((g.vp_tokens(), g.asks().map(|a| a.2)), ([3, 0], Some(0)));
    }

    /// One card, one token: Moneylender's Copper, Mine's Treasure, Remodel's card; a card gained
    /// on the way is not trashed. Declining Moneylender and Mine trashes nothing.
    #[test]
    fn one_card_trashed_is_one_token() {
        for (by, trashed, gained) in [
            (id::MONEYLENDER, id::COPPER, None),
            (id::MINE, id::COPPER, Some(id::SILVER)),
            (id::REMODEL, id::ESTATE, Some(id::SILVER)),
        ] {
            let hand = [by, id::COPPER, id::ESTATE, id::ESTATE, id::ESTATE];
            let mut g = with(&["Moneylender", "Mine", "Remodel"], &hand);
            g.play(by);
            if by != id::REMODEL {
                let mut declined = g;
                declined.step(Choice::Stop);
                assert_eq!(declined.vp_tokens(), [0, 0], "{}", by.name());
            }
            g.step(card(trashed));
            assert_eq!(g.vp_tokens(), [1, 0], "{}", by.name());
            if let Some(c) = gained {
                g.step(card(c));
            }
            assert_eq!(g.vp_tokens(), [1, 0], "{}", by.name());
        }
    }

    /// Sentry trashes from the deck, one card at each of its two decisions; a card discarded or
    /// put back gives nothing.
    #[test]
    fn sentry_gives_a_token_for_each_card_it_trashes() {
        const TRASH: Choice = Choice::Mode(0);
        const DISCARD: Choice = Choice::Mode(1);
        for (fates, tokens) in [([TRASH, TRASH], 2), ([TRASH, DISCARD], 1), ([DISCARD, TRASH], 1)] {
            let mut g = with(&["Sentry"], &[id::SENTRY, id::COPPER, id::COPPER, id::COPPER, id::COPPER]);
            g.play(id::SENTRY);
            for f in fates {
                g.step(f);
            }
            assert_eq!(g.vp_tokens(), [tokens, 0], "{fates:?}");
        }
    }

    /// Ratcatcher, called at the start of a turn, trashes a card from the hand.
    #[test]
    fn a_called_ratcatcher_s_trash_gives_a_token() {
        let mut g = game(&["Ratcatcher"], &[], Rules::default());
        g.to_mat(P0, id::RATCATCHER);
        g.arrange(P0, &[id::COPPER; 5], &[id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[], &[]);
        g.next_turn();
        g.next_turn();
        g.step(card(id::RATCATCHER));
        g.step(card(id::ESTATE));
        assert_eq!(g.vp_tokens(), [1, 0]);
    }

    /// An opponent's Bandit makes the victim trash: the victim takes the token, in the other
    /// player's turn (the wiki's page for Tomb). A victim with nothing to trash takes none.
    #[test]
    fn the_victim_of_a_bandit_takes_the_token() {
        for (top, tokens) in [([id::SILVER, id::ESTATE], 1), ([id::COPPER, id::ESTATE], 0)] {
            let mut g = game(&["Bandit"], &[], Rules::default());
            g.arrange(P0, &[id::BANDIT, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &COPPERS, &[], &[]);
            g.arrange(P1, &[id::COPPER; 5], &[&top[..], &COPPERS].concat(), &[], &[]);
            g.action_phase();
            g.play(id::BANDIT);
            assert_eq!((g.turn().0, g.vp_tokens()), (P0, [0, tokens]), "{top:?}");
        }
    }

    /// A card trashed from the Supply, by the player the step names, on the other player's turn:
    /// no card the engine runs does this yet, so the step runs by itself.
    #[test]
    fn a_card_trashed_from_the_supply_gives_its_trasher_a_token() {
        let mut g = with(&["Village"], &[id::COPPER; 5]);
        let (village, trash) = (g.slot(id::VILLAGE), g.size(Loc::Trash));
        for (p, tokens) in [(P0, [1, 0]), (P1, [1, 1])] {
            g.run_steps(&[Step::Trash { player: p, card: village, from: Loc::Supply, unheard: None }]);
            assert_eq!((g.turn().0, g.vp_tokens()), (P0, tokens));
        }
        assert_eq!((g.count(Loc::Supply, id::VILLAGE), g.size(Loc::Trash)), (8, trash + 2));
    }

    /// Dominion-Alchemy-Rules p.5 and Dominion-Empires-Rules p.4: in a possessed turn the cards
    /// the possessed player trashes are set aside and come back at its end, and they were
    /// trashed: the possessed player takes the tokens and keeps them. The possessor takes none.
    #[test]
    fn a_possessed_player_takes_and_keeps_the_tokens_of_cards_that_come_back() {
        let mut g = game(&["Possession", "Chapel"], &[], Rules::default());
        let hand = [id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &COPPERS, &[], &[]);
        g.arrange(P1, &[id::CHAPEL, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE], &[id::SILVER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        g.play(id::CHAPEL);
        g.step(card(id::COPPER));
        g.step(card(id::ESTATE));
        g.step(Choice::Stop);
        assert_eq!((g.vp_tokens(), g.size(Loc::PossessedTrash(P1))), ([0, 2], 2));
        g.next_turn();
        assert_eq!((g.vp_tokens(), g.size(Loc::PossessedTrash(P1))), ([0, 2], 0));
        let back = [id::COPPER, id::ESTATE].map(|c| g.count(Loc::Discard(P1), c));
        assert_eq!(back, [2, 2], "the card of the hand and the one that came back, of each kind");
    }

    /// The possessor, a victim of the Bandit the possessed player plays, trashes their own card
    /// and takes the token.
    #[test]
    fn the_possessor_takes_the_token_of_their_own_card() {
        let mut g = game(&["Possession", "Bandit"], &[], Rules::default());
        let hand = [id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[id::SILVER; 12], &[], &[]);
        g.arrange(P1, &[id::BANDIT, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        let trash = g.size(Loc::Trash);
        g.play(id::BANDIT);
        assert_eq!((g.vp_tokens(), g.size(Loc::Trash)), ([1, 0], trash + 1));
    }

    /// A Reckless card returned to its pile at Clean-up is not trashed; its second time trashes
    /// again (Moneylender: two Coppers, two tokens).
    #[test]
    fn a_reckless_card_trashes_twice_and_its_return_is_no_trash() {
        let mut g = Game::traits(&["Moneylender"], &["Tomb"], &[("Reckless", "Moneylender")]);
        g.arrange(P0, &[id::MONEYLENDER, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::MONEYLENDER);
        g.step(card(id::COPPER));
        g.step(card(id::COPPER));
        assert_eq!((g.vp_tokens(), g.coins()), ([2, 0], 6));
        g.next_turn();
        assert_eq!((g.vp_tokens(), g.count(Loc::Supply, id::MONEYLENDER)), ([2, 0], 10));
    }

    /// A card used for the Way gives nothing by itself; the Way's card that trashes (Chapel, set
    /// aside) gives a token for each card.
    #[test]
    fn the_way_s_chapel_gives_the_tokens_of_its_cards() {
        let k = Kingdom::from_names(&["Smithy"], &["Way of the Mouse", "Tomb"]).and_then(|k| k.with_mouse("Chapel"));
        let mut g = Game::of(k.expect("the Way and its card"), Rules::default(), 17);
        g.arrange(P0, &[id::SMITHY, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE], &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::SMITHY);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!(g.vp_tokens(), [0, 0]);
        g.step(card(id::COPPER));
        g.step(card(id::ESTATE));
        g.step(Choice::Stop);
        assert_eq!((g.vp_tokens(), g.count(Loc::InPlay(P0), id::SMITHY)), ([2, 0], 1));
    }

    /// Both players see both players' tokens, and a sample of an observation keeps them. A game
    /// without Tomb gives none for a trash.
    #[test]
    fn the_tokens_are_public_and_only_tomb_gives_them() {
        let hand = [id::CHAPEL, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        let mut g = with(&["Chapel"], &hand);
        g.play(id::CHAPEL);
        g.step(card(id::COPPER));
        g.step(Choice::Stop);
        for viewer in [P0, P1] {
            let o = g.s.observe(viewer);
            assert_eq!([P0, P1].map(|p| o.vp_tokens(p)), [1, 0]);
            let sample = o.determinize(&mut Rng::new(3)).observe(viewer);
            assert_eq!([P0, P1].map(|p| sample.vp_tokens(p)), [1, 0]);
        }
        let mut g = Game::new(&["Chapel"]);
        g.arrange(P0, &hand, &COPPERS, &[], &[]);
        g.action_phase();
        g.play(id::CHAPEL);
        g.step(card(id::COPPER));
        g.step(Choice::Stop);
        assert_eq!(g.vp_tokens(), [0, 0]);
    }
}
