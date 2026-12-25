//! Two Buys, then the attack of the Knights. It costs four, the others five
//! (`docs/rules/cards/dark_ages.md`).

use crate::card::prelude::*;

pub(crate) struct SirMartin;

impl Behavior for SirMartin {
    const ID: CardId = id::SIR_MARTIN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, SirMartin>, me: Me) {
    let mut p = h.plan();
    p.add_buys(2);
    p.attack_others(me, Hit);
}

knight!(SirMartin);

frames!(SirMartin => enum Frame {
    then Each(EachOther<Hit>),
    ask TrashOne(TrashOne),
});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Two Buys, whatever the attack finds.
    #[test]
    fn it_gives_its_player_that_much() {
        let mut g = Game::new(&["Dame Anna"]);
        g.arrange(P0, &[id::SIR_MARTIN], &[id::SILVER; 5], &[], &[]);
        g.arrange(P1, &[], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::SIR_MARTIN);
        assert_eq!((g.actions(), g.buys(), g.coins(), g.size(Loc::Hand(P0))), (0, 3, 0, 0));
        assert_eq!(g.size(Loc::Discard(P1)), 2);
    }
}
