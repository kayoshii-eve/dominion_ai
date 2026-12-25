//! A coin and a Buy. Whoever trashes it gains a Loot, whatever trashed it (DomPlunder p.5).

use crate::card::prelude::*;

pub(crate) struct JewelledEgg;

impl Behavior for JewelledEgg {
    const ID: CardId = id::JEWELLED_EGG;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: trashed }];
    const COMPANIONS: &'static [Companion] = LOOT;
}

fn play(h: Hook<'_, JewelledEgg>, _me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.add_buys(1);
}

fn trashed(h: Hook<'_, JewelledEgg>, f: Fired) {
    let loots = loot_pile(h.state());
    h.plan().gain_top(f.player, loots, GainTo::Discard);
}

frames!(JewelledEgg => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const C: CardId = id::COPPER;

    /// DomPlunder p.5: a coin and a Buy; "play all" plays it.
    #[test]
    fn a_coin_and_a_buy() {
        let mut g = Game::at_treasures(&[], &[id::JEWELLED_EGG, C], &[C; 5]);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.buys()), (2, 2));
    }

    /// Two trashed together bring two Loots, the second gained once the first is dealt with.
    #[test]
    fn each_one_trashed_brings_a_loot() {
        let mut g = Game::loots(&["Chapel", "Watchtower"], &[]);
        g.arrange(P0, &[id::CHAPEL, id::JEWELLED_EGG, id::JEWELLED_EGG, id::WATCHTOWER], &[C; 5], &[], &[]);
        g.action_phase();
        let trash = g.size(Loc::Trash);
        g.play(id::CHAPEL);
        g.step(card(id::JEWELLED_EGG));
        g.step(card(id::JEWELLED_EGG));
        g.close(id::CHAPEL);
        let left = |g: &Game| g.s.observe(P1).face_down(id::SWORD).0;
        assert_eq!((left(&g), g.size(Loc::Discard(P0))), (29, 1), "Watchtower is asked about the first");
        g.step(card(id::WATCHTOWER));
        g.step(Choice::Mode(0));
        assert_eq!((left(&g), g.size(Loc::Discard(P0))), (28, 1), "then the second is gained");
        assert_eq!(g.size(Loc::Trash), trash + 3, "two Eggs and the first Loot");
    }
}
