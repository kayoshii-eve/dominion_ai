//! A Shelter: a Victory card worth nothing. Trashed, it draws a card at once, in the middle of
//! whatever trashed it (Dominion-Rules-DarkAges p.11).

use crate::card::prelude::*;

pub(crate) struct OvergrownEstate;

impl Behavior for OvergrownEstate {
    const ID: CardId = id::OVERGROWN_ESTATE;
    const SCORE: Option<ScoreFn> = Some(|_, _| 0);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: trashed }];
}

fn trashed(h: Hook<'_, OvergrownEstate>, f: Fired) {
    h.plan().draw(f.player, 1);
}

frames!(OvergrownEstate => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    fn game(piles: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
        let k = Kingdom::from_names(piles, &[]).and_then(Kingdom::with_shelters).expect("runs");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// Dominion-Rules-DarkAges p.11: worth nothing; trashed, it draws a card at once.
    #[test]
    fn trashed_it_draws_a_card() {
        let mut g = game(&["Chapel"], &[id::CHAPEL, id::OVERGROWN_ESTATE, id::COPPER], &[id::GOLD, id::SILVER]);
        assert_eq!(g.vp()[0], 0);
        g.play(id::CHAPEL);
        g.step(card(id::OVERGROWN_ESTATE));
        g.close(id::CHAPEL);
        let hand = [id::GOLD, id::SILVER, id::COPPER].map(|c| g.count(Loc::Hand(P0), c));
        assert_eq!((hand, g.size(Loc::Hand(P0))), ([1, 0, 1], 2));
    }

    /// The draw comes before what follows the trash: it is in hand when Upgrade asks for its gain.
    #[test]
    fn the_draw_comes_in_the_middle_of_the_effect() {
        let mut g = game(
            &["Upgrade", "Moat", "Village"],
            &[id::UPGRADE, id::OVERGROWN_ESTATE],
            &[id::COPPER, id::GOLD, id::SILVER],
        );
        g.play(id::UPGRADE);
        g.step(card(id::OVERGROWN_ESTATE));
        assert_eq!(g.count(Loc::Hand(P0), id::GOLD), 1, "{:?}", g.asks());
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::UPGRADE)));
        g.accepted(&[card(id::ESTATE), card(id::MOAT)]);
    }

    /// With no card in deck and discard pile it draws none, and it counts as a Victory card.
    #[test]
    fn with_nothing_to_draw_it_draws_none() {
        let mut g = game(&["Chapel"], &[id::CHAPEL, id::OVERGROWN_ESTATE], &[]);
        g.play(id::CHAPEL);
        g.step(card(id::OVERGROWN_ESTATE));
        assert_eq!(g.size(Loc::Hand(P0)), 0);
        assert!(crate::ids::info(id::OVERGROWN_ESTATE).types.has(crate::ids::Types::VICTORY));
    }

    /// The card drawn is its owner's alone.
    #[test]
    fn the_draw_is_hidden() {
        let [mut a, mut b] = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(x, y)| {
            game(&["Chapel"], &[id::CHAPEL, id::OVERGROWN_ESTATE, id::COPPER, y], &[x, id::COPPER, id::COPPER])
        });
        for g in [&mut a, &mut b] {
            g.play(id::CHAPEL);
            g.step(card(id::OVERGROWN_ESTATE));
            g.close(id::CHAPEL);
        }
        assert!(a.s.observe(P1) == b.s.observe(P1));
    }
}
