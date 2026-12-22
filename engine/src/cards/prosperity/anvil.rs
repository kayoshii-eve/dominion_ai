//! A Treasure: one coin; then a Treasure from hand may be discarded to gain a card costing at
//! most four coins (Prosperity-2022 p.4). It asks, so "play all" leaves it in hand.

use crate::card::prelude::*;

pub(crate) struct Anvil;

impl Behavior for Anvil {
    const ID: CardId = id::ANVIL;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, Anvil>, me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.ask(DiscardTreasure { owner: me.owner() });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardTreasure {
    owner: Player,
}

impl Decide<Anvil> for DiscardTreasure {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.types_of(card).has(Types::TREASURE))
    }

    fn resume(self, h: Hook<'_, Anvil>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let mut p = h.plan();
        p.discard(self.owner, card, Loc::Hand(self.owner));
        p.ask(GainUpToFour { owner: self.owner });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainUpToFour {
    owner: Player,
}

impl Decide<Anvil> for GainUpToFour {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).le(Cost::coins(4))
    }

    fn resume(self, h: Hook<'_, Anvil>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Anvil => enum Frame {
    ask DiscardTreasure(DiscardTreasure),
    ask GainUpToFour(GainUpToFour),
});
holds!(DiscardTreasure { owner });
holds!(GainUpToFour { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Anvil", "Village", "Smithy", "Possession"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g
    }

    /// Prosperity-2022 p.4: the coin, then an optional Treasure discarded for a gain of up to
    /// four.
    #[test]
    fn discards_a_treasure_to_gain_up_to_four() {
        let mut g = ready(&[id::ANVIL, id::COPPER, id::ESTATE]);
        g.step(card(id::ANVIL));
        assert_eq!(offered(&g.legal()), [None, Some("Copper")]);
        g.step(card(id::COPPER));
        let legal = g.legal();
        assert!(legal.contains(&card(id::SMITHY)) && !legal.contains(&card(id::DUCHY)), "{legal:?}");
        assert!(!legal.contains(&Choice::Stop), "the gain is required");
        g.step(card(id::SMITHY));
        let zones = (g.count(Loc::Discard(P0), id::COPPER), g.count(Loc::Discard(P0), id::SMITHY), g.coins());
        assert_eq!(zones, (1, 1, 1));
    }

    /// The discard may be declined, and with no Treasure held there is the coin alone; "play
    /// all" does not play it.
    #[test]
    fn declines_and_is_left_by_play_all() {
        let mut g = ready(&[id::ANVIL, id::COPPER]);
        g.step(card(id::ANVIL));
        g.step(Choice::Stop);
        assert_eq!((g.coins(), g.count(Loc::Hand(P0), id::COPPER), g.size(Loc::Discard(P0))), (1, 1, 0));
        let mut g = ready(&[id::ANVIL, id::ESTATE]);
        g.step(card(id::ANVIL));
        assert_eq!((g.coins(), g.size(Loc::Discard(P0))), (1, 0));
        let mut g = ready(&[id::ANVIL, id::COPPER]);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.count(Loc::Hand(P0), id::ANVIL)), (1, 1));
    }

    /// In a possessed turn the possessor chooses and gains.
    #[test]
    fn in_a_possessed_turn() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.arrange(P1, &[id::ANVIL, id::COPPER], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.until(P1, Phase::Treasure);
        g.step(card(id::ANVIL));
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::COPPER));
        g.step(card(id::SMITHY));
        assert_eq!((g.count(Loc::Discard(P0), id::SMITHY), g.count(Loc::Discard(P1), id::COPPER)), (1, 1));
    }

    /// Declining the discard shows nothing of the hand.
    #[test]
    fn a_declined_discard_shows_nothing() {
        // The other card lies unseen in the deck: the Supply is the same in both worlds.
        let seen = |held: CardId, under: CardId| {
            let mut g = Game::new(&PILES);
            g.arrange(P0, &[id::ANVIL, id::COPPER, held], &[under], &[], &[]);
            g.action_phase();
            g.until(P0, Phase::Treasure);
            g.step(card(id::ANVIL));
            g.step(Choice::Stop);
            g.s.observe(P1)
        };
        assert_eq!(seen(id::ESTATE, id::DUCHY), seen(id::DUCHY, id::ESTATE));
    }
}
