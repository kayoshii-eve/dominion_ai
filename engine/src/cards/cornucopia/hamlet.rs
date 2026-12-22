//! A card and an Action; then a card may be discarded for an Action, and after it another for a
//! Buy, each its own discard (CornucopiaGuilds-2024 p.5).

use crate::card::prelude::*;

pub(crate) struct Hamlet;

impl Behavior for Hamlet {
    const ID: CardId = id::HAMLET;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Hamlet>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.ask(ForAction { owner: me.owner() });
    p.ask(ForBuy { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ForAction {
    owner: Player,
}

impl Decide<Hamlet> for ForAction {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Hamlet>, a: Option<Slot>) {
        if let Some(card) = a {
            let mut p = h.plan();
            p.discard(self.owner, card, Loc::Hand(self.owner));
            p.add_actions(1);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ForBuy {
    owner: Player,
}

impl Decide<Hamlet> for ForBuy {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Hamlet>, a: Option<Slot>) {
        if let Some(card) = a {
            let mut p = h.plan();
            p.discard(self.owner, card, Loc::Hand(self.owner));
            p.add_buys(1);
        }
    }
}

frames!(Hamlet => enum Frame {
    ask ForAction(ForAction),
    ask ForBuy(ForBuy),
});
holds!(ForAction { owner });
holds!(ForBuy { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 3] = ["Hamlet", "Throne Room", "Royal Carriage"];
    const DECK: [CardId; 8] = [id::COPPER; 8];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    fn counters(g: &Game) -> (u8, u8, u16) {
        (g.actions(), g.buys(), g.size(Loc::Hand(P0)))
    }

    /// CornucopiaGuilds-2024 p.5: a card for an Action, then a card for a Buy.
    #[test]
    fn discards_for_an_action_and_a_buy() {
        let mut g = ready(&[id::HAMLET, id::ESTATE, id::DUCHY]);
        g.play(id::HAMLET);
        g.step(card(id::ESTATE));
        g.step(card(id::DUCHY));
        assert_eq!(counters(&g), (2, 2, 1));
    }

    #[test]
    fn each_discard_may_be_declined() {
        let mut g = ready(&[id::HAMLET, id::ESTATE]);
        g.play(id::HAMLET);
        g.step(Choice::Stop);
        g.step(card(id::ESTATE));
        assert_eq!(counters(&g), (1, 2, 1));

        let mut g = ready(&[id::HAMLET, id::ESTATE]);
        g.play(id::HAMLET);
        g.step(card(id::ESTATE));
        g.step(Choice::Stop);
        assert_eq!(counters(&g), (2, 1, 1));
    }

    #[test]
    fn with_an_empty_hand_gives_neither() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::HAMLET], &[], &[], &[]);
        g.action_phase();
        g.play(id::HAMLET);
        assert_eq!(counters(&g), (1, 1, 0));
    }

    #[test]
    fn under_throne_room_and_royal_carriage() {
        let mut g = ready(&[id::THRONE_ROOM, id::HAMLET, id::ESTATE, id::ESTATE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::HAMLET));
        for c in [id::ESTATE, id::ESTATE, id::COPPER, id::COPPER] {
            g.step(card(c));
        }
        assert_eq!(counters(&g), (4, 3, 0));

        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::HAMLET], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::HAMLET);
        g.step(Choice::Stop);
        g.step(Choice::Stop);
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::COPPER));
        g.step(Choice::Stop);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (3, 1));
    }

    #[test]
    fn played_where_it_is_not_in_play() {
        let plays = commanded(id::HAMLET, &[id::ESTATE, id::DUCHY], &DECK);
        assert_eq!(plays.len(), 4);
        for (by, mut g) in plays {
            g.step(card(id::ESTATE));
            g.step(card(id::DUCHY));
            assert_eq!(g.buys(), 2, "{}", by.name());
            assert_eq!(g.actions(), 2, "{}", by.name());
        }
    }

    #[test]
    fn in_a_possessed_turn() {
        let mut g = possessed(&PILES, &[id::HAMLET, id::ESTATE, id::DUCHY], &DECK);
        g.play(id::HAMLET);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::ESTATE));
        g.step(card(id::DUCHY));
        assert_eq!((g.actions(), g.buys(), g.count(Loc::Discard(P1), id::DUCHY)), (2, 2, 1));
    }

    #[test]
    fn the_draw_is_hidden() {
        alike(P1, drawing(&PILES, id::HAMLET, 1), 1, playing(&[id::HAMLET]));
    }

    #[test]
    fn the_cards_kept_are_hidden() {
        let w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let hand = [id::HAMLET, x, id::ESTATE, id::COPPER, id::COPPER];
            let mut top = [id::COPPER; 16];
            top[12] = y;
            g.arrange(P0, &hand, &top, &[], &[]);
            g.action_phase();
        });
        alike(P1, w, 0, playing(&[id::HAMLET, id::ESTATE]));
    }
}
