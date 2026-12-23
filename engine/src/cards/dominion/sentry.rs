//! A card-defined answer enum (`Fate`), and cards one player has seen and the other has not.
//! The cards looked at are known deck positions seen by the owner, and the frames hold positions,
//! never the cards. The player says both fates first; then the cards to trash go at once, what
//! that sets off acts (Dominion-Rules-DarkAges p.6), the cards to discard go at once (Q-0009: two
//! show their number and one on top, as every several-at-once discard does; one alone is public),
//! and the rest goes back on top.

use crate::card::prelude::*;
use crate::card::Plan;
use crate::decision::{Choice, Modes};
use crate::frame::{Hidden, Public};

pub(crate) struct Sentry;

impl Behavior for Sentry {
    const ID: CardId = id::SENTRY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Sentry>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.look_top(me.owner(), 2);
    p.ask(FateOf { me, first: None });
}

modes!(
    pub(crate) enum Fate {
        Trash,
        Discard,
        Back,
    }
);
modes!(
    pub(crate) enum OnTop {
        First,
        Second,
    }
);

impl Public for Fate {
    fn records(&mut self, v: &mut dyn Hidden) {
        v.answered(Choice::Mode(self.index()));
    }
}

/// The fate of a card looked at: the first, or the second once the `first` is said. The card asked
/// about is on top, unless the first stays on the deck or waits there to be discarded; then it is
/// under it. Asked only while a looked-at card is there: with fewer than two cards in deck and
/// discard pile together, there is one decision (Dominion2nd p.8, p.14).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FateOf {
    me: Me,
    first: Option<Fate>,
}

impl Decide<Sentry> for FateOf {
    type Answer = Fate;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, _a: Fate) -> bool {
        s.looked(self.me.owner()) > 0
    }

    /// A first card to trash changes places with the second, so that the second is on top when it
    /// is asked about, as the row of a policy shows it.
    fn resume(self, h: Hook<'_, Sentry>, a: Fate) {
        let owner = self.me.owner();
        let both = h.state().looked(owner) == 2;
        let [top, second] = [0, 1].map(|i| h.state().known_top(owner, i));
        let mut p = h.plan();
        match self.first {
            None if both => {
                if a == Fate::Trash {
                    p.swap_looked(owner);
                }
                p.ask(FateOf { first: Some(a), ..self });
            }
            None => settle(p, self.me, &[(top, a)]),
            Some(Fate::Trash) => settle(p, self.me, &[(top, a), (second, Fate::Trash)]),
            Some(first) => settle(p, self.me, &[(top, first), (second, a)]),
        }
    }
}

/// Carries out the fates of the cards looked at. One of two leaves by its kind: the other player
/// sees which card left, and not from which place. The discard of the one left after a trash waits
/// below what the trash sets off, so its step names no card: the other player may not know it yet.
fn settle(mut p: Plan<'_, Sentry>, me: Me, fates: &[(Option<Slot>, Fate)]) {
    let owner = me.owner();
    let (mut trash, mut discard, mut back) = (Vec::new(), Vec::new(), 0);
    for &(card, fate) in fates {
        match fate {
            Fate::Trash => trash.extend(card),
            Fate::Discard => discard.extend(card),
            Fate::Back => back += 1,
        }
    }
    let looked = fates.len() as u8;
    match trash[..] {
        [] => {}
        [card] => {
            p.trash(owner, card, Loc::DeckTop(owner, looked));
        }
        _ => {
            p.trash_top(owner, 2);
        }
    }
    match discard[..] {
        [] => {}
        [card] if trash.is_empty() => {
            p.discard(owner, card, Loc::DeckTop(owner, looked));
        }
        [_] => {
            p.discard_from_deck(owner, 0);
        }
        _ => {
            p.discard_top(owner, 2);
        }
    }
    if back == 2 {
        p.ask(Order { me });
    }
}

/// With two kept: which goes on top. Two of one kind give one choice, which the engine takes.
/// The card goes on top by `place_known`, `First` too, which leaves it there: the other player
/// may not learn which answer it was.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Order {
    me: Me,
}

impl Decide<Sentry> for Order {
    type Answer = OnTop;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: OnTop) -> bool {
        let owner = self.me.owner();
        a == OnTop::First || s.known_top(owner, 0) != s.known_top(owner, 1)
    }

    fn resume(self, h: Hook<'_, Sentry>, a: OnTop) {
        let owner = self.me.owner();
        let top = h.state().known_top(owner, u8::from(a == OnTop::Second));
        if let Some(card) = top {
            h.plan().place_known(owner, card, 0, 2);
        }
    }
}

frames!(Sentry => enum Frame {
    ask FateOf(FateOf),
    ask Order(Order),
});
holds!(FateOf { me, first });
holds!(Order { me });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const TRASH: Choice = Choice::Mode(0);
    const DISCARD: Choice = Choice::Mode(1);
    const BACK: Choice = Choice::Mode(2);
    const FIRST: Choice = Choice::Mode(0);
    const SECOND: Choice = Choice::Mode(1);

    fn sentry_played(top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&["Sentry"]);
        g.arrange(P0, &[id::SENTRY], top, &[], discard);
        g.action_phase();
        g.play(id::SENTRY);
        g
    }

    /// Dominion2nd p.14: a card and an Action first, then a look at the next two, each trashed,
    /// discarded, or put back; the fates are modes, with no Stop.
    #[test]
    fn sentry_draws_then_decides_the_fate_of_the_top_two() {
        let mut g = sentry_played(&[id::COPPER, id::ESTATE, id::CURSE, id::GOLD], &[]);
        assert_eq!((g.count(Loc::Hand(P0), id::COPPER), g.actions()), (1, 1));
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::SENTRY), 0)));
        assert_eq!(g.legal(), [TRASH, DISCARD, BACK]);
        for c in [Choice::Stop, Choice::Mode(3), card(id::ESTATE)] {
            g.refused(c);
        }
        let trash = g.count(Loc::Trash, id::ESTATE);
        g.step(TRASH);
        g.step(DISCARD);
        assert_eq!((g.count(Loc::Trash, id::ESTATE), g.count(Loc::Discard(P0), id::CURSE)), (trash + 1, 1));
        assert_eq!((g.size(Loc::Deck(P0)), g.count(Loc::Deck(P0), id::GOLD)), (1, 1), "the Gold below stays");
    }

    /// Dominion2nd p.14: the six ways of the two cards. Both put back ask for the order unless
    /// they are one kind.
    #[test]
    fn sentry_allows_each_combination_of_fates() {
        let top = [id::COPPER, id::ESTATE, id::CURSE, id::GOLD];
        for (first, second) in [(TRASH, TRASH), (DISCARD, DISCARD), (TRASH, DISCARD), (TRASH, BACK), (DISCARD, BACK)] {
            let mut g = sentry_played(&top, &[]);
            g.step(first);
            g.step(second);
            let kept = u16::from(first == BACK) + u16::from(second == BACK);
            assert_eq!(g.size(Loc::Deck(P0)), 1 + kept, "{first:?} {second:?}");
            assert!(g.past_actions(), "{first:?} {second:?}");
        }
        let mut g = sentry_played(&top, &[]);
        g.step(BACK);
        g.step(BACK);
        assert_eq!((g.asks(), g.legal()), (Some((P0, Asker::Card(id::SENTRY), 1)), vec![FIRST, SECOND]));
        let mut kept = g;
        kept.step(FIRST);
        assert_eq!([0, 1].map(|i| kept.s.known_top(P0, i)), [g.s.slot_of(id::ESTATE), g.s.slot_of(id::CURSE)]);
        g.step(SECOND);
        assert_eq!([0, 1].map(|i| g.s.known_top(P0, i)), [g.s.slot_of(id::CURSE), g.s.slot_of(id::ESTATE)]);
        let mut same = sentry_played(&[id::COPPER, id::ESTATE, id::ESTATE], &[]);
        same.step(BACK);
        same.step(BACK);
        assert!(same.past_actions(), "one kind: one order, which the engine takes");
    }

    /// Dominion-Rules-DarkAges p.6: the fates come first and both cards are trashed before what that
    /// sets off acts; the player then orders the two.
    #[test]
    fn sentry_trashes_both_cards_before_either_acts() {
        for first in [id::SQUIRE, id::RATS] {
            let mut g = Game::new(&["Sentry", "Rats", "Squire", "Witch", "Militia"]);
            g.arrange(P0, &[id::SENTRY], &[id::COPPER, id::SQUIRE, id::RATS, id::GOLD], &[], &[]);
            g.action_phase();
            g.play(id::SENTRY);
            let trashed = |g: &Game| [id::SQUIRE, id::RATS].map(|c| g.count(Loc::Trash, c));
            g.step(TRASH);
            assert_eq!((g.asks(), trashed(&g)), (Some((P0, Asker::Card(id::SENTRY), 0)), [0, 0]));
            assert_eq!(g.s.known_top(P0, 0), g.s.slot_of(id::RATS), "the card asked about is on top");
            g.step(TRASH);
            assert_eq!((g.asks(), trashed(&g)), (Some((P0, Asker::Turn(Phase::Action), 1)), [1, 1]));
            assert_eq!((g.size(Loc::Hand(P0)), g.legal().len()), (1, 2), "neither has acted");
            g.step(card(first));
            assert_eq!(g.asks(), Some((P0, Asker::Card(id::SQUIRE), 1)), "which Attack");
            assert_eq!(g.count(Loc::Hand(P0), id::GOLD), u8::from(first == id::RATS), "{first:?} goes first");
            g.step(card(id::WITCH));
            assert!(g.past_actions(), "{:?}", g.asks());
            assert_eq!((g.count(Loc::Discard(P0), id::WITCH), g.count(Loc::Hand(P0), id::GOLD)), (1, 1));
        }
    }

    /// While what a trash sets off is asked, the other player does not see which card Sentry
    /// discards after it.
    #[test]
    fn the_card_sentry_discards_after_a_trash_is_hidden_until_then() {
        for (trashed_first, fates) in [(false, [DISCARD, TRASH]), (true, [TRASH, DISCARD])] {
            let seen = [id::GOLD, id::ESTATE].map(|other| {
                let top = if trashed_first { [id::SQUIRE, other] } else { [other, id::SQUIRE] };
                let mut g = Game::new(&["Sentry", "Squire", "Witch", "Militia"]);
                let held = if other == id::GOLD { id::ESTATE } else { id::GOLD };
                g.arrange(P0, &[id::SENTRY, held], &[id::COPPER, top[0], top[1]], &[], &[]);
                g.action_phase();
                g.play(id::SENTRY);
                fates.iter().for_each(|&f| g.step(f));
                assert_eq!(g.asks(), Some((P0, Asker::Card(id::SQUIRE), 1)), "which Attack");
                g.s.observe(P1)
            });
            assert_eq!(seen[0].unreached(), 0, "{fates:?}");
            assert!(seen[0] == seen[1], "{fates:?}: P1 sees the card to discard");
        }
    }

    /// The discard comes after the trash and what that sets off, whichever fate was said first.
    #[test]
    fn sentry_discards_after_the_trash_and_what_it_sets_off() {
        for (top, fates) in [([id::GOLD, id::SQUIRE], [DISCARD, TRASH]), ([id::SQUIRE, id::GOLD], [TRASH, DISCARD])] {
            let mut g = Game::new(&["Sentry", "Squire", "Witch", "Militia"]);
            g.arrange(P0, &[id::SENTRY], &[id::COPPER, top[0], top[1]], &[], &[]);
            g.action_phase();
            g.play(id::SENTRY);
            g.step(fates[0]);
            g.step(fates[1]);
            assert_eq!(g.asks(), Some((P0, Asker::Card(id::SQUIRE), 1)), "which Attack");
            assert_eq!((g.count(Loc::Trash, id::SQUIRE), g.size(Loc::Discard(P0))), (1, 0), "{fates:?}");
            g.step(card(id::WITCH));
            assert_eq!(g.top_of_discard(P0), Some(id::GOLD), "{fates:?}");
        }
    }

    /// Dominion2nd p.8: looking shows the cards to their owner only; a card trashed or discarded
    /// is public; a card put back stays known to its owner only.
    #[test]
    fn sentry_shows_the_owner_only_the_cards_it_keeps() {
        let mut g = sentry_played(&[id::COPPER, id::ESTATE, id::GOLD], &[]);
        assert_eq!((g.seen(P0, Loc::Deck(P0), id::GOLD), g.seen(P1, Loc::Deck(P0), id::GOLD)), (1, 0));
        g.step(DISCARD);
        g.step(BACK);
        assert_eq!(g.seen(P1, Loc::Discard(P0), id::ESTATE), 1);
        assert_eq!((g.seen(P0, Loc::Deck(P0), id::GOLD), g.seen(P1, Loc::Deck(P0), id::GOLD)), (1, 0));
    }

    /// Q-0009: the two cards discarded go at once, after the second fate. The other player sees
    /// two discarded and one of them on top; the owner sees both.
    #[test]
    fn the_two_cards_sentry_discards_go_together_and_show_one_on_top() {
        let mut g = sentry_played(&[id::COPPER, id::ESTATE, id::CURSE, id::GOLD], &[]);
        g.step(DISCARD);
        assert_eq!(g.size(Loc::Discard(P0)), 0, "the first waits for the second fate");
        g.step(DISCARD);
        assert_eq!((g.count(Loc::Discard(P0), id::ESTATE), g.count(Loc::Discard(P0), id::CURSE)), (1, 1));
        let shown = [id::ESTATE, id::CURSE].map(|c| g.seen(P1, Loc::Discard(P0), c));
        assert_eq!(shown[0] + shown[1], 1, "one card on top: {shown:?}");
        assert_eq!([id::ESTATE, id::CURSE].map(|c| g.seen(P0, Loc::Discard(P0), c)), [1, 1]);
    }

    /// Dominion2nd p.8, p.14: one card left in deck and discard pile together after the draw:
    /// one fate; none left: no fate at all.
    #[test]
    fn sentry_with_a_short_deck_decides_only_the_cards_there_are() {
        let mut g = sentry_played(&[id::COPPER, id::GOLD], &[]);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::SENTRY), 0)));
        g.step(TRASH);
        assert!(g.past_actions(), "the second fate has no card");
        let g = sentry_played(&[id::COPPER], &[]);
        assert!(g.past_actions(), "nothing to look at");
        let mut g = sentry_played(&[id::COPPER], &[id::GOLD, id::ESTATE]);
        g.step(TRASH);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::SENTRY), 0)), "the discard pile shuffled in for the look");
    }

    /// Dominion2nd p.8, p.14: the card Sentry draws is seen by P0 alone. The worlds swap a card
    /// in P0's hand with the one on top of its deck; P1 cannot tell them apart through P1's
    /// next decision.
    #[test]
    fn the_card_sentry_draws_is_hidden_from_the_other_player() {
        alike(P1, drawing(&["Sentry"], id::SENTRY, 1), 1, playing(&[id::SENTRY]));
    }

    /// Dominion2nd p.8, p.14: the cards Sentry looks at and puts back stay P0's alone. The
    /// worlds swap each of the two looked-at cards with a card deep in P0's deck; P0 keeps both
    /// and puts `on_top` on top, and P1 cannot tell the worlds apart through P1's next decision.
    fn the_cards_sentry_puts_back_are_hidden_from(on_top: Choice) {
        let w = worlds(&["Sentry"], id::GOLD, id::SILVER, |g, x, y| {
            let mut top = vec![id::COPPER, x, y];
            top.extend([id::COPPER; 5]);
            top.extend([y, x]);
            top.extend([id::COPPER; 6]);
            g.arrange(P0, &[id::SENTRY, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &top, &[], &[]);
            g.action_phase();
        });
        let mut play = playing(&[id::SENTRY]);
        let asked = alike(P1, w, 1, |g| match g.asks() {
            Some((_, Asker::Card(c), 0)) if c == id::SENTRY => BACK,
            Some((_, Asker::Card(c), 1)) if c == id::SENTRY => on_top,
            _ => play(g),
        });
        assert!(asked.contains(&Asker::Card(id::SENTRY)), "{asked:?}");
    }

    /// The second card looked at goes on top: the engine moves it, with the first.
    #[test]
    fn the_order_of_the_cards_sentry_puts_back_is_hidden_from_the_other_player() {
        the_cards_sentry_puts_back_are_hidden_from(SECOND);
    }

    /// The first card looked at stays on top: the engine moves nothing.
    #[test]
    fn the_cards_sentry_puts_back_in_their_order_are_hidden_from_the_other_player() {
        the_cards_sentry_puts_back_are_hidden_from(FIRST);
    }

    /// Dominion2nd p.8, p.14: P1 had seen both cards Sentry looks at (shown by test setup).
    /// Once P0 puts them back in the order it chooses, P1 no longer knows which position holds
    /// which.
    #[test]
    fn the_other_player_loses_track_of_the_cards_sentry_puts_back_in_order() {
        let mut g = Game::new(&["Sentry"]);
        g.arrange(P0, &[id::SENTRY], &[id::COPPER, id::GOLD, id::ESTATE], &[], &[]);
        g.show_top(P0, 3);
        g.action_phase();
        g.play(id::SENTRY);
        assert_eq!((g.seen(P1, Loc::Deck(P0), id::GOLD), g.seen(P1, Loc::Deck(P0), id::ESTATE)), (1, 1));
        g.step(BACK);
        g.step(BACK);
        g.step(SECOND);
        assert_eq!(g.s.known_top(P0, 0), g.s.slot_of(id::ESTATE));
        assert_eq!((g.seen(P1, Loc::Deck(P0), id::GOLD), g.seen(P1, Loc::Deck(P0), id::ESTATE)), (0, 0));
    }

    /// P1 had seen the upper of the two cards only. It learns nothing of the answer: its mark goes
    /// when P0 leaves the order too.
    #[test]
    fn the_other_player_cannot_tell_whether_sentry_changed_the_order() {
        let ends = [FIRST, SECOND].map(|order| {
            let mut g = Game::new(&["Sentry"]);
            g.arrange(P0, &[id::SENTRY], &[id::COPPER, id::GOLD, id::ESTATE], &[], &[]);
            g.show_top(P0, 3);
            g.action_phase();
            g.play(id::SENTRY);
            assert_eq!(g.seen(P1, Loc::Deck(P0), id::GOLD), 1);
            g.step(BACK);
            g.step(BACK);
            g.step(order);
            g.s
        });
        assert_ne!(ends[0], ends[1]);
        assert_eq!(ends[0].observe(P1), ends[1].observe(P1));
    }
}
