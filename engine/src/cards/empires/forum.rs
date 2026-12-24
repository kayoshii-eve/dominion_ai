//! Three cards, an Action and two discards. Gaining it, bought or not, gives a Buy, which is of no
//! use out of its gainer's turn (`docs/rules/cards/empires.md`, Forum).

use crate::card::prelude::*;

pub(crate) struct Forum;

impl Behavior for Forum {
    const ID: CardId = id::FORUM;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: gained }];
}

fn play(h: Hook<'_, Forum>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 3);
    p.add_actions(1);
    p.pick(Discard { owner: me.owner() });
}

fn gained(h: Hook<'_, Forum>, f: Fired) {
    if f.player == h.state().turn_player() {
        h.plan().add_buys(1);
    }
}

/// Two cards, or the whole hand when it holds fewer, discarded at once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Discard {
    owner: Player,
}

impl Selects<Forum> for Discard {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, s: &State) -> SetSpec {
        let n = s.size(Loc::Hand(self.owner)).min(2) as u8;
        SetSpec { from: Loc::Hand(self.owner), min: n, max: n }
    }

    fn take(self, h: Hook<'_, Forum>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

frames!(Forum => enum Frame {
    pick Discard(Discard),
});
holds!(Discard { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Forum", "Craftsman", "Village", "Throne Room"];

    fn ready(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, discard, &[]);
        g.action_phase();
        g
    }

    /// EM p.9: three cards, an Action, two discards of which the other player sees the top one.
    #[test]
    fn draws_three_and_discards_two() {
        let mut g = ready(&[id::FORUM, id::ESTATE], &[id::GOLD, id::SILVER, id::DUCHY], &[]);
        g.play(id::FORUM);
        g.step(card(id::SILVER));
        g.step(card(id::ESTATE));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.buys()), (2, 1, 1));
        assert_eq!((g.size(Loc::Discard(P0)), g.known(P1, Loc::Discard(P0))), (2, 1));
        assert!([Some(id::ESTATE), Some(id::SILVER)].contains(&g.top_of_discard(P0)));
    }

    #[test]
    fn a_hand_short_of_two_gives_what_it_has_and_a_short_deck_is_shuffled() {
        let mut g = ready(&[id::FORUM], &[id::GOLD], &[]);
        g.play(id::FORUM);
        g.close(id::FORUM);
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Discard(P0), id::GOLD), g.actions()), (0, 1, 1));
        let mut g = ready(&[id::FORUM], &[], &[]);
        g.play(id::FORUM);
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Discard(P0)), g.actions()), (0, 0, 1));
        let mut g = ready(&[id::FORUM, id::ESTATE], &[id::GOLD], &[id::SILVER, id::SILVER]);
        g.play(id::FORUM);
        assert_eq!(g.size(Loc::Hand(P0)), 4, "one card, a shuffle, two cards");
    }

    #[test]
    fn each_way_of_playing_it_draws_and_discards_each_play() {
        for &host in Host::of(id::FORUM) {
            let mut g = hosted(host, id::FORUM, &[], &[]);
            // Coppers alone are drawn, so the discards need no pick.
            host.again(&mut g);
            assert_eq!(g.size(Loc::Hand(P0)), host.plays(), "{host:?}");
        }
    }

    /// E22: the Buy comes with the gain, bought or not.
    #[test]
    fn gaining_it_gives_a_buy() {
        let mut g = Game::new(&PILES);
        g.buy_phase(P0, &[id::GOLD, id::GOLD]);
        g.step(card(id::FORUM));
        assert_eq!((g.coins(), g.buys()), (1, 1), "bought");
        let mut g = ready(&[id::CRAFTSMAN, id::COPPER], &[], &[]);
        g.play(id::CRAFTSMAN);
        g.step(card(id::FORUM));
        assert_eq!((g.buys(), g.count(Loc::Discard(P0), id::FORUM)), (2, 1), "gained");
    }

    /// Possession gives the gain to the possessor, whose turn it is not.
    #[test]
    fn gained_in_the_other_player_s_turn_it_gives_nothing() {
        let mut g = possessed(&PILES, &[id::CRAFTSMAN, id::COPPER], &[id::COPPER; 8]);
        g.play(id::CRAFTSMAN);
        g.step(card(id::FORUM));
        assert_eq!((g.buys(), g.count(Loc::Discard(P0), id::FORUM)), (1, 1));
    }

    /// A Swindler in P0's turn hands P1 a Forum.
    #[test]
    fn gained_by_the_other_player_it_gives_the_turn_s_player_nothing() {
        let mut g = Game::new(&["Forum", "Swindler"]);
        g.arrange(P0, &[id::SWINDLER], &[], &[], &[]);
        g.arrange(P1, &[], &[id::DUCHY], &[], &[]);
        g.action_phase();
        g.play(id::SWINDLER);
        g.step(card(id::FORUM));
        assert_eq!((g.buys(), g.count(Loc::Discard(P1), id::FORUM)), (1, 1));
    }

    /// The other player is told how many were discarded and the top one.
    #[test]
    fn the_card_under_the_top_one_stays_unknown() {
        let [mut a, mut b] = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::FORUM, id::COPPER, x], &[id::ESTATE, id::ESTATE, id::ESTATE, y], &[], &[]);
            g.action_phase();
        });
        for (g, under) in [(&mut a, id::GOLD), (&mut b, id::SILVER)] {
            g.play(id::FORUM);
            g.step(card(id::COPPER));
            g.step(card(under));
            assert_eq!(g.top_of_discard(P0), Some(id::COPPER), "{under:?}");
        }
        assert!(a.s.observe(P1) == b.s.observe(P1));
    }
}
