//! A card and two Actions. Gained, it gains a card that costs less than it does then, from the
//! Supply (Hinterlands-2022 p.3, `docs/rules/cards/hinterlands.md`).

use crate::card::prelude::*;

pub(crate) struct BorderVillage;

impl Behavior for BorderVillage {
    const ID: CardId = id::BORDER_VILLAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, BorderVillage>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(2);
}

fn gained(h: Hook<'_, BorderVillage>, f: Fired) {
    if let Some(border) = f.moved {
        h.plan().ask(Cheaper { owner: f.player, border });
    }
}

/// Required; with no cheaper card in the Supply the effect ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Cheaper {
    owner: Player,
    border: Slot,
}

impl Decide<BorderVillage> for Cheaper {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).lt(s.cost_of(self.border))
    }

    fn resume(self, h: Hook<'_, BorderVillage>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(BorderVillage => enum Frame {
    ask Cheaper(Cheaper),
});
holds!(Cheaper { owner } cards { border });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Border Village", "Highway", "Nomads", "Lost City", "Port"];

    fn buying(coins: u16) -> Game {
        let mut g = Game::new(&PILES);
        g.buy_phase(P0, &[id::COPPER]);
        g.add_coins(coins - 1);
        // A Buy stays, so the turn does not end with the purchase.
        g.set_buys(2);
        g
    }

    #[test]
    fn each_way_of_playing_it_draws_and_adds_actions() {
        for &host in Host::of(id::BORDER_VILLAGE) {
            let mut g = hosted(host, id::BORDER_VILLAGE, &[], &[]);
            host.again(&mut g);
            let n = host.plays() as u8;
            assert_eq!(g.count(Loc::Hand(P0), id::COPPER), n, "{host:?}");
        }
    }

    /// Bought, it gains a card of at most 5, never a second Border Village; the other card goes
    /// on top of it, and its own ability acts.
    #[test]
    fn gained_it_gains_a_cheaper_card_which_acts_in_turn() {
        let mut g = buying(6);
        g.step(card(id::BORDER_VILLAGE));
        g.refused(card(id::BORDER_VILLAGE));
        g.refused(card(id::GOLD));
        g.step(card(id::NOMADS));
        let discard = [id::BORDER_VILLAGE, id::NOMADS].map(|c| g.count(Loc::Discard(P0), c));
        assert_eq!((discard, g.coins(), g.top_of_discard(P0)), ([1, 1], 2, Some(id::NOMADS)));
    }

    /// Both costs are read when the ability resolves: two Highways take Border Village to 4, so
    /// Gold, at 4 too, is not offered, and Lost City, at 3, is.
    #[test]
    fn the_cost_is_read_when_it_is_gained() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::HIGHWAY, id::HIGHWAY], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::HIGHWAY);
        g.play(id::HIGHWAY);
        g.until(P0, Phase::Buy);
        g.add_coins(4);
        g.set_buys(2);
        g.step(card(id::BORDER_VILLAGE));
        g.refused(card(id::GOLD));
        g.step(card(id::LOST_CITY));
        assert_eq!(g.count(Loc::Discard(P0), id::LOST_CITY), 1);
    }

    #[test]
    fn a_possessor_gains_both() {
        let mut g = possessed(&["Border Village"], &[], &[id::COPPER; 8]);
        g.buy_phase(P1, &[id::COPPER]);
        g.add_coins(5);
        g.step(card(id::BORDER_VILLAGE));
        g.step(card(id::DUCHY));
        let theirs = [id::BORDER_VILLAGE, id::DUCHY].map(|c| g.count(Loc::Discard(P0), c));
        assert_eq!(theirs, [1, 1]);
    }

    #[test]
    fn the_card_drawn_is_hidden_from_the_other_player() {
        alike(P1, drawing(&PILES, id::BORDER_VILLAGE, 1), 1, playing(&[id::BORDER_VILLAGE]));
    }

    /// With every pile of cheaper cards empty the gain asks nothing and the empty piles end the game:
    /// the discard pile holds it and the Copper played.
    #[test]
    fn with_no_cheaper_card_it_gains_alone() {
        let mut g = buying(6);
        for c in [id::COPPER, id::SILVER, id::ESTATE, id::DUCHY, id::CURSE] {
            g.drain(c, g.count(Loc::Supply, c));
        }
        for c in [id::HIGHWAY, id::NOMADS, id::LOST_CITY, id::PORT] {
            g.drain(c, g.count(Loc::Supply, c));
        }
        g.step(card(id::BORDER_VILLAGE));
        let discard = [id::BORDER_VILLAGE, id::COPPER].map(|c| g.count(Loc::Discard(P0), c));
        assert_eq!((discard, g.asks()), ([1, 1], None));
    }

    #[test]
    fn it_draws_through_a_shuffle_and_with_nothing_to_draw() {
        for (discard, drawn) in [(&[id::SILVER][..], 1), (&[], 0)] {
            let mut g = Game::new(&PILES);
            g.arrange(P0, &[id::BORDER_VILLAGE, id::LOST_CITY], &[], &[], discard);
            g.action_phase();
            g.play(id::BORDER_VILLAGE);
            assert_eq!((g.size(Loc::Hand(P0)), g.actions()), (1 + drawn, 2));
        }
    }
}
