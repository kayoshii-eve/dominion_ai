//! The player gains a Silver onto the deck. Every other player who holds a Victory card shows
//! one and puts it on top of their deck; one who holds none shows the whole hand. With only one
//! deck card, the put-back card becomes the whole deck (Dominion2nd p.12).

use crate::card::prelude::*;

pub(crate) struct Bureaucrat;

impl Behavior for Bureaucrat {
    const ID: CardId = id::BUREAUCRAT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Bureaucrat>, me: Me) {
    let silver = h.state().slot_of(id::SILVER);
    let mut p = h.plan();
    if let Some(silver) = silver {
        p.gain(me.owner(), silver, GainTo::DeckTop);
    }
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Bureaucrat> for Hit {
    fn hit(self, h: Hook<'_, Bureaucrat>, attacker: Me, victim: Player) {
        let s = h.state();
        let holds_victory = s.any(Loc::Hand(victim), &|c| s.types_of(c, Whose::Player(victim)).has(Types::VICTORY));
        let mut p = h.plan();
        if holds_victory {
            p.ask(PutBack { victim });
        } else {
            p.reveal_hand(victim);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PutBack {
    victim: Player,
}

impl Decide<Bureaucrat> for PutBack {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.victim
    }

    fn among(&self, s: &State) -> Among {
        Among::hand(self.victim)
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card, Whose::Player(self.victim)).has(Types::VICTORY)
    }

    /// Shown on the way, so the deck position it lands on is seen by both players.
    fn resume(self, h: Hook<'_, Bureaucrat>, card: Slot) {
        h.plan().reveal_topdeck(self.victim, card);
    }
}

frames!(Bureaucrat => enum Frame {
    then Each(EachOther<Hit>),
    ask PutBack(PutBack),
});
