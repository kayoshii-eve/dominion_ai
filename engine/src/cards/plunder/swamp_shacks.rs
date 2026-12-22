use crate::card::prelude::*;

pub(crate) struct SwampShacks;

impl Behavior for SwampShacks {
    const ID: CardId = id::SWAMP_SHACKS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// A card for every three cards the player has in play, this one, Treasures and Durations of
/// earlier turns included.
fn play(h: Hook<'_, SwampShacks>, me: Me) {
    let n = (h.state().size(Loc::InPlay(me.owner())) / 3) as u8;
    let mut p = h.plan();
    p.add_actions(2);
    p.draw(me.owner(), n);
}

frames!(SwampShacks => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Swamp Shacks", "Village", "Throne Room", "Overlord", "Caravan", "Possession"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::SILVER; 12], &[], &[]);
        g.action_phase();
        g
    }

    /// PL p.7: two Actions, and a card for every three cards in play, rounded down.
    #[test]
    fn draws_a_card_for_every_three_cards_in_play() {
        let mut g = ready(&[id::VILLAGE, id::SWAMP_SHACKS]);
        g.play(id::VILLAGE);
        g.play(id::SWAMP_SHACKS);
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::SILVER)), (3, 1), "two in play: none drawn");

        let mut g = ready(&[id::VILLAGE, id::VILLAGE, id::SWAMP_SHACKS]);
        g.play(id::VILLAGE);
        g.play(id::VILLAGE);
        g.play(id::SWAMP_SHACKS);
        assert_eq!(g.count(Loc::Hand(P0), id::SILVER), 3, "two from the Villages, one for three in play");
    }

    /// A Duration kept from an earlier turn counts.
    #[test]
    fn a_duration_of_an_earlier_turn_counts() {
        let mut g = ready(&[id::CARAVAN, id::CARAVAN]);
        g.play(id::CARAVAN);
        g.next_turn();
        g.next_turn();
        g.arrange(P0, &[id::VILLAGE, id::SWAMP_SHACKS], &[id::SILVER; 6], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.play(id::SWAMP_SHACKS);
        assert_eq!(g.count(Loc::Hand(P0), id::SILVER), 2, "one from Village, one for three in play");
    }

    /// Under Throne Room twice (two cards in play: none drawn, four Actions), by Overlord in
    /// place (the Overlord and nothing else), and in a possessed turn.
    #[test]
    fn under_throne_room_overlord_and_possession() {
        let mut g = ready(&[id::THRONE_ROOM, id::SWAMP_SHACKS]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SWAMP_SHACKS));
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (4, 0));

        let mut g = ready(&[id::VILLAGE, id::VILLAGE, id::OVERLORD]);
        g.play(id::VILLAGE);
        g.play(id::VILLAGE);
        g.play(id::OVERLORD);
        g.step(card(id::SWAMP_SHACKS));
        assert_eq!(g.count(Loc::Hand(P0), id::SILVER), 3);

        let mut g = ready(&[id::POSSESSION]);
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[id::SWAMP_SHACKS], &[id::SILVER; 12], &[], &[]);
        g.action_phase();
        g.play(id::SWAMP_SHACKS);
        assert_eq!(g.actions(), 2);
    }

    /// As the Estate's card under Inheritance: the Estate is the card in play.
    #[test]
    fn played_as_the_estate_s_card() {
        let mut g = inheriting(&["Swamp Shacks"], id::SWAMP_SHACKS);
        g.arrange(P0, &[id::ESTATE], &[id::SILVER; 12], &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (2, 0));
    }

    /// The cards drawn are the owner's secret.
    #[test]
    fn the_draw_is_hidden_from_the_other_player() {
        let worlds = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = [id::COPPER; 12];
            (top[2], top[11]) = (x, y);
            g.arrange(P0, &[id::VILLAGE, id::VILLAGE, id::SWAMP_SHACKS], &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, worlds, 1, playing(&[id::VILLAGE, id::SWAMP_SHACKS]));
    }
}
