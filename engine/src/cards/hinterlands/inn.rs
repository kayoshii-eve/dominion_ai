//! Two cards and two Actions, then two cards of the hand are discarded. Gained, any number of
//! Action cards of the discard pile, itself included, are shown and shuffled into the deck
//! (Hinterlands-2022 p.5, `docs/rules/cards/hinterlands.md`). The deck is shuffled with none
//! shown too (Q-0193).

use crate::card::prelude::*;

pub(crate) struct Inn;

impl Behavior for Inn {
    const ID: CardId = id::INN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, Inn>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.add_actions(2);
    p.pick(Discard { owner: me.owner() });
}

/// Two cards, or the whole hand when it holds fewer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
}

impl Selects<Inn> for Discard {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(2) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Inn>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

fn gained(h: Hook<'_, Inn>, f: Fired) {
    let mut p = h.plan();
    p.look_discard(f.player);
    p.ask(Back { owner: f.player });
}

/// One Action card of the discard pile after another, until the player stops: each is shown on its
/// way onto the deck, and the stop shuffles the deck. The set-aside group the shuffle would take
/// in is empty: no card that holds one gains a card meanwhile.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Back {
    owner: Player,
}

impl Decide<Inn> for Back {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Discard(self.owner))
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.types_of(card).has(Types::ACTION))
    }

    fn resume(self, h: Hook<'_, Inn>, a: Option<Slot>) {
        let mut p = h.plan();
        match a {
            Some(card) => {
                p.discard_to_deck_shown(self.owner, card, 1);
                p.ask(self);
            }
            None => {
                p.shuffle_aside_into_deck(self.owner);
            }
        }
    }
}

frames!(Inn => enum Frame {
    pick Discard(Discard),
    ask Back(Back),
});
holds!(Discard { owner });
holds!(Back { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Inn", "Village", "Nomads", "Possession"];

    fn buying(discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.buy_phase(P0, &[id::COPPER]);
        g.arrange(P0, &[], &[id::GOLD, id::GOLD], &[], discard);
        g.add_coins(4);
        g.set_buys(2);
        g
    }

    #[test]
    fn each_way_of_playing_it_draws_two_and_discards_two() {
        for &host in Host::of(id::INN) {
            let mut g = hosted(host, id::INN, &[id::ESTATE, id::ESTATE], &[]);
            let n = host.plays() as u8;
            for play in 0..n {
                if play == 1 {
                    host.again(&mut g);
                }
                let first = g.legal()[0];
                g.step(first);
                if g.asks().is_some_and(|a| a.1 == Asker::Card(id::INN)) {
                    let next = g.legal()[0];
                    g.step(next);
                }
            }
            assert_eq!(g.size(Loc::Discard(P0)), 2 * u16::from(n), "{host:?}");
        }
    }

    #[test]
    fn it_draws_through_a_shuffle_and_discards_what_a_short_hand_holds() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::INN], &[id::ESTATE], &[], &[]);
        g.action_phase();
        g.play(id::INN);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)), g.actions()), (0, 1, 2));
    }

    /// Bought, it may take itself and the Village; an Estate is not offered, and the rest stays.
    #[test]
    fn gained_it_shuffles_the_chosen_actions_into_the_deck() {
        let mut g = buying(&[id::VILLAGE, id::ESTATE]);
        g.step(card(id::INN));
        g.refused(card(id::ESTATE));
        g.step(card(id::INN));
        g.step(card(id::VILLAGE));
        assert_eq!((g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (4, 1));
        assert_eq!(g.known(P0, Loc::Deck(P0)), 0, "shuffled");
    }

    /// With none chosen the deck is shuffled all the same: nobody knows its top any more.
    #[test]
    fn with_none_chosen_the_deck_is_shuffled_too() {
        let mut g = buying(&[]);
        g.show_top(P0, 2);
        g.step(card(id::INN));
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::Deck(P0)), g.known(P0, Loc::Deck(P0))), (2, 0));
    }

    /// The other player learns the Actions shuffled in and the top of what is left, not which
    /// card lies under it.
    #[test]
    fn the_rest_of_the_discard_pile_is_the_owner_s_to_know() {
        let mut w = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.buy_phase(P0, &[id::COPPER]);
            g.arrange(P0, &[], &[], &[y, id::COPPER], &[id::VILLAGE, x, id::ESTATE]);
            g.hide_discard(P0);
            g.add_coins(4);
            g.set_buys(2);
        });
        w.iter_mut().for_each(|g| {
            g.step(card(id::INN));
        });
        // Inn, the top of the pile, stays: taking it would show what lies under it.
        alike(P1, w, 1, playing(&[id::VILLAGE]));
    }

    /// The possessor gains it, so the pile and the deck are the possessor's.
    #[test]
    fn a_possessor_shuffles_their_own_pile() {
        let mut g = possessed(&["Inn", "Village"], &[], &[id::COPPER; 8]);
        g.buy_phase(P1, &[id::COPPER]);
        g.add_coins(4);
        g.step(card(id::INN));
        assert_eq!(g.asks().map(|a| (a.0, a.1)), Some((P0, Asker::Card(id::INN))));
    }

    /// One card in the deck, then the discard pile shuffled for the second.
    #[test]
    fn it_draws_its_second_card_through_a_shuffle() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::INN, id::ESTATE], &[id::GOLD], &[], &[id::SILVER; 3]);
        g.action_phase();
        g.play(id::INN);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0)), g.size(Loc::Discard(P0))), (3, 2, 0));
        assert_eq!([id::GOLD, id::SILVER].map(|c| g.count(Loc::Hand(P0), c)), [1, 1]);
    }

    /// With no deck, the Inn alone becomes it.
    #[test]
    fn gained_with_an_empty_deck_it_makes_one() {
        let mut g = Game::new(&PILES);
        g.buy_phase(P0, &[id::COPPER]);
        g.arrange(P0, &[], &[], &[], &[]);
        g.add_coins(4);
        g.set_buys(2);
        g.step(card(id::INN));
        g.step(card(id::INN));
        g.close(id::INN);
        assert_eq!((g.count(Loc::Deck(P0), id::INN), g.size(Loc::Discard(P0))), (1, 0));
    }
}
