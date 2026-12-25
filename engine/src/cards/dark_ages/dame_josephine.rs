//! The attack of the Knights alone; worth two points at the end of the game
//! (`docs/rules/cards/dark_ages.md`).

use crate::card::prelude::*;

pub(crate) struct DameJosephine;

impl Behavior for DameJosephine {
    const ID: CardId = id::DAME_JOSEPHINE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const SCORE: Option<ScoreFn> = Some(score);
}

fn play(h: Hook<'_, DameJosephine>, me: Me) {
    h.plan().attack_others(me, Hit);
}

fn score(_s: &State, _p: Player) -> i16 {
    2
}

knight!(DameJosephine);

frames!(DameJosephine => enum Frame {
    then Each(EachOther<Hit>),
    ask TrashOne(TrashOne),
});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// It is a Victory card too, worth two points; its play is the attack alone.
    #[test]
    fn it_is_worth_two_points() {
        let mut g = Game::new(&["Dame Anna"]);
        g.arrange(P0, &[id::DAME_JOSEPHINE], &[id::SILVER; 5], &[], &[]);
        g.arrange(P1, &[], &[id::GOLD, id::COPPER], &[], &[]);
        assert_eq!(g.vp(), [2, 0]);
        g.action_phase();
        g.play(id::DAME_JOSEPHINE);
        assert_eq!((g.count(Loc::Trash, id::GOLD), g.count(Loc::Discard(P1), id::COPPER)), (1, 1));
        assert_eq!((g.actions(), g.buys(), g.coins(), g.size(Loc::Hand(P0))), (0, 1, 0, 0));
    }
}
