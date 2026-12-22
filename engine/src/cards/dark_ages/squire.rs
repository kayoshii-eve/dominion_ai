//! Played: one coin, then two Actions, two Buys, or a Silver. Trashed itself, it gains its
//! trasher an Attack card from the Supply, of any cost (Dominion-Rules-DarkAges p.10).

use crate::card::prelude::*;

pub(crate) struct Squire;

impl Behavior for Squire {
    const ID: CardId = id::SQUIRE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: trashed }];
}

fn play(h: Hook<'_, Squire>, me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.ask(Choose { owner: me.owner() });
}

fn trashed(h: Hook<'_, Squire>, f: Fired) {
    h.plan().ask(GainAttack { owner: f.player });
}

modes!(
    pub(crate) enum Boost {
        Actions,
        Buys,
        Silver,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Squire> for Choose {
    type Answer = Boost;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Squire>, a: Boost) {
        let silver = h.state().slot_of(id::SILVER);
        let mut p = h.plan();
        match (a, silver) {
            (Boost::Actions, _) => p.add_actions(2),
            (Boost::Buys, _) => p.add_buys(2),
            (Boost::Silver, Some(silver)) => p.gain(self.owner, silver, GainTo::Discard),
            (Boost::Silver, None) => return,
        };
    }
}

/// Required; with no Attack in the Supply the effect ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainAttack {
    owner: Player,
}

impl Decide<Squire> for GainAttack {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.types_of(card).has(Types::ATTACK)
    }

    fn resume(self, h: Hook<'_, Squire>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Squire => enum Frame {
    ask Choose(Choose),
    ask GainAttack(GainAttack),
});
holds!(Choose { owner });
holds!(GainAttack { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Squire", "Chapel", "Market Square", "Witch", "Militia", "Throne Room"];
    /// The question of a window in P0's Action phase.
    const WINDOW: Option<(Player, Asker, u8)> = Some((P0, Asker::Turn(Phase::Action), 1));
    const PICK: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::SQUIRE), 1));

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[id::COPPER; 6], &[]);
        g.action_phase();
        g
    }

    /// Dominion-Rules-DarkAges p.10: a coin, and one of the three, chosen after it.
    #[test]
    fn squire_gives_a_coin_and_one_of_three_things() {
        let ends: Vec<_> = (0..3)
            .map(|mode| {
                let mut g = ready(&[id::SQUIRE, id::COPPER], &[]);
                g.play(id::SQUIRE);
                assert_eq!((g.asks(), g.coins()), (Some((P0, Asker::Card(id::SQUIRE), 0)), 1));
                g.refused(Choice::Stop);
                g.step(Choice::Mode(mode));
                (g.actions(), g.buys(), g.count(Loc::Discard(P0), id::SILVER))
            })
            .collect();
        assert_eq!(ends, [(2, 1, 0), (0, 3, 0), (0, 1, 1)]);
    }

    /// The same page: trashed, it gains an Attack of any cost; only the Attacks with cards left,
    /// and one must be taken.
    #[test]
    fn a_trashed_squire_gains_an_attack_from_the_supply() {
        let mut g = ready(&[id::CHAPEL, id::SQUIRE, id::COPPER], &[]);
        g.play(id::CHAPEL);
        g.step(card(id::SQUIRE));
        g.close(id::CHAPEL);
        assert_eq!((g.asks(), offered(&g.legal())), (PICK, vec![Some("Witch"), Some("Militia")]));
        g.refused(Choice::Stop);
        g.refused(card(id::CHAPEL));
        let mut taken = g;
        taken.step(card(id::WITCH));
        assert!(taken.past_actions());
        assert_eq!(taken.count(Loc::Discard(P0), id::WITCH), 1);
    }

    /// With every Attack pile empty the trash asks nothing.
    #[test]
    fn with_no_attack_left_a_trashed_squire_gains_nothing() {
        let mut g = ready(&[id::CHAPEL, id::SQUIRE, id::COPPER], &[]);
        for c in [id::WITCH, id::MILITIA] {
            g.drain(c, g.count(Loc::Supply, c));
        }
        g.play(id::CHAPEL);
        g.step(card(id::SQUIRE));
        g.close(id::CHAPEL);
        assert!(g.past_actions(), "{:?}", g.asks());
        assert_eq!(g.size(Loc::Discard(P0)), 0);
    }

    /// `docs/rules/turn-structure.md` W3: with a Market Square in hand the holder orders the two,
    /// and either order gives the Gold and the Attack.
    #[test]
    fn a_market_square_and_the_squire_act_in_either_order() {
        for first in [id::SQUIRE, id::MARKET_SQUARE] {
            let mut g = ready(&[id::CHAPEL, id::SQUIRE, id::MARKET_SQUARE], &[]);
            g.play(id::CHAPEL);
            g.step(card(id::SQUIRE));
            g.close(id::CHAPEL);
            assert_eq!((g.asks(), offered(&g.legal())), (WINDOW, vec![Some("Squire"), Some("Market Square")]));
            g.step(card(first));
            if first == id::SQUIRE {
                g.step(card(id::WITCH));
                assert_eq!((g.asks(), offered(&g.legal())), (WINDOW, vec![None, Some("Market Square")]));
                g.step(card(id::MARKET_SQUARE));
            } else {
                assert_eq!(g.asks(), PICK);
                g.step(card(id::WITCH));
            }
            assert!(g.past_actions(), "{:?}", g.asks());
            assert_eq!([id::GOLD, id::WITCH].map(|c| g.count(Loc::Discard(P0), c)), [1, 1]);
        }
    }

    /// Two Squires trashed at once gain an Attack each.
    #[test]
    fn two_squires_trashed_at_once_gain_two_attacks() {
        let mut g = ready(&[id::CHAPEL, id::SQUIRE, id::SQUIRE], &[]);
        g.play(id::CHAPEL);
        g.step(card(id::SQUIRE));
        g.step(card(id::SQUIRE));
        g.step(card(id::WITCH));
        g.step(card(id::MILITIA));
        assert!(g.past_actions(), "{:?}", g.asks());
        assert_eq!([id::WITCH, id::MILITIA].map(|c| g.count(Loc::Discard(P0), c)), [1, 1]);
    }

    /// The gained card and the choice are public; the hand is not. The worlds differ in the card
    /// left in P0's hand and the one on the deck.
    #[test]
    fn a_trashed_squire_shows_nothing_of_the_hand() {
        let pair = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::CHAPEL, id::SQUIRE, x], &[id::COPPER, id::COPPER, id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        alike(P1, pair, 0, playing(&[id::CHAPEL, id::SQUIRE, id::WITCH]));
    }
}
