//! A card and an Action, then the attack of the Knights
//! (`docs/rules/cards/dark_ages.md`).

use crate::card::prelude::*;

pub(crate) struct SirBailey;

impl Behavior for SirBailey {
    const ID: CardId = id::SIR_BAILEY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, SirBailey>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.attack_others(me, Hit);
}

knight!(SirBailey);

frames!(SirBailey => enum Frame {
    then Each(EachOther<Hit>),
    ask TrashOne(TrashOne),
});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// A card and an Action, whatever the attack finds.
    #[test]
    fn it_gives_its_player_that_much() {
        let mut g = Game::new(&["Dame Anna"]);
        g.arrange(P0, &[id::SIR_BAILEY], &[id::SILVER; 5], &[], &[]);
        g.arrange(P1, &[], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::SIR_BAILEY);
        assert_eq!((g.actions(), g.buys(), g.coins(), g.size(Loc::Hand(P0))), (1, 1, 0, 1));
        assert_eq!(g.size(Loc::Discard(P1)), 2);
    }
}
