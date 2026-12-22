//! Trash a card from hand; gain by its types: a Duchy for an Action, a Transmute for a
//! Treasure, a Gold for a Victory card (Dominion-Alchemy-Rules p.6).

use crate::card::prelude::*;

pub(crate) struct Transmute;

impl Behavior for Transmute {
    const ID: CardId = id::TRANSMUTE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Transmute>, me: Me) {
    h.plan().ask(TrashOne { owner: me.owner() });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Transmute> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    /// The types are those the card has when trashed; every one that applies gains, in this
    /// order, and an empty pile gives nothing.
    fn resume(self, h: Hook<'_, Transmute>, card: Slot) {
        let s = h.state();
        let types = s.types_of(card);
        let gains = [(Types::ACTION, id::DUCHY), (Types::TREASURE, id::TRANSMUTE), (Types::VICTORY, id::GOLD)]
            .map(|(t, gain)| if types.has(t) { s.slot_of(gain) } else { None });
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        for gain in gains.into_iter().flatten() {
            p.gain(self.owner, gain, GainTo::Discard);
        }
    }
}

frames!(Transmute => enum Frame {
    ask TrashOne(TrashOne),
});
holds!(TrashOne { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::Step;

    const PILES: [&str; 8] =
        ["Transmute", "Throne Room", "Village", "Gardens", "Familiar", "Overlord", "Astrolabe", "Royal Carriage"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.ask_everything();
        g.arrange(P0, hand, &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g
    }

    /// Duchies, Transmutes and Golds in P0's discard pile.
    fn gained(g: &Game) -> [u8; 3] {
        [id::DUCHY, id::TRANSMUTE, id::GOLD].map(|c| g.count(Loc::Discard(P0), c))
    }

    #[test]
    fn gains_by_the_type_of_the_trashed_card() {
        for (c, want) in [
            (id::VILLAGE, [1, 0, 0]),
            (id::FAMILIAR, [1, 0, 0]),
            (id::OVERLORD, [1, 0, 0]),
            (id::COPPER, [0, 1, 0]),
            (id::ASTROLABE, [0, 1, 0]),
            (id::GARDENS, [0, 0, 1]),
            (id::ESTATE, [0, 0, 1]),
            (id::CURSE, [0, 0, 0]),
        ] {
            let mut g = ready(&[id::TRANSMUTE, c]);
            g.play(id::TRANSMUTE);
            g.step(card(c));
            assert_eq!((gained(&g), g.count(Loc::Trash, c) > 0), (want, true), "{}", c.name());
        }
    }

    /// An empty hand trashes and gains nothing; an empty pile gives nothing.
    #[test]
    fn with_an_empty_hand_or_an_empty_pile() {
        let mut g = ready(&[id::TRANSMUTE]);
        g.play(id::TRANSMUTE);
        assert_eq!(gained(&g), [0, 0, 0]);
        let mut g = ready(&[id::TRANSMUTE, id::VILLAGE]);
        g.drain(id::DUCHY, 8);
        g.play(id::TRANSMUTE);
        g.step(card(id::VILLAGE));
        assert_eq!((gained(&g), g.count(Loc::Trash, id::VILLAGE)), ([0, 0, 0], 1));
    }

    /// Under Inheritance an Estate is an Action and a Victory card: a Duchy, then a Gold.
    #[test]
    fn an_inherited_estate_gains_a_duchy_and_a_gold() {
        let mut g = Game::traits(&PILES, &["Inheritance"], &[]);
        g.ask_everything();
        let k = g.slot(id::VILLAGE);
        g.run_steps(&[Step::Inherit { player: P0, card: Some(k) }]);
        g.arrange(P0, &[id::TRANSMUTE, id::ESTATE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::TRANSMUTE);
        g.step(card(id::ESTATE));
        assert_eq!((gained(&g), g.top_of_discard(P0)), ([1, 0, 1], Some(id::GOLD)));
    }

    #[test]
    fn under_throne_room_and_royal_carriage_it_runs_twice() {
        let mut g = ready(&[id::THRONE_ROOM, id::TRANSMUTE, id::VILLAGE, id::COPPER]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::TRANSMUTE));
        g.step(card(id::VILLAGE));
        g.step(card(id::COPPER));
        assert_eq!(gained(&g), [1, 1, 0]);

        let mut g = Game::new(&PILES);

        g.ask_everything();
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::TRANSMUTE, id::VILLAGE, id::ESTATE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::TRANSMUTE);
        g.step(card(id::VILLAGE));
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(card(id::ESTATE));
        assert_eq!(gained(&g), [1, 0, 1]);
    }

    /// With Cheap the types decide as before; Tomb gives the trasher its token.
    #[test]
    fn with_cheap_and_tomb() {
        let mut g = Game::traits(&PILES, &["Tomb", "Cheap"], &[("Cheap", "Village")]);
        g.ask_everything();
        g.arrange(P0, &[id::TRANSMUTE, id::VILLAGE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::TRANSMUTE);
        g.step(card(id::VILLAGE));
        g.step(card(id::TOMB));
        assert_eq!((gained(&g), g.vp_tokens()), ([1, 0, 0], [1, 0]));
    }

    /// The trash opens Tomb's window while the gain is still planned: both players observe that
    /// state whole.
    #[test]
    fn the_gain_planned_under_tombs_window_is_public() {
        let mut g = Game::traits(&PILES, &["Tomb"], &[]);
        g.ask_everything();
        g.arrange(P0, &[id::TRANSMUTE, id::VILLAGE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::TRANSMUTE);
        g.step(card(id::VILLAGE));
        assert_eq!(gained(&g), [0, 0, 0]);
        assert_eq!([P0, P1].map(|p| g.s.observe(p).unreached()), [0, 0]);
    }

    /// Dominion-Alchemy-Rules p.5: in a possessed turn the card is set aside and the possessor
    /// gains.
    #[test]
    fn in_a_possessed_turn_the_possessor_gains() {
        let mut g = Game::new(&["Transmute", "Possession"]);
        g.ask_everything();
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::TRANSMUTE, id::ESTATE], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::TRANSMUTE);
        g.step(card(id::ESTATE));
        assert_eq!((gained(&g), g.count(Loc::PossessedTrash(P1), id::ESTATE)), ([0, 0, 1], 1));
        assert_eq!(g.count(Loc::Discard(P1), id::GOLD), 0);
    }
}
