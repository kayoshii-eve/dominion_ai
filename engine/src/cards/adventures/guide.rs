//! Played: one card, one Action, then onto the Tavern mat. At the start of a later turn of its
//! owner it may be called: the owner discards the whole hand and draws five cards
//! (Dominion-Adventures-Rules p.12).

use crate::card::prelude::*;

pub(crate) struct Guide;

impl Behavior for Guide {
    const ID: CardId = id::GUIDE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::StartOfTurn, live: Live::Tavern, optional: true, fire: call }];
}

fn play(h: Hook<'_, Guide>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.to_tavern(me);
}

fn call(h: Hook<'_, Guide>, f: Fired) {
    let mut p = h.plan();
    p.pick(DiscardHand { owner: f.player });
    p.draw(f.player, 5);
}

/// The whole hand, discarded at once; it may be empty (Q-0023).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardHand {
    owner: Player,
}

impl Selects<Guide> for DiscardHand {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(u8::MAX as u16) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Guide>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Guide => enum Frame {
    pick DiscardHand(DiscardHand),
});
holds!(DiscardHand { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 3] = ["Guide", "Throne Room", "Possession"];
    const WINDOW: Asker = Asker::Turn(Phase::Start);

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::with(&PILES, Rules::default(), 17);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// From a turn of P0 to P0's next start-of-turn window.
    fn to_window(g: &mut Game) {
        g.next_turn();
        g.next_turn();
        assert_eq!((g.turn().0, g.asks().map(|a| a.1)), (P0, Some(WINDOW)));
    }

    /// Takes the only choice of each discard.
    fn discard(g: &mut Game) {
        while g.asks().map(|a| a.1) == Some(Asker::Card(id::GUIDE)) {
            let c = g.legal()[0];
            g.step(c);
        }
    }

    /// Dominion-Adventures-Rules p.12: a card, an Action, onto the mat; called, the hand goes
    /// and five cards come; the called card is discarded at that turn's Clean-up.
    #[test]
    fn goes_to_the_mat_and_called_replaces_the_hand() {
        let mut g = ready(&[id::GUIDE, id::COPPER], &[id::COPPER; 20]);
        g.play(id::GUIDE);
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.count(Loc::Tavern(P0), id::GUIDE)), (2, 1, 1));
        to_window(&mut g);
        g.step(card(id::GUIDE));
        discard(&mut g);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)) >= 5), (5, true));
        assert_eq!((g.count(Loc::Tavern(P0), id::GUIDE), g.count(Loc::InPlay(P0), id::GUIDE)), (0, 1));
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::GUIDE), 0);
    }

    /// Declined, it stays on the mat and the hand stays.
    #[test]
    fn declined_it_waits() {
        let mut g = ready(&[id::GUIDE], &[id::COPPER; 20]);
        g.play(id::GUIDE);
        to_window(&mut g);
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Tavern(P0), id::GUIDE)), (5, 1));
    }

    /// With an empty hand it can still be called (Q-0023); the draw shuffles in the middle and
    /// takes what there is.
    #[test]
    fn called_with_an_empty_hand_and_a_short_deck() {
        let mut g = ready(&[id::GUIDE], &[id::COPPER; 20]);
        g.play(id::GUIDE);
        to_window(&mut g);
        g.arrange(P0, &[], &[id::GOLD], &[], &[id::SILVER]);
        g.step(card(id::GUIDE));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0)) + g.size(Loc::Discard(P0))), (2, 0));
    }

    /// Under Throne Room two cards and two Actions, and one move to the mat.
    #[test]
    fn under_throne_room_moves_once() {
        let mut g = ready(&[id::THRONE_ROOM, id::GUIDE], &[id::COPPER; 20]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::GUIDE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.count(Loc::Tavern(P0), id::GUIDE)), (2, 2, 1));
    }

    /// In a possessed turn the possessor calls from the possessed player's mat.
    #[test]
    fn under_possession() {
        let mut g = ready(&[id::POSSESSION], &[id::COPPER; 20]);
        g.play(id::POSSESSION);
        g.to_mat(P1, id::GUIDE);
        g.next_turn();
        assert_eq!((g.turn().1, g.actor(), g.asks().map(|a| a.1)), (TurnKind::Possessed, Some(P0), Some(WINDOW)));
        g.step(card(id::GUIDE));
        discard(&mut g);
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::InPlay(P1), id::GUIDE)), (5, 1));
    }

    /// The five drawn are the owner's to know. The worlds compare right after the call, before
    /// a Clean-up shows one of them.
    #[test]
    fn the_other_player_does_not_learn_the_new_hand() {
        let [a, b] = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.to_mat(P0, id::GUIDE);
            let top = [&[id::COPPER; 5][..], &[x], &[id::COPPER; 4], &[y]].concat();
            g.arrange(P0, &[], &top, &[], &[]);
            g.action_phase();
        })
        .map(|mut g| {
            to_window(&mut g);
            g.step(card(id::GUIDE));
            discard(&mut g);
            g
        });
        assert!(a.s.observe(P0) != b.s.observe(P0), "the worlds differ");
        assert!(a.s.observe(P1) == b.s.observe(P1), "P1 told the worlds apart");
    }

    /// A Guide played where it lies, under Band of Misfits, the Estate token or Way of the Mouse,
    /// is not "this card" in play: its card and Action come, and nothing goes to the mat
    /// (Dominion-Rules-DarkAges p.5; Dominion-Adventures-Rules p.17; Dominion-Menagerie-Rules
    /// p.14). The played one leaves play, so a Royal Carriage is offered no call (p.14).
    #[test]
    fn played_where_it_lies_it_stays_off_the_mat() {
        let mut lies = Game::new(&["Guide", "Band of Misfits"]);
        lies.arrange(P0, &[id::BAND_OF_MISFITS], &[id::COPPER; 5], &[], &[]);
        lies.action_phase();
        lies.play(id::BAND_OF_MISFITS);
        let mut heir = Game::inheriting(id::GUIDE, &[id::ESTATE], &[id::COPPER; 5]);
        heir.play(id::ESTATE);
        let mut mouse = Game::mouse(&["Village"], "Guide", Rules::default(), 17);
        mouse.arrange(P0, &[id::VILLAGE], &[id::COPPER; 5], &[], &[]);
        mouse.action_phase();
        mouse.play(id::VILLAGE);
        mouse.step(card(id::WAY_OF_THE_MOUSE));
        for g in [lies, heir, mouse] {
            assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.count(Loc::Tavern(P0), id::GUIDE)), (1, 1, 0));
        }

        let mut g = Game::with_carriage("Guide", &[id::GUIDE, id::COPPER], &[id::COPPER; 5]);
        g.play(id::GUIDE);
        assert_eq!(g.count(Loc::Tavern(P0), id::ROYAL_CARRIAGE), 1);
        assert_ne!(g.asks().map(|a| a.2), Some(1));
    }

    /// The hand is discarded together: the other player learns its count and its top card only.
    #[test]
    fn the_other_player_does_not_learn_the_hand_discarded() {
        let [a, b] = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.to_mat(P0, id::GUIDE);
            g.action_phase();
            g.next_turn();
            let deck = [&[id::COPPER; 8][..], &[y]].concat();
            g.arrange(P0, &[x, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &deck, &[], &[]);
            g.next_turn();
        })
        .map(|mut g| {
            g.step(card(id::GUIDE));
            discard(&mut g);
            g
        });
        assert_eq!(a.top_of_discard(P0), b.top_of_discard(P0), "the public card is the same");
        assert!(a.s.observe(P0) != b.s.observe(P0), "the worlds differ for their owner");
        assert!(a.s.observe(P1) == b.s.observe(P1), "a card under the top one shows");
    }
}
