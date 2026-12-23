//! A Way. One card and an Action in place of the played card's own instructions (the saved
//! Japanese wiki page on the expansion).

use crate::card::prelude::*;

pub(crate) struct WayOfThePig;

impl Behavior for WayOfThePig {
    const ID: CardId = id::WAY_OF_THE_PIG;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfThePig>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
}

frames!(WayOfThePig => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// The one card drawn is known to its owner only.
    #[test]
    fn the_draw_is_hidden() {
        let [mut a, mut b] = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(x, y)| {
            let mut g = Game::traits(&["Smithy"], &["Way of the Pig"], &[]);
            g.arrange(P0, &[id::SMITHY], &[x], &[y, id::COPPER], &[]);
            g.action_phase();
            g.play(id::SMITHY);
            g
        });
        a.step(Choice::Card(id::WAY_OF_THE_PIG));
        b.step(Choice::Card(id::WAY_OF_THE_PIG));
        assert_eq!((a.size(Loc::Hand(P0)), a.actions()), (1, 1));
        assert!(a.s.observe(P0) != b.s.observe(P0), "the worlds differ");
        assert!(a.s.observe(P1) == b.s.observe(P1), "the other player told them apart");
    }
}
