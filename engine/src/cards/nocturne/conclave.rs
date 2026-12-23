//! Two coins; the player may play an Action card from hand of which no copy is in play, and gets
//! an Action once it has resolved (Dominion-Nocturne-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct Conclave;

impl Behavior for Conclave {
    const ID: CardId = id::CONCLAVE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for Conclave {}

fn play(h: Hook<'_, Conclave>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.ask(Choose { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Conclave> for Choose {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.types_of(card).has(Types::ACTION) && s.count(Loc::InPlay(self.owner), card) == 0)
    }

    /// Conclave does not stay for the card it plays, as Vassal does not.
    fn resume(self, h: Hook<'_, Conclave>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let mut p = h.plan();
        p.play(self.owner, card, Loc::Hand(self.owner), None, 1);
        p.add_actions(1);
    }
}

frames!(Conclave => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    const COPPERS: [CardId; 16] = [id::COPPER; 16];

    /// P0 holds `hand` over Coppers, at its Action decision.
    fn with(hand: &[CardId]) -> Game {
        let mut g = Game::new(&["Conclave", "Village", "Smithy", "Throne Room"]);
        g.arrange(P0, hand, &COPPERS, &[], &[]);
        g.action_phase();
        g
    }

    const CHOOSE: Asker = Asker::Card(id::CONCLAVE);

    /// Dominion-Nocturne-Rules p.5: two coins, an Action of another name played without an Action,
    /// and one Action once it has resolved.
    #[test]
    fn an_action_of_another_name_is_played_for_an_action() {
        let mut g = with(&[id::CONCLAVE, id::SMITHY, id::CONCLAVE, id::ESTATE]);
        g.play(id::CONCLAVE);
        assert_eq!((g.coins(), g.asks()), (2, Some((P0, CHOOSE, 0))));
        assert_eq!(g.legal(), [Choice::Stop, card(id::SMITHY)], "its own copy is in play");
        g.play(id::SMITHY);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0)), g.count(Loc::InPlay(P0), id::SMITHY)), (1, 5, 1));
    }

    #[test]
    fn declined_it_gives_the_coins_alone() {
        let mut g = with(&[id::CONCLAVE, id::VILLAGE]);
        g.play(id::CONCLAVE);
        g.step(Choice::Stop);
        assert_eq!((g.coins(), g.actions(), g.count(Loc::Hand(P0), id::VILLAGE)), (2, 0, 1));
    }

    /// The second play of a Throne Room cannot play the name the first put into play.
    #[test]
    fn a_throne_room_cannot_play_the_same_name_twice() {
        let mut g = with(&[id::THRONE_ROOM, id::CONCLAVE, id::VILLAGE, id::VILLAGE, id::SMITHY]);
        g.play(id::THRONE_ROOM);
        g.play(id::CONCLAVE);
        g.play(id::VILLAGE);
        assert_eq!(g.asks(), Some((P0, CHOOSE, 0)));
        assert_eq!(g.legal(), [Choice::Stop, card(id::SMITHY)]);
        g.play(id::SMITHY);
        assert_eq!((g.coins(), g.actions()), (4, 4));
    }

    #[test]
    fn every_way_of_playing_it_offers_the_action() {
        for &host in Host::of(id::CONCLAVE) {
            let g = hosted(host, id::CONCLAVE, &[id::ROYAL_CARRIAGE], &[]);
            assert_eq!((g.asks(), g.coins()), (Some((P0, CHOOSE, 0)), 2), "{host:?}");
        }
    }

    #[test]
    fn a_possessed_turn_plays_the_possessed_players_card() {
        let mut g = possessed(&["Conclave", "Village"], &[id::CONCLAVE, id::VILLAGE], &[id::COPPER; 8]);
        g.play(id::CONCLAVE);
        assert_eq!(g.actor(), Some(P0));
        g.play(id::VILLAGE);
        assert_eq!((g.actions(), g.count(Loc::InPlay(P1), id::VILLAGE)), (3, 1));
    }

    /// The other player learns nothing of a hand from a Conclave that plays nothing.
    #[test]
    fn a_declined_conclave_shows_no_hand() {
        let w = worlds(&["Conclave", "Village"], id::VILLAGE, id::ESTATE, |g, x, y| {
            g.arrange(P0, &[id::CONCLAVE, id::VILLAGE, x], &[y, id::COPPER, id::COPPER], &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 1, playing(&[id::CONCLAVE]));
    }
}
