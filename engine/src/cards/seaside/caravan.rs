use crate::card::prelude::*;

pub(crate) struct Caravan;

impl Behavior for Caravan {
    const ID: CardId = id::CARAVAN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Each play registers its own next-turn half, hosted by this Caravan. A Throne Room that played
/// keeps it (`Zones::keep`). By the supplied page on the February 2025 errata no current card plays
/// a Duration card without it entering play, so no other card hosts the half (read from the
/// pages, not built).
/// Two plays register the same value, which the engine keeps as one entry with a count of two.
fn play(h: Hook<'_, Caravan>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.at_next_turn(me, NextTurn);
}

/// `f.player` is the Caravan's owner.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Caravan> for NextTurn {
    fn resume(self, h: Hook<'_, Caravan>, f: Fired) {
        h.plan().draw(f.player, 1);
    }
}

frames!(Caravan => enum Frame {
    later NextTurn(NextTurn),
});
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Caravan", "Throne Room", "Village", "Smithy"];

    /// P0 holds `hand` over `top` and is at its Action decision.
    fn caravan_ready(rules: Rules, hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::with(&PILES, rules, 17);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    const FOUR_COPPERS: [CardId; 5] = [id::CARAVAN, id::COPPER, id::COPPER, id::COPPER, id::COPPER];

    /// Seaside2nd p.4: one card and one Action when played, then one card at the start of the
    /// next turn. P0's deck: Silver, five Coppers for the Clean-up, then Gold.
    #[test]
    fn caravan_draws_now_and_at_the_start_of_its_owner_s_next_turn() {
        let top = [id::SILVER, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::GOLD];
        let mut g = caravan_ready(Rules::default(), &FOUR_COPPERS, &top);
        g.play(id::CARAVAN);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::SILVER), g.actions()), (5, 1, 1));
        g.next_turn();
        assert_eq!((g.turn().0, g.size(Loc::Hand(P1))), (P1, 5), "nothing for the other player");
        g.next_turn();
        assert_eq!(g.turn().0, P0);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::GOLD)), (6, 1), "five, then Caravan's card");
    }

    /// Seaside2nd p.3: a Duration card is kept out of the discard pile while an effect of it is
    /// still to come. Caravan survives its own turn's Clean-up and the other player's turn, and
    /// is discarded in that later turn's Clean-up, once its second card is drawn.
    #[test]
    fn caravan_stays_in_play_until_the_clean_up_of_the_turn_it_draws_in() {
        let mut g = caravan_ready(Rules::default(), &FOUR_COPPERS, &[id::COPPER; 12]);
        g.play(id::CARAVAN);
        g.next_turn();
        assert_eq!((g.count(Loc::InPlay(P0), id::CARAVAN), g.count(Loc::Discard(P0), id::CARAVAN)), (1, 0));
        assert_eq!(g.pending(), 1);
        g.next_turn();
        assert_eq!(
            (g.turn().0, g.count(Loc::InPlay(P0), id::CARAVAN), g.pending()),
            (P0, 1, 0),
            "drawn, still in play"
        );
        g.next_turn();
        assert_eq!((g.count(Loc::InPlay(P0), id::CARAVAN), g.count(Loc::Discard(P0), id::CARAVAN)), (0, 1));
    }

    /// Seaside2nd p.3 and Dominion2nd p.9: the start-of-turn effect is required, so the window
    /// offers it without Stop; it is offered to its owner only. With `auto_single` off the
    /// one-choice window comes back to the caller.
    #[test]
    fn the_start_of_turn_draw_is_required_and_offered_to_its_owner_only() {
        let mut g = caravan_ready(Rules { auto_single: false }, &FOUR_COPPERS, &[id::COPPER; 12]);
        g.play(id::CARAVAN);
        g.next_turn();
        assert_eq!(g.asks(), Some((P1, Asker::Turn(Phase::Action), 0)), "no window for P0's effect in P1's turn");
        g.next_turn();
        let window = Some((P0, Asker::Turn(Phase::Start), 1));
        assert_eq!((g.asks(), g.legal()), (window, vec![card(id::CARAVAN)]));
        for c in [Choice::Stop, card(id::VILLAGE), Choice::Mode(0)] {
            g.refused(c);
        }
        g.step(card(id::CARAVAN));
        assert_eq!((g.size(Loc::Hand(P0)), g.asks()), (6, Some((P0, Asker::Turn(Phase::Action), 0))));
    }

    /// Seaside2nd p.3: each play does its own part next turn. Two Caravans played: one pending
    /// entry with a count of two, two cards next turn, one window decision each, and both stay
    /// until that turn's Clean-up.
    #[test]
    fn two_caravans_draw_two_cards_next_turn_one_at_a_time() {
        let hand = [id::CARAVAN, id::CARAVAN, id::COPPER, id::COPPER, id::COPPER];
        let mut g = caravan_ready(Rules { auto_single: false }, &hand, &[id::COPPER; 14]);
        g.play(id::CARAVAN);
        g.play(id::CARAVAN);
        assert_eq!((g.pending(), g.actions()), (1, 1));
        g.next_turn();
        g.next_turn();
        for drawn in [6, 7] {
            assert_eq!((g.asks().map(|a| a.1), g.legal()), (Some(Asker::Turn(Phase::Start)), vec![card(id::CARAVAN)]));
            g.step(card(id::CARAVAN));
            assert_eq!(g.size(Loc::Hand(P0)), drawn);
        }
        assert_eq!((g.count(Loc::InPlay(P0), id::CARAVAN), g.pending()), (2, 0));
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P0), id::CARAVAN), 2);
    }

    /// Seaside2nd p.3: the Throne Room that played a Duration card twice is kept with it until
    /// that card goes. Throne Room on Caravan: two cards and two Actions now, both cards stay,
    /// two cards next turn, both discarded in that turn's Clean-up.
    #[test]
    fn throne_room_on_caravan_stays_with_it_and_draws_two_next_turn() {
        let hand = [id::THRONE_ROOM, id::CARAVAN, id::COPPER, id::COPPER, id::COPPER];
        let mut g = caravan_ready(Rules::default(), &hand, &[id::COPPER; 14]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::CARAVAN));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.pending()), (5, 2, 1));
        g.next_turn();
        assert_eq!([id::THRONE_ROOM, id::CARAVAN].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1], "both stay");
        g.next_turn();
        assert_eq!(g.size(Loc::Hand(P0)), 7, "two cards for the two plays");
        g.next_turn();
        assert_eq!([id::THRONE_ROOM, id::CARAVAN].map(|c| g.count(Loc::Discard(P0), c)), [1, 1]);
        assert_eq!(g.size(Loc::InPlay(P0)), 0);
    }

    /// Seaside2nd p.3 names the card that played the Duration card itself; the supplied page on
    /// the 2019 rule changes (section on Duration cards played without entering play) says a
    /// Throne Room that played another card, not the Duration card, is discarded as usual. A
    /// Throne Room plays a Throne Room, which plays Caravan twice and Village twice: the inner
    /// Throne Room stays with the Caravan, the outer one and the Village go.
    #[test]
    fn of_two_throne_rooms_only_the_one_that_played_the_caravan_stays() {
        let hand = [id::THRONE_ROOM, id::THRONE_ROOM, id::CARAVAN, id::VILLAGE, id::COPPER];
        let mut g = caravan_ready(Rules::default(), &hand, &[id::COPPER; 16]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::CARAVAN));
        g.step(card(id::VILLAGE));
        g.next_turn();
        let stayed = [id::THRONE_ROOM, id::CARAVAN, id::VILLAGE].map(|c| g.count(Loc::InPlay(P0), c));
        assert_eq!(stayed, [1, 1, 0], "the inner Throne Room and the Caravan stay");
        assert_eq!([id::THRONE_ROOM, id::VILLAGE].map(|c| g.count(Loc::Discard(P0), c)), [1, 1]);
        g.next_turn();
        assert_eq!(g.size(Loc::Hand(P0)), 7, "two cards for the two Caravan plays");
        g.next_turn();
        assert_eq!((g.size(Loc::InPlay(P0)), g.count(Loc::Discard(P0), id::THRONE_ROOM)), (0, 2));
        let (_, _, pinned) = g.bounds(&PILES);
        assert!(g.max.pinned <= pinned, "{:?} against {pinned}", g.max);
    }

    /// The same pages: a Throne Room plays a Throne Room, which plays two Caravans twice each.
    /// The inner Throne Room played both, so it stays with them; four cards next turn.
    #[test]
    fn throne_room_on_throne_room_on_two_caravans_keeps_the_inner_one_with_both() {
        let hand = [id::THRONE_ROOM, id::THRONE_ROOM, id::CARAVAN, id::CARAVAN, id::COPPER];
        let mut g = caravan_ready(Rules::default(), &hand, &[id::COPPER; 20]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::CARAVAN));
        g.step(card(id::CARAVAN));
        g.next_turn();
        assert_eq!([id::THRONE_ROOM, id::CARAVAN].map(|c| g.count(Loc::InPlay(P0), c)), [1, 2]);
        assert_eq!(g.count(Loc::Discard(P0), id::THRONE_ROOM), 1, "the outer Throne Room");
        g.next_turn();
        assert_eq!(g.size(Loc::Hand(P0)), 9, "five, then four for the four Caravan plays");
        g.next_turn();
        assert_eq!(g.size(Loc::InPlay(P0)), 0);
    }

    /// Dominion2nd p.14, Seaside2nd p.3: a Throne Room on a Throne Room on Village and Smithy
    /// plays no Duration card, so nothing stays.
    #[test]
    fn throne_room_on_throne_room_on_village_and_smithy_keeps_nothing() {
        let hand = [id::THRONE_ROOM, id::THRONE_ROOM, id::VILLAGE, id::SMITHY, id::COPPER];
        let mut g = caravan_ready(Rules::default(), &hand, &[id::COPPER; 20]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::THRONE_ROOM));
        g.step(card(id::VILLAGE));
        g.step(card(id::SMITHY));
        g.next_turn();
        assert_eq!(g.size(Loc::InPlay(P0)), 0);
        assert_eq!([id::THRONE_ROOM, id::VILLAGE, id::SMITHY].map(|c| g.count(Loc::Discard(P0), c)), [2, 1, 1]);
    }

    /// Seaside2nd p.3, Dominion2nd p.8: with no card to draw, Caravan still gives its Action and
    /// still stays, since its next-turn draw is left to do; that draw finds nothing either, and
    /// it is discarded in that turn's Clean-up, which shuffles it back as the only card to draw.
    #[test]
    fn caravan_with_nothing_to_draw_still_stays_for_its_next_turn() {
        let mut g = caravan_ready(Rules::default(), &[id::CARAVAN], &[]);
        g.play(id::CARAVAN);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (0, 1));
        g.next_turn();
        assert_eq!((g.count(Loc::InPlay(P0), id::CARAVAN), g.size(Loc::Hand(P0))), (1, 0));
        g.next_turn();
        assert_eq!((g.turn().0, g.size(Loc::Hand(P0)), g.pending()), (P0, 0, 0));
        g.next_turn();
        assert_eq!((g.count(Loc::InPlay(P0), id::CARAVAN), g.count(Loc::Hand(P0), id::CARAVAN)), (0, 1));
    }

    /// Dominion2nd p.8: the next-turn draw from an empty deck shuffles the discard pile first.
    /// The card is known to its owner only: the other player sees one more card in hand.
    #[test]
    fn the_next_turn_draw_shuffles_when_the_deck_is_empty_and_only_its_owner_sees_it() {
        let mut g = caravan_ready(Rules::default(), &FOUR_COPPERS, &[id::COPPER; 6]);
        g.play(id::CARAVAN);
        g.next_turn();
        g.arrange(P0, &[id::COPPER; 5], &[], &[], &[id::GOLD]);
        g.next_turn();
        assert_eq!((g.turn().0, g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Discard(P0))), (P0, 1, 0));
        assert_eq!((g.seen(P1, Loc::Hand(P0), id::GOLD), g.seen(P1, Loc::InPlay(P0), id::CARAVAN)), (0, 1));
    }

    /// Each player's start-of-turn window offers that player's entries only, and resolving one
    /// takes a copy of that entry and no other: P0's Caravan in turn 1, P1's in turn 2; at turn
    /// 3 P0 draws and P1's entry waits for turn 4.
    #[test]
    fn each_start_of_turn_window_takes_its_own_player_s_entry() {
        let mut g = caravan_ready(Rules::default(), &FOUR_COPPERS, &[id::COPPER; 12]);
        g.play(id::CARAVAN);
        g.next_turn();
        g.arrange(P1, &[id::CARAVAN, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::SILVER; 12], &[], &[]);
        g.action_phase();
        g.play(id::CARAVAN);
        assert_eq!(g.pending(), 2);
        g.next_turn();
        assert_eq!((g.turn().0, g.size(Loc::Hand(P0)), g.pending()), (P0, 6, 1));
        g.next_turn();
        assert_eq!((g.turn().0, g.size(Loc::Hand(P1)), g.pending()), (P1, 6, 0));
    }

    /// Dominion2nd p.8, Seaside2nd p.4: the card Caravan draws when played is seen by P0 alone.
    /// The worlds swap a card in P0's hand with the one on top of its deck; P1 cannot tell
    /// them apart through P1's next decision.
    #[test]
    fn the_card_caravan_draws_when_played_is_hidden_from_the_other_player() {
        alike(P1, drawing(&PILES, id::CARAVAN, 1), 1, playing(&[id::CARAVAN]));
    }
}
