//! A card, an Action and a coin; for the rest of the turn, each time its player gains an Attack, each
//! other player discards down to three cards (`docs/rules/cards/allies.md`, Skirmisher).

use crate::card::prelude::*;

pub(crate) struct Skirmisher;

impl Behavior for Skirmisher {
    const ID: CardId = id::SKIRMISHER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Whether it affects a player is settled as it is played (Allies-2023 p.6), so each victim has a
/// registration.
fn play(h: Hook<'_, Skirmisher>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_coins(1);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Skirmisher> for Hit {
    fn hit(self, h: Hook<'_, Skirmisher>, attacker: Me, _victim: Player) {
        h.plan().each_time(attacker.owner(), When::Gain, AttackGained);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct AttackGained;

impl Later<Skirmisher> for AttackGained {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.moved.is_some_and(|card| s.types_of(card).has(Types::ATTACK))
    }

    fn resume(self, h: Hook<'_, Skirmisher>, f: Fired) {
        let victim = f.player.other();
        let n = h.hand_size(victim);
        if n > 3 {
            let excess = (n - 3).min(u8::MAX.into()) as u8;
            h.plan().pick(DiscardDown { victim, excess });
        }
    }
}

/// Discarded together, as for Militia (Q-0009).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardDown {
    victim: Player,
    excess: u8,
}

impl Selects<Skirmisher> for DiscardDown {
    fn subject(&self) -> Player {
        self.victim
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.victim), min: self.excess, max: self.excess }
    }

    fn take(self, h: Hook<'_, Skirmisher>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Skirmisher => enum Frame {
    then Each(EachOther<Hit>),
    each AttackGained(AttackGained),
    pick Discard(DiscardDown),
});
holds!(Hit {});
holds!(AttackGained {});
holds!(DiscardDown { victim, excess });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::{GainTo, Step};

    const S: CardId = id::SKIRMISHER;

    fn played(plays: usize, theirs: &[CardId]) -> Game {
        let mut g = Game::new(&["Skirmisher", "Militia", "Moat", "Village"]);
        g.arrange(P0, &[S, S, id::VILLAGE], &[id::COPPER; 6], &[], &[]);
        g.arrange(P1, theirs, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        (0..plays).for_each(|_| g.play(S));
        g
    }

    fn gain(g: &mut Game, p: Player, c: CardId) {
        let step = Step::Gain { player: p, card: g.slot(c), to: GainTo::Discard, own: true, bought: false };
        g.run_steps(&[step]);
    }

    /// Allies-2023 p.6: an Attack gained cuts the other hand to three, another card does not, nor does
    /// the other player's gain; a second Skirmisher finds three cards left.
    #[test]
    fn each_attack_gained_cuts_the_other_hand_to_three() {
        for plays in [1, 2] {
            let mut g = played(plays, &[id::ESTATE, id::ESTATE, id::COPPER, id::GOLD, id::GOLD]);
            assert_eq!((g.actions(), g.coins(), g.size(Loc::Hand(P0))), (1, plays as u16, 3));
            gain(&mut g, P0, id::VILLAGE);
            gain(&mut g, P1, id::MILITIA);
            assert_eq!(g.asks().map(|a| a.1), Some(Asker::Turn(Phase::Action)), "{plays}");
            gain(&mut g, P0, id::MILITIA);
            assert_eq!(g.asks().map(|a| (a.0, a.1)), Some((P1, Asker::Card(S))));
            // The second Estate is then the only card left to pick.
            g.step(card(id::ESTATE));
            assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Discard(P1), id::ESTATE)), (3, 2));
            assert_eq!(g.asks().map(|a| a.1), Some(Asker::Turn(Phase::Action)), "{plays}");
            gain(&mut g, P0, S);
            assert_eq!(g.size(Loc::Hand(P1)), 3);
        }
    }

    /// Over with the turn.
    #[test]
    fn it_ends_with_the_turn() {
        let mut g = played(1, &[id::COPPER; 5]);
        g.next_turn();
        gain(&mut g, P0, id::MILITIA);
        assert_eq!((g.size(Loc::Hand(P1)), g.pending()), (5, 0));
    }

    /// The same page: a Moat shown at the play protects for the turn, and at a gain it is too late.
    #[test]
    fn a_moat_answers_the_play_and_not_the_gain() {
        for shown in [true, false] {
            let mut g = played(1, &[id::MOAT, id::COPPER, id::COPPER, id::COPPER, id::COPPER]);
            g.step(if shown { card(id::MOAT) } else { Choice::Stop });
            g.close(id::MOAT);
            gain(&mut g, P0, id::MILITIA);
            let asked = g.asks().map(|a| a.1);
            assert_eq!(asked == Some(Asker::Card(S)), !shown, "{asked:?}");
        }
    }
}
