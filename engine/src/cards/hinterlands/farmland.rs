//! 2 points. Gained, a card from hand is trashed and one costing exactly two more is gained,
//! never a Farmland (Hinterlands-2022 p.4, `docs/rules/cards/hinterlands.md`).

use crate::card::prelude::*;

pub(crate) struct Farmland;

impl Behavior for Farmland {
    const ID: CardId = id::FARMLAND;
    const SCORE: Option<ScoreFn> = Some(score);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn score(_s: &State, _p: Player) -> i16 {
    2
}

fn gained(h: Hook<'_, Farmland>, f: Fired) {
    h.plan().ask(TrashOne { owner: f.player });
}

/// Required while the hand holds a card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Farmland> for TrashOne {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Farmland>, card: Slot) {
        let cost = h.state().cost_of(card).plus(2);
        let mut p = h.plan();
        p.trash(self.owner, card, Loc::Hand(self.owner));
        p.ask(TwoMore { owner: self.owner, cost });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TwoMore {
    owner: Player,
    cost: Cost,
}

impl Decide<Farmland> for TwoMore {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card) == self.cost && s.id(card) != id::FARMLAND
    }

    fn resume(self, h: Hook<'_, Farmland>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Farmland => enum Frame {
    ask TrashOne(TrashOne),
    ask TwoMore(TwoMore),
});
holds!(TrashOne { owner });
holds!(TwoMore { owner } cards { cost });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Farmland", "Border Village", "Nomads", "Chapel", "Possession"];

    fn buying(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Buy);
        g.add_coins(6);
        g.set_buys(2);
        g.step(card(id::FARMLAND));
        g
    }

    /// Nomads (4) becomes Border Village (6), which gains in turn: two points stay.
    #[test]
    fn gained_it_trashes_one_and_gains_exactly_two_more() {
        let mut g = buying(&[id::NOMADS, id::ESTATE]);
        g.step(card(id::NOMADS));
        assert_eq!(g.coins(), 2, "Nomads trashed");
        g.refused(card(id::FARMLAND));
        g.refused(card(id::DUCHY));
        g.step(card(id::BORDER_VILLAGE));
        g.step(card(id::SILVER));
        let gained = [id::FARMLAND, id::BORDER_VILLAGE, id::SILVER].map(|c| g.count(Loc::Discard(P0), c));
        assert_eq!((gained, g.count(Loc::Trash, id::NOMADS)), ([1, 1, 1], 1));
    }

    /// An Estate (2) gives a card of 4, and with no card two dearer the trash stands alone; an
    /// empty hand gives neither.
    #[test]
    fn with_no_fitting_card_or_an_empty_hand() {
        // One card and one card to gain: the engine takes both without asking.
        let g = buying(&[id::GOLD]);
        assert_eq!((g.count(Loc::Trash, id::GOLD), g.count(Loc::Discard(P0), id::PROVINCE)), (1, 1));
        let g = buying(&[]);
        assert_eq!(
            (g.count(Loc::Discard(P0), id::FARMLAND), g.asks().map(|a| a.1)),
            (1, Some(Asker::Turn(Phase::Buy)))
        );
        let g = buying(&[id::PROVINCE]);
        assert_eq!((g.count(Loc::Trash, id::PROVINCE), g.count(Loc::Discard(P0), id::FARMLAND)), (1, 1));
    }

    #[test]
    fn it_counts_two_points() {
        assert_eq!(super::score(&Game::new(&PILES).s, P0), 2);
    }

    #[test]
    fn a_possessor_trashes_from_their_own_hand() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION, id::ESTATE], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::GOLD], &[id::COPPER; 8], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.until(P1, Phase::Buy);
        g.add_coins(6);
        g.step(card(id::FARMLAND));
        assert_eq!(g.count(Loc::Discard(P0), id::FARMLAND), 1);
        let asked = g.asks().map(|a| (a.0, a.1));
        assert_ne!(asked, Some((P1, Asker::Card(id::FARMLAND))), "the gain is the possessor's");
    }

    /// The one card two dearer is out: the Gold is trashed all the same.
    #[test]
    fn with_the_fitting_pile_empty_the_card_is_still_trashed() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::GOLD], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Buy);
        g.drain(id::PROVINCE, g.count(Loc::Supply, id::PROVINCE));
        g.add_coins(6);
        g.set_buys(2);
        g.step(card(id::FARMLAND));
        assert_eq!((g.count(Loc::Trash, id::GOLD), g.size(Loc::Discard(P0))), (1, 1));
    }
}
