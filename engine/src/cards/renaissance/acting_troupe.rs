//! Four Villagers, and the card is trashed. The Villagers are got also when it cannot be: a
//! second play by Throne Room, or a play where it lies (Dominion-Renaissance-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct ActingTroupe;

impl Behavior for ActingTroupe {
    const ID: CardId = id::ACTING_TROUPE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, ActingTroupe>, me: Me) {
    let mut p = h.plan();
    p.add_villagers(me.owner(), 4);
    p.trash_this(me);
}

frames!(ActingTroupe => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 3] = ["Acting Troupe", "Throne Room", "Village"];

    fn held(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::GOLD; 6], &[], &[]);
        g.action_phase();
        g
    }

    #[test]
    fn four_villagers_and_the_card_is_trashed() {
        let mut g = held(&[id::ACTING_TROUPE]);
        g.play(id::ACTING_TROUPE);
        assert_eq!((g.tokens(P0).1, g.count(Loc::Trash, id::ACTING_TROUPE)), (4, 1));
        g.step(Choice::SPEND_VILLAGER);
        assert_eq!((g.tokens(P0).1, g.actions()), (3, 1));
    }

    #[test]
    fn throne_room_gives_eight_and_trashes_it_once() {
        let mut g = held(&[id::THRONE_ROOM, id::ACTING_TROUPE]);
        g.play(id::THRONE_ROOM);
        g.play(id::ACTING_TROUPE);
        assert_eq!((g.tokens(P0).1, g.count(Loc::Trash, id::ACTING_TROUPE)), (8, 1));
    }

    /// The Villagers are the possessed player's; the trashed card comes back to them.
    #[test]
    fn in_a_possessed_turn_the_villagers_stay_with_the_possessed_player() {
        let mut g = possessed(&PILES, &[id::ACTING_TROUPE], &[id::COPPER; 6]);
        g.play(id::ACTING_TROUPE);
        assert_eq!((g.tokens(P1).1, g.tokens(P0).1), (4, 0));
    }
}
