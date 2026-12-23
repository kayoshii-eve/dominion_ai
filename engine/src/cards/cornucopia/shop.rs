//! A card and a coin; then an Action card from hand with no copy of it in play may be played
//! (CornucopiaGuilds-2024 p.7). Shop does not stay in play for the card it plays.

use crate::card::prelude::*;

pub(crate) struct Shop;

impl Behavior for Shop {
    const ID: CardId = id::SHOP;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for Shop {}

fn play(h: Hook<'_, Shop>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_coins(1);
    p.ask(PlayOne { owner: me.owner() });
}

/// What is in play is read when the card is chosen, this Shop included.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct PlayOne {
    owner: Player,
}

impl Decide<Shop> for PlayOne {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::ACTION) && s.count(Loc::InPlay(self.owner), c) == 0)
    }

    fn resume(self, h: Hook<'_, Shop>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().play(self.owner, card, Loc::Hand(self.owner), None, 1);
        }
    }
}

frames!(Shop => enum Frame {
    ask PlayOne(PlayOne),
});
holds!(PlayOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Shop", "Village", "Throne Room", "Caravan", "Royal Carriage"];
    const DECK: [CardId; 6] = [id::COPPER; 6];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    /// CornucopiaGuilds-2024 p.7: a card, a coin, and an Action from hand without its Action.
    #[test]
    fn plays_an_action_with_no_copy_in_play() {
        let mut g = ready(&[id::SHOP, id::VILLAGE]);
        g.play(id::SHOP);
        assert_eq!((g.size(Loc::Hand(P0)), g.coins()), (2, 1));
        assert_eq!(g.legal(), [Choice::Stop, card(id::VILLAGE)]);
        g.step(card(id::VILLAGE));
        assert_eq!((g.actions(), g.count(Loc::InPlay(P0), id::VILLAGE)), (2, 1));
    }

    #[test]
    fn a_name_in_play_is_not_offered() {
        let mut g = ready(&[id::VILLAGE, id::VILLAGE, id::SHOP, id::SHOP]);
        g.play(id::VILLAGE);
        g.play(id::SHOP);
        assert!(g.past_actions() || g.asks().map(|a| a.1) != Some(Asker::Card(id::SHOP)), "{:?}", g.legal());
        assert_eq!(g.count(Loc::Hand(P0), id::SHOP), 1);
    }

    #[test]
    fn may_be_declined_and_runs_with_nothing_to_draw() {
        let mut g = ready(&[id::SHOP, id::VILLAGE]);
        g.play(id::SHOP);
        g.step(Choice::Stop);
        assert_eq!((g.count(Loc::Hand(P0), id::VILLAGE), g.actions()), (1, 0));

        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::SHOP], &[], &[], &[]);
        g.action_phase();
        g.play(id::SHOP);
        assert_eq!((g.size(Loc::Hand(P0)), g.coins()), (0, 1));
    }

    /// The second time, the card the first played is in play.
    #[test]
    fn under_throne_room() {
        let mut g = ready(&[id::THRONE_ROOM, id::SHOP, id::VILLAGE, id::VILLAGE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SHOP));
        g.step(card(id::VILLAGE));
        assert_eq!((g.coins(), g.count(Loc::InPlay(P0), id::VILLAGE)), (2, 1));
        assert_eq!(g.count(Loc::Hand(P0), id::VILLAGE), 1);
    }

    #[test]
    fn replayed_by_royal_carriage() {
        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::SHOP, id::VILLAGE], &DECK, &[], &[]);
        g.action_phase();
        g.play(id::SHOP);
        g.step(Choice::Stop);
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::VILLAGE));
        assert_eq!((g.coins(), g.actions()), (2, 2));
    }

    /// Shop plays a card once, so it leaves play at its Clean-up and a Duration stays without it.
    #[test]
    fn does_not_stay_with_a_duration_it_played() {
        let mut g = ready(&[id::SHOP, id::CARAVAN]);
        g.play(id::SHOP);
        g.step(card(id::CARAVAN));
        g.next_turn();
        assert_eq!((g.count(Loc::InPlay(P0), id::SHOP), g.count(Loc::InPlay(P0), id::CARAVAN)), (0, 1));
    }

    #[test]
    fn played_where_it_is_not_in_play() {
        let plays = commanded(id::SHOP, &[id::MOAT], &[id::COPPER; 6]);
        assert_eq!(plays.len(), 4);
        for (by, mut g) in plays {
            assert_eq!(g.asks(), Some((P0, Asker::Card(id::SHOP), 0)), "{}", by.name());
            g.step(card(id::MOAT));
            assert_eq!((g.coins(), g.count(Loc::InPlay(P0), id::MOAT)), (1, 1), "{}", by.name());
        }
    }

    /// Where the Shop that plays is not in play itself, a Shop in hand has no copy in play.
    #[test]
    fn a_supply_shop_may_play_a_shop_from_hand() {
        let mut g = Game::new(&["Shop", "Band of Misfits", "Village"]);
        g.arrange(P0, &[id::BAND_OF_MISFITS, id::SHOP], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::BAND_OF_MISFITS);
        g.play(id::SHOP);
        g.step(card(id::SHOP));
        assert_eq!((g.coins(), g.count(Loc::InPlay(P0), id::SHOP)), (2, 1));
    }

    /// The possessor chooses the card the possessed player plays.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = possessed(&PILES, &[id::SHOP, id::VILLAGE], &DECK);
        g.play(id::SHOP);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::VILLAGE));
        assert_eq!((g.coins(), g.count(Loc::InPlay(P1), id::VILLAGE)), (1, 1));
    }

    /// The draw is its owner's to know.
    #[test]
    fn the_draw_is_hidden() {
        alike(P1, drawing(&PILES, id::SHOP, 1), 1, playing(&[id::SHOP]));
    }
}
