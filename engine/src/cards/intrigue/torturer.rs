//! Three cards; the other player chooses to discard two cards or to gain a Curse to hand,
//! whether or not it can be done.

use crate::card::prelude::*;

pub(crate) struct Torturer;

impl Behavior for Torturer {
    const ID: CardId = id::TORTURER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Torturer>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 3);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Torturer> for Hit {
    fn hit(self, h: Hook<'_, Torturer>, _attacker: Me, victim: Player) {
        h.plan().ask(Choose { victim });
    }
}

modes!(
    pub(crate) enum TorturerMode {
        Discard,
        Curse,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    victim: Player,
}

impl Decide<Torturer> for Choose {
    type Answer = TorturerMode;

    fn subject(&self) -> Player {
        self.victim
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Torturer>, mode: TorturerMode) {
        let held = h.hand_size(self.victim);
        let curse = h.state().slot_of(id::CURSE);
        let mut p = h.plan();
        match (mode, curse) {
            (TorturerMode::Discard, _) if held > 0 => p.pick(DiscardTwo { victim: self.victim }),
            (TorturerMode::Curse, Some(curse)) => {
                p.gain(self.victim, curse, GainTo::Hand);
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardTwo {
    victim: Player,
}

impl Selects<Torturer> for DiscardTwo {
    fn subject(&self) -> Player {
        self.victim
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.victim)).min(2) as u8;
        SetSpec { from: Loc::Hand(self.victim), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Torturer>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Torturer => enum Frame {
    then Each(EachOther<Hit>),
    ask Choose(Choose),
    pick DiscardTwo(DiscardTwo),
});
holds!(Hit {});
holds!(Choose { victim });
holds!(DiscardTwo { victim });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn chosen(mode: u8, theirs: &[CardId], curses: u8) -> Game {
        let mut g = Game::new(&["Torturer"]);
        g.ask_everything();
        g.drain(id::CURSE, 10 - curses);
        g.arrange(P0, &[id::TORTURER], &[id::COPPER; 6], &[], &[]);
        g.arrange(P1, theirs, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::TORTURER);
        g.step(Choice::Mode(mode));
        g
    }

    /// Two discards, or a Curse to hand.
    #[test]
    fn the_victim_chooses() {
        let mut g = chosen(0, &[id::ESTATE, id::DUCHY, id::GOLD], 10);
        g.step(card(id::ESTATE));
        g.step(card(id::DUCHY));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Hand(P1)), g.size(Loc::Discard(P1))), (3, 1, 2));

        let g = chosen(1, &[id::ESTATE], 10);
        assert_eq!(g.count(Loc::Hand(P1), id::CURSE), 1);
    }

    /// What cannot be done may be chosen: an empty Curse pile, a hand of one or none.
    #[test]
    fn what_cannot_be_done_may_be_chosen() {
        let g = chosen(1, &[id::ESTATE], 0);
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Hand(P1), id::CURSE)), (1, 0));
        let mut g = chosen(0, &[id::ESTATE], 10);
        g.step(card(id::ESTATE));
        assert_eq!(g.size(Loc::Hand(P1)), 0);
        let g = chosen(0, &[], 10);
        assert_eq!(g.size(Loc::Discard(P1)), 0);
    }

    /// With two cards or more, one discard is not enough.
    #[test]
    fn the_second_discard_is_required() {
        let mut g = chosen(0, &[id::ESTATE, id::DUCHY, id::GOLD], 10);
        g.step(card(id::ESTATE));
        g.refused(Choice::Stop);
    }
}
