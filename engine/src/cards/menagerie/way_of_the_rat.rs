//! A Way. Its player may discard a Treasure to gain a copy of the played card from the Supply
//! (Menagerie rulebook 2025 p.14). The Treasure may go when no copy can be gained (Q-0129).

use crate::card::prelude::*;

pub(crate) struct WayOfTheRat;

impl Behavior for WayOfTheRat {
    const ID: CardId = id::WAY_OF_THE_RAT;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheRat>, me: Me) {
    h.plan().ask(DiscardTreasure { owner: me.owner(), copy: me.card() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardTreasure {
    owner: Player,
    /// The kind of the card played by the Way.
    copy: Slot,
}

impl Decide<WayOfTheRat> for DiscardTreasure {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::TREASURE))
    }

    fn resume(self, h: Hook<'_, WayOfTheRat>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let in_supply = h.state().in_supply(self.copy);
        let mut p = h.plan();
        p.discard(self.owner, card, Loc::Hand(self.owner));
        if in_supply {
            p.gain(self.owner, self.copy, GainTo::Discard);
        }
    }
}

frames!(WayOfTheRat => enum Frame {
    ask DiscardTreasure(DiscardTreasure),
});
holds!(DiscardTreasure { owner } cards { copy });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const WAY: Choice = Choice::Card(id::WAY_OF_THE_RAT);

    /// A game with this Way alone; P0 holds `hand` over `top`, at the Action phase.
    fn game(piles: &[&str], hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::traits(piles, &["Way of the Rat"], &[]);
        g.arrange(P0, hand, top, discard, &[]);
        g.action_phase();
        g
    }

    #[test]
    fn a_treasure_buys_a_copy_of_the_played_card_and_may_be_kept() {
        for take in [true, false] {
            let mut g = game(&["Smithy"], &[id::SMITHY, id::COPPER, id::ESTATE], &[id::COPPER; 3], &[]);
            g.play(id::SMITHY);
            g.step(WAY);
            assert_eq!(g.legal(), vec![Choice::Stop, card(id::COPPER)]);
            g.step(if take { card(id::COPPER) } else { Choice::Stop });
            let got = u8::from(take);
            assert_eq!(g.count(Loc::Discard(P0), id::SMITHY), got);
            assert_eq!(g.count(Loc::Discard(P0), id::COPPER), got);
            assert_eq!(g.count(Loc::Hand(P0), id::COPPER), 1 - got);
        }
    }

    /// An empty pile: the Treasure may still go, and nothing is gained.
    #[test]
    fn with_the_pile_empty_the_treasure_goes_for_nothing() {
        let mut g = game(&["Smithy"], &[id::SMITHY, id::COPPER], &[id::COPPER; 3], &[]);
        g.drain(id::SMITHY, 10);
        g.play(id::SMITHY);
        g.step(WAY);
        g.step(card(id::COPPER));
        assert_eq!((g.count(Loc::Discard(P0), id::COPPER), g.count(Loc::Discard(P0), id::SMITHY)), (1, 0));
    }

    #[test]
    fn setup_refuses_it_with_inheritance_and_a_second_way() {
        for other in ["Inheritance", "Way of the Ox", "Way of the Mouse"] {
            let k = crate::setup::Kingdom::from_names(&["Smithy"], &["Way of the Rat", other]);
            assert!(matches!(k, Err(crate::setup::SetupError::Way { .. })), "{other}: {k:?}");
        }
    }

    /// The discarded Treasure is shown, the rest of the hand is not: the worlds swap a card
    /// kept in hand with one in the deck.
    #[test]
    fn the_other_player_sees_the_treasure_discarded_and_nothing_kept() {
        let [mut a, mut b] = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(x, y)| {
            let mut g = game(&["Smithy"], &[id::SMITHY, id::COPPER, x], &[y, id::COPPER], &[]);
            g.play(id::SMITHY);
            g.step(WAY);
            g
        });
        assert!(a.s.observe(P1) == b.s.observe(P1));
        a.step(card(id::COPPER));
        b.step(card(id::COPPER));
        assert_eq!(a.seen(P1, Loc::Discard(P0), id::COPPER), 1);
        assert!(a.s.observe(P0) != b.s.observe(P0), "the worlds differ");
        assert!(a.s.observe(P1) == b.s.observe(P1), "the other player told them apart");
    }
}
