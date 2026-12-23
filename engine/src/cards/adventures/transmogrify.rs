//! Played: one Action, then onto the Tavern mat. At the start of a later turn of its owner it may
//! be called: the owner trashes a card from hand and gains to hand a card costing at most one
//! coin more (Dominion-Adventures-Rules p.15).

use crate::card::prelude::*;

pub(crate) struct Transmogrify;

impl Behavior for Transmogrify {
    const ID: CardId = id::TRANSMOGRIFY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::StartOfTurn, live: Live::Tavern, optional: true, fire: call }];
}

fn play(h: Hook<'_, Transmogrify>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.to_tavern(me);
}

fn call(h: Hook<'_, Transmogrify>, f: Fired) {
    h.plan().ask(TrashOne { owner: f.player });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Transmogrify> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Transmogrify>, card: Slot) {
        let cap = h.state().cost_of(card).plus(1);
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(GainUpTo { owner: self.owner, cap });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
    cap: Cost,
}

impl Decide<Transmogrify> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(self.cap)
    }

    fn resume(self, h: Hook<'_, Transmogrify>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Hand);
    }
}

frames!(Transmogrify => enum Frame {
    ask TrashOne(TrashOne),
    ask GainUpTo(GainUpTo),
});
holds!(TrashOne { owner });
holds!(GainUpTo { owner } cards { cap });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 3] = ["Transmogrify", "Throne Room", "Possession"];
    const WINDOW: Asker = Asker::Turn(Phase::Start);

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::with(&PILES, Rules::default(), 17);
        g.arrange(P0, hand, &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g
    }

    /// Plays it, goes to P0's next start-of-turn window and gives P0 `hand`.
    fn at_window(hand: &[CardId]) -> Game {
        let mut g = ready(&[id::TRANSMOGRIFY]);
        g.play(id::TRANSMOGRIFY);
        assert_eq!((g.actions(), g.count(Loc::Tavern(P0), id::TRANSMOGRIFY)), (1, 1));
        g.next_turn();
        g.next_turn();
        assert_eq!((g.turn().0, g.asks().map(|a| a.1)), (P0, Some(WINDOW)));
        g.arrange(P0, hand, &[id::COPPER; 10], &[], &[]);
        g
    }

    /// Dominion-Adventures-Rules p.15: an Estate (2) becomes a card of at most 3, into the hand.
    #[test]
    fn trashes_one_and_gains_to_hand_one_coin_more_at_most() {
        let mut g = at_window(&[id::ESTATE, id::COPPER]);
        let trashed = g.count(Loc::Trash, id::ESTATE);
        g.step(card(id::TRANSMOGRIFY));
        g.step(card(id::ESTATE));
        assert!(g.legal().contains(&card(id::SILVER)) && g.legal().contains(&card(id::ESTATE)));
        assert!(!g.legal().contains(&card(id::DUCHY)) && !g.legal().contains(&Choice::Stop));
        g.step(card(id::SILVER));
        assert_eq!((g.count(Loc::Hand(P0), id::SILVER), g.count(Loc::Trash, id::ESTATE) - trashed), (1, 1));
        assert_eq!(g.count(Loc::InPlay(P0), id::TRANSMOGRIFY), 1);
    }

    /// The limit is a cost: its Debt and its Potion count, not the coins alone (Dominion-Alchemy-Rules
    /// p.2; Dominion-Empires-Rules p.4).
    #[test]
    fn debt_and_potion_are_part_of_the_limit() {
        for (trashed, possession) in [(id::COPPER, false), (id::POSSESSION, true)] {
            // Every choice is asked, so that the trash is not taken for a gain of the same card.
            let rules = Rules { auto_single: false };
            let mut g = Game::with(&["Transmogrify", "Possession", "Overlord"], rules, 17);
            g.to_mat(P0, id::TRANSMOGRIFY);
            g.arrange(P0, &[], &[id::COPPER; 10], &[], &[]);
            g.action_phase();
            g.next_turn();
            g.next_turn();
            g.arrange(P0, &[trashed], &[id::COPPER; 10], &[], &[]);
            g.step(card(id::TRANSMOGRIFY));
            g.step(card(trashed));
            let offers = [id::POSSESSION, id::OVERLORD].map(|c| g.legal().contains(&card(c)));
            assert_eq!(offers, [possession, false], "after {}", trashed.name());
        }
    }

    /// With an empty hand it can be called and does nothing (Q-0023).
    #[test]
    fn called_with_an_empty_hand() {
        let mut g = at_window(&[]);
        g.step(card(id::TRANSMOGRIFY));
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::InPlay(P0), id::TRANSMOGRIFY)), (0, 1));
    }

    /// With no card that may be gained, only the trash happens.
    #[test]
    fn with_no_card_to_gain() {
        let mut g = at_window(&[id::COPPER]);
        let left = g.count(Loc::Supply, id::COPPER);
        g.drain(id::COPPER, left);
        g.drain(id::CURSE, 10);
        let owned = g.s.owned(P0);
        g.step(card(id::TRANSMOGRIFY));
        assert_eq!(g.s.owned(P0), owned - 1, "trashed, and nothing gained");
    }

    /// Under Throne Room two Actions and one move to the mat.
    #[test]
    fn under_throne_room_moves_once() {
        let mut g = ready(&[id::THRONE_ROOM, id::TRANSMOGRIFY]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::TRANSMOGRIFY));
        assert_eq!((g.actions(), g.count(Loc::Tavern(P0), id::TRANSMOGRIFY)), (2, 1));
    }

    /// In a possessed turn the trashed card comes back, and the gained card goes to the
    /// possessor's discard pile and not to a hand (Dominion-Alchemy-Rules p.5).
    #[test]
    fn under_possession() {
        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.to_mat(P1, id::TRANSMOGRIFY);
        g.next_turn();
        assert_eq!((g.turn().1, g.actor()), (TurnKind::Possessed, Some(P0)));
        g.arrange(P1, &[id::ESTATE], &[id::COPPER; 10], &[], &[]);
        let before = g.count(Loc::Trash, id::ESTATE);
        g.step(card(id::TRANSMOGRIFY));
        g.step(card(id::SILVER));
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.size(Loc::Hand(P1))), (1, 0));
        g.next_turn();
        assert_eq!(g.count(Loc::Trash, id::ESTATE), before);
    }

    /// The cards kept are the owner's to know.
    #[test]
    fn the_other_player_does_not_learn_the_hand() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.to_mat(P0, id::TRANSMOGRIFY);
            g.arrange(P0, &[], &[], &[], &[]);
            g.arrange(P0, &[id::COPPER], &[id::ESTATE, x, id::COPPER, id::COPPER, id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 2, playing(&[id::TRANSMOGRIFY, id::ESTATE]));
    }

    /// A Transmogrify played where it lies, under Band of Misfits or the Estate token, gives its
    /// Action and nothing goes to the mat (Dominion-Rules-DarkAges p.5;
    /// Dominion-Adventures-Rules p.17). The played one leaves play, so a Royal Carriage is offered
    /// no call (p.14).
    #[test]
    fn played_where_it_lies_it_stays_off_the_mat() {
        let mut lies = Game::new(&["Transmogrify", "Band of Misfits"]);
        lies.arrange(P0, &[id::BAND_OF_MISFITS], &[id::COPPER; 5], &[], &[]);
        lies.action_phase();
        lies.play(id::BAND_OF_MISFITS);
        let mut heir = Game::inheriting(id::TRANSMOGRIFY, &[id::ESTATE], &[id::COPPER; 5]);
        heir.play(id::ESTATE);
        for g in [lies, heir] {
            assert_eq!((g.actions(), g.count(Loc::Tavern(P0), id::TRANSMOGRIFY)), (1, 0));
        }

        let mut g = Game::with_carriage("Transmogrify", &[id::TRANSMOGRIFY, id::COPPER], &[]);
        g.play(id::TRANSMOGRIFY);
        assert_eq!(g.count(Loc::Tavern(P0), id::ROYAL_CARRIAGE), 1);
        assert_ne!(g.asks().map(|a| a.2), Some(1));
    }
}
