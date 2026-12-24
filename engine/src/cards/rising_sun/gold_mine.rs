//! A card, an Action and a Buy; then a Gold and four Debt may be taken, the two together, with an
//! empty Gold pile too (`docs/rules/cards/rising_sun.md`, Gold Mine).

use crate::card::prelude::*;

pub(crate) struct GoldMine;

impl Behavior for GoldMine {
    const ID: CardId = id::GOLD_MINE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, GoldMine>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_buys(1);
    p.ask(Dig { owner: me.owner() });
}

modes!(
    pub(crate) enum Vein {
        Leave,
        Take,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Dig {
    owner: Player,
}

impl Decide<GoldMine> for Dig {
    type Answer = Vein;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, GoldMine>, a: Vein) {
        if a == Vein::Take {
            let gold = h.state().slot_of(id::GOLD);
            let mut p = h.plan();
            if let Some(gold) = gold {
                p.gain(self.owner, gold, GainTo::Discard);
            }
            p.take_debt(4);
        }
    }
}

frames!(GoldMine => enum Frame {
    ask Dig(Dig),
});
holds!(Dig { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 2] = ["Gold Mine", "Village"];
    const LEAVE: Choice = Choice::Mode(0);
    const TAKE: Choice = Choice::Mode(1);

    fn played(top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::GOLD_MINE], top, &[], &[]);
        g.action_phase();
        g.play(id::GOLD_MINE);
        g
    }

    fn took(g: &Game) -> (u32, u8) {
        (g.debt(P0), g.count(Loc::Discard(P0), id::GOLD))
    }

    /// RisingSun-2024 p.5: a card, an Action, a Buy; the Gold and the four Debt are one choice.
    #[test]
    fn the_gold_and_the_debt_come_together_or_not_at_all() {
        for (choice, want) in [(TAKE, (6, 1)), (LEAVE, (2, 0))] {
            let mut g = played(&[id::SILVER]);
            assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.buys()), (1, 1, 2));
            assert_eq!(g.legal(), [LEAVE, TAKE]);
            g.set_debt(P0, 2);
            g.step(choice);
            assert_eq!(took(&g), want, "{choice:?}");
        }
    }

    #[test]
    fn with_no_gold_left_and_no_card_the_debt_is_still_offered() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::GOLD_MINE], &[], &[], &[]);
        g.drain(id::GOLD, g.count(Loc::Supply, id::GOLD));
        g.action_phase();
        g.play(id::GOLD_MINE);
        g.step(TAKE);
        assert_eq!(took(&g), (4, 0));
    }

    /// Coins an Action gave may pay before the Gold or after it: both lines are offered.
    #[test]
    fn debt_is_paid_before_the_gold_and_after_it() {
        let mut g = played(&[id::SILVER]);
        g.add_coins(1);
        g.set_debt(P0, 1);
        assert_eq!(g.legal(), [LEAVE, TAKE, Choice::PAY_DEBT]);
        g.step(TAKE);
        assert!(g.legal().contains(&Choice::PAY_DEBT), "at the next Action decision");
        g.until(P0, Phase::Treasure);
        assert!(g.legal().contains(&Choice::PAY_DEBT));
        g.step(Choice::PAY_DEBT);
        assert_eq!((g.debt(P0), g.coins()), (4, 0));
    }

    #[test]
    fn each_way_of_playing_it_asks_each_play() {
        for &host in Host::of(id::GOLD_MINE) {
            let mut g = hosted(host, id::GOLD_MINE, &[], &[]);
            for _ in 0..host.plays() {
                g.step(TAKE);
                if g.legal().contains(&card(id::ROYAL_CARRIAGE)) {
                    host.again(&mut g);
                }
            }
            let n = host.plays();
            let (debt, gold) = took(&g);
            assert_eq!((debt, gold as u16, g.buys() as u16), (4 * u32::from(n), n, 1 + n), "{host:?}");
        }
    }

    #[test]
    fn in_a_possessed_turn_the_possessor_takes_both() {
        let mut g = possessed(&["Gold Mine"], &[id::GOLD_MINE], &[id::COPPER; 8]);
        g.play(id::GOLD_MINE);
        g.step(TAKE);
        assert_eq!((g.debt(P0), g.debt(P1), g.count(Loc::Discard(P0), id::GOLD)), (4, 0, 1));
    }
}
