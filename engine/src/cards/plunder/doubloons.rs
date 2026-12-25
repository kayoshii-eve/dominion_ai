//! Three coins. Whoever gains it gains a Gold too (DomPlunder p.9).

use crate::card::prelude::*;

pub(crate) struct Doubloons;

impl Behavior for Doubloons {
    const ID: CardId = id::DOUBLOONS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, Doubloons>, _me: Me) {
    h.plan().add_coins(3);
}

fn gained(h: Hook<'_, Doubloons>, f: Fired) {
    if let Some(gold) = h.state().slot_of(id::GOLD) {
        h.plan().gain(f.player, gold, GainTo::Discard);
    }
}

frames!(Doubloons => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// DomPlunder p.9: three coins; the gain brings a Gold, whatever gained it.
    #[test]
    fn three_coins_and_a_gold_when_gained() {
        let mut g = Game::at_treasures(&[], &[id::DOUBLOONS, id::COPPER], &[id::COPPER; 5]);
        g.step(Choice::Mode(0));
        assert_eq!(g.coins(), 4, "\"play all\" plays it");
        let mut g = Game::loots(&["Chapel"], &[]);
        g.arrange(P0, &[id::CHAPEL, id::JEWELLED_EGG], &[id::COPPER; 5], &[], &[]);
        g.show_on_pile(id::DOUBLOONS);
        g.action_phase();
        g.play(id::CHAPEL);
        g.step(card(id::JEWELLED_EGG));
        g.close(id::CHAPEL);
        let has = [id::DOUBLOONS, id::GOLD].map(|c| g.count(Loc::Discard(P0), c));
        assert_eq!(has, [1, 1]);
    }
}
