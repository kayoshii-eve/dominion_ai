use crate::card::prelude::*;

pub(crate) struct SilverMine;

/// A choice of pile, so "play all" leaves it (`docs/rules/cards/plunder.md`, Silver Mine).
impl Behavior for SilverMine {
    const ID: CardId = id::SILVER_MINE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, SilverMine>, me: Me) {
    h.plan().ask(Gain { me });
}

/// Required: with no Supply Treasure cheaper than this card there is no legal choice and the
/// effect ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Gain {
    me: Me,
}

impl Decide<SilverMine> for Gain {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    /// This card's cost at the time of the gain.
    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::TREASURE) && s.cost_of(card).lt(s.cost_of(self.me.card()))
    }

    fn resume(self, h: Hook<'_, SilverMine>, card: Slot) {
        h.plan().gain(self.me.owner(), card, GainTo::Hand);
    }
}

frames!(SilverMine => enum Frame {
    ask Gain(Gain),
});
holds!(Gain { me });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Silver Mine", "Astrolabe", "Possession", "Royal Carriage"];

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 12], &[], &[]);
        g.until(P0, Phase::Treasure);
        g
    }

    /// PL p.7: a Supply Treasure cheaper than this card, to hand, where it can be played at
    /// once; its own price is not cheaper than itself.
    #[test]
    fn gains_a_cheaper_treasure_to_hand() {
        let mut g = ready(&[id::SILVER_MINE]);
        g.play(id::SILVER_MINE);
        assert_eq!(offered(&g.legal()), [Some("Copper"), Some("Silver"), Some("Potion"), Some("Astrolabe")]);
        g.refused(card(id::SILVER_MINE));
        g.refused(card(id::GOLD));
        g.refused(Choice::Stop);
        g.step(card(id::SILVER));
        assert_eq!((g.count(Loc::Hand(P0), id::SILVER), g.coins()), (1, 0));
        g.play(id::SILVER);
        assert_eq!(g.coins(), 2);
    }

    /// With every cheaper Treasure pile empty nothing is gained.
    #[test]
    fn gains_nothing_when_the_cheaper_piles_are_empty() {
        let mut g = ready(&[id::SILVER_MINE, id::COPPER]);
        for (c, n) in [(id::COPPER, 46), (id::SILVER, 40), (id::ASTROLABE, 10), (id::POTION, 16)] {
            g.drain(c, n);
        }
        g.play(id::SILVER_MINE);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::COPPER)), (1, 1));
    }

    /// The possessor chooses, and gains the card (Dominion-Alchemy-Rules p.5).
    #[test]
    fn in_a_possessed_turn_the_possessor_gains() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[id::SILVER_MINE], &[id::COPPER; 12], &[], &[]);
        g.until(P1, Phase::Treasure);
        assert_eq!(g.actor(), Some(P0));
        g.play(id::SILVER_MINE);
        g.step(card(id::SILVER));
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.count(Loc::Hand(P1), id::SILVER)), (1, 0));
    }
}
