//! A Way. Two cards when this turn ends, after the Clean-up draw, once for each play that used
//! it (Menagerie rulebook 2025 p.14).

use crate::card::prelude::*;

pub(crate) struct WayOfTheSquirrel;

impl Behavior for WayOfTheSquirrel {
    const ID: CardId = id::WAY_OF_THE_SQUIRREL;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheSquirrel>, me: Me) {
    h.plan().this_turn(me.owner(), When::TurnEnd, DrawAtEnd);
}

/// `f.player` is the player who used the Way.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DrawAtEnd;

impl Later<WayOfTheSquirrel> for DrawAtEnd {
    fn resume(self, h: Hook<'_, WayOfTheSquirrel>, f: Fired) {
        h.plan().draw(f.player, 2);
    }
}

frames!(WayOfTheSquirrel => enum Frame {
    later DrawAtEnd(DrawAtEnd),
});
holds!(DrawAtEnd {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const WAY: Choice = Choice::Card(id::WAY_OF_THE_SQUIRREL);

    /// A game with this Way alone; P0 holds `hand` over `top`, at the Action phase.
    fn game(piles: &[&str], hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::traits(piles, &["Way of the Squirrel"], &[]);
        g.arrange(P0, hand, top, discard, &[]);
        g.action_phase();
        g
    }

    #[test]
    fn draws_two_more_after_the_clean_up_draw_for_each_use() {
        let mut g = game(&["Village", "Throne Room"], &[id::THRONE_ROOM, id::VILLAGE], &[id::COPPER; 10], &[]);
        g.play(id::THRONE_ROOM);
        g.step(Choice::Stop);
        g.step(card(id::VILLAGE));
        g.step(WAY);
        g.step(WAY);
        assert_eq!(g.size(Loc::Hand(P0)), 0);
        g.next_turn();
        assert_eq!(g.size(Loc::Hand(P0)), 9);
    }

    /// The cards drawn are the owner's to know: the other player cannot tell a Gold in hand and a
    /// Silver drawn from the reverse, through its next turn.
    #[test]
    fn the_other_player_does_not_learn_the_draw() {
        let worlds = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(held, drawn)| {
            let hand = [id::SMITHY, held, held, id::COPPER, id::COPPER];
            let top = [&[id::COPPER; 5][..], &[drawn, drawn], &[id::COPPER; 6]].concat();
            game(&["Smithy"], &hand, &top, &[])
        });
        alike(P1, worlds, 1, playing(&[id::SMITHY, id::WAY_OF_THE_SQUIRREL]));
    }
}
