//! An Action; then two coins, or the hand is discarded for four new cards and every other
//! player with five or more cards does the same.

use crate::card::prelude::*;

pub(crate) struct Minion;

impl Behavior for Minion {
    const ID: CardId = id::MINION;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Minion>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.ask(Choose { me });
}

modes!(
    pub(crate) enum MinionMode {
        Coins,
        Cycle,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<Minion> for Choose {
    type Answer = MinionMode;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Minion>, mode: MinionMode) {
        let owner = self.me.owner();
        let held = h.hand_size(owner);
        let mut p = h.plan();
        match mode {
            MinionMode::Coins => {
                p.add_coins(2);
            }
            MinionMode::Cycle if held > 0 => p.pick(DiscardOwn { me: self.me }),
            MinionMode::Cycle => {
                p.draw(owner, 4);
                p.attack_others(self.me, Hit);
            }
        }
    }
}

/// The user's whole hand, at once; the attack follows the user's own four cards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardOwn {
    me: Me,
}

impl Selects<Minion> for DiscardOwn {
    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn set(&self, s: &State) -> SetSpec {
        whole_hand(s, self.me.owner())
    }

    fn take(self, h: Hook<'_, Minion>, sel: Selection) -> Spent {
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        p.draw(self.me.owner(), 4);
        p.attack_others(self.me, Hit);
        spent
    }
}

fn whole_hand(s: &State, p: Player) -> SetSpec {
    let n = s.size(Loc::Hand(p)).min(u8::MAX as u16) as u8;
    SetSpec { from: Loc::Hand(p), min: n, max: n }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Minion> for Hit {
    fn hit(self, h: Hook<'_, Minion>, _attacker: Me, victim: Player) {
        if h.hand_size(victim) >= 5 {
            h.plan().pick(DiscardTheirs { victim });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardTheirs {
    victim: Player,
}

impl Selects<Minion> for DiscardTheirs {
    fn subject(&self) -> Player {
        self.victim
    }

    fn set(&self, s: &State) -> SetSpec {
        whole_hand(s, self.victim)
    }

    fn take(self, h: Hook<'_, Minion>, sel: Selection) -> Spent {
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        p.draw(self.victim, 4);
        spent
    }
}

frames!(Minion => enum Frame {
    ask Choose(Choose),
    pick DiscardOwn(DiscardOwn),
    then Each(EachOther<Hit>),
    pick DiscardTheirs(DiscardTheirs),
});
holds!(Choose { me });
holds!(DiscardOwn { me });
holds!(Hit {});
holds!(DiscardTheirs { victim });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn chosen(mode: u8, theirs: &[CardId]) -> Game {
        let mut g = Game::new(&["Minion", "Moat"]);
        g.arrange(P0, &[id::MINION, id::ESTATE], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, theirs, &[id::SILVER; 8], &[], &[]);
        g.action_phase();
        g.play(id::MINION);
        if g.legal().contains(&Choice::Stop) {
            g.step(Choice::Stop);
        }
        g.step(Choice::Mode(mode));
        g
    }

    /// Two coins leave both hands; the other choice cycles a hand of five, not one of four.
    #[test]
    fn coins_or_new_hands() {
        let g = chosen(0, &[id::ESTATE; 5]);
        assert_eq!((g.coins(), g.actions(), g.size(Loc::Hand(P1))), (2, 1, 5));

        let g = chosen(1, &[id::ESTATE; 5]);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Hand(P1)), g.count(Loc::Hand(P1), id::SILVER)), (4, 4, 4));
        assert_eq!(g.count(Loc::Discard(P1), id::ESTATE), 5);

        let g = chosen(1, &[id::ESTATE; 4]);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P1), id::ESTATE)), (4, 4));
    }

    /// A Moat shown keeps the hand; the user's own hand is cycled all the same.
    #[test]
    fn a_moat_keeps_the_hand() {
        let mut g = Game::new(&["Minion", "Moat"]);
        g.arrange(P0, &[id::MINION, id::ESTATE], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[id::MOAT, id::ESTATE, id::ESTATE, id::ESTATE, id::ESTATE], &[id::SILVER; 8], &[], &[]);
        g.action_phase();
        g.play(id::MINION);
        g.step(card(id::MOAT));
        if g.legal().contains(&Choice::Stop) {
            g.step(Choice::Stop);
        }
        g.step(Choice::Mode(1));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Hand(P1))), (4, 5));
    }

    /// Under Throne Room the hands are cycled twice; an empty hand still draws four.
    #[test]
    fn under_throne_room() {
        let mut g = Game::new(&["Minion", "Throne Room"]);
        g.ask_everything();
        g.arrange(P0, &[id::THRONE_ROOM, id::MINION], &[id::COPPER; 8], &[], &[]);
        g.arrange(P1, &[], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::MINION));
        g.step(Choice::Mode(1));
        assert_eq!(g.size(Loc::Hand(P0)), 4);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.actions(), g.size(Loc::Hand(P0))), (2, 2, 4));
    }
}
