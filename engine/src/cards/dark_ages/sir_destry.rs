//! Two cards, then the attack of the Knights
//! (`docs/rules/cards/dark_ages.md`).

use crate::card::prelude::*;

pub(crate) struct SirDestry;

impl Behavior for SirDestry {
    const ID: CardId = id::SIR_DESTRY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, SirDestry>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.attack_others(me, Hit);
}

knight!(SirDestry);

frames!(SirDestry => enum Frame {
    then Each(EachOther<Hit>),
    ask TrashOne(TrashOne),
});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Two cards, whatever the attack finds.
    #[test]
    fn it_gives_its_player_that_much() {
        let mut g = Game::new(&["Dame Anna"]);
        g.arrange(P0, &[id::SIR_DESTRY], &[id::SILVER; 5], &[], &[]);
        g.arrange(P1, &[], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::SIR_DESTRY);
        assert_eq!((g.actions(), g.buys(), g.coins(), g.size(Loc::Hand(P0))), (0, 1, 0, 2));
        assert_eq!(g.size(Loc::Discard(P1)), 2);
    }
}
