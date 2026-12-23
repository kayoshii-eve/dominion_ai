//! A Way. Its player may return the played card to its pile, and then gains a card of the Supply
//! costing exactly one coin more than it (Menagerie rulebook p.13), read at the gain. A card
//! that cannot go back (see Way of the Horse) is not offered, and nothing is gained.

use crate::card::prelude::*;

pub(crate) struct WayOfTheButterfly;

impl Behavior for WayOfTheButterfly {
    const ID: CardId = id::WAY_OF_THE_BUTTERFLY;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheButterfly>, me: Me) {
    if h.state().can_return(me) {
        h.plan().ask(Offer { me });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Offer {
    me: Me,
}

impl Decide<WayOfTheButterfly> for Offer {
    type Answer = Option<Accept>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, WayOfTheButterfly>, a: Option<Accept>) {
        if a.is_some() {
            let mut p = h.plan();
            p.to_pile(self.me);
            p.ask(GainOneMore { owner: self.me.owner(), returned: self.me.card() });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainOneMore {
    owner: Player,
    returned: Slot,
}

impl Decide<WayOfTheButterfly> for GainOneMore {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card) == s.cost_of(self.returned).plus(1)
    }

    fn resume(self, h: Hook<'_, WayOfTheButterfly>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

modes!(
    pub(crate) enum Accept {
        Return,
    }
);

frames!(WayOfTheButterfly => enum Frame {
    ask Offer(Offer),
    ask GainOneMore(GainOneMore),
});
holds!(Offer { me });
holds!(GainOneMore { owner } cards { returned });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const WAY: Choice = Choice::Card(id::WAY_OF_THE_BUTTERFLY);
    const RETURN: Choice = Choice::Mode(0);
    const PILES: [&str; 7] =
        ["Smithy", "Market", "Artisan", "Throne Room", "Royal Carriage", "Band of Misfits", "Overlord"];
    const DECK: [CardId; 8] = [id::COPPER; 8];

    fn game(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::traits(piles, &["Way of the Butterfly"], &[]);
        g.arrange(P0, hand, &DECK, &[], &[]);
        g.action_phase();
        g
    }

    fn by_way(g: &mut Game, c: CardId) {
        g.play(c);
        g.step(WAY);
    }

    fn discarded(g: &Game, c: CardId) -> u8 {
        g.count(Loc::Discard(P0), c)
    }

    /// The card goes back and a card costing one coin more is gained, of any type.
    #[test]
    fn returns_the_card_for_one_costing_exactly_one_more() {
        let mut g = game(&PILES, &[id::SMITHY]);
        let pile = g.count(Loc::Supply, id::SMITHY);
        by_way(&mut g, id::SMITHY);
        assert_eq!(g.legal(), vec![Choice::Stop, RETURN]);
        g.step(RETURN);
        assert_eq!((g.count(Loc::Supply, id::SMITHY), g.count(Loc::InPlay(P0), id::SMITHY)), (pile + 1, 0));
        let five = [id::DUCHY, id::MARKET, id::ROYAL_CARRIAGE, id::BAND_OF_MISFITS].map(card);
        assert_eq!(g.legal(), five);
        g.step(card(id::DUCHY));
        assert_eq!((discarded(&g, id::DUCHY), g.size(Loc::Hand(P0)), g.actions()), (1, 0, 0));
    }

    #[test]
    fn the_card_may_be_kept_and_nothing_is_gained() {
        let mut g = game(&PILES, &[id::SMITHY]);
        by_way(&mut g, id::SMITHY);
        g.step(Choice::Stop);
        assert_eq!((g.count(Loc::InPlay(P0), id::SMITHY), g.size(Loc::Discard(P0))), (1, 0));
    }

    /// Nothing costs seven, or the piles that cost five are empty: the card goes back all the
    /// same.
    #[test]
    fn with_no_card_at_that_cost_it_only_goes_back() {
        for (c, empty) in [(id::ARTISAN, &[][..]), (id::SMITHY, &[id::DUCHY, id::MARKET][..])] {
            let mut g = game(&PILES, &[c]);
            for &e in empty {
                let left = g.count(Loc::Supply, e);
                g.drain(e, left);
            }
            let pile = g.count(Loc::Supply, c);
            by_way(&mut g, c);
            g.step(RETURN);
            assert_eq!((g.count(Loc::Supply, c), g.size(Loc::Discard(P0))), (pile + 1, 0), "{}", c.name());
        }
    }

    #[test]
    fn a_second_play_offers_nothing_once_the_card_is_gone() {
        let mut g = game(&PILES, &[id::THRONE_ROOM, id::SMITHY]);
        g.play(id::THRONE_ROOM);
        g.step(Choice::Stop);
        g.step(card(id::SMITHY));
        g.step(WAY);
        g.step(RETURN);
        g.step(card(id::MARKET));
        g.step(WAY);
        assert!(g.past_actions(), "{:?}", g.asks());
        assert_eq!((discarded(&g, id::MARKET), g.size(Loc::Discard(P0))), (1, 1));
    }

    /// Royal Carriage is offered after a card that was kept, not after one that went back.
    #[test]
    fn royal_carriage_is_offered_only_for_a_card_still_in_play() {
        for keep in [true, false] {
            let mut g = game(&PILES, &[id::SMITHY]);
            g.to_mat(P0, id::ROYAL_CARRIAGE);
            by_way(&mut g, id::SMITHY);
            g.step(if keep { Choice::Stop } else { RETURN });
            if !keep {
                g.step(card(id::MARKET));
            }
            assert_eq!(g.legal().contains(&card(id::ROYAL_CARRIAGE)), keep, "{:?}", g.legal());
        }
    }

    #[test]
    fn a_card_played_where_it_lies_is_not_offered() {
        for by in [id::BAND_OF_MISFITS, id::OVERLORD] {
            let mut g = game(&PILES, &[by]);
            g.play(by);
            g.step(Choice::Stop);
            g.step(card(id::SMITHY));
            g.step(WAY);
            assert!(g.past_actions(), "{:?}", g.asks());
            assert_eq!((g.count(Loc::InPlay(P0), by), g.size(Loc::Discard(P0))), (1, 0));
        }
    }

    /// The Estate goes back, and a card costing three is gained.
    #[test]
    fn an_inherited_estate_goes_back_for_a_card_costing_three() {
        let mut g = Game::traits(&["Smithy"], &["Way of the Butterfly", "Inheritance"], &[]);
        g.arrange(P0, &[id::GOLD, id::GOLD, id::COPPER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        g.step(card(id::INHERITANCE));
        while g.turn().0 != P0 || g.turn().2 == 1 {
            g.next_turn();
        }
        g.arrange(P0, &[id::ESTATE], &DECK, &[], &[]);
        g.action_phase();
        let pile = g.count(Loc::Supply, id::ESTATE);
        by_way(&mut g, id::ESTATE);
        g.step(RETURN);
        assert_eq!((g.count(Loc::Supply, id::ESTATE), discarded(&g, id::SILVER)), (pile + 1, 1));
    }

    /// The possessed player's card goes back and the possessor gains the other.
    #[test]
    fn in_a_possessed_turn_the_possessor_gains() {
        let mut g = game(&["Smithy", "Possession"], &[id::POSSESSION]);
        g.arrange(P1, &[id::SMITHY], &DECK, &[], &[]);
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        by_way(&mut g, id::SMITHY);
        assert_eq!(g.actor(), Some(P0));
        // The Duchy is the one card at five, so the run loop takes it.
        g.step(RETURN);
        assert_eq!((discarded(&g, id::DUCHY), g.count(Loc::Discard(P1), id::DUCHY)), (1, 0));
    }

    /// A Potion stays in the cost: a University (2 and a Potion) gives a card at 3 and a Potion,
    /// not a Silver.
    #[test]
    fn a_potion_in_the_cost_stays_there() {
        let mut g = game(&["University", "Familiar", "Smithy"], &[id::UNIVERSITY]);
        by_way(&mut g, id::UNIVERSITY);
        g.step(RETURN);
        g.step(Choice::Stop);
        assert_eq!(discarded(&g, id::FAMILIAR), 1);
    }

    /// The cost is the one at the gain: under a Highway the Smithy costs 3 and a Duchy 4.
    #[test]
    fn the_costs_are_those_of_the_turn() {
        let mut g = game(&["Smithy", "Highway", "Market"], &[id::HIGHWAY, id::SMITHY]);
        g.play(id::HIGHWAY);
        g.step(Choice::Stop);
        by_way(&mut g, id::SMITHY);
        g.step(RETURN);
        assert_eq!(g.legal(), vec![card(id::DUCHY), card(id::HIGHWAY), card(id::MARKET)]);
    }

    #[test]
    fn a_card_with_no_pile_is_not_offered() {
        let mut g = game(&PILES, &[id::SMITHY]);
        g.unpile(id::SMITHY);
        by_way(&mut g, id::SMITHY);
        assert!(g.past_actions(), "{:?}", g.asks());
        assert_eq!((g.count(Loc::InPlay(P0), id::SMITHY), g.size(Loc::Discard(P0))), (1, 0));
    }

    /// A Cheap Market costs four, as the Smithy does, though it is printed at five.
    #[test]
    fn a_cheap_pile_is_compared_at_its_lowered_cost() {
        let mut g = Game::traits(&PILES, &["Way of the Butterfly"], &[("Cheap", "Market")]);
        g.arrange(P0, &[id::SMITHY], &DECK, &[], &[]);
        g.action_phase();
        by_way(&mut g, id::SMITHY);
        g.step(RETURN);
        assert_eq!(g.legal(), [id::DUCHY, id::ROYAL_CARRIAGE, id::BAND_OF_MISFITS].map(card));
    }

    /// The return and the gain are public and say nothing of the hand.
    #[test]
    fn the_other_player_learns_nothing_of_the_hand() {
        let [mut a, mut b] = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(x, y)| {
            let mut g = Game::traits(&["Smithy", "Market"], &["Way of the Butterfly"], &[]);
            g.arrange(P0, &[id::SMITHY, x], &[y, id::COPPER], &[], &[]);
            g.action_phase();
            by_way(&mut g, id::SMITHY);
            g
        });
        assert!(a.s.observe(P1) == b.s.observe(P1));
        for g in [&mut a, &mut b] {
            g.step(RETURN);
            g.step(card(id::MARKET));
        }
        assert!(a.s.observe(P0) != b.s.observe(P0), "the worlds differ");
        assert!(a.s.observe(P1) == b.s.observe(P1), "the other player told them apart");
    }
}
