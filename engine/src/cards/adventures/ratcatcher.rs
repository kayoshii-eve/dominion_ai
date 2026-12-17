//! Played: one card, one more Action, then onto the Tavern mat. At the start of a later turn of
//! its owner it may be called: the engine moves it into play, and the owner trashes a card from
//! hand (Dominion-Adventures-Rules p.5, p.14).

use crate::card::prelude::*;

pub(crate) struct Ratcatcher;

impl Behavior for Ratcatcher {
    const ID: CardId = id::RATCATCHER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::StartOfTurn, live: Live::Tavern, optional: true, fire: call }];
}

fn play(h: Hook<'_, Ratcatcher>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.to_tavern(me);
}

/// Runs once the window's call has put the card into play (`turn::fire`).
fn call(h: Hook<'_, Ratcatcher>, f: Fired) {
    h.plan().ask(TrashOne { owner: f.player });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Ratcatcher> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Ratcatcher>, card: Slot) {
        h.plan().trash(self.owner, card, Loc::Hand(self.owner));
    }
}

frames!(Ratcatcher => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::chance::Rng;
    use crate::observe::Zone;
    use crate::selfcheck::kit::*;

    const PILES: [&str; 7] = ["Ratcatcher", "Throne Room", "Caravan", "Possession", "Gardens", "Village", "Outpost"];

    /// The start-of-turn window and Ratcatcher's question, by asker; the window is step 1 of its
    /// phase, the question step 0 of the card.
    const WINDOW: Asker = Asker::Turn(Phase::Start);
    const TRASH: Asker = Asker::Card(id::RATCATCHER);

    fn played(g: &Game, c: CardId) -> u8 {
        g.s.played_this_turn(g.slot(c))
    }

    fn mat(g: &Game, p: Player) -> u8 {
        g.count(Loc::Tavern(p), id::RATCATCHER)
    }

    /// P0 plays Ratcatcher in turn 1 from a hand of four Coppers more, over `top`: `top[0]` is the
    /// card it draws, the next five P0's hand in turn 3. Returns at P0's first decision in turn 3.
    fn called_next_turn(top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        let hand = [id::RATCATCHER, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, top, &[id::COPPER; 6], &[]);
        g.action_phase();
        g.play(id::RATCATCHER);
        g.next_turn();
        g.next_turn();
        assert_eq!(g.turn(), (P0, TurnKind::Normal, 3));
        g
    }

    const TOP: [CardId; 6] = [id::SILVER, id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER];

    /// Dominion-Adventures-Rules p.14: one card and one Action, then onto its owner's Tavern mat.
    /// p.5: a card on the mat is not in play, nothing discards it at Clean-up, and every player
    /// sees it; it is the owner's to call at the start of a later turn of theirs, not the other
    /// player's turn.
    #[test]
    fn ratcatcher_draws_a_card_gives_an_action_and_goes_to_its_owner_s_mat() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::RATCATCHER, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &TOP, &[], &[]);
        g.action_phase();
        g.play(id::RATCATCHER);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::SILVER), g.actions()), (5, 1, 1));
        assert_eq!((mat(&g, P0), g.size(Loc::InPlay(P0)), played(&g, id::RATCATCHER)), (1, 0, 1));
        assert_eq!(g.s.observe(P1).known(Zone::Tavern(P0), id::RATCATCHER), 1, "the mat is public");
        g.next_turn();
        assert_eq!(g.turn().0, P1);
        assert_ne!(g.asks().map(|a| a.1), Some(WINDOW), "nothing to call in the other player's turn");
        assert_eq!((mat(&g, P0), g.count(Loc::Discard(P0), id::RATCATCHER)), (1, 0), "not discarded at Clean-up");
    }

    /// Dominion-Adventures-Rules p.5, p.14: at the start of its owner's next turn the call is
    /// offered, and may be declined; calling moves the card from the mat into play and trashes a
    /// card from hand. Calling is not playing: no Action is used and no play counted. The called
    /// card is discarded with the other cards in play at that turn's Clean-up.
    #[test]
    fn ratcatcher_is_called_at_its_owner_s_next_turn_and_trashes_a_card_from_hand() {
        let mut g = called_next_turn(&TOP);
        assert_eq!((g.asks(), g.legal()), (Some((P0, WINDOW, 1)), vec![Choice::Stop, card(id::RATCATCHER)]));
        let (trash, estates) = (g.size(Loc::Trash), g.count(Loc::Trash, id::ESTATE));
        g.step(card(id::RATCATCHER));
        assert_eq!((g.asks(), g.legal()), (Some((P0, TRASH, 0)), vec![card(id::COPPER), card(id::ESTATE)]));
        assert_eq!((mat(&g, P0), g.count(Loc::InPlay(P0), id::RATCATCHER)), (0, 1), "the mat to play");
        assert_eq!((g.actions(), played(&g, id::RATCATCHER)), (1, 0), "no Action used, no play counted");
        g.step(card(id::ESTATE));
        let trashed = (g.size(Loc::Trash) - trash, g.count(Loc::Trash, id::ESTATE) - estates);
        assert_eq!((trashed, g.size(Loc::Hand(P0))), ((1, 1), 4));
        assert!(g.past_actions(), "no copy left on the mat: the window closed");
        g.next_turn();
        let ratcatchers = [Loc::InPlay(P0), Loc::Discard(P0), Loc::Tavern(P0)].map(|at| g.count(at, id::RATCATCHER));
        assert_eq!(ratcatchers, [0, 1, 0], "discarded at that turn's Clean-up");
    }

    /// Dominion-Adventures-Rules p.5: two Ratcatchers on the mat can both be called at the start
    /// of one turn, one after the other, each trashing a card. The window offers the call again
    /// only while a copy is left on the mat; Stop declines the rest.
    #[test]
    fn two_ratcatchers_on_the_mat_are_called_one_at_a_time_in_one_window() {
        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::RATCATCHER);
        g.to_mat(P0, id::RATCATCHER);
        let top = [id::ESTATE, id::SILVER, id::COPPER, id::COPPER, id::COPPER];
        g.arrange(P0, &[id::COPPER; 5], &top, &[id::COPPER; 6], &[]);
        g.next_turn();
        g.next_turn();
        let trash = g.size(Loc::Trash);
        let mut declined = None;
        for (left, gone) in [(1, id::ESTATE), (0, id::SILVER)] {
            assert_eq!((g.asks(), g.legal()), (Some((P0, WINDOW, 1)), vec![Choice::Stop, card(id::RATCATCHER)]));
            g.step(card(id::RATCATCHER));
            assert_eq!(g.asks(), Some((P0, TRASH, 0)), "each call asks for a card");
            g.step(card(gone));
            assert_eq!(mat(&g, P0), left);
            if left == 1 {
                let mut d = g;
                d.step(Choice::Stop);
                declined = Some(d);
            }
        }
        assert!(g.past_actions(), "no copy left: the window closed");
        let in_play = g.count(Loc::InPlay(P0), id::RATCATCHER);
        assert_eq!((in_play, g.size(Loc::Hand(P0)), g.size(Loc::Trash) - trash), (2, 3, 2));
        let d = declined.expect("the first call");
        assert!(d.past_actions(), "Stop closed the window");
        assert_eq!((mat(&d, P0), d.count(Loc::InPlay(P0), id::RATCATCHER)), (1, 1));
    }

    /// Dominion-Adventures-Rules p.5 lets the call happen at its time whatever the hand holds,
    /// and p.15 (Transmogrify, another Reserve card that trashes from hand when called) says
    /// what follows when there is no card to trash. Reading (adventures.md): with an empty hand
    /// the call is offered, the card moves into play and nothing is trashed.
    #[test]
    fn a_ratcatcher_called_with_an_empty_hand_moves_into_play_and_trashes_nothing() {
        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::RATCATCHER);
        g.arrange(P0, &[], &[], &[], &[]);
        g.next_turn();
        g.next_turn();
        assert_eq!(g.size(Loc::Hand(P0)), 0);
        assert_eq!((g.asks(), g.legal()), (Some((P0, WINDOW, 1)), vec![Choice::Stop, card(id::RATCATCHER)]));
        let trash = g.size(Loc::Trash);
        g.step(card(id::RATCATCHER));
        assert!(g.past_actions(), "nothing to trash: nothing asked");
        let at = [Loc::InPlay(P0), Loc::Tavern(P0)].map(|at| g.count(at, id::RATCATCHER));
        assert_eq!((at, g.size(Loc::Trash) - trash), ([1, 0], 0));
    }

    /// P0 played Caravan in turn 1 and has a Ratcatcher on its mat: the next hand is Estate and
    /// four Coppers, and the card Caravan draws in turn 3 is a Gold. Returns at that window.
    fn caravan_and_ratcatcher_waiting() -> Game {
        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::RATCATCHER);
        let top = [id::SILVER, id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::GOLD];
        g.arrange(P0, &[id::CARAVAN, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &top, &[id::COPPER; 6], &[]);
        g.action_phase();
        g.play(id::CARAVAN);
        g.next_turn();
        g.next_turn();
        g
    }

    /// Dominion-Adventures-Rules p.8 and p.14: things that happen at the start of a turn are done
    /// in the order the player picks. Caravan's draw is required and the call optional, so the
    /// window offers both and no Stop. Calling first trashes from the hand before the draw (no
    /// Gold to pick), drawing first lets the trash pick the Gold just drawn.
    #[test]
    fn with_caravan_s_draw_waiting_the_player_orders_the_call_and_the_draw() {
        let g = caravan_and_ratcatcher_waiting();
        let mut both = g.legal();
        both.sort_by_key(|c| c.index());
        let mut want = vec![card(id::CARAVAN), card(id::RATCATCHER)];
        want.sort_by_key(|c| c.index());
        assert_eq!((g.asks(), both), (Some((P0, WINDOW, 1)), want), "both, and no Stop");
        let mut first = g;
        first.step(card(id::RATCATCHER));
        assert_eq!(first.legal(), vec![card(id::COPPER), card(id::ESTATE)], "the hand before the draw");
        first.step(card(id::ESTATE));
        assert!(first.past_actions(), "the draw, the only effect left, was taken by the engine");
        assert_eq!((first.size(Loc::Hand(P0)), first.count(Loc::Hand(P0), id::GOLD)), (5, 1));
        let mut then = g;
        then.step(card(id::CARAVAN));
        assert_eq!((then.asks(), then.legal()), (Some((P0, WINDOW, 1)), vec![Choice::Stop, card(id::RATCATCHER)]));
        then.step(card(id::RATCATCHER));
        assert_eq!(then.legal(), vec![card(id::COPPER), card(id::GOLD), card(id::ESTATE)], "the hand after the draw");
        then.step(card(id::GOLD));
        assert_eq!((then.size(Loc::Hand(P0)), then.count(Loc::Trash, id::GOLD)), (5, 1));
    }

    /// Dominion2nd p.14, Dominion-Adventures-Rules p.14, Dominion-Rules-DarkAges p.4. P0 calls a
    /// Ratcatcher, then Throne Room plays another from hand twice. The first play moves that
    /// copy to the mat; the second gives its card and its Action, but the copy has left play, so
    /// nothing moves: not that copy, which is on the mat, and not the called copy, which is in
    /// play but is not the card the play expects. Mat 1, in play the called copy and Throne Room.
    /// At Clean-up nothing keeps Throne Room in play: it is discarded with the called copy.
    #[test]
    fn throne_room_moves_its_ratcatcher_to_the_mat_once_and_never_the_called_copy() {
        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::RATCATCHER);
        let top = [id::THRONE_ROOM, id::RATCATCHER, id::ESTATE, id::COPPER, id::COPPER, id::SILVER, id::GOLD];
        g.arrange(P0, &[id::COPPER; 5], &top, &[id::COPPER; 6], &[]);
        g.next_turn();
        g.next_turn();
        g.step(card(id::RATCATCHER));
        g.step(card(id::ESTATE));
        assert_eq!((mat(&g, P0), g.count(Loc::InPlay(P0), id::RATCATCHER)), (0, 1), "the called copy");
        g.play(id::THRONE_ROOM);
        g.step(card(id::RATCATCHER));
        assert_eq!(mat(&g, P0), 1, "one move to the mat");
        assert_eq!([id::RATCATCHER, id::THRONE_ROOM].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
        let drawn = [id::SILVER, id::GOLD].map(|c| g.count(Loc::Hand(P0), c));
        assert_eq!((g.size(Loc::Hand(P0)), drawn, g.actions()), (4, [1, 1], 2), "two cards, two Actions");
        assert_eq!(played(&g, id::RATCATCHER), 2);
        g.next_turn();
        let discarded = [id::RATCATCHER, id::THRONE_ROOM].map(|c| g.count(Loc::Discard(P0), c));
        assert_eq!((discarded, g.size(Loc::InPlay(P0)), mat(&g, P0)), ([1, 1], 0, 1));
    }

    /// Dominion-Alchemy-Rules p.5: in a possessed turn the possessor makes the possessed player's
    /// decisions, and a card the possessed player trashes is set aside until after Clean-up.
    /// The mat that matters is the possessed player's (adventures.md, a reading). P1 has two
    /// Ratcatchers on its mat: in P1's possessed turn P0 calls one, picks the card to trash, and
    /// declines the other; the trashed card is set aside, the called copy goes to P1's discard
    /// pile at that Clean-up and the set-aside card after it. P1's own turn next opens its window
    /// as any turn does, for P1 to decide.
    #[test]
    fn in_a_possessed_turn_the_possessor_calls_from_the_possessed_player_s_mat() {
        let mut g = Game::new(&PILES);
        g.to_mat(P1, id::RATCATCHER);
        g.to_mat(P1, id::RATCATCHER);
        g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::ESTATE, id::SILVER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        assert_eq!(
            (g.asks(), g.actor(), g.legal()),
            (Some((P1, WINDOW, 1)), Some(P0), vec![Choice::Stop, card(id::RATCATCHER)])
        );
        let trash = g.size(Loc::Trash);
        g.step(card(id::RATCATCHER));
        let hand = vec![card(id::COPPER), card(id::SILVER), card(id::ESTATE)];
        assert_eq!((g.asks(), g.actor(), g.legal()), (Some((P1, TRASH, 0)), Some(P0), hand));
        g.step(card(id::ESTATE));
        let set_aside = g.count(Loc::PossessedTrash(P1), id::ESTATE);
        assert_eq!((set_aside, g.size(Loc::Trash) - trash, mat(&g, P1)), (1, 0, 1), "set aside, not trashed");
        assert_eq!((g.asks(), g.legal()), (Some((P1, WINDOW, 1)), vec![Choice::Stop, card(id::RATCATCHER)]));
        g.step(Choice::Stop);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Normal, 3));
        let back = [id::RATCATCHER, id::ESTATE].map(|c| g.count(Loc::Discard(P1), c));
        assert_eq!((back, g.size(Loc::PossessedTrash(P1)), g.size(Loc::InPlay(P1))), ([1, 1], 0, 0));
        assert_eq!(
            (g.asks(), g.actor(), g.legal()),
            (Some((P1, WINDOW, 1)), Some(P1), vec![Choice::Stop, card(id::RATCATCHER)])
        );
    }

    /// The other half of the reading: the possessor's own mat is not the possessed player's, so
    /// in P1's possessed turn nothing is offered from P0's mat.
    #[test]
    fn the_possessor_s_own_mat_offers_nothing_in_the_possessed_turn() {
        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::RATCATCHER);
        g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        assert_ne!(g.asks().map(|a| a.1), Some(WINDOW));
        assert_eq!(mat(&g, P0), 1);
    }

    /// Seaside2nd p.5 with Dominion-Adventures-Rules p.5: an Outpost turn starts as any turn does,
    /// so a Ratcatcher put on the mat in the turn before can be called at its start.
    #[test]
    fn a_ratcatcher_played_before_an_outpost_turn_is_called_at_its_start() {
        let mut g = Game::new(&PILES);
        let hand = [id::VILLAGE, id::RATCATCHER, id::OUTPOST, id::COPPER, id::COPPER];
        g.arrange(P0, &hand, &[id::SILVER, id::COPPER, id::ESTATE, id::COPPER, id::COPPER], &[id::COPPER; 6], &[]);
        g.action_phase();
        hand[..3].iter().for_each(|&c| g.play(c));
        g.next_turn();
        assert_eq!(g.turn(), (P0, TurnKind::Outpost, 2));
        assert_eq!((g.asks(), g.legal()), (Some((P0, WINDOW, 1)), vec![Choice::Stop, card(id::RATCATCHER)]));
        let estates = g.count(Loc::Trash, id::ESTATE);
        g.step(card(id::RATCATCHER));
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Trash, id::ESTATE) - estates, g.count(Loc::InPlay(P0), id::RATCATCHER)), (1, 1));
    }

    /// Dominion-Adventures-Rules p.5: cards on the mat are counted in their owner's deck at the end;
    /// Dominion2nd p.12: Gardens is worth one point per ten cards its owner has. P0 holds nine
    /// cards, Gardens among them, and a Ratcatcher on the mat makes ten: one point, at the end of
    /// a game the Province pile ends.
    #[test]
    fn a_ratcatcher_on_the_mat_counts_among_its_owner_s_cards_at_the_end() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::GARDENS, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 4], &[], &[]);
        g.to_mat(P0, id::RATCATCHER);
        assert_eq!(g.vp()[0], 1);
        g.drain(id::PROVINCE, 8);
        g.next_turn();
        let result = g.s.status().over().expect("the game is over");
        assert_eq!(result.vp[0], 1, "Gardens counts the card on the mat");
    }

    /// Dominion-Adventures-Rules p.5: the card on the mat is one of its owner's cards at the end,
    /// counted once like any other. P0 holds eight cards, Gardens among them, and one Ratcatcher
    /// on the mat: nine cards, so Gardens is worth nothing (Dominion2nd p.12). Counted twice the
    /// mat would make ten cards and one point; left out, eight cards.
    #[test]
    fn a_ratcatcher_on_the_mat_is_counted_once_at_the_end() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::GARDENS, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 3], &[], &[]);
        g.to_mat(P0, id::RATCATCHER);
        g.drain(id::PROVINCE, 8);
        g.next_turn();
        let result = g.s.status().over().expect("the game is over");
        assert_eq!((g.s.owned(P0), result.vp[0]), (9, 0), "eight cards and the one on the mat, once");
    }

    /// Two worlds that `build` makes from the same game with `auto_single` off, so that every
    /// decision is returned in both: world A with `(x, y)`, world B with `(y, x)`.
    fn worlds_returning(x: CardId, y: CardId, build: impl Fn(&mut Game, CardId, CardId)) -> [Game; 2] {
        [(x, y), (y, x)].map(|(x, y)| {
            let mut g = Game::with(&PILES, Rules { auto_single: false }, 17);
            build(&mut g, x, y);
            g
        })
    }

    /// Steps both worlds with the choices `choose` makes in world A, until `done` holds there.
    /// At every decision the worlds ask the same, `viewer`'s observations agree, and a sample of
    /// that observation observes as it. Returns who asked at each decision.
    fn alike_until(
        viewer: Player,
        [mut a, mut b]: [Game; 2],
        mut choose: impl FnMut(&Game) -> Choice,
        done: impl Fn(&Game) -> bool,
    ) -> ([Game; 2], Vec<Asker>) {
        let mut asked = Vec::new();
        for n in 0..80 {
            assert_eq!(a.s.decision(), b.s.decision(), "the worlds ask differently at decision {n}");
            let obs = a.s.observe(viewer);
            assert!(obs == b.s.observe(viewer), "{viewer:?} told the worlds apart at decision {n}: {:?}", a.asks());
            assert!(obs.determinize(&mut Rng::new(n)).observe(viewer) == obs, "a sample at decision {n}");
            if done(&a) {
                return ([a, b], asked);
            }
            asked.extend(a.asks().map(|d| d.1));
            let c = choose(&a);
            a.step(c);
            b.step(c);
        }
        panic!("not done within 80 decisions");
    }

    /// Calls every Ratcatcher, trashes `trash` (or the lowest card when the hand holds none), and
    /// stops everywhere else.
    fn calling(trash: CardId) -> impl FnMut(&Game) -> Choice {
        move |g| match g.asks() {
            Some((_, WINDOW, 1)) if g.legal().contains(&card(id::RATCATCHER)) => card(id::RATCATCHER),
            Some((_, TRASH, 0)) if g.legal().contains(&card(trash)) => card(trash),
            _ if g.legal().contains(&Choice::Stop) => Choice::Stop,
            _ => g.legal()[0],
        }
    }

    fn in_turn_3_past_actions(g: &Game) -> bool {
        g.turn().2 == 3 && g.past_actions()
    }

    /// Dominion2nd p.8: a drawn card is its owner's to see. The worlds swap the card Ratcatcher
    /// draws with one in P0's hand; P1 cannot tell them apart through its next decision.
    #[test]
    fn the_card_ratcatcher_draws_is_hidden_from_the_other_player() {
        alike(P1, drawing(&PILES, id::RATCATCHER, 1), 1, playing(&[id::RATCATCHER]));
    }

    /// The call and the trash show the other player the card called and the card trashed, and
    /// nothing of the rest of the hand. The worlds put a Ratcatcher or a Gold in P0's turn-3
    /// hand, the other deep in its deck; P0 calls the Ratcatcher on its mat and trashes an
    /// Estate in both. A window that marked the called kind as used when the hand held a copy
    /// would show P1 which world it is in, at the question that follows the call.
    #[test]
    fn calling_with_a_copy_in_hand_or_none_looks_the_same_to_the_other_player() {
        let w = worlds_returning(id::RATCATCHER, id::GOLD, |g, x, y| {
            g.to_mat(P0, id::RATCATCHER);
            let mut top = vec![x, id::ESTATE, id::COPPER, id::COPPER, id::COPPER];
            top.extend([id::COPPER; 6]);
            top.push(y);
            g.arrange(P0, &[id::COPPER; 5], &top, &[], &[]);
        });
        let (_, asked) = alike_until(P1, w, calling(id::ESTATE), in_turn_3_past_actions);
        assert!(asked.contains(&WINDOW) && asked.contains(&TRASH), "{asked:?}");
    }

    /// Dominion2nd p.8 (the trash is face up): the card trashed is the other player's to see.
    /// The worlds hold a Gold or a Silver in P0's turn-3 hand; P1 cannot tell them apart up to
    /// Ratcatcher's question, and P0 trashes that card: then P1 can, and its observation lists
    /// the card in the trash.
    #[test]
    fn the_card_trashed_is_shown_to_the_other_player() {
        let w = worlds_returning(id::GOLD, id::SILVER, |g, x, y| {
            g.to_mat(P0, id::RATCATCHER);
            let mut top = vec![x, id::ESTATE, id::COPPER, id::COPPER, id::COPPER];
            top.extend([id::COPPER; 6]);
            top.push(y);
            g.arrange(P0, &[id::COPPER; 5], &top, &[], &[]);
        });
        let at_trash = |g: &Game| g.asks().map(|d| d.1) == Some(TRASH);
        let ([mut a, mut b], _) = alike_until(P1, w, calling(id::ESTATE), at_trash);
        a.step(card(id::GOLD));
        b.step(card(id::SILVER));
        let (oa, ob) = (a.s.observe(P1), b.s.observe(P1));
        assert!(oa != ob, "P1 tells the worlds apart by the card trashed");
        assert_eq!((oa.known(Zone::Trash, id::GOLD), ob.known(Zone::Trash, id::SILVER)), (1, 1));
    }

    /// The owner as the viewer, in an Outpost turn: P0 plays Ratcatcher, then calls the one on
    /// its mat and trashes an Estate at the start of its Outpost turn. The worlds swap a card of
    /// P1's hand with one in P1's deck, which none of this shows P0.
    #[test]
    fn the_play_the_call_and_the_trash_show_their_owner_nothing_of_the_other_player_s_cards() {
        let w = worlds_returning(id::GOLD, id::SILVER, |g, x, y| {
            g.to_mat(P0, id::RATCATCHER);
            let hand = [id::VILLAGE, id::RATCATCHER, id::OUTPOST, id::COPPER, id::COPPER];
            g.arrange(P0, &hand, &[id::SILVER, id::COPPER, id::ESTATE, id::COPPER, id::COPPER], &[id::COPPER; 6], &[]);
            g.arrange(
                P1,
                &[x, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
                &[id::COPPER, y],
                &[id::COPPER; 6],
                &[],
            );
        });
        let mut playing = playing(&[id::VILLAGE, id::RATCATCHER, id::OUTPOST]);
        let mut call = calling(id::ESTATE);
        let choose = move |g: &Game| {
            if g.turn().2 == 1 && g.asks().map(|d| d.1) == Some(Asker::Turn(Phase::Action)) {
                playing(g)
            } else {
                call(g)
            }
        };
        let done = |g: &Game| g.turn() == (P0, TurnKind::Outpost, 2) && g.past_actions();
        let (_, asked) = alike_until(P0, w, choose, done);
        assert!(asked.contains(&TRASH), "{asked:?}");
    }

    /// In a possessed turn, with each player as the viewer: P0 calls P1's Ratcatcher and trashes
    /// an Estate from P1's hand. Seen by P1, the worlds swap two of P0's cards P1 has not seen; seen
    /// by P0, two of P1's deck cards P0 has not seen.
    #[test]
    fn the_call_in_a_possessed_turn_shows_each_player_nothing_hidden() {
        for viewer in [P0, P1] {
            let w = worlds_returning(id::GOLD, id::SILVER, |g, x, y| {
                g.to_mat(P1, id::RATCATCHER);
                let (mine, theirs) = if viewer == P1 { ([x, y], [id::COPPER; 2]) } else { ([id::COPPER; 2], [x, y]) };
                let mut top = vec![id::COPPER; 6];
                top.push(mine[0]);
                g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &top, &[mine[1]], &[]);
                let mut deep = vec![id::COPPER; 6];
                deep.push(theirs[0]);
                g.arrange(P1, &[id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &deep, &[theirs[1]], &[]);
            });
            let mut call = calling(id::ESTATE);
            let choose = move |g: &Game| match g.asks() {
                Some((_, Asker::Turn(Phase::Action), 0)) if g.legal().contains(&card(id::POSSESSION)) => {
                    card(id::POSSESSION)
                }
                _ => call(g),
            };
            let done = |g: &Game| g.turn().1 == TurnKind::Possessed && g.past_actions();
            let (_, asked) = alike_until(viewer, w, choose, done);
            assert!(asked.contains(&TRASH), "{viewer:?}: {asked:?}");
        }
    }
}
