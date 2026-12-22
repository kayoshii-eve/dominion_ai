//! Two Actions; the hand is revealed, and with no Action in it two cards are drawn.

use crate::card::prelude::*;

pub(crate) struct ShantyTown;

impl Behavior for ShantyTown {
    const ID: CardId = id::SHANTY_TOWN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, ShantyTown>, me: Me) {
    let mut p = h.plan();
    p.add_actions(2);
    p.reveal_hand(me.owner());
    p.then(Check { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Check {
    owner: Player,
}

impl Then<ShantyTown> for Check {
    fn resume(self, h: Hook<'_, ShantyTown>) {
        if !h.state().hand_has(self.owner, Types::ACTION) {
            h.plan().draw(self.owner, 2);
        }
    }
}

frames!(ShantyTown => enum Frame {
    then Check(Check),
});
holds!(Check { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    fn played(hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Shanty Town", "Mill"]);
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::SHANTY_TOWN);
        g
    }

    /// A Mill is an Action: no draw. Without one, two cards. The hand is shown either way.
    #[test]
    fn draws_two_without_an_action() {
        let g = played(&[id::SHANTY_TOWN, id::COPPER]);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (2, 3));
        assert_eq!(g.seen(P1, Loc::Hand(P0), id::COPPER), 1);

        let g = played(&[id::SHANTY_TOWN, id::MILL]);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (2, 1));
    }

    /// An Estate under its owner's Inheritance token is an Action: no draw.
    #[test]
    fn an_inherited_estate_is_an_action() {
        let mut g = Game::traits(&["Shanty Town", "Village"], &["Inheritance"], &[]);
        let k = g.slot(id::VILLAGE);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::SHANTY_TOWN, id::ESTATE], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::SHANTY_TOWN);
        assert_eq!(g.size(Loc::Hand(P0)), 1);
    }
}
