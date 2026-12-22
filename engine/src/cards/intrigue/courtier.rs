//! A card of the hand is revealed; for each of its types one different choice of an Action, a
//! Buy, three coins and a Gold, all chosen first and then followed in the order listed.

use crate::card::prelude::*;

pub(crate) struct Courtier;

impl Behavior for Courtier {
    const ID: CardId = id::COURTIER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Courtier>, me: Me) {
    h.plan().ask(Show { owner: me.owner() });
}

/// Required while the hand holds a card; the card stays in hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Show {
    owner: Player,
}

impl Decide<Courtier> for Show {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Courtier>, card: Slot) {
        let types = h.state().types_of(card).0.count_ones();
        let left = types.min(<CourtierMode as crate::decision::Modes>::ALL.len() as u32) as u8;
        let mut p = h.plan();
        p.reveal(self.owner, card);
        p.ask(Choose { owner: self.owner, taken: 0, left });
    }
}

modes!(
    pub(crate) enum CourtierMode {
        Action,
        Buy,
        Coins,
        Gold,
    }
);

/// `taken`: a bit for each mode chosen so far; `left`: the choices still to make.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
    taken: u8,
    left: u8,
}

impl Decide<Courtier> for Choose {
    type Answer = CourtierMode;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, _s: &State, mode: CourtierMode) -> bool {
        self.taken >> (mode as u8) & 1 == 0
    }

    fn resume(self, h: Hook<'_, Courtier>, mode: CourtierMode) {
        let taken = self.taken | 1 << (mode as u8);
        if self.left > 1 {
            h.plan().ask(Choose { taken, left: self.left - 1, ..self });
            return;
        }
        let gold = h.state().slot_of(id::GOLD);
        let chosen = |m: CourtierMode| taken >> (m as u8) & 1 == 1;
        let mut p = h.plan();
        if chosen(CourtierMode::Action) {
            p.add_actions(1);
        }
        if chosen(CourtierMode::Buy) {
            p.add_buys(1);
        }
        if chosen(CourtierMode::Coins) {
            p.add_coins(3);
        }
        if let (true, Some(gold)) = (chosen(CourtierMode::Gold), gold) {
            p.gain(self.owner, gold, GainTo::Discard);
        }
    }
}

frames!(Courtier => enum Frame {
    ask Show(Show),
    ask Choose(Choose),
});
holds!(Show { owner });
holds!(Choose { owner, taken, left });

#[cfg(test)]
mod tests {
    use crate::decision::Asker;
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    fn shown(c: CardId) -> Game {
        let mut g = Game::new(&["Courtier", "Mill"]);
        g.ask_everything();
        g.arrange(P0, &[id::COURTIER, c], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::COURTIER);
        g.step(card(c));
        g
    }

    /// One choice for a Copper, two for a Mill; both sides see the card shown.
    #[test]
    fn a_choice_per_type() {
        let mut g = shown(id::COPPER);
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::COPPER), 1);
        g.step(Choice::Mode(2));
        assert_eq!((g.coins(), g.actions(), g.buys()), (3, 0, 1));

        let mut g = shown(id::MILL);
        g.step(Choice::Mode(3));
        g.refused(Choice::Mode(3));
        assert_eq!(g.size(Loc::Discard(P0)), 0);
        g.step(Choice::Mode(1));
        assert_eq!((g.buys(), g.count(Loc::Discard(P0), id::GOLD), g.size(Loc::Hand(P0))), (2, 1, 1));
    }

    /// An empty hand reveals nothing and chooses nothing.
    #[test]
    fn with_an_empty_hand() {
        let mut g = Game::new(&["Courtier"]);
        g.ask_everything();
        g.arrange(P0, &[id::COURTIER], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::COURTIER);
        assert!(!matches!(g.asks(), Some((_, Asker::Card(_), _))));
    }

    /// An Estate under Inheritance is a Victory, an Action and a Command card: three choices.
    #[test]
    fn an_inherited_estate_has_three_types() {
        let mut g = Game::traits(&["Courtier", "Village"], &["Inheritance"], &[]);
        g.ask_everything();
        let k = g.slot(id::VILLAGE);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::COURTIER, id::ESTATE], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::COURTIER);
        g.step(card(id::ESTATE));
        for m in [0, 1, 2] {
            g.step(Choice::Mode(m));
        }
        assert_eq!((g.actions(), g.buys(), g.coins()), (1, 2, 3));
    }
}
