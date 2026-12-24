//! A card and an Action; then the top card of the deck is revealed and goes to the hand when it
//! costs five coins or more, whatever else it costs (Dominion-Empires-Rules p.10).

use crate::card::prelude::*;

pub(crate) struct Patrician;

impl Behavior for Patrician {
    const ID: CardId = id::PATRICIAN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Patrician>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.reveal_in_place(me.owner(), 1);
    p.then(Revealed { owner: me.owner() });
}

/// The cost is read as it is now, by its coins. No decision.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Revealed {
    owner: Player,
}

impl Then<Patrician> for Revealed {
    fn resume(self, h: Hook<'_, Patrician>) {
        let s = h.state();
        if s.known_top(self.owner, 0).is_some_and(|k| s.cost_of(k).coins >= 5) {
            h.plan().top_to_hand(self.owner);
        }
    }
}

frames!(Patrician => enum Frame {
    then Revealed(Revealed),
});
holds!(Revealed { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    fn played(top: &[CardId], piles: &[&str]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, &[id::PATRICIAN], top, &[], &[]);
        g.action_phase();
        g.play(id::PATRICIAN);
        g
    }

    /// Empires p.10: a card and an Action; the revealed card goes to the hand from five coins up,
    /// Debt being no coins, and stays on the deck otherwise. Both players have seen it.
    #[test]
    fn a_card_of_five_coins_goes_to_the_hand() {
        let four = (id::SMITHY, false);
        for (top, taken) in [(id::GOLD, true), (id::DUCHY, true), four, (id::SILVER, false), (id::CITY_QUARTER, false)]
        {
            let g = played(&[id::COPPER, top, id::COPPER], &["Patrician", "City Quarter", "Smithy"]);
            assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (1, 1 + u16::from(taken)), "{}", top.name());
            let at = if taken { Loc::Hand(P0) } else { Loc::Deck(P0) };
            assert_eq!(g.seen(P1, at, top), 1);
        }
    }

    #[test]
    fn with_no_card_to_reveal() {
        let g = played(&[id::GOLD], &["Patrician"]);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (1, 1, 0));
    }

    /// Both players see the card revealed and nothing under it.
    #[test]
    fn nothing_under_the_revealed_card_is_learned() {
        let world = |second: CardId, third: CardId| {
            let mut g = Game::new(&["Patrician"]);
            g.arrange(P0, &[id::PATRICIAN], &[id::COPPER, id::SILVER, second, third], &[], &[]);
            g.action_phase();
            g.play(id::PATRICIAN);
            g
        };
        let (a, b) = (world(id::GOLD, id::DUCHY), world(id::DUCHY, id::GOLD));
        assert_eq!(a.s.observe(P1), b.s.observe(P1));
        assert_ne!(a.s.observe(P0), b.s.observe(P0), "their owner put them there");
    }
}
