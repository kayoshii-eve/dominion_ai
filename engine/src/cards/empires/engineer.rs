//! A card costing up to four is gained; then it may be trashed to gain a second. The second
//! follows only a trash that happened: not at the second play of a copy already trashed, nor one
//! back on its pile (`docs/rules/cards/empires.md`, Engineer).

use crate::card::prelude::*;

pub(crate) struct Engineer;

impl Behavior for Engineer {
    const ID: CardId = id::ENGINEER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Engineer>, me: Me) {
    let mut p = h.plan();
    p.ask(GainUpTo { owner: me.owner() });
    p.ask(Choose { me });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpTo {
    owner: Player,
}

impl Decide<Engineer> for GainUpTo {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(Cost::coins(4))
    }

    fn resume(self, h: Hook<'_, Engineer>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

modes!(
    pub(crate) enum Fate {
        Keep,
        Trash,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<Engineer> for Choose {
    type Answer = Fate;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: Fate) -> bool {
        a == Fate::Keep || s.still_in_play(self.me)
    }

    fn resume(self, h: Hook<'_, Engineer>, a: Fate) {
        if a == Fate::Trash {
            h.plan().trash_this(self.me).after(Trashed { owner: self.me.owner() });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trashed {
    owner: Player,
}

impl After<Engineer> for Trashed {
    fn resume(self, h: Hook<'_, Engineer>, did: Outcome) {
        if did.moved > 0 {
            h.plan().ask(GainUpTo { owner: self.owner });
        }
    }
}

frames!(Engineer => enum Frame {
    ask GainUpTo(GainUpTo),
    ask Choose(Choose),
    after Trashed(Trashed),
});
holds!(GainUpTo { owner });
holds!(Choose { me });
holds!(Trashed { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const PILES: [&str; 2] = ["Engineer", "Throne Room"];
    const KEEP: Choice = Choice::Mode(0);
    const TRASH: Choice = Choice::Mode(1);

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g
    }

    fn silvers(g: &Game, p: Player) -> u8 {
        g.count(Loc::Discard(p), id::SILVER)
    }

    /// EM p.9: a card up to four, which must be taken; after the trash a second one.
    #[test]
    fn a_second_card_follows_the_trash() {
        let mut g = ready(&[id::ENGINEER]);
        g.play(id::ENGINEER);
        let legal = g.legal();
        assert_eq!((legal.contains(&card(id::DUCHY)), legal.contains(&Choice::Stop)), (false, false));
        g.step(card(id::SILVER));
        assert_eq!(g.legal(), [KEEP, TRASH]);
        g.step(TRASH);
        g.step(card(id::SILVER));
        assert_eq!((silvers(&g, P0), g.count(Loc::Trash, id::ENGINEER)), (2, 1));

        let mut g = ready(&[id::ENGINEER]);
        g.play(id::ENGINEER);
        g.step(card(id::SILVER));
        g.step(KEEP);
        assert_eq!((silvers(&g, P0), g.count(Loc::InPlay(P0), id::ENGINEER)), (1, 1));
    }

    #[test]
    fn with_no_card_to_gain_it_may_still_be_trashed() {
        let mut g = ready(&[id::ENGINEER]);
        for c in [id::COPPER, id::SILVER, id::ESTATE, id::CURSE, id::THRONE_ROOM] {
            g.drain(c, g.count(Loc::Supply, c));
        }
        g.play(id::ENGINEER);
        assert_eq!(g.legal(), [KEEP, TRASH]);
        g.step(TRASH);
        assert_eq!((g.size(Loc::Discard(P0)), g.count(Loc::Trash, id::ENGINEER)), (0, 1));
    }

    /// Played twice: trashed at the first, the second play only gains; kept and then trashed,
    /// three cards come.
    #[test]
    fn played_twice_it_gains_two_or_three() {
        for (first, gains) in [(TRASH, 3), (KEEP, 3)] {
            let mut g = ready(&[id::THRONE_ROOM, id::ENGINEER]);
            g.play(id::THRONE_ROOM);
            g.step(card(id::ENGINEER));
            g.step(card(id::SILVER));
            g.step(first);
            if first == TRASH {
                g.step(card(id::SILVER));
                g.step(card(id::SILVER));
            } else {
                g.step(card(id::SILVER));
                g.step(TRASH);
                g.step(card(id::SILVER));
            }
            assert_eq!(silvers(&g, P0), gains, "{first:?}");
            assert_ne!(g.asks().map(|a| a.1), Some(Asker::Card(id::ENGINEER)));
        }
        let mut g = hosted(Host::Carriage, id::ENGINEER, &[], &[]);
        g.step(card(id::SILVER));
        g.step(KEEP);
        Host::Carriage.again(&mut g);
        g.step(card(id::SILVER));
        g.step(TRASH);
        g.step(card(id::SILVER));
        assert_eq!(silvers(&g, P0), 3);
    }

    /// Way of the Horse sends it back to its pile: the second play of a Throne Room gains once,
    /// and finds nothing to trash.
    #[test]
    fn back_on_its_pile_it_gains_once() {
        let k = Kingdom::from_names(&PILES, &["Way of the Horse"]).expect("runs");
        let mut g = Game::of(k, Default::default(), 17);
        g.arrange(P0, &[id::THRONE_ROOM, id::ENGINEER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(Choice::Stop);
        g.step(card(id::ENGINEER));
        g.step(card(id::WAY_OF_THE_HORSE));
        g.step(Choice::Stop);
        g.step(card(id::SILVER));
        assert_eq!((silvers(&g, P0), g.count(Loc::Trash, id::ENGINEER)), (1, 0));
    }

    /// Possession: the possessor gains both cards, and the trash counts.
    #[test]
    fn in_a_possessed_turn_the_possessor_gains() {
        let mut g = possessed(&["Engineer"], &[id::ENGINEER], &[id::COPPER; 8]);
        g.play(id::ENGINEER);
        g.step(card(id::SILVER));
        g.step(TRASH);
        g.step(card(id::SILVER));
        assert_eq!((silvers(&g, P0), silvers(&g, P1)), (2, 0));
    }
}
