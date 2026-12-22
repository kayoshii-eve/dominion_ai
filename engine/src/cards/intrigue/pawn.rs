//! Two different of a card, an Action, a Buy and a coin: both chosen first, then followed in
//! the order listed.

use crate::card::prelude::*;

pub(crate) struct Pawn;

impl Behavior for Pawn {
    const ID: CardId = id::PAWN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Pawn>, me: Me) {
    h.plan().ask(First { owner: me.owner() });
}

modes!(
    pub(crate) enum PawnMode {
        Card,
        Action,
        Buy,
        Coin,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct First {
    owner: Player,
}

impl Decide<Pawn> for First {
    type Answer = PawnMode;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Pawn>, first: PawnMode) {
        h.plan().ask(Second { owner: self.owner, first });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Second {
    owner: Player,
    first: PawnMode,
}

impl Decide<Pawn> for Second {
    type Answer = PawnMode;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, _s: &State, mode: PawnMode) -> bool {
        mode != self.first
    }

    fn resume(self, h: Hook<'_, Pawn>, second: PawnMode) {
        let chosen = |m| m == self.first || m == second;
        let mut p = h.plan();
        if chosen(PawnMode::Card) {
            p.draw(self.owner, 1);
        }
        if chosen(PawnMode::Action) {
            p.add_actions(1);
        }
        if chosen(PawnMode::Buy) {
            p.add_buys(1);
        }
        if chosen(PawnMode::Coin) {
            p.add_coins(1);
        }
    }
}

frames!(Pawn => enum Frame {
    ask First(First),
    ask Second(Second),
});
holds!(First { owner });
holds!(Second { owner } cards { first });

#[cfg(test)]
mod tests {
    use crate::Rules;
    use crate::selfcheck::kit::*;

    /// Two different ones: the first chosen is not offered again.
    #[test]
    fn two_different_choices() {
        let mut g = Game::new(&["Pawn"]);
        g.arrange(P0, &[id::PAWN], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::PAWN);
        g.step(Choice::Mode(3));
        g.refused(Choice::Mode(3));
        assert_eq!(g.coins(), 0);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.size(Loc::Hand(P0)), g.actions(), g.buys()), (1, 1, 0, 1));
    }

    /// Used where it lies (Band of Misfits), twice (Throne Room, chosen anew each time) and by
    /// the Way of the Mouse.
    #[test]
    fn where_it_lies_twice_and_by_the_way() {
        let mut g = Game::new(&["Pawn", "Band of Misfits", "Throne Room"]);
        g.ask_everything();
        g.arrange(P0, &[id::BAND_OF_MISFITS], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::PAWN));
        g.step(Choice::Mode(2));
        g.step(Choice::Mode(3));
        assert_eq!((g.buys(), g.coins()), (2, 1));

        let mut g = Game::new(&["Pawn", "Throne Room"]);
        g.ask_everything();
        g.arrange(P0, &[id::THRONE_ROOM, id::PAWN], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::PAWN));
        for m in [2, 3, 1, 3] {
            g.step(Choice::Mode(m));
        }
        assert_eq!((g.buys(), g.coins(), g.actions()), (2, 2, 1));

        let mut g = Game::mouse(&["Village"], "Pawn", Rules { auto_single: false }, 17);
        g.arrange(P0, &[id::VILLAGE], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        g.step(Choice::Mode(1));
        g.step(Choice::Mode(2));
        assert_eq!((g.actions(), g.buys()), (1, 2));
    }
}
