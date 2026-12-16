//! Works only on the first Outpost play of a turn, and only when the turn before was another
//! player's. Then the Clean-up draws three cards instead of five and the player takes an extra
//! turn after this one; Outpost stays in play until that turn starts (Seaside2nd p.5).

use crate::card::prelude::*;

pub(crate) struct Outpost;

impl Behavior for Outpost {
    const ID: CardId = id::OUTPOST;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Outpost>, me: Me) {
    let s = h.state();
    let works = !s.turn_has(Flag::OutpostPlayed) && !s.previous_turn_was_mine();
    let mut p = h.plan();
    p.set_flag(Flag::OutpostPlayed);
    if works {
        p.cleanup_draw(3);
        p.extra_turn(me.owner(), TurnKind::Outpost);
        p.hold_until_next_turn(me);
    }
}

frames!(Outpost => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Outpost", "Caravan", "Throne Room", "Village", "Smithy"];

    /// P0 holds `hand` over `top` and is at its Action decision of turn 1.
    fn outpost_ready(rules: Rules, hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::with(&PILES, rules, 17);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    const HAND: [CardId; 5] = [id::OUTPOST, id::COPPER, id::COPPER, id::COPPER, id::COPPER];

    /// Seaside2nd p.5: the first Outpost of a turn whose previous turn was another player's
    /// (here the first turn of the game) gives an extra turn after this one, with a hand of 3.
    /// The extra turn is P0's, a turn like any other but for the hand; P1's turn follows it.
    #[test]
    fn outpost_gives_an_extra_turn_with_a_hand_of_three() {
        let mut g = outpost_ready(Rules::default(), &HAND, &[id::SILVER; 12]);
        g.play(id::OUTPOST);
        assert_eq!(g.actions(), 0);
        g.next_turn();
        assert_eq!(g.turn(), (P0, TurnKind::Outpost, 2));
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::SILVER)), (3, 3));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 0)), "decided by P0");
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Normal, 3));
        assert_eq!(g.size(Loc::Hand(P0)), 5, "the extra turn's own Clean-up draws five");
    }

    /// Seaside2nd p.3, p.5: Outpost stays in play through the extra turn it gives, and is
    /// discarded in that turn's Clean-up. Its hold is no effect, so no window offers it: with
    /// `auto_single` off the extra turn starts at its Action decision.
    #[test]
    fn outpost_stays_in_play_until_the_clean_up_of_the_extra_turn() {
        let mut g = outpost_ready(Rules { auto_single: false }, &HAND, &[id::SILVER; 12]);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!(g.turn().1, TurnKind::Outpost);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0)), "no window for the hold");
        assert_eq!((g.count(Loc::InPlay(P0), id::OUTPOST), g.pending()), (1, 0));
        g.next_turn();
        assert_eq!((g.count(Loc::InPlay(P0), id::OUTPOST), g.count(Loc::Discard(P0), id::OUTPOST)), (0, 1));
    }

    /// Seaside2nd p.5: only the first Outpost played in a turn does anything. Throne Room on
    /// Outpost plays it twice: one extra turn, and the Throne Room stays with it (p.3).
    #[test]
    fn a_second_outpost_play_in_one_turn_does_nothing_more() {
        let hand = [id::THRONE_ROOM, id::OUTPOST, id::COPPER, id::COPPER, id::COPPER];
        let mut g = outpost_ready(Rules::default(), &hand, &[id::SILVER; 16]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::OUTPOST));
        assert_eq!(g.s.played_this_turn(g.slot(id::OUTPOST)), 2);
        g.next_turn();
        assert_eq!((g.turn().1, g.size(Loc::Hand(P0))), (TurnKind::Outpost, 3));
        assert_eq!([id::THRONE_ROOM, id::OUTPOST].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1], "both stay");
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Normal, 3), "one extra turn, not two");
        assert_eq!([id::THRONE_ROOM, id::OUTPOST].map(|c| g.count(Loc::Discard(P0), c)), [1, 1]);
    }

    /// Seaside2nd p.5, p.3: of two Outposts played in one turn, the second does nothing, so it
    /// has nothing left to do and is discarded in this turn's Clean-up while the first stays.
    #[test]
    fn of_two_outposts_in_one_turn_only_the_first_stays() {
        let hand = [id::VILLAGE, id::OUTPOST, id::OUTPOST, id::COPPER, id::COPPER];
        let mut g = outpost_ready(Rules::default(), &hand, &[id::SILVER; 16]);
        g.play(id::VILLAGE);
        g.play(id::OUTPOST);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().1, g.size(Loc::Hand(P0))), (TurnKind::Outpost, 3));
        assert_eq!((g.count(Loc::InPlay(P0), id::OUTPOST), g.count(Loc::Discard(P0), id::OUTPOST)), (1, 1));
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Normal, 3), "one extra turn");
    }

    /// Seaside2nd p.5: Outpost played in the turn after the player's own turn (the extra turn
    /// itself) does nothing: no other extra turn, a hand of five, and it is discarded at once.
    #[test]
    fn outpost_in_the_turn_after_its_player_s_own_turn_does_nothing() {
        let mut top = vec![id::OUTPOST, id::COPPER, id::COPPER];
        top.extend([id::SILVER; 10]);
        let mut g = outpost_ready(Rules::default(), &HAND, &top);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!(g.turn().1, TurnKind::Outpost);
        g.action_phase();
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Normal, 3));
        assert_eq!(g.size(Loc::Hand(P0)), 5);
        assert_eq!((g.count(Loc::InPlay(P0), id::OUTPOST), g.count(Loc::Discard(P0), id::OUTPOST)), (0, 2));
    }

    /// Seaside2nd p.5: extra turns do not count for the tie-breaker. P0 takes two turns to P1's
    /// one, with three Estates each: a tie on turns counted, so the win is shared.
    #[test]
    fn the_extra_turn_does_not_count_for_the_tie_breaker() {
        let mut top = vec![id::SILVER; 9];
        top.extend([id::ESTATE; 3]);
        let mut g = outpost_ready(Rules::default(), &HAND, &top);
        g.play(id::OUTPOST);
        g.next_turn();
        g.next_turn();
        g.drain(id::PROVINCE, 8);
        g.next_turn();
        let r = g.s.status().over().expect("no Province left: over at the end of P1's turn");
        assert_eq!((r.vp, r.winner, r.turns), ([3, 3], None, 3));
    }

    /// Seaside2nd p.5, Dominion-Alchemy-Rules p.6: the game ends when the turn that empties the
    /// last pile ends, and no extra turn follows: P0's Outpost turn is not taken.
    #[test]
    fn no_extra_turn_follows_the_turn_that_ends_the_game() {
        let mut g = outpost_ready(Rules::default(), &HAND, &[id::SILVER; 12]);
        g.drain(id::PROVINCE, 8);
        g.play(id::OUTPOST);
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        let r = g.s.status().over().expect("over");
        assert_eq!(r.turns, 1, "the Outpost turn was not taken");
    }

    /// Dominion2nd p.6, p.4: the game ending inside an extra turn. P0, whose cards are now
    /// Outpost, Coppers and Golds, buys the last Province in its Outpost turn: the game ends
    /// once that turn is over, P0 with 6 points to P1's 3 Estates.
    #[test]
    fn the_game_ends_inside_the_extra_turn() {
        let mut g = outpost_ready(Rules::default(), &HAND, &[id::GOLD; 12]);
        g.drain(id::PROVINCE, 7);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!(g.turn().1, TurnKind::Outpost);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        g.step(card(id::PROVINCE));
        let r = g.s.status().over().expect("over at the end of the Outpost turn");
        assert_eq!((r.vp, r.winner, r.turns), ([6, 3], Some(P0), 2));
    }

    /// Seaside2nd p.3, p.4, p.5: a Caravan played with Outpost draws at the start of the Outpost
    /// turn, the owner's next turn; one played in the Outpost turn draws at the start of the
    /// owner's turn after P1's.
    #[test]
    fn caravan_in_an_outpost_turn() {
        let hand = [id::OUTPOST, id::CARAVAN, id::COPPER, id::COPPER, id::COPPER];
        let mut top = vec![id::SILVER, id::CARAVAN, id::COPPER, id::COPPER, id::GOLD];
        top.extend([id::COPPER; 12]);
        let mut g = outpost_ready(Rules::default(), &hand, &top);
        g.play(id::CARAVAN);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!(g.turn().1, TurnKind::Outpost);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::GOLD)), (4, 1), "three, then Caravan's card");
        g.action_phase();
        g.play(id::CARAVAN);
        g.next_turn();
        assert_eq!((g.turn().0, g.count(Loc::InPlay(P0), id::CARAVAN)), (P1, 1), "the second Caravan waits");
        g.next_turn();
        assert_eq!((g.turn().0, g.size(Loc::Hand(P0))), (P0, 6));
    }

    /// Seaside2nd p.5: the extra turn and the three-card hand are public; the three cards are
    /// known to P0 only.
    #[test]
    fn the_three_cards_drawn_are_known_to_their_owner_only() {
        let mut g = outpost_ready(Rules::default(), &HAND, &[id::GOLD; 12]);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.size(Loc::Hand(P0)), g.seen(P1, Loc::Hand(P0), id::GOLD)), (3, 0));
        assert_eq!(g.seen(P1, Loc::InPlay(P0), id::OUTPOST), 1);
    }

    /// Dominion2nd p.8: the three-card Clean-up draw from a deck of one shuffles the discard
    /// pile under it.
    #[test]
    fn the_three_card_draw_shuffles_a_short_deck() {
        let mut g = outpost_ready(Rules::default(), &HAND, &[id::GOLD]);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().1, g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::GOLD)), (TurnKind::Outpost, 3, 1));
        assert_eq!(g.size(Loc::Deck(P0)) + g.size(Loc::Hand(P0)), 5, "Gold and the four Coppers discarded");
    }
}
