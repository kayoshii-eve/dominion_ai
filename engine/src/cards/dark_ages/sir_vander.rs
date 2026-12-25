//! The attack of the Knights alone. Trashed, by whichever player's effect, it gains its owner a Gold
//! (`docs/rules/cards/dark_ages.md`).

use crate::card::prelude::*;

pub(crate) struct SirVander;

impl Behavior for SirVander {
    const ID: CardId = id::SIR_VANDER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: trashed }];
}

fn play(h: Hook<'_, SirVander>, me: Me) {
    h.plan().attack_others(me, Hit);
}

fn trashed(h: Hook<'_, SirVander>, f: Fired) {
    if let Some(gold) = h.state().slot_of(id::GOLD) {
        h.plan().gain(f.player, gold, GainTo::Discard);
    }
}

knight!(SirVander);

frames!(SirVander => enum Frame {
    then Each(EachOther<Hit>),
    ask TrashOne(TrashOne),
});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Trashed by its own player's Chapel or by the other's Knight, its owner gains a Gold; with no
    /// Gold left, nothing.
    #[test]
    fn its_owner_gains_a_gold_when_it_is_trashed() {
        for golds in [30, 0] {
            let mut g = Game::new(&["Dame Anna", "Chapel"]);
            g.drain(id::GOLD, 30 - golds);
            g.arrange(P0, &[id::CHAPEL, id::SIR_VANDER], &[], &[], &[]);
            g.action_phase();
            g.play(id::CHAPEL);
            g.step(card(id::SIR_VANDER));
            g.close(id::CHAPEL);
            assert_eq!(g.count(Loc::Discard(P0), id::GOLD), golds.min(1));
        }
        let mut g = Game::new(&["Dame Anna"]);
        g.arrange(P0, &[id::DAME_MOLLY], &[], &[], &[]);
        g.arrange(P1, &[], &[id::SIR_VANDER, id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::DAME_MOLLY);
        let golds = [P0, P1].map(|p| g.count(Loc::Discard(p), id::GOLD));
        assert_eq!((golds, g.count(Loc::Trash, id::SIR_VANDER)), ([0, 1], 1));
        assert_eq!(g.count(Loc::Trash, id::DAME_MOLLY), 1, "it met a Knight");
    }

    /// Played and met by a Knight, it is trashed from play and its player gains the Gold.
    #[test]
    fn trashed_from_play_it_gains_its_player_a_gold() {
        let mut g = Game::new(&["Dame Anna"]);
        g.arrange(P0, &[id::SIR_VANDER], &[], &[], &[]);
        g.arrange(P1, &[], &[id::DAME_MOLLY, id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::SIR_VANDER);
        assert_eq!([id::DAME_MOLLY, id::SIR_VANDER].map(|c| g.count(Loc::Trash, c)), [1, 1]);
        assert_eq!([P0, P1].map(|p| g.count(Loc::Discard(p), id::GOLD)), [1, 0]);
    }
}
