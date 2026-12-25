//! Played: one more Action, then onto the Tavern mat. Right after one of its owner's Actions
//! has resolved without leaving play, it may be called to play that Action again; it then
//! remains in play while the replayed card remains (Dominion-Adventures-Rules p.14-15).

use crate::card::prelude::*;

pub(crate) struct RoyalCarriage;

impl Behavior for RoyalCarriage {
    const ID: CardId = id::ROYAL_CARRIAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::ActionResolved, live: Live::Tavern, optional: true, fire: call }];
    /// Only an Action still in play is played again (Dominion-Adventures-Rules p.14).
    const WANTS: Option<WantsFn> = Some(|_, f| f.play.is_some_and(PlayId::in_play));
}

/// Its hooks play a card.
impl PlaysCards for RoyalCarriage {}

fn play(h: Hook<'_, RoyalCarriage>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.to_tavern(me);
}

/// `f.me` names this copy in play: `turn::fire` called it from the Tavern mat (`call`), which is
/// not a play of it. `f.play` is the resolved Action, still in play (`WANTS`). The window opens
/// again after the replay for the next call; a Royal Carriage or a Ratcatcher that stayed in play
/// by the Way and moved itself to the mat in its replay can no longer be the target of one.
fn call(h: Hook<'_, RoyalCarriage>, f: Fired) {
    if let (Some(target), Some(me)) = (f.play, f.me) {
        h.plan().replay(target, Some(me));
    }
}

frames!(RoyalCarriage => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 8] = [
        "Royal Carriage",
        "Throne Room",
        "Village",
        "Caravan",
        "Ratcatcher",
        "Band of Misfits",
        "Possession",
        "Smithy",
    ];

    /// The Action decision is step 0 of the Action phase, a window during it step 1.
    const ACTION: Asker = Asker::Turn(Phase::Action);
    const RC: CardId = id::ROYAL_CARRIAGE;
    /// The decision after the Action phase when no Action card is left in hand.
    const TREASURE: Option<(Player, Asker, u8)> = Some((P0, Asker::Turn(Phase::Treasure), 0));

    fn mat(g: &Game, p: Player) -> u8 {
        g.count(Loc::Tavern(p), RC)
    }

    fn played(g: &Game, c: CardId) -> u8 {
        g.s.played_this_turn(g.slot(c))
    }

    /// P0 with `on_mat` Royal Carriages on its mat, `hand` and `top`, at its Action decision.
    fn ready(on_mat: usize, hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        for _ in 0..on_mat {
            g.to_mat(P0, RC);
        }
        g.arrange(P0, hand, top, &[id::COPPER; 6], &[]);
        g.action_phase();
        g
    }

    const COPPERS: [CardId; 4] = [id::COPPER; 4];
    const TOP: [CardId; 6] = [id::SILVER, id::GOLD, id::ESTATE, id::DUCHY, id::COPPER, id::COPPER];

    fn with_coppers(first: &[CardId]) -> Vec<CardId> {
        first.iter().copied().chain(COPPERS).take(5).collect()
    }

    /// Dominion-Adventures-Rules p.14, p.5: one more Action, then onto its owner's Tavern mat,
    /// where it is not in play; the play that moved it is over, so nothing offers a call for it.
    /// Dominion-Rules-DarkAges p.4: under Throne Room the second play cannot move the card again,
    /// so it gives only the Action. Throne Room itself has resolved in play: it is offered.
    #[test]
    fn royal_carriage_gives_an_action_and_goes_to_the_mat_once_under_throne_room() {
        let mut g = ready(0, &with_coppers(&[RC]), &TOP);
        g.play(RC);
        assert_eq!((mat(&g, P0), g.count(Loc::InPlay(P0), RC), g.actions()), (1, 0, 1));
        assert_eq!(g.asks(), TREASURE, "no offer for a card that left play");
        let mut g = ready(0, &with_coppers(&[id::THRONE_ROOM, RC]), &TOP);
        g.play(id::THRONE_ROOM);
        g.step(card(RC));
        assert_eq!((mat(&g, P0), g.count(Loc::InPlay(P0), RC), g.actions(), played(&g, RC)), (1, 0, 2, 2));
        assert_eq!((g.asks(), g.legal()), (Some((P0, ACTION, 1)), vec![Choice::Stop, card(RC)]), "for Throne Room");
    }

    /// The rules page and Dominion-Adventures-Rules p.14-15: right after a Village resolves in
    /// play its owner may call a Royal Carriage from the mat; the call plays the Village again,
    /// with no decision to skip it and no Action used. The called copy is in play and goes to
    /// the discard pile at that turn's Clean-up. Declining leaves the mat and the play as they
    /// were.
    #[test]
    fn a_call_after_a_village_replays_it_and_the_carriage_is_discarded_at_clean_up() {
        let mut g = ready(1, &with_coppers(&[id::VILLAGE]), &TOP);
        g.play(id::VILLAGE);
        assert_eq!((g.asks(), g.legal()), (Some((P0, ACTION, 1)), vec![Choice::Stop, card(RC)]));
        let mut declined = g;
        declined.step(Choice::Stop);
        assert_eq!(declined.asks(), TREASURE);
        let seen =
            (mat(&declined, P0), declined.size(Loc::Hand(P0)), declined.actions(), played(&declined, id::VILLAGE));
        assert_eq!(seen, (1, 5, 2, 1), "declined: nothing changed");
        g.step(card(RC));
        assert_eq!(g.asks(), TREASURE, "the replay ran without a question");
        let seen = (mat(&g, P0), g.count(Loc::InPlay(P0), RC), g.actions(), played(&g, id::VILLAGE));
        assert_eq!(seen, (0, 1, 4, 2));
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::GOLD)), (6, 1), "the second draw");
        g.next_turn();
        let discarded = [RC, id::VILLAGE].map(|c| g.count(Loc::Discard(P0), c));
        assert_eq!((discarded, g.size(Loc::InPlay(P0))), ([1, 1], 0));
    }

    /// The rules page: no call after a card that is not in play once its play resolved
    /// (Ratcatcher moved to the mat), nor after a card played where it lies (the Supply Village
    /// under Band of Misfits); a call after Band of Misfits' own play replays it, and the replay
    /// chooses a pile again (Throne Room's rule, the Band of Misfits page; a reading in
    /// play-in-place.md).
    #[test]
    fn no_call_after_a_card_that_left_play_or_a_play_in_place_and_one_after_band_of_misfits() {
        let mut g = ready(1, &with_coppers(&[id::RATCATCHER]), &TOP);
        g.play(id::RATCATCHER);
        assert_eq!((g.asks(), mat(&g, P0)), (TREASURE, 1), "Ratcatcher is on the mat");
        let mut g = ready(1, &with_coppers(&[id::BAND_OF_MISFITS]), &TOP);
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::VILLAGE));
        assert_eq!((g.asks(), g.legal()), (Some((P0, ACTION, 1)), vec![Choice::Stop, card(RC)]));
        let mut declined = g;
        declined.step(Choice::Stop);
        assert_eq!(declined.asks(), TREASURE, "one offer only: none came for the Village");
        g.step(card(RC));
        let pick = Some((P0, Asker::Card(id::BAND_OF_MISFITS), 0));
        assert_eq!(g.asks(), pick, "the first offer was Band of Misfits', and its replay picks again");
        g.step(card(id::SMITHY));
        assert_eq!((g.asks(), g.actions(), g.size(Loc::Hand(P0))), (TREASURE, 2, 8));
        assert_eq!((played(&g, id::BAND_OF_MISFITS), played(&g, id::VILLAGE), played(&g, id::SMITHY)), (2, 1, 1));
    }

    /// The rules page: Caravan's effect at the start of the next turn is not a play, so no call
    /// is offered there.
    #[test]
    fn no_call_at_a_duration_card_s_later_effect() {
        let top = [id::SILVER, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::GOLD];
        let mut g = ready(1, &with_coppers(&[id::CARAVAN]), &top);
        g.play(id::CARAVAN);
        assert_eq!(g.asks(), Some((P0, ACTION, 1)), "after the play itself");
        g.next_turn();
        g.next_turn();
        assert_eq!(g.turn(), (P0, TurnKind::Normal, 3));
        assert_eq!((g.asks(), g.count(Loc::Hand(P0), id::GOLD), mat(&g, P0)), (TREASURE, 1, 1));
    }

    /// Dominion-Adventures-Rules p.15: any number of Royal Carriages may be used on one play.
    /// The call comes right after the Village's play resolves, and the replay's end is the same
    /// moment for the copy left: the window offers it again (and does not open a second window
    /// of its own, which would ask twice for one moment). Order: offer, call, offer, call, the
    /// Action decision; with Stop at the second offer one copy stays on the mat.
    #[test]
    fn two_carriages_both_replay_one_village_one_offer_after_another() {
        let mut g = ready(2, &with_coppers(&[id::VILLAGE]), &TOP);
        g.play(id::VILLAGE);
        let mut asked = Vec::new();
        for _ in 0..2 {
            asked.push((g.asks(), g.legal()));
            g.step(card(RC));
        }
        let offer = (Some((P0, ACTION, 1)), vec![Choice::Stop, card(RC)]);
        assert_eq!(asked, vec![offer.clone(), offer]);
        assert_eq!(g.asks(), TREASURE);
        let seen = (mat(&g, P0), g.count(Loc::InPlay(P0), RC), played(&g, id::VILLAGE), g.actions());
        assert_eq!(seen, (0, 2, 3, 6));
        let mut once = ready(2, &with_coppers(&[id::VILLAGE]), &TOP);
        once.play(id::VILLAGE);
        once.step(card(RC));
        once.step(Choice::Stop);
        assert_eq!((once.asks(), mat(&once, P0), played(&once, id::VILLAGE)), (TREASURE, 1, 2));
    }

    /// The rules page: under Throne Room each play of the Village resolves and is offered a
    /// call, and Throne Room plays the second only once the first has resolved completely
    /// (Dominion2nd p.14), so a call after the first play replays it before the second play.
    /// Two copies on the mat: at the first offer one is called; when the offer comes again the
    /// Village has been played twice and drawn the Silver and the Gold, not the Estate.
    #[test]
    fn under_throne_room_each_play_is_offered_and_a_call_comes_before_the_second_play() {
        let mut g = ready(2, &with_coppers(&[id::THRONE_ROOM, id::VILLAGE]), &TOP);
        g.play(id::THRONE_ROOM);
        g.step(card(id::VILLAGE));
        assert_eq!((g.asks(), played(&g, id::VILLAGE)), (Some((P0, ACTION, 1)), 1), "after the first play");
        g.step(card(RC));
        assert_eq!((g.asks(), g.legal()), (Some((P0, ACTION, 1)), vec![Choice::Stop, card(RC)]));
        let drawn = [id::SILVER, id::GOLD, id::ESTATE].map(|c| g.count(Loc::Hand(P0), c));
        assert_eq!((played(&g, id::VILLAGE), drawn), (2, [1, 1, 0]), "the replay ran before the second play");
        g.step(Choice::Stop);
        assert_eq!((g.asks(), played(&g, id::VILLAGE)), (Some((P0, ACTION, 1)), 3), "after the second play");
        assert_eq!(g.count(Loc::Hand(P0), id::ESTATE), 1);
        g.step(card(RC));
        assert_eq!((g.asks(), played(&g, id::VILLAGE), mat(&g, P0)), (TREASURE, 4, 0));
    }

    /// The rules page, Dominion-Adventures-Rules p.15: a Royal Carriage that replayed a Duration
    /// card stays in play while that card does. The Caravan and the Carriage stay through the
    /// Clean-up of turn 1; at the start of turn 3 the two plays draw two cards, the Estate and
    /// the Duchy; both cards go to the discard pile at that turn's Clean-up.
    #[test]
    fn a_carriage_that_replayed_caravan_stays_with_it_and_the_next_turn_draws_two() {
        let mut top = vec![id::SILVER, id::GOLD];
        top.extend([id::COPPER; 5]);
        top.extend([id::ESTATE, id::DUCHY]);
        let mut g = ready(1, &with_coppers(&[id::CARAVAN]), &top);
        g.play(id::CARAVAN);
        g.step(card(RC));
        g.next_turn();
        let stayed = [RC, id::CARAVAN].map(|c| g.count(Loc::InPlay(P0), c));
        assert_eq!((stayed, g.count(Loc::Discard(P0), RC)), ([1, 1], 0), "both stay through Clean-up");
        g.next_turn();
        assert_eq!(g.turn(), (P0, TurnKind::Normal, 3));
        let drawn = [id::ESTATE, id::DUCHY].map(|c| g.count(Loc::Hand(P0), c));
        assert_eq!((g.size(Loc::Hand(P0)), drawn), (7, [1, 1]));
        g.next_turn();
        let discarded = [RC, id::CARAVAN].map(|c| g.count(Loc::Discard(P0), c));
        assert_eq!((discarded, g.size(Loc::InPlay(P0))), ([1, 1], 0));
    }

    /// The rules page: Vassal plays an Action from the discard pile into play; that play resolves
    /// in play and is offered a call, which replays the Village, not the Vassal.
    #[test]
    fn the_action_vassal_plays_is_offered_a_call() {
        let mut g = Game::new(&["Royal Carriage", "Vassal", "Village"]);
        g.to_mat(P0, RC);
        g.arrange(P0, &with_coppers(&[id::VASSAL]), &[id::VILLAGE, id::SILVER, id::GOLD], &[id::COPPER; 6], &[]);
        g.action_phase();
        g.play(id::VASSAL);
        g.step(card(id::VILLAGE));
        assert_eq!((g.asks(), g.legal()), (Some((P0, ACTION, 1)), vec![Choice::Stop, card(RC)]));
        g.step(card(RC));
        assert_eq!(g.asks(), TREASURE);
        let seen = (played(&g, id::VILLAGE), played(&g, id::VASSAL), g.count(Loc::Hand(P0), id::GOLD));
        assert_eq!((seen, g.actions()), ((2, 1, 1), 4));
    }

    /// Dominion-Adventures-Rules p.5: calling is not playing, so a called Ratcatcher has no play
    /// that resolves and no call follows it.
    #[test]
    fn a_called_ratcatcher_is_offered_no_call() {
        let mut g = Game::new(&PILES);
        g.to_mat(P0, RC);
        g.to_mat(P0, id::RATCATCHER);
        g.arrange(P0, &[id::COPPER; 5], &[id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[], &[]);
        g.next_turn();
        g.next_turn();
        let start = Asker::Turn(Phase::Start);
        assert_eq!((g.asks(), g.legal()), (Some((P0, start, 1)), vec![Choice::Stop, card(id::RATCATCHER)]));
        g.step(card(id::RATCATCHER));
        g.step(card(id::ESTATE));
        assert_eq!((g.asks(), mat(&g, P0)), (TREASURE, 1));
    }

    /// The Reserve reading of adventures.md (Q-0024): in a possessed turn the possessor decides,
    /// and the Royal Carriage called is the possessed player's, from that player's mat; the
    /// possessor's own copy stays on its mat. The called copy is the possessed player's and goes
    /// to that player's discard pile at Clean-up.
    #[test]
    fn in_a_possessed_turn_the_possessor_calls_the_possessed_player_s_carriage() {
        let mut g = Game::new(&PILES);
        g.to_mat(P0, RC);
        g.to_mat(P1, RC);
        g.arrange(P0, &with_coppers(&[id::POSSESSION]), &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &with_coppers(&[id::VILLAGE]), &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        g.play(id::VILLAGE);
        let offer = (Some((P1, ACTION, 1)), Some(P0), vec![Choice::Stop, card(RC)]);
        assert_eq!((g.asks(), g.actor(), g.legal()), offer);
        g.step(card(RC));
        let seen = (mat(&g, P0), mat(&g, P1), g.count(Loc::InPlay(P1), RC), played(&g, id::VILLAGE));
        assert_eq!(seen, (1, 0, 1, 2));
        g.next_turn();
        assert_eq!((g.count(Loc::Discard(P1), RC), g.count(Loc::InPlay(P1), RC)), (1, 0));
    }
}
