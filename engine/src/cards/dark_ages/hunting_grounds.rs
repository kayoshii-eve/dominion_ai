//! Played: four cards. Trashed itself, it gains its trasher a Duchy or three Estates, at the
//! trasher's choice, an empty pile included (Dominion-Rules-DarkAges p.7).

use crate::card::prelude::*;

pub(crate) struct HuntingGrounds;

impl Behavior for HuntingGrounds {
    const ID: CardId = id::HUNTING_GROUNDS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: trashed }];
}

fn play(h: Hook<'_, HuntingGrounds>, me: Me) {
    h.plan().draw(me.owner(), 4);
}

fn trashed(h: Hook<'_, HuntingGrounds>, f: Fired) {
    h.plan().ask(Choose { owner: f.player });
}

modes!(
    pub(crate) enum Land {
        Duchy,
        Estates,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<HuntingGrounds> for Choose {
    type Answer = Land;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, HuntingGrounds>, a: Land) {
        let (card, n) = match a {
            Land::Duchy => (id::DUCHY, 1),
            Land::Estates => (id::ESTATE, 3),
        };
        let Some(card) = h.state().slot_of(card) else { return };
        let mut p = h.plan();
        for _ in 0..n {
            p.gain(self.owner, card, GainTo::Discard);
        }
    }
}

frames!(HuntingGrounds => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Hunting Grounds", "Chapel", "Bandit", "Market Square", "Remodel"];
    const PICK: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::HUNTING_GROUNDS), 0));

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[id::COPPER; 6], &[]);
        g.action_phase();
        g
    }

    fn trashed() -> Game {
        let mut g = ready(&[id::CHAPEL, id::HUNTING_GROUNDS, id::COPPER], &[]);
        g.play(id::CHAPEL);
        g.step(card(id::HUNTING_GROUNDS));
        g.close(id::CHAPEL);
        assert_eq!((g.asks(), g.legal()), (PICK, vec![Choice::Mode(0), Choice::Mode(1)]));
        g
    }

    #[test]
    fn hunting_grounds_draws_four_cards() {
        let mut g = ready(&[id::HUNTING_GROUNDS], &[id::GOLD; 5]);
        g.play(id::HUNTING_GROUNDS);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.actions()), (4, 0));
    }

    /// Dominion-Rules-DarkAges p.7: a Duchy, or three Estates.
    #[test]
    fn trashed_it_gains_a_duchy_or_three_estates() {
        for (mode, want) in [(0, [1, 0]), (1, [0, 3])] {
            let mut g = trashed();
            g.step(Choice::Mode(mode));
            assert!(g.past_actions());
            assert_eq!([id::DUCHY, id::ESTATE].map(|c| g.count(Loc::Discard(P0), c)), want);
        }
    }

    /// The same page: with a pile short, the choice stands and gains what is there.
    #[test]
    fn a_short_pile_can_be_chosen_and_gives_what_it_has() {
        for (mode, left) in [(0, 0), (1, 2)] {
            let mut g = trashed();
            let c = [id::DUCHY, id::ESTATE][mode as usize];
            g.drain(c, g.count(Loc::Supply, c) - left);
            assert_eq!(g.legal(), [Choice::Mode(0), Choice::Mode(1)]);
            g.step(Choice::Mode(mode));
            assert!(g.past_actions());
            assert_eq!((g.size(Loc::Discard(P0)), g.count(Loc::Discard(P0), c)), (u16::from(left), left));
        }
    }

    /// Two trashed at once each ask; the answers are apart.
    #[test]
    fn two_trashed_at_once_choose_apart() {
        let mut g = ready(&[id::CHAPEL, id::HUNTING_GROUNDS, id::HUNTING_GROUNDS], &[]);
        g.play(id::CHAPEL);
        g.step(card(id::HUNTING_GROUNDS));
        g.step(card(id::HUNTING_GROUNDS));
        g.step(Choice::Mode(0));
        assert_eq!(g.asks(), PICK);
        g.step(Choice::Mode(1));
        assert!(g.past_actions());
        assert_eq!([id::DUCHY, id::ESTATE].map(|c| g.count(Loc::Discard(P0), c)), [1, 3]);
    }

    /// The choice shows the other player nothing of the hand or the deck: the worlds differ there.
    #[test]
    fn the_choice_shows_nothing_else() {
        let pair = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::CHAPEL, id::HUNTING_GROUNDS, x], &[id::COPPER, id::COPPER, id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        alike(P1, pair, 0, playing(&[id::CHAPEL, id::HUNTING_GROUNDS]));
    }
}
