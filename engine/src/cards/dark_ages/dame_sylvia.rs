//! Two coins, then the attack of the Knights
//! (`docs/rules/cards/dark_ages.md`).

use crate::card::prelude::*;

pub(crate) struct DameSylvia;

impl Behavior for DameSylvia {
    const ID: CardId = id::DAME_SYLVIA;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, DameSylvia>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.attack_others(me, Hit);
}

knight!(DameSylvia);

frames!(DameSylvia => enum Frame {
    then Each(EachOther<Hit>),
    ask TrashOne(TrashOne),
});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Two coins, whatever the attack finds.
    #[test]
    fn it_gives_its_player_that_much() {
        let mut g = Game::new(&["Dame Anna"]);
        g.arrange(P0, &[id::DAME_SYLVIA], &[id::SILVER; 5], &[], &[]);
        g.arrange(P1, &[], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::DAME_SYLVIA);
        assert_eq!((g.actions(), g.buys(), g.coins(), g.size(Loc::Hand(P0))), (0, 1, 2, 0));
        assert_eq!(g.size(Loc::Discard(P1)), 2);
    }
}
