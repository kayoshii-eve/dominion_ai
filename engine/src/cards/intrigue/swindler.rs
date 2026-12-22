//! Two coins; the other player trashes the top card of their deck and gains a card of the same
//! cost that the attacker picks. With no card at that cost nothing is gained.

use crate::card::prelude::*;

pub(crate) struct Swindler;

impl Behavior for Swindler {
    const ID: CardId = id::SWINDLER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Swindler>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Swindler> for Hit {
    fn hit(self, h: Hook<'_, Swindler>, attacker: Me, victim: Player) {
        h.plan().trash_from_deck(victim, 0).after(Trashed { by: attacker.owner(), victim });
    }
}

/// Receives the trashed card; nothing when the victim had no card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trashed {
    by: Player,
    victim: Player,
}

impl After<Swindler> for Trashed {
    fn resume(self, h: Hook<'_, Swindler>, did: Outcome) {
        let Some(card) = did.card.filter(|_| did.moved > 0) else { return };
        let cost = h.state().cost_of(card);
        h.plan().ask(Swap { by: self.by, victim: self.victim, cost });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Swap {
    by: Player,
    victim: Player,
    cost: Cost,
}

impl Decide<Swindler> for Swap {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.by
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card) == self.cost
    }

    fn resume(self, h: Hook<'_, Swindler>, card: Slot) {
        h.plan().gain(self.victim, card, GainTo::Discard);
    }
}

frames!(Swindler => enum Frame {
    then Each(EachOther<Hit>),
    after Trashed(Trashed),
    ask Swap(Swap),
});
holds!(Hit {});
holds!(Trashed { by, victim });
holds!(Swap { by, victim } cards { cost });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn played(top: CardId) -> Game {
        let mut g = Game::new(&["Swindler", "Moat"]);
        g.ask_everything();
        g.arrange(P0, &[id::SWINDLER], &[id::COPPER; 6], &[], &[]);
        g.arrange(P1, &[], &[top, id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::SWINDLER);
        g
    }

    /// A Silver trashed lets the attacker give a Swindler, which costs the same.
    #[test]
    fn the_attacker_picks_a_card_of_the_same_cost() {
        let mut g = played(id::SILVER);
        g.refused(card(id::COPPER));
        g.step(card(id::SWINDLER));
        assert_eq!((g.coins(), g.count(Loc::Trash, id::SILVER), g.count(Loc::Discard(P1), id::SWINDLER)), (2, 1, 1));
    }

    /// No card costs what a Gold does here, so the trash is all; an empty deck gives nothing.
    #[test]
    fn no_pile_of_that_cost_and_no_card() {
        let g = played(id::GOLD);
        assert_eq!((g.count(Loc::Trash, id::GOLD), g.size(Loc::Discard(P1))), (1, 0));

        let mut g = Game::new(&["Swindler"]);

        g.ask_everything();
        g.arrange(P0, &[id::SWINDLER], &[id::COPPER; 6], &[], &[]);
        g.arrange(P1, &[], &[], &[], &[]);
        g.action_phase();
        g.play(id::SWINDLER);
        assert_eq!((g.coins(), g.size(Loc::Discard(P1))), (2, 0));
    }

    /// A cost with a Potion is its own cost: a Silver (3) does not give a Familiar (3 and a
    /// Potion), and a trashed Familiar gives no card of 3 coins alone.
    #[test]
    fn a_potion_is_part_of_the_cost() {
        let top = |c: CardId| {
            let mut g = Game::new(&["Swindler", "Familiar"]);
            g.ask_everything();
            g.arrange(P0, &[id::SWINDLER], &[id::COPPER; 6], &[], &[]);
            g.arrange(P1, &[], &[c, id::COPPER], &[], &[]);
            g.action_phase();
            g.play(id::SWINDLER);
            g
        };
        let g = top(id::SILVER);
        g.refused(card(id::FAMILIAR));
        let g = top(id::FAMILIAR);
        g.refused(card(id::SILVER));
        assert!(g.legal().contains(&card(id::FAMILIAR)));
    }
}
