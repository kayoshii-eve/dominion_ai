//! Four cards and one more Buy for the player; the other player draws one card, wanted or not
//! (Dominion2nd p.12). Not an Attack, so no reaction window.

use crate::card::prelude::*;

pub(crate) struct CouncilRoom;

impl Behavior for CouncilRoom {
    const ID: CardId = id::COUNCIL_ROOM;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, CouncilRoom>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 4);
    p.add_buys(1);
    p.draw(me.owner().other(), 1);
}

frames!(CouncilRoom => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// Dominion2nd p.12: four cards and a Buy for the player; the other player draws one,
    /// wanted or not, with no decision. Each player's draw is hidden from the other.
    #[test]
    fn council_room_draws_four_gives_a_buy_and_the_other_player_draws_one() {
        let mut g = Game::new(&["Council Room"]);
        g.arrange(P0, &[id::COUNCIL_ROOM], &[id::SILVER, id::SILVER, id::SILVER, id::SILVER], &[], &[]);
        g.arrange(P1, &[id::COPPER; 5], &[id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::COUNCIL_ROOM);
        assert_eq!((g.count(Loc::Hand(P0), id::SILVER), g.buys(), g.actions()), (4, 2, 0));
        assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Hand(P1), id::GOLD)), (6, 1));
        assert_eq!((g.seen(P0, Loc::Hand(P1), id::GOLD), g.seen(P1, Loc::Hand(P0), id::SILVER)), (0, 0));
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Turn(Phase::Treasure)), "no decision on the way");
    }

    /// Dominion2nd p.8: an other player with nothing to draw draws nothing; a short deck draws
    /// what there is.
    #[test]
    fn council_room_draws_what_there_is() {
        let mut g = Game::new(&["Council Room"]);
        g.arrange(P0, &[id::COUNCIL_ROOM], &[id::GOLD, id::GOLD], &[], &[]);
        g.arrange(P1, &[id::COPPER; 5], &[], &[], &[]);
        g.action_phase();
        g.play(id::COUNCIL_ROOM);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Hand(P1)), g.buys()), (2, 5, 2));
    }

    /// Dominion2nd p.8, p.12: the four cards the player draws are seen by that player alone. The
    /// worlds swap each card drawn, at every position, with a card in P0's hand; P1 cannot tell
    /// them apart through P1's next decision.
    #[test]
    fn the_four_cards_council_room_draws_are_hidden_from_the_other_player() {
        alike(P1, drawing(&["Council Room"], id::COUNCIL_ROOM, 4), 1, playing(&[id::COUNCIL_ROOM]));
    }

    /// Dominion2nd p.8, p.12: the card the other player draws is seen by that player alone. The
    /// worlds swap it with a card in P1's hand; P0 cannot tell them apart at its next decision,
    /// after the draw.
    #[test]
    fn the_card_council_room_gives_the_other_player_is_hidden_from_the_player() {
        let w = worlds(&["Council Room"], id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(
                P0,
                &[id::COUNCIL_ROOM, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
                &[id::COPPER; 8],
                &[],
                &[],
            );
            let mut top = vec![y];
            top.extend([id::COPPER; 16]);
            g.arrange(P1, &[x, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &top, &[], &[]);
            g.action_phase();
        });
        alike(P0, w, 0, playing(&[id::COUNCIL_ROOM]));
    }
}
