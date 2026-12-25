//! Two coins; each other player with five cards in hand or more keeps one hidden and shows the rest,
//! and the player of the Archer picks one of those, which they discard
//! (`docs/rules/cards/allies.md`, Archer).

use crate::card::prelude::*;

pub(crate) struct Archer;

impl Behavior for Archer {
    const ID: CardId = id::ARCHER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Archer>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Archer> for Hit {
    fn hit(self, h: Hook<'_, Archer>, attacker: Me, victim: Player) {
        if h.hand_size(victim) >= 5 {
            h.plan().ask(Hide { attacker: attacker.owner(), victim });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hide {
    attacker: Player,
    victim: Player,
}

impl Decide<Archer> for Hide {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.victim
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.victim)
    }

    fn resume(self, h: Hook<'_, Archer>, card: Slot) {
        let s = h.state();
        let known = s.known_in_hand(self.victim, card) == s.count(Loc::Hand(self.victim), card);
        let mut p = h.plan();
        p.reveal_rest(self.victim, card);
        p.ask(Pick { attacker: self.attacker, victim: self.victim, hidden: known.then_some(card) });
    }
}

/// The attacker picks out of the cards shown, which are the ones they know in that hand less the
/// hidden one, when they know that one too. `hidden` names it only then, so the pause holds nothing
/// that the attacker does not know.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Pick {
    attacker: Player,
    victim: Player,
    hidden: Option<Slot>,
}

impl Decide<Archer> for Pick {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.attacker
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.victim)
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.known_in_hand(self.victim, card) > u8::from(self.hidden == Some(card))
    }

    fn resume(self, h: Hook<'_, Archer>, card: Slot) {
        h.plan().discard(self.victim, card, Loc::Hand(self.victim));
    }
}

frames!(Archer => enum Frame {
    then Each(EachOther<Hit>),
    ask Hide(Hide),
    ask Pick(Pick),
});
holds!(Hit {});
holds!(Hide { attacker, victim });
holds!(Pick { attacker, victim } cards { hidden });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::view::{Entry, Verb};

    const A: CardId = id::ARCHER;
    const HAND: [CardId; 5] = [id::COPPER, id::COPPER, id::ESTATE, id::GOLD, id::SILVER];

    /// P1 holds `theirs`; P0 has played an Archer, for `known` cards of which P1 showed the hand before.
    fn shot(piles: &[&str], theirs: &[CardId], known: bool) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, &[A, A], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, theirs, &[id::COPPER; 5], &[], &[]);
        if known {
            g.run_steps(&[crate::turn::Step::RevealHand { player: P1 }]);
        }
        g.action_phase();
        g.set_actions(2);
        g.play(A);
        g
    }

    /// Allies-2023 p.6: the victim hides one, the rest is shown, the attacker picks the discard.
    #[test]
    fn the_victim_hides_one_and_the_attacker_picks_of_the_rest() {
        let mut g = shot(&["Battle Plan"], &HAND, false);
        assert_eq!((g.coins(), g.asks()), (2, Some((P1, Asker::Card(A), 1))));
        g.accepted(&[id::COPPER, id::ESTATE, id::GOLD, id::SILVER].map(card));
        let log = g.log_of_choice(card(id::GOLD), P0);
        let rest = vec![id::COPPER, id::COPPER, id::SILVER, id::ESTATE];
        let shown = |e: &Entry| {
            matches!(e, Entry::Moved { player: P1, verb: Verb::RevealRest, count: 4, cards, .. }
            if { let (mut a, mut b) = (cards.clone(), rest.clone()); a.sort(); b.sort(); a == b })
        };
        assert!(log.len() == 1 && shown(&log[0]), "{log:?}");
        g.step(card(id::GOLD));
        assert_eq!(g.asks(), Some((P0, Asker::Card(A), 2)));
        g.accepted(&[id::COPPER, id::ESTATE, id::SILVER].map(card));
        g.refused(card(id::GOLD));
        g.step(card(id::SILVER));
        let hand = Loc::Hand(P1);
        assert_eq!((g.size(hand), g.count(Loc::Discard(P1), id::SILVER), g.known(P0, hand)), (4, 1, 3));
        assert_eq!((g.seen(P0, hand, id::COPPER), g.seen(P0, hand, id::GOLD)), (2, 0));
    }

    /// Two worlds that differ in the hidden card look the same to the attacker, before and after the
    /// pick, and offer the same cards; the victim's log names it in neither.
    #[test]
    fn the_attacker_cannot_tell_which_card_stays_hidden() {
        for hidden in [[id::GOLD, id::PROVINCE], [id::COPPER, id::GOLD]] {
            let mut worlds = hidden.map(|h| {
                let mut g = shot(&["Battle Plan"], &[id::COPPER, id::COPPER, id::ESTATE, id::SILVER, h], false);
                let log = g.log_of_choice(card(h), P0);
                g.step(card(h));
                (g, log)
            });
            assert_eq!(worlds[0].1, worlds[1].1);
            assert_eq!(worlds[0].0.legal(), worlds[1].0.legal());
            for _ in 0..2 {
                let [a, b] = [0, 1].map(|i| {
                    let g = &worlds[i].0;
                    (g.seen(P0, Loc::Hand(P1), id::COPPER), g.known(P0, Loc::Hand(P1)), g.asks())
                });
                assert_eq!(a, b);
                worlds.iter_mut().filter(|w| w.0.asks() == Some((P0, Asker::Card(A), 2))).for_each(|w| {
                    w.0.step(card(id::ESTATE));
                });
            }
        }
    }

    /// A card the attacker had seen before is still hidden from the pick, not from what they know.
    #[test]
    fn a_hidden_card_known_before_cannot_be_picked() {
        let mut g = shot(&["Battle Plan"], &HAND, true);
        g.step(card(id::GOLD));
        g.accepted(&[id::COPPER, id::ESTATE, id::SILVER].map(card));
        g.step(card(id::ESTATE));
        assert_eq!((g.seen(P0, Loc::Hand(P1), id::GOLD), g.known(P0, Loc::Hand(P1))), (1, 4));
        let mut two = shot(&["Battle Plan"], &HAND, true);
        two.step(card(id::COPPER));
        two.accepted(&[id::COPPER, id::ESTATE, id::GOLD, id::SILVER].map(card));
    }

    /// Four cards are left alone, so a second Archer does nothing; a Moat keeps the hand hidden.
    #[test]
    fn a_hand_of_four_or_a_moat_is_left_alone() {
        let mut g = shot(&["Battle Plan"], &HAND, false);
        g.step(card(id::GOLD));
        g.step(card(id::SILVER));
        g.play(A);
        assert_eq!((g.asks(), g.coins()), (Some((P0, Asker::Turn(Phase::Buy), 0)), 4));
        let mut g = shot(&["Battle Plan", "Moat"], &[id::MOAT, id::COPPER, id::COPPER, id::COPPER, id::GOLD], false);
        g.step(card(id::MOAT));
        g.close(id::MOAT);
        assert_eq!((g.size(Loc::Hand(P1)), g.seen(P0, Loc::Hand(P1), id::GOLD)), (5, 0));
    }

    /// The discarded card is one in the hand of a player who answers it: Tunnel brings its Gold.
    #[test]
    fn a_tunnel_answers_the_discard() {
        let mut g =
            shot(&["Battle Plan", "Tunnel"], &[id::TUNNEL, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE], false);
        g.step(card(id::ESTATE));
        g.step(card(id::TUNNEL));
        assert_eq!(g.actor(), Some(P1));
        g.step(card(id::TUNNEL));
        assert_eq!(g.count(Loc::Discard(P1), id::GOLD), 1);
    }

    /// Possessed, the player of the Archer is the one whose turn it is, and the possessor, whose hand
    /// is shown, picks for both.
    #[test]
    fn a_possessor_picks_for_the_attacker() {
        let mut g = Game::new(&["Battle Plan", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[A], &[id::COPPER; 6], &[], &[]);
        g.arrange(P0, &HAND, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(A);
        assert_eq!((g.actor(), g.asks().map(|a| a.2)), (Some(P0), Some(1)));
        g.step(card(id::GOLD));
        assert_eq!((g.actor(), g.known(P1, Loc::Hand(P0))), (Some(P0), 4));
        g.step(card(id::ESTATE));
        assert_eq!(g.count(Loc::Discard(P0), id::ESTATE), 1);
    }
}
