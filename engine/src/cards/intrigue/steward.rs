//! Two cards, two coins, or two cards of the hand trashed.

use crate::card::prelude::*;

pub(crate) struct Steward;

impl Behavior for Steward {
    const ID: CardId = id::STEWARD;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Steward>, me: Me) {
    h.plan().ask(Choose { owner: me.owner() });
}

modes!(
    pub(crate) enum StewardMode {
        Cards,
        Coins,
        Trash,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Steward> for Choose {
    type Answer = StewardMode;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Steward>, mode: StewardMode) {
        let held = h.hand_size(self.owner);
        let mut p = h.plan();
        match mode {
            StewardMode::Cards => {
                p.draw(self.owner, 2);
            }
            StewardMode::Coins => {
                p.add_coins(2);
            }
            StewardMode::Trash if held > 0 => p.pick(TrashTwo { owner: self.owner }),
            StewardMode::Trash => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashTwo {
    owner: Player,
}

impl Selects<Steward> for TrashTwo {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(2) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Steward>, sel: Selection) -> Spent {
        h.plan().trash_selected(sel)
    }
}

frames!(Steward => enum Frame {
    ask Choose(Choose),
    pick TrashTwo(TrashTwo),
});
holds!(Choose { owner });
holds!(TrashTwo { owner });

#[cfg(test)]
mod tests {
    use crate::decision::Asker;
    use crate::selfcheck::kit::*;

    fn chosen(mode: u8, hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Steward"]);
        g.ask_everything();
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::STEWARD);
        g.step(Choice::Mode(mode));
        g
    }

    /// One of three: cards, coins, or two trashed.
    #[test]
    fn one_of_three() {
        let g = chosen(0, &[id::STEWARD]);
        assert_eq!((g.size(Loc::Hand(P0)), g.coins()), (2, 0));
        let g = chosen(1, &[id::STEWARD]);
        assert_eq!((g.size(Loc::Hand(P0)), g.coins()), (0, 2));
        let mut g = chosen(2, &[id::STEWARD, id::ESTATE, id::COPPER, id::GOLD]);
        g.step(card(id::COPPER));
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Hand(P0))), (1, 1));
    }

    /// Fewer than two cards: what there is; an empty hand may still choose it.
    #[test]
    fn trashing_with_a_short_hand() {
        let mut g = chosen(2, &[id::STEWARD, id::ESTATE]);
        g.step(card(id::ESTATE));
        assert_eq!(g.size(Loc::Hand(P0)), 0);
        let g = chosen(2, &[id::STEWARD]);
        assert!(!matches!(g.asks(), Some((_, Asker::Card(_), _))));
    }

    /// With two cards or more, one trashed is not enough.
    #[test]
    fn the_second_trash_is_required() {
        let mut g = chosen(2, &[id::STEWARD, id::ESTATE, id::COPPER, id::GOLD]);
        g.step(card(id::ESTATE));
        g.refused(Choice::Stop);
    }
}
