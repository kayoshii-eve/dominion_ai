//! Three cards; at the start of its player's next turn it goes from play onto their deck
//! (DomPlunder p.4).

use crate::card::prelude::*;

pub(crate) struct Crew;

impl Behavior for Crew {
    const ID: CardId = id::CREW;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Crew>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 3);
    p.at_next_turn(me, NextTurn);
}

/// Played twice by a Throne Room it goes once: the second copy finds no card in play.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Crew> for NextTurn {
    fn wants(&self, _s: &State, f: &Fired) -> bool {
        f.me.is_some()
    }

    fn resume(self, h: Hook<'_, Crew>, f: Fired) {
        if let Some(me) = f.me {
            h.plan().to_deck(me);
        }
    }
}

frames!(Crew => enum Frame {
    later NextTurn(NextTurn),
});
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const CREW: Choice = Choice::Card(id::CREW);
    const PILES: [&str; 4] = ["Crew", "Throne Room", "Caravan", "Village"];

    /// P0 holds `hand` over a deck of Coppers in its Action phase, with Actions to spare.
    /// Every decision is asked.
    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::with(&PILES, Rules { auto_single: false }, 17);
        g.arrange(P0, hand, &[id::COPPER; 25], &[], &[]);
        g.action_phase();
        g.set_actions(5);
        g
    }

    /// P0's next turn has begun, up to its first decision.
    fn next_turn(g: &mut Game) {
        g.next_turn();
        g.next_turn();
        assert_eq!(g.turn().0, P0);
    }

    fn asks_for_an_action(g: &Game) -> bool {
        g.asks() == Some((P0, Asker::Turn(Phase::Action), 0))
    }

    /// DomPlunder p.4: three cards now; at the start of the next turn it goes onto the deck, and the
    /// other player sees it there.
    #[test]
    fn it_goes_onto_the_deck_at_the_start_of_the_next_turn() {
        let mut g = ready(&[id::CREW]);
        g.step(CREW);
        assert_eq!(g.size(Loc::Hand(P0)), 3);
        next_turn(&mut g);
        assert_eq!(g.count(Loc::InPlay(P0), id::CREW), 1, "it stays for the next turn");
        assert_eq!(g.legal(), vec![CREW]);
        g.step(CREW);
        assert_eq!((g.count(Loc::InPlay(P0), id::CREW), g.count(Loc::Deck(P0), id::CREW)), (0, 1));
        assert_eq!([P0, P1].map(|p| g.seen(p, Loc::Deck(P0), id::CREW)), [1, 1], "both know it");
        assert_eq!(g.size(Loc::Hand(P0)), 5);
    }

    /// DomPlunder p.4: under a Throne Room six cards and one card to put back; the Throne Room waited
    /// with it and goes at this turn's Clean-up. The second copy asks for nothing.
    #[test]
    fn under_a_throne_room_it_goes_back_once() {
        let mut g = ready(&[id::THRONE_ROOM, id::CREW]);
        g.step(card(id::THRONE_ROOM));
        g.step(CREW);
        assert_eq!(g.size(Loc::Hand(P0)), 6);
        next_turn(&mut g);
        assert_eq!([id::THRONE_ROOM, id::CREW].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
        assert_eq!(g.legal(), vec![CREW]);
        g.step(CREW);
        assert!(asks_for_an_action(&g), "asked once");
        assert_eq!([id::THRONE_ROOM, id::CREW].map(|c| g.count(Loc::InPlay(P0), c)), [1, 0]);
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::THRONE_ROOM), 0);
    }

    /// DomPlunder p.4: the owner orders it against a draw of the same moment.
    #[test]
    fn its_owner_orders_it_against_a_draw() {
        for (first, drawn) in [(CREW, 1), (card(id::CARAVAN), 0)] {
            let mut g = ready(&[id::CREW, id::CARAVAN]);
            g.step(CREW);
            g.step(card(id::CARAVAN));
            next_turn(&mut g);
            assert_eq!(g.legal().len(), 2, "{:?}", g.legal());
            g.step(first);
            g.step(g.legal()[0]);
            assert_eq!(g.count(Loc::Hand(P0), id::CREW), drawn, "{first:?}");
            assert!(asks_for_an_action(&g));
        }
    }

    /// Each of two finds its own card, one of them under a Throne Room.
    #[test]
    fn two_go_back_each_by_itself() {
        let mut g = ready(&[id::THRONE_ROOM, id::CREW, id::CREW]);
        g.step(card(id::THRONE_ROOM));
        g.step(CREW);
        g.step(CREW);
        next_turn(&mut g);
        while g.legal() == vec![CREW] {
            g.step(CREW);
        }
        assert_eq!((g.count(Loc::InPlay(P0), id::CREW), g.count(Loc::Deck(P0), id::CREW)), (0, 2));
        let waiting = g.pending();
        g.next_turn();
        assert_eq!((waiting, g.pending()), (1, 0), "the copy that found no card goes with the turn");
    }
}
