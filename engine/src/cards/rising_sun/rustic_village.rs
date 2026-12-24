//! An Omen: a Sun, a card and two Actions; two cards may be discarded for a card. With one card in
//! hand it may be discarded, and draws nothing (RisingSun-2024 p.7).

use crate::card::prelude::*;

pub(crate) struct RusticVillage;

impl Behavior for RusticVillage {
    const ID: CardId = id::RUSTIC_VILLAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, RusticVillage>, me: Me) {
    let mut p = h.plan();
    p.take_sun(me.owner());
    p.draw(me.owner(), 1);
    p.add_actions(2);
    p.ask(Offer { owner: me.owner() });
}

modes!(
    pub(crate) enum Accept {
        DiscardTwo,
    }
);

/// Stop declines. Not offered an empty hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Offer {
    owner: Player,
}

impl Decide<RusticVillage> for Offer {
    type Answer = Option<Accept>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn allows(&self, s: &State, a: Option<Accept>) -> bool {
        a.is_none() || s.size(Loc::Hand(self.owner)) > 0
    }

    fn resume(self, h: Hook<'_, RusticVillage>, a: Option<Accept>) {
        if a.is_some() {
            h.plan().pick(DiscardTwo { owner: self.owner });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardTwo {
    owner: Player,
}

impl Selects<RusticVillage> for DiscardTwo {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(2) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, RusticVillage>, sel: Selection) -> Spent {
        let two = sel.len() == 2;
        let mut p = h.plan();
        let spent = p.discard_selected(sel);
        if two {
            p.draw(self.owner, 1);
        }
        spent
    }
}

frames!(RusticVillage => enum Frame {
    ask Offer(Offer),
    pick DiscardTwo(DiscardTwo),
});
holds!(Offer { owner });
holds!(DiscardTwo { owner });

/// The Omen's own effects, and the Prophecy that comes with an Omen.
#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::{Kingdom, SetupError};

    const RUSTIC: Choice = Choice::Card(id::RUSTIC_VILLAGE);
    const TWO: Choice = Choice::Mode(0);

    /// Answers the picks of the two cards, each with `c` while it is offered.
    fn discard(g: &mut Game, c: CardId) {
        while g.asks().map(|a| a.1) == Some(Asker::Card(id::RUSTIC_VILLAGE)) && !g.legal().contains(&TWO) {
            let legal = g.legal();
            g.step(if legal.contains(&card(c)) { card(c) } else { legal[0] });
        }
    }

    #[test]
    fn each_play_takes_a_sun_a_card_two_actions_and_offers_a_card_for_two() {
        for &host in Host::of(id::RUSTIC_VILLAGE) {
            let mut g = hosted(host, id::RUSTIC_VILLAGE, &[id::ESTATE; 4], &[id::GOLD, id::GOLD, id::GOLD, id::GOLD]);
            for play in 1..=host.plays() {
                if play == 2 {
                    host.again(&mut g);
                }
                assert_eq!(u16::from(5 - g.sun()), play, "{host:?}: the Sun comes first");
                g.accepted(&[TWO, Choice::Stop]);
                g.step(TWO);
                discard(&mut g, id::ESTATE);
            }
            assert_eq!(u16::from(g.count(Loc::Hand(P0), id::GOLD)), 2 * host.plays(), "{host:?}");
            assert_eq!(u16::from(g.count(Loc::Discard(P0), id::ESTATE)), 2 * host.plays(), "{host:?}");
        }
    }

    /// The card drawn can be one of the two. One card alone may go, and draws nothing; declining
    /// draws nothing; an empty hand is not asked.
    #[test]
    fn only_two_cards_discarded_draw_a_card() {
        let ready = |hand: &[CardId], top: &[CardId]| {
            let mut g = Game::new(&["Rustic Village"]);
            g.arrange(P0, &[&[id::RUSTIC_VILLAGE], hand].concat(), top, &[], &[]);
            g.action_phase();
            g.play(id::RUSTIC_VILLAGE);
            g
        };
        let mut g = ready(&[id::COPPER], &[id::ESTATE, id::GOLD]);
        assert_eq!((g.sun(), g.actions()), (4, 2));
        g.step(TWO);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::GOLD)), (1, 1));

        let mut g = ready(&[id::COPPER], &[id::ESTATE, id::GOLD]);
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0))), (2, 0));

        let mut g = ready(&[], &[id::ESTATE, id::GOLD]);
        g.step(TWO);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)), g.size(Loc::Deck(P0))), (0, 1, 1));

        let g = ready(&[], &[]);
        assert_eq!(g.asks().map(|a| (a.1, a.2)), Some((Asker::Turn(Phase::Buy), 0)), "nothing to discard");
    }

    #[test]
    fn the_other_player_sees_one_of_the_two_cards_discarded() {
        let two = worlds(&["Rustic Village"], id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::RUSTIC_VILLAGE, x, id::COPPER], &[id::COPPER, id::COPPER, y], &[], &[]);
            g.action_phase();
            g.play(id::RUSTIC_VILLAGE);
            g.step(TWO);
        });
        alike_discarding(two, P0, [&[card(id::GOLD), card(id::COPPER)], &[card(id::SILVER), card(id::COPPER)]]);
        unseen(P1, holding(&["Rustic Village"], id::RUSTIC_VILLAGE, 1), &[RUSTIC, Choice::Stop]);
    }

    /// With an Omen a game has one Prophecy with five Suns, without one neither; an Ally can be beside it.
    #[test]
    fn a_game_has_one_prophecy_exactly_when_it_has_an_omen() {
        let start = |k: &Kingdom| k.start(Rules::default(), &mut crate::chance::Rng::new(3));
        let made = |piles: &[&str], l: &[&str]| Kingdom::from_names(piles, l).expect("a kingdom that can be completed");
        let refused = |k: &Kingdom, c: CardId| {
            assert!(matches!(start(k), Err(SetupError::Prophecy { card, .. }) if card == c));
        };
        refused(&made(&["Rustic Village"], &[]), id::RUSTIC_VILLAGE);
        refused(&made(&["Village"], &["Growth"]), id::GROWTH);
        let two = Kingdom::from_names(&["Poet"], &["Growth", "Great Leader"]);
        assert!(matches!(two, Err(SetupError::Prophecy { card: id::GREAT_LEADER, .. })), "{two:?}");
        let sun = |k: &Kingdom| start(k).map(|s| [P0, P1].map(|v| s.observe(v).sun()));
        assert_eq!(sun(&made(&["Rustic Village", "Poet"], &["Growth"])), Ok([5, 5]));
        assert_eq!(sun(&made(&["Underling", "Poet"], &["Growth", "Cave Dwellers"])), Ok([5, 5]));
        assert_eq!(sun(&made(&["Village"], &[])), Ok([0, 0]));
    }

    /// With no Sun left an Omen's Sun does nothing, and the rest of it goes on.
    #[test]
    fn after_the_last_sun_an_omen_takes_none() {
        let mut g = Game::new(&["Rustic Village"]);
        g.arrange(P0, &[id::RUSTIC_VILLAGE, id::RUSTIC_VILLAGE], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.set_sun(1);
        for hand in [2, 2] {
            g.play(id::RUSTIC_VILLAGE);
            g.step(Choice::Stop);
            assert_eq!((g.sun(), g.size(Loc::Hand(P0))), (0, hand));
        }
    }
}
