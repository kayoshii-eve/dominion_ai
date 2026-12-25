//! Three coins and a Buy; each other player discards down to four cards (DomPlunder p.10). An Attack
//! played as a Treasure: Moat and Shield answer it.

use crate::card::prelude::*;

pub(crate) struct Sword;

impl Behavior for Sword {
    const ID: CardId = id::SWORD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, Sword>, me: Me) {
    let mut p = h.plan();
    p.add_coins(3);
    p.add_buys(1);
    p.attack_others(me, Hit);
}

/// Per victim: a hand above four cards is cut back to four by discarding.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Sword> for Hit {
    fn hit(self, h: Hook<'_, Sword>, _attacker: Me, victim: Player) {
        let n = h.hand_size(victim);
        if n > 4 {
            let excess = (n - 4).min(u8::MAX as u16) as u8;
            h.plan().pick(DiscardDown { victim, excess });
        }
    }
}

/// The victim picks the cards to discard: one kind per decision, then the engine hands the
/// whole set over once. They go together: the number and the top card are public, the rest
/// hidden (assumption, Q-0009).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardDown {
    victim: Player,
    excess: u8,
}

impl Selects<Sword> for DiscardDown {
    fn subject(&self) -> Player {
        self.victim
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.victim), min: self.excess, max: self.excess }
    }

    fn take(self, h: Hook<'_, Sword>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Sword => enum Frame {
    then Each(EachOther<Hit>),
    pick Discard(DiscardDown),
});
holds!(Hit {});
holds!(DiscardDown { victim, excess });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const C: CardId = id::COPPER;

    /// DomPlunder p.10: three coins, a Buy, and the other player keeps four cards.
    #[test]
    fn the_other_player_keeps_four() {
        for (n, discarded) in [(6, 2), (4, 0)] {
            let mut g = Game::loots(&[], &[]);
            g.arrange(P0, &[id::SWORD], &[C; 6], &[], &[]);
            g.arrange(P1, &vec![C; n], &[C; 6], &[], &[]);
            g.action_phase();
            g.until(P0, Phase::Treasure);
            g.play(id::SWORD);
            assert_eq!((g.coins(), g.buys()), (3, 2));
            for _ in 0..4 {
                if g.actor() == Some(P1) {
                    let c = g.legal()[0];
                    g.step(c);
                }
            }
            assert_eq!((g.size(Loc::Hand(P1)), g.size(Loc::Discard(P1))), (4, discarded));
        }
    }
}
