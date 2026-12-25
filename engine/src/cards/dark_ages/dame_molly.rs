//! Two Actions, then the attack of the Knights
//! (`docs/rules/cards/dark_ages.md`).

use crate::card::prelude::*;

pub(crate) struct DameMolly;

impl Behavior for DameMolly {
    const ID: CardId = id::DAME_MOLLY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, DameMolly>, me: Me) {
    let mut p = h.plan();
    p.add_actions(2);
    p.attack_others(me, Hit);
}

knight!(DameMolly);

frames!(DameMolly => enum Frame {
    then Each(EachOther<Hit>),
    ask TrashOne(TrashOne),
});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Two Actions, whatever the attack finds.
    #[test]
    fn it_gives_its_player_that_much() {
        let mut g = Game::new(&["Dame Anna"]);
        g.arrange(P0, &[id::DAME_MOLLY], &[id::SILVER; 5], &[], &[]);
        g.arrange(P1, &[], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::DAME_MOLLY);
        assert_eq!((g.actions(), g.buys(), g.coins(), g.size(Loc::Hand(P0))), (2, 1, 0, 0));
        assert_eq!(g.size(Loc::Discard(P1)), 2);
    }
}
