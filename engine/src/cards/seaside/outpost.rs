//! The 2023 errata (Japanese Dominion wiki, page on the 2023 errata about extra turns, supplied
//! by the user): the next hand is three cards whenever Outpost is played, and an extra turn
//! follows this one unless it would be the player's third turn in a row, a limit the queue
//! applies when the turn would be taken (`ExtraTurns::take`). Seaside2nd p.5 predates it.

use crate::card::prelude::*;

pub(crate) struct Outpost;

impl Behavior for Outpost {
    const ID: CardId = id::OUTPOST;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Outpost stays in play until its extra turn starts (Seaside2nd p.3, Q-0016) only when that
/// turn will be taken: it is the turn's first Outpost and the turn before this one was not the
/// player's. With two players, Outpost and Possession that is exactly when the queue takes the
/// Outpost turn, as the very next turn (a model test in `turn.rs` shows it). Any other Outpost
/// does nothing in a later turn.
fn play(h: Hook<'_, Outpost>, me: Me) {
    let s = h.state();
    let first = !s.turn_has(Flag::OutpostPlayed);
    let stays = first && !s.previous_turn_was_mine();
    let mut p = h.plan();
    p.set_flag(Flag::OutpostPlayed);
    // Three and not five, once a turn: what else changes the draw adds to it (Expedition).
    if first {
        p.cleanup_draw(-2);
    }
    p.extra_turn(me.owner(), TurnKind::Outpost);
    if stays {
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

    /// The 2023 errata and Seaside2nd p.5: Outpost in a turn whose previous turn was another
    /// player's (here the first turn of the game) gives P0 the next turn too, with a hand of 3.
    /// The extra turn is P0's, a turn like any other but for the hand; P1's follows.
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

    /// The 2023 errata: Throne Room on Outpost plays it twice; the second extra turn would be
    /// P0's third turn in a row, so one extra turn, and the Throne Room stays with the Outpost
    /// (Seaside2nd p.3).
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

    /// Seaside2nd p.3 and the supplied page on the 2019 rule changes: a Throne Room plays a Throne
    /// Room, which plays Outpost twice and Village twice. The inner Throne Room played the
    /// Outpost and stays with it through the extra turn; the outer one is discarded at once.
    #[test]
    fn throne_room_on_throne_room_on_outpost_keeps_the_inner_one_only() {
        let hand = [id::THRONE_ROOM, id::THRONE_ROOM, id::OUTPOST, id::VILLAGE, id::COPPER];
        let mut g = outpost_ready(Rules::default(), &hand, &[id::SILVER; 16]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::OUTPOST));
        g.step(card(id::VILLAGE));
        g.next_turn();
        assert_eq!((g.turn().1, g.size(Loc::Hand(P0))), (TurnKind::Outpost, 3));
        assert_eq!([id::THRONE_ROOM, id::OUTPOST].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
        assert_eq!([id::THRONE_ROOM, id::VILLAGE].map(|c| g.count(Loc::Discard(P0), c)), [1, 1]);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Normal, 3));
        assert_eq!([id::THRONE_ROOM, id::OUTPOST].map(|c| g.count(Loc::Discard(P0), c)), [2, 1]);
    }

    /// The 2023 errata, Seaside2nd p.3: of two Outposts played in one turn, the second's extra
    /// turn would be P0's third turn in a row, so it does nothing later and is discarded in
    /// this turn's Clean-up while the first stays (Q-0016's reading).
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

    /// The 2023 errata: Outpost played in the extra turn after the player's own turn gives no
    /// turn, its extra turn being the player's third in a row, but the next hand is still three
    /// cards. That Outpost is discarded at once. Seaside2nd p.5, older, drew five here.
    #[test]
    fn outpost_in_the_turn_after_its_player_s_own_turn_gives_no_turn_but_a_hand_of_three() {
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
        assert_eq!(g.size(Loc::Hand(P0)), 3, "a hand of three without the turn");
        assert_eq!((g.count(Loc::InPlay(P0), id::OUTPOST), g.count(Loc::Discard(P0), id::OUTPOST)), (0, 2));
        g.next_turn();
        assert_eq!((g.turn(), g.size(Loc::Hand(P0))), ((P0, TurnKind::Normal, 4), 3));
    }

    /// Seaside2nd p.5: a tie is broken on normal turns only. P0 takes two turns to P1's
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
