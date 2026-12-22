//! The card queues the turn. Everything the possessed turn changes (who decides, where gains
//! go, trashed cards set aside, what the possessor sees) is turn structure, each in one place:
//! `State::actor`, the gain step, the trash step, `State::observe`.

use crate::card::prelude::*;

pub(crate) struct Possession;

impl Behavior for Possession {
    const ID: CardId = id::POSSESSION;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Possession>, me: Me) {
    h.plan().extra_turn(me.owner().other(), TurnKind::Possessed);
}

frames!(Possession => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 10] =
        ["Possession", "Harbinger", "Village", "Chapel", "Militia", "Moat", "Library", "Sentry", "Bandit", "Mine"];

    /// P0 plays Possession from `hand` at turn 1; P1 holds `theirs` over `top`, with `discard`.
    /// Returns at the first decision of P1's possessed turn.
    fn possessed(piles: &[&str], theirs: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, theirs, top, &[], discard);
        g.hide_discard(P1);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        g
    }

    /// Dominion-Alchemy-Rules p.5: Harbinger tells the possessed player to look through their
    /// discard pile, which the possessor then sees and chooses from. At that decision the
    /// possessor's observation offers the real choices, and so does a sample of it.
    #[test]
    fn the_possessor_sees_the_discard_pile_harbinger_looks_through() {
        let theirs = [id::HARBINGER, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        let mut g = possessed(&PILES, &theirs, &[id::SILVER; 8], &[id::GOLD, id::DUCHY, id::ESTATE]);
        g.play(id::HARBINGER);
        assert_eq!((g.actor(), g.asks()), (Some(P0), Some((P1, Asker::Card(id::HARBINGER), 0))));
        let obs = g.s.observe(P0);
        assert_eq!(obs.legal(), Some(g.s.legal()), "the possessor's observation offers the real choices");
        let mut rng = crate::chance::Rng::new(3);
        for _ in 0..50 {
            assert_eq!(obs.determinize(&mut rng).legal(), g.s.legal(), "a sample offers them too");
        }
        g.step(card(id::GOLD));
        assert_eq!(g.seen(P0, Loc::Discard(P1), id::DUCHY), 1, "the pile looked through stays known");
    }

    const COPPERS: [CardId; 5] = [id::COPPER; 5];

    /// Dominion-Alchemy-Rules p.5: after P0's turn is completely over, P1 takes a turn whose
    /// decisions P0 makes; P1's own turn follows it, then P0's. P1 is the subject of each
    /// decision and P0 its actor.
    #[test]
    fn possession_gives_a_turn_after_this_one_that_the_possessor_decides() {
        let mut g =
            possessed(&PILES, &[id::VILLAGE, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::SILVER; 12], &[]);
        assert_eq!(g.size(Loc::Hand(P0)), 5, "P0's turn was over: discarded and drawn");
        assert_eq!((g.actor(), g.asks()), (Some(P0), Some((P1, Asker::Turn(Phase::Action), 0))));
        g.next_turn();
        assert_eq!((g.turn(), g.actor()), ((P1, TurnKind::Normal, 3), Some(P1)));
        g.next_turn();
        assert_eq!(g.turn(), (P0, TurnKind::Normal, 4));
    }

    /// Dominion-Alchemy-Rules p.6: Possession is not a Duration; it is discarded in the
    /// Clean-up of the turn it was played in.
    #[test]
    fn possession_is_discarded_in_the_clean_up_of_its_own_turn() {
        let g = possessed(&PILES, &COPPERS, &[id::SILVER; 12], &[]);
        assert_eq!((g.count(Loc::InPlay(P0), id::POSSESSION), g.count(Loc::Discard(P0), id::POSSESSION)), (0, 1));
        assert_eq!(g.pending(), 0);
    }

    /// Dominion-Alchemy-Rules p.5, and the page: Possession is no Attack, so P1's Moat is not
    /// offered when P0 plays it; P0 goes on to its Treasures.
    #[test]
    fn possession_is_no_attack_and_opens_no_reaction_window() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::MOAT, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &REST, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 0)));
    }

    /// Dominion-Alchemy-Rules p.5: the possessor gains every card the possessed player would
    /// have gained, to the possessor's discard pile: a buy here, paid with P1's coins.
    #[test]
    fn a_card_bought_in_the_possessed_turn_goes_to_the_possessor() {
        let mut g =
            possessed(&PILES, &[id::GOLD, id::GOLD, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[]);
        let golds = |g: &Game, p: Player| {
            [Loc::Hand(p), Loc::Deck(p), Loc::Discard(p), Loc::InPlay(p)]
                .map(|at| g.count(at, id::GOLD))
                .iter()
                .sum::<u8>()
        };
        let supply = g.count(Loc::Supply, id::GOLD);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P1, Phase::Buy);
        assert_eq!((g.actor(), g.coins()), (Some(P0), 9));
        g.step(card(id::GOLD));
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), golds(&g, P0), golds(&g, P1)), (1, 1, 2));
        assert_eq!(g.count(Loc::Supply, id::GOLD), supply - 1);
    }

    /// Dominion-Alchemy-Rules p.5, p.3: a card the possessed player trashes is set aside, not
    /// put in the trash, and goes to that player's discard pile after the Clean-up, once the next
    /// hand is drawn: Chapel trashes two Coppers; P1's next hand holds neither.
    #[test]
    fn trashed_cards_are_set_aside_and_return_after_the_clean_up() {
        let theirs = [id::CHAPEL, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE];
        let mut g = possessed(&PILES, &theirs, &[id::SILVER; 12], &[]);
        let trash = g.size(Loc::Trash);
        g.play(id::CHAPEL);
        g.step(card(id::COPPER));
        g.step(card(id::COPPER));
        g.step(Choice::Stop);
        assert_eq!((g.count(Loc::PossessedTrash(P1), id::COPPER), g.size(Loc::Trash)), (2, trash));
        assert_eq!(g.seen(P0, Loc::PossessedTrash(P1), id::COPPER), 2, "set aside face up");
        g.next_turn();
        assert_eq!((g.size(Loc::PossessedTrash(P1)), g.count(Loc::Discard(P1), id::COPPER)), (0, 2));
        assert_eq!((g.count(Loc::Hand(P1), id::COPPER), g.size(Loc::Hand(P1))), (0, 5));
    }

    /// Dominion-Alchemy-Rules p.5: through the controlled turn P0 knows P1's cards and answers
    /// each of P1's decisions: P0's observation holds P1's hand and the legal choices,
    /// P1's holds the decision but not its choices.
    #[test]
    fn the_possessor_sees_the_possessed_hand_and_holds_the_choices() {
        let theirs = [id::VILLAGE, id::GOLD, id::DUCHY, id::COPPER, id::COPPER];
        let g = possessed(&PILES, &theirs, &[id::SILVER; 12], &[]);
        let (mine, theirs_view) = (g.s.observe(P0), g.s.observe(P1));
        for (c, n) in [(id::VILLAGE, 1), (id::GOLD, 1), (id::DUCHY, 1), (id::COPPER, 2)] {
            assert_eq!(mine.known(crate::observe::Zone::Hand(P1), c), n, "{}", c.name());
        }
        assert_eq!(mine.legal(), Some(g.s.legal()));
        assert_eq!((theirs_view.legal(), theirs_view.decision().map(|d| d.actor)), (None, Some(P0)));
    }

    /// Dominion-Alchemy-Rules p.5, p.3: the Clean-up is part of the possessed turn, so the
    /// possessor sees the next hand drawn there, and keeps knowing it into P1's own turn.
    #[test]
    fn the_possessor_sees_the_next_hand_drawn_in_the_clean_up() {
        let top = [id::SILVER, id::GOLD, id::DUCHY, id::ESTATE, id::COPPER, id::COPPER];
        let mut g = possessed(&PILES, &COPPERS, &top, &[]);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Normal));
        let marks: u8 = [id::SILVER, id::GOLD, id::DUCHY, id::ESTATE, id::COPPER]
            .map(|c| g.seen(P0, Loc::Hand(P1), c))
            .iter()
            .sum();
        assert_eq!(marks, 5, "every card of P1's hand is known to P0");
        assert_eq!(g.s.observe(P0).known(crate::observe::Zone::Hand(P1), id::GOLD), 1);
    }

    /// Dominion-Alchemy-Rules p.2: Possession costs six coins and a Potion. Six coins alone do
    /// not buy it; with a Potion played they do, and the Potion is spent. The Potion pile is in
    /// the Supply because Possession is.
    #[test]
    fn possession_is_bought_with_six_coins_and_a_potion() {
        let mut g = Game::new(&["Possession", "Village"]);
        assert_eq!(g.count(Loc::Supply, id::POTION), 16);
        g.arrange(P0, &[id::GOLD, id::GOLD, id::POTION, id::ESTATE, id::ESTATE], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(card(id::GOLD));
        g.step(card(id::GOLD));
        let mut without = g;
        without.step(Choice::Stop);
        assert!(!without.legal().contains(&card(id::POSSESSION)), "no Potion: not offered");
        without.refused(card(id::POSSESSION));
        g.step(card(id::POTION));
        assert_eq!((g.asks(), g.coins(), g.potions()), (Some((P0, Asker::Turn(Phase::Buy), 0)), 6, 1));
        assert!(g.legal().contains(&card(id::POSSESSION)));
        g.step(card(id::POSSESSION));
        assert_eq!((g.count(Loc::Discard(P0), id::POSSESSION), g.potions()), (1, 0));
    }

    /// The 2023 errata (Japanese Dominion wiki, page for Possession, supplied by the user):
    /// however many times Possession is played in a turn, it gives one possessed turn. Two plays:
    /// one possessed turn, then P1's own turn. The Alchemy rulebook (p.6) still gives two.
    #[test]
    fn two_possessions_in_one_turn_give_one_possessed_turn() {
        let mut g = Game::new(&PILES);
        let hand = [id::VILLAGE, id::POSSESSION, id::POSSESSION, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.play(id::POSSESSION);
        g.play(id::POSSESSION);
        for (number, kind) in [(2, TurnKind::Possessed), (3, TurnKind::Normal)] {
            g.next_turn();
            assert_eq!(g.turn(), (P1, kind, number));
        }
    }

    /// The 2023 errata, with Dominion2nd p.14: Throne Room plays Possession twice, which gives
    /// one possessed turn, and nothing keeps the Throne Room in play.
    #[test]
    fn throne_room_on_possession_gives_one_possessed_turn() {
        let mut g = Game::new(&["Possession", "Throne Room"]);
        let hand = [id::THRONE_ROOM, id::POSSESSION, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::POSSESSION));
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        assert_eq!(g.count(Loc::Discard(P0), id::THRONE_ROOM), 1, "nothing kept it in play");
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Normal, 3));
    }

    /// The 2023 errata: a possessed turn is not taken when it would be its player's second extra
    /// turn in a row. P0 plays Village, Outpost and Possession, then Possession again in its
    /// Outpost turn: P1's first possessed turn is taken, the second would follow it straight away
    /// and is not, and P1's own turn comes next.
    #[test]
    fn a_possessed_turn_straight_after_its_player_s_extra_turn_is_not_taken() {
        let mut g = Game::new(&["Possession", "Outpost", "Village"]);
        let hand = [id::VILLAGE, id::OUTPOST, id::POSSESSION, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[id::COPPER, id::POSSESSION, id::COPPER, id::COPPER], &[id::COPPER; 10], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.play(id::OUTPOST);
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P0, TurnKind::Outpost, 2));
        g.action_phase();
        g.play(id::POSSESSION);
        let mut order = Vec::new();
        for _ in 0..3 {
            g.next_turn();
            order.push((g.turn().0, g.turn().1));
        }
        assert_eq!(order, [(P1, TurnKind::Possessed), (P1, TurnKind::Normal), (P0, TurnKind::Normal)]);
    }

    /// The 2023 errata, read as in Q-0017: "in a row" counts turns as they follow each other, so
    /// a turn of the other player in between breaks the row (the page's three-player example has
    /// one player's possessed turn straight after another's). P1, possessed, possesses P0, who,
    /// possessed, possesses P1 again: three possessed turns, then P1's own turn.
    #[test]
    fn possessed_turns_of_the_two_players_may_follow_each_other() {
        let mut g = Game::new(&PILES);
        let hand = [id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &hand, &[id::COPPER; 6], &[]);
        g.arrange(P1, &hand, &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        let mut order = Vec::new();
        for _ in 0..4 {
            g.next_turn();
            order.push((g.turn().0, g.turn().1, g.actor()));
            if g.turn().1 == TurnKind::Possessed && g.legal().contains(&card(id::POSSESSION)) {
                g.play(id::POSSESSION);
            }
        }
        let expected = [
            (P1, TurnKind::Possessed, Some(P0)),
            (P0, TurnKind::Possessed, Some(P1)),
            (P1, TurnKind::Possessed, Some(P0)),
            (P1, TurnKind::Normal, Some(P1)),
        ];
        assert_eq!(order, expected);
    }

    /// Dominion-Alchemy-Rules p.5: Possession and Outpost in one turn: the Outpost turn first.
    #[test]
    fn possession_and_outpost_in_one_turn_take_the_outpost_turn_first() {
        let mut g = Game::new(&["Possession", "Outpost", "Village"]);
        let hand = [id::VILLAGE, id::POSSESSION, id::OUTPOST, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.play(id::POSSESSION);
        g.play(id::OUTPOST);
        let mut order = Vec::new();
        for _ in 0..3 {
            g.next_turn();
            order.push((g.turn().0, g.turn().1));
        }
        assert_eq!(order, [(P0, TurnKind::Outpost), (P1, TurnKind::Possessed), (P1, TurnKind::Normal)]);
    }

    /// Dominion-Alchemy-Rules p.5, p.6: Outpost played in a possessed turn gives the possessed
    /// player the extra turn (the previous turn was the possessor's), and that player decides it.
    #[test]
    fn outpost_in_a_possessed_turn_gives_the_possessed_player_an_extra_turn_of_their_own() {
        let piles = ["Possession", "Outpost"];
        let mut g =
            possessed(&piles, &[id::OUTPOST, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::SILVER; 12], &[]);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1, g.size(Loc::Hand(P1))), (P1, TurnKind::Outpost, 3));
        assert_eq!(g.actor(), Some(P1));
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Normal), "P1's own turn still follows");
        assert_eq!(g.count(Loc::InPlay(P1), id::OUTPOST), 0);
    }

    /// Dominion-Alchemy-Rules p.5 and the 2023 errata: after a possessed turn the possessed
    /// player still takes the normal turn. An Outpost played there gives no turn, which would be
    /// the player's third turn in a row (a possessed turn is the possessed player's), but the
    /// next hand is three cards.
    #[test]
    fn outpost_in_the_turn_after_a_possessed_turn_gives_no_turn_but_a_hand_of_three() {
        let piles = ["Possession", "Outpost"];
        let mut g = possessed(&piles, &COPPERS, &[id::OUTPOST, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[]);
        g.next_turn();
        assert_eq!(g.turn().1, TurnKind::Normal);
        g.action_phase();
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!(g.turn().0, P0, "no extra turn for P1");
        assert_eq!(g.size(Loc::Hand(P1)), 3);
    }

    /// The 2023 errata: the turn player's waiting turns resolve first. P0 plays Outpost and
    /// Possession, then Outpost again in its Outpost turn. P0's second Outpost turn resolves
    /// next and lapses, as P0's third turn in a row; P1's possessed turn follows, then P1's own
    /// turn. Taken in the order reserved (Q-0011's answer), the possessed turn would come first
    /// and P0's Outpost turn after it, no longer a third in a row.
    #[test]
    fn an_outpost_turn_that_would_be_a_third_in_a_row_lapses_before_the_possessed_turn() {
        let mut g = Game::new(&["Possession", "Outpost", "Village"]);
        let hand = [id::VILLAGE, id::OUTPOST, id::POSSESSION, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[id::COPPER, id::OUTPOST, id::COPPER, id::COPPER], &[id::COPPER; 10], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.play(id::OUTPOST);
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P0, TurnKind::Outpost, 2));
        g.action_phase();
        g.play(id::OUTPOST);
        let mut order = Vec::new();
        for _ in 0..3 {
            g.next_turn();
            order.push((g.turn().0, g.turn().1));
        }
        assert_eq!(order, [(P1, TurnKind::Possessed), (P1, TurnKind::Normal), (P0, TurnKind::Normal)]);
    }

    /// The 2023 errata give one possessed turn per turn however often Possession is played.
    /// A three-turn game: P0 plays Outpost and Possession twice; in its Outpost turn
    /// P0 plays Possession twice; in P1's possessed turn P1 plays Outpost and Possession twice.
    /// P1's Outpost turn comes next, then P0's possessed turn, and no turn is dropped. A queue
    /// that reserved a possessed turn per play would hold four that lapse here and drop P1's
    /// Outpost turn.
    #[test]
    fn possessions_played_twice_in_three_turns_drop_no_turn() {
        let mut g = Game::new(&["Possession", "Outpost", "Village"]);
        let five = [id::VILLAGE, id::VILLAGE, id::OUTPOST, id::POSSESSION, id::POSSESSION];
        let three = [id::VILLAGE, id::POSSESSION, id::POSSESSION];
        g.arrange(P0, &five, &[id::COPPER; 3], &[id::COPPER; 10], &[]);
        g.action_phase();
        five.iter().for_each(|&c| g.play(c));
        g.next_turn();
        assert_eq!(g.turn(), (P0, TurnKind::Outpost, 2));
        g.arrange(P0, &three, &[id::COPPER; 5], &[id::COPPER; 10], &[]);
        g.action_phase();
        three.iter().for_each(|&c| g.play(c));
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 3));
        g.arrange(P1, &five, &[id::COPPER; 3], &[id::COPPER; 10], &[]);
        g.action_phase();
        five.iter().for_each(|&c| g.play(c));
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Outpost, 4));
        g.next_turn();
        assert_eq!((g.turn(), g.dropped()), ((P0, TurnKind::Possessed, 5), 0));
    }

    /// Dominion-Alchemy-Rules p.6: Possession played in a possessed turn makes the possessed
    /// player possess the next player, here the possessor.
    #[test]
    fn possession_in_a_possessed_turn_possesses_the_possessor() {
        let theirs = [id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        let mut g = possessed(&PILES, &theirs, &[id::SILVER; 12], &[]);
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P0, TurnKind::Possessed, 3));
        assert_eq!((g.actor(), g.asks().map(|a| a.0)), (Some(P1), Some(P0)));
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Normal, 4));
    }

    /// Dominion-Alchemy-Rules p.6: a tie is broken on normal turns only. P1 takes a
    /// possessed turn and a normal one to P0's one: equal points, equal turns counted, a shared
    /// win.
    #[test]
    fn the_possessed_turn_does_not_count_for_the_tie_breaker() {
        let mut g = possessed(&PILES, &COPPERS, &[id::COPPER; 12], &[]);
        g.next_turn();
        g.drain(id::PROVINCE, 8);
        g.next_turn();
        let r = g.s.status().over().expect("no Province left: over at the end of P1's turn");
        assert_eq!((r.vp, r.winner, r.turns), ([0, 0], None, 3));
    }

    /// The reading of Q-0017 with Outpost: P0 takes its Outpost turn, then P1 in its own turn
    /// plays Possession. P1's turn breaks the row, so P0's possessed turn is taken although
    /// P0's turn before it was an extra turn.
    #[test]
    fn a_possessed_turn_after_the_other_player_s_turn_is_taken_after_an_outpost_turn() {
        let mut g = Game::new(&["Possession", "Outpost"]);
        g.arrange(P0, &[id::OUTPOST, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!(g.turn(), (P0, TurnKind::Outpost, 2));
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Normal, 3));
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!((g.turn(), g.actor()), ((P0, TurnKind::Possessed, 4), Some(P1)));
    }

    /// Dominion-Alchemy-Rules p.6, and the page: the game-end check falls at the end of each
    /// turn, so when the turn that played Possession ends the game, no possessed turn follows.
    #[test]
    fn no_possessed_turn_follows_the_turn_that_ends_the_game() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.drain(id::PROVINCE, 8);
        g.action_phase();
        g.play(id::POSSESSION);
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        let r = g.s.status().over().expect("over at the end of P0's turn");
        assert_eq!((r.turns, g.turn().1), (1, TurnKind::Normal), "the possessed turn was not taken");
    }

    /// Dominion-Alchemy-Rules p.5, p.6: the game ends inside a possessed turn when it takes the
    /// last Province, which the possessor gains; no further turn is taken.
    #[test]
    fn the_game_ends_inside_a_possessed_turn() {
        let mut g = possessed(&PILES, &[id::GOLD, id::GOLD, id::GOLD, id::COPPER, id::COPPER], &[id::COPPER; 12], &[]);
        g.drain(id::PROVINCE, 7);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P1, Phase::Buy);
        g.step(card(id::PROVINCE));
        let r = g.s.status().over().expect("over at the end of the possessed turn");
        assert_eq!((r.vp, r.winner, r.turns), ([6, 0], Some(P0), 2));
    }

    /// Dominion-Alchemy-Rules p.5: a possessed turn with nothing in the possessed player's hand,
    /// deck or discard pile is still taken; every decision is forced.
    #[test]
    fn a_possessed_turn_with_no_cards_is_still_taken() {
        let g = possessed(&PILES, &[], &[], &[]);
        assert_eq!((g.size(Loc::Hand(P1)), g.actor()), (0, Some(P0)));
    }

    const REST: [CardId; 12] = [id::SILVER; 12];

    /// Dominion-Alchemy-Rules p.5: an Attack the possessor makes the possessed player play hits
    /// the possessor, who answers it from its own hand. Militia: P0 discards down to three,
    /// choosing itself; P1's turn gets the two coins.
    #[test]
    fn militia_in_a_possessed_turn_hits_the_possessor() {
        let mut g = Game::new(&PILES);
        let next = [id::SILVER, id::ESTATE, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &next, &[id::COPPER; 6], &[]);
        g.arrange(P1, &[id::MILITIA, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &REST, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::MILITIA);
        assert_eq!((g.asks(), g.actor()), (Some((P0, Asker::Card(id::MILITIA), 1)), Some(P0)));
        g.step(card(id::COPPER));
        g.step(card(id::COPPER));
        assert_eq!((g.size(Loc::Hand(P0)), g.coins()), (3, 2));
    }

    /// Dominion-Alchemy-Rules p.5: the possessor, not the possessed player, reveals its own Moat
    /// to that Attack, and is unaffected.
    #[test]
    fn the_possessor_answers_the_attack_with_its_own_moat() {
        let mut g = Game::new(&PILES);
        g.arrange(
            P0,
            &[id::POSSESSION, id::MOAT, id::COPPER, id::COPPER, id::COPPER],
            &[id::MOAT; 1],
            &[id::COPPER; 12],
            &[],
        );
        g.arrange(P1, &[id::MILITIA, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &REST, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::MILITIA);
        assert_eq!((g.asks(), g.actor()), (Some((P0, Asker::Turn(Phase::Action), 1)), Some(P0)));
        g.step(card(id::MOAT));
        assert_eq!((g.size(Loc::Hand(P0)), g.seen(P1, Loc::Hand(P0), id::MOAT)), (5, 1));
    }

    /// Dominion-Alchemy-Rules p.5, Dominion2nd p.13: Library in a possessed turn. The possessor
    /// answers the question about the drawn Action and sees that card, which its observation
    /// holds.
    #[test]
    fn library_in_a_possessed_turn_shows_the_possessor_the_drawn_card() {
        let theirs = [id::LIBRARY, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        let mut g = possessed(&PILES, &theirs, &[id::VILLAGE, id::SILVER, id::SILVER], &[]);
        g.play(id::LIBRARY);
        assert_eq!((g.asks(), g.actor()), (Some((P1, Asker::Card(id::LIBRARY), 2)), Some(P0)));
        assert_eq!(g.s.observe(P0).legal(), Some(g.s.legal()), "Stop or the Village");
        assert_eq!(g.legal(), vec![Choice::Stop, card(id::VILLAGE)]);
        g.step(card(id::VILLAGE));
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Discard(P1), id::VILLAGE)), (6, 1));
    }

    /// Dominion-Alchemy-Rules p.5, Dominion2nd p.14: Sentry in a possessed turn. The possessor
    /// sees the two cards looked at and chooses their fates; the trashed one is set aside.
    #[test]
    fn sentry_in_a_possessed_turn_shows_the_possessor_the_cards_and_sets_the_trashed_one_aside() {
        let theirs = [id::SENTRY, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        let mut g = possessed(&PILES, &theirs, &[id::SILVER, id::ESTATE, id::GOLD, id::COPPER, id::COPPER], &[]);
        let trash = g.size(Loc::Trash);
        g.play(id::SENTRY);
        assert_eq!((g.asks(), g.actor()), (Some((P1, Asker::Card(id::SENTRY), 0)), Some(P0)));
        assert_eq!((g.seen(P0, Loc::Deck(P1), id::ESTATE), g.seen(P0, Loc::Deck(P1), id::GOLD)), (1, 1));
        assert_eq!(g.s.observe(P0).legal(), Some(g.s.legal()));
        g.step(Choice::Mode(0));
        g.step(Choice::Mode(2));
        assert_eq!((g.count(Loc::PossessedTrash(P1), id::ESTATE), g.size(Loc::Trash)), (1, trash));
    }

    /// Dominion-Alchemy-Rules p.5: Bandit in a possessed turn. The Gold goes to the possessor;
    /// the possessor's own Treasure it trashes goes to the trash and is not returned.
    #[test]
    fn bandit_in_a_possessed_turn_gives_the_possessor_the_gold_and_trashes_its_treasure() {
        let mut g = Game::new(&PILES);
        g.arrange(
            P0,
            &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
            &[id::COPPER; 5],
            &[id::SILVER, id::ESTATE],
            &[],
        );
        g.arrange(P1, &[id::BANDIT, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &REST, &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        let trash = g.count(Loc::Trash, id::SILVER);
        g.play(id::BANDIT);
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.count(Loc::Discard(P1), id::GOLD)), (1, 0));
        assert_eq!((g.count(Loc::Trash, id::SILVER), g.size(Loc::PossessedTrash(P0))), (trash + 1, 0));
        g.next_turn();
        assert_eq!(g.count(Loc::Trash, id::SILVER), trash + 1, "not returned");
    }

    /// Dominion-Alchemy-Rules p.5: Mine in a possessed turn. The Silver trashed is set aside for
    /// P1; the Gold, which would go to P1's hand, goes to the possessor's discard pile.
    #[test]
    fn mine_in_a_possessed_turn_sets_aside_the_treasure_and_the_possessor_gains_the_new_one() {
        let theirs = [id::MINE, id::SILVER, id::COPPER, id::COPPER, id::COPPER];
        let mut g = possessed(&PILES, &theirs, &REST, &[]);
        g.play(id::MINE);
        g.step(card(id::SILVER));
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::MINE), 1)));
        g.step(card(id::GOLD));
        assert_eq!((g.count(Loc::PossessedTrash(P1), id::SILVER), g.count(Loc::Hand(P1), id::GOLD)), (1, 0));
        assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1);
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P1), id::SILVER), 1, "returned after the Clean-up");
    }

    /// Dominion-Alchemy-Rules p.5: Remodel in a possessed turn: the Estate trashed is set aside,
    /// the card gained goes to the possessor.
    #[test]
    fn remodel_in_a_possessed_turn() {
        let piles = ["Possession", "Remodel", "Village"];
        let theirs = [id::REMODEL, id::ESTATE, id::COPPER, id::COPPER, id::COPPER];
        let mut g = possessed(&piles, &theirs, &REST, &[]);
        g.play(id::REMODEL);
        g.step(card(id::ESTATE));
        g.step(card(id::VILLAGE));
        assert_eq!((g.count(Loc::PossessedTrash(P1), id::ESTATE), g.count(Loc::Discard(P0), id::VILLAGE)), (1, 1));
    }

    /// Dominion-Alchemy-Rules p.5, Dominion2nd p.12, and the 2023 errata: Artisan in a possessed
    /// turn. The Silver P1 would gain to its hand goes to the possessor's discard pile, the
    /// card's own gain place, so P1 then puts one of its own cards on its deck: the Silver is not
    /// among them.
    #[test]
    fn artisan_in_a_possessed_turn_gains_for_the_possessor_and_puts_back_one_of_p1_s_cards() {
        let piles = ["Possession", "Artisan"];
        let theirs = [id::ARTISAN, id::ESTATE, id::COPPER, id::COPPER, id::COPPER];
        let mut g = possessed(&piles, &theirs, &[id::COPPER; 12], &[]);
        g.play(id::ARTISAN);
        assert_eq!((g.asks(), g.actor()), (Some((P1, Asker::Card(id::ARTISAN), 0)), Some(P0)));
        g.step(card(id::SILVER));
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.count(Loc::Hand(P1), id::SILVER)), (1, 0));
        assert_eq!(offered(&g.legal()), [Some("Copper"), Some("Estate")], "P1's own cards only");
        g.step(card(id::ESTATE));
        assert_eq!(g.seen(P0, Loc::Deck(P1), id::ESTATE), 1, "the possessor saw where it went");
    }

    /// Dominion-Alchemy-Rules p.5, Dominion2nd p.12: Bureaucrat in a possessed turn. The Silver
    /// P1 would gain onto its deck goes to the possessor's discard pile; the Attack hits the
    /// possessor, who puts a Victory card from its own hand onto its own deck.
    #[test]
    fn bureaucrat_in_a_possessed_turn_gains_for_the_possessor_and_hits_it() {
        let mut g = Game::new(&["Possession", "Bureaucrat"]);
        let next = [id::ESTATE, id::DUCHY, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &next, &[id::COPPER; 6], &[]);
        g.arrange(P1, &[id::BUREAUCRAT, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::BUREAUCRAT);
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.count(Loc::Deck(P1), id::SILVER)), (1, 0));
        assert_eq!((g.asks(), g.actor()), (Some((P0, Asker::Card(id::BUREAUCRAT), 1)), Some(P0)));
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Hand(P0), id::ESTATE), g.seen(P1, Loc::Deck(P0), id::ESTATE)), (0, 1));
    }

    /// Dominion-Alchemy-Rules p.5: Workshop in a possessed turn; the card gained goes to the
    /// possessor.
    #[test]
    fn workshop_in_a_possessed_turn_gains_for_the_possessor() {
        let piles = ["Possession", "Workshop", "Village"];
        let theirs = [id::WORKSHOP, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        let mut g = possessed(&piles, &theirs, &REST, &[]);
        g.play(id::WORKSHOP);
        g.step(card(id::VILLAGE));
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.count(Loc::Discard(P1), id::VILLAGE)), (1, 0));
    }

    /// Dominion-Alchemy-Rules p.5, Dominion2nd p.14: Witch in a possessed turn. P1 draws two; the
    /// Curse goes to the other player, the possessor, as its own gain.
    #[test]
    fn witch_in_a_possessed_turn_curses_the_possessor() {
        let piles = ["Possession", "Witch"];
        let theirs = [id::WITCH, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        let mut g = possessed(&piles, &theirs, &REST, &[]);
        g.play(id::WITCH);
        assert_eq!(g.size(Loc::Hand(P1)), 6);
        assert_eq!((g.count(Loc::Discard(P0), id::CURSE), g.count(Loc::Discard(P1), id::CURSE)), (1, 0));
    }

    /// Seaside2nd p.4, Dominion-Alchemy-Rules p.5: Caravan played in a possessed turn belongs to
    /// P1. P1 draws one card now and one more when P1's following turn begins, a turn P1 decides
    /// itself.
    #[test]
    fn caravan_in_a_possessed_turn_draws_for_the_possessed_player_next_turn() {
        let piles = ["Possession", "Caravan"];
        let theirs = [id::CARAVAN, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        let mut g = possessed(&piles, &theirs, &REST, &[]);
        g.play(id::CARAVAN);
        assert_eq!(g.size(Loc::Hand(P1)), 5);
        g.next_turn();
        assert_eq!((g.turn().1, g.actor(), g.size(Loc::Hand(P1))), (TurnKind::Normal, Some(P1), 6));
        assert_eq!(g.count(Loc::InPlay(P1), id::CARAVAN), 1);
    }

    /// Dominion-Alchemy-Rules p.5, through the public API: a caller that plays two agents asks
    /// whose decision it is (`Decision::actor`) and observes that player. At every decision of
    /// the possessed turn the actor is the possessor, its observation offers exactly the real
    /// choices and holds the possessed player's whole hand, and the agent chooses from the
    /// observation alone. The turn has Library, Sentry, Harbinger, Militia and Chapel to play.
    #[test]
    fn a_caller_asks_the_possessor_and_its_observation_holds_what_it_may_know() {
        let theirs = [id::VILLAGE, id::LIBRARY, id::SENTRY, id::HARBINGER, id::CHAPEL];
        let top = [id::MILITIA, id::VILLAGE, id::ESTATE, id::GOLD, id::MINE, id::COPPER, id::COPPER, id::SILVER];
        let mut g = possessed(&PILES, &theirs, &top, &[id::DUCHY, id::BANDIT]);
        let mut rng = crate::chance::Rng::new(11);
        let mut asked = 0;
        while g.turn().1 == TurnKind::Possessed {
            let d = g.s.decision().expect("the game goes on");
            let obs = g.s.observe(d.actor);
            if d.subject == P1 {
                assert_eq!(d.actor, P0, "the possessor answers for P1");
                asked += 1;
            }
            let legal = obs.legal().expect("the actor's observation holds the choices");
            assert_eq!(legal, g.s.legal());
            for name in PILES.iter().chain(&["Copper", "Silver", "Gold", "Estate", "Duchy"]) {
                let c = CardId::by_name(name).expect("a card");
                assert_eq!(obs.known(crate::observe::Zone::Hand(P1), c), g.count(Loc::Hand(P1), c), "{name}");
            }
            let plays: Vec<Choice> = legal.as_slice().iter().copied().filter(|&c| c != Choice::Stop).collect();
            let c = if plays.is_empty() { Choice::Stop } else { plays[rng.below(plays.len() as u32) as usize] };
            g.step(c);
        }
        assert!(asked >= 8, "{asked} decisions of the possessed turn");
    }

    /// Dominion-Alchemy-Rules p.2, Dominion2nd p.5: with the Potion pile empty no Potion is
    /// offered, and with the Possession pile empty no Possession is, whatever is in play.
    #[test]
    fn empty_potion_and_possession_piles_offer_neither() {
        let mut g = Game::new(&["Possession", "Village"]);
        g.arrange(P0, &[id::GOLD, id::GOLD, id::POTION, id::ESTATE, id::ESTATE], &[id::COPPER; 6], &[], &[]);
        g.drain(id::POSSESSION, 10);
        g.drain(id::POTION, 15);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        assert_eq!((g.asks().map(|a| a.1), g.coins(), g.potions()), (Some(Asker::Turn(Phase::Buy)), 6, 1));
        for c in [id::POSSESSION, id::POTION] {
            assert!(!g.legal().contains(&card(c)), "{}", c.name());
            g.refused(card(c));
        }
    }
}
