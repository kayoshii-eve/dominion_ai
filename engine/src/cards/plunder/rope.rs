use crate::card::prelude::*;

pub(crate) struct Rope;

/// A Duration Treasure that asks nothing when played, so "play all" plays it (Q-0006).
impl Behavior for Rope {
    const ID: CardId = id::ROPE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Rope>, me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.add_buys(1);
    p.at_next_turn(me, NextTurn);
}

/// `f.player` is the Rope's owner: a card, then the optional trash.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Rope> for NextTurn {
    fn resume(self, h: Hook<'_, Rope>, f: Fired) {
        let mut p = h.plan();
        p.draw(f.player, 1);
        p.ask(MayTrash { owner: f.player });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct MayTrash {
    owner: Player,
}

impl Decide<Rope> for MayTrash {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Rope>, a: Option<Slot>) {
        let Some(card) = a else { return };
        h.plan().trash(self.owner, card, Loc::Hand(self.owner));
    }
}

frames!(Rope => enum Frame {
    later NextTurn(NextTurn),
    ask MayTrash(MayTrash),
});
holds!(NextTurn {});
holds!(MayTrash { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 4] = ["Rope", "King's Cache", "Outpost", "Possession"];
    const ASK: Asker = Asker::Card(id::ROPE);

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 20], &[], &[]);
        g.until(P0, Phase::Treasure);
        g
    }

    /// P0's next turn up to Rope's question.
    fn to_ask(g: &mut Game) {
        for _ in 0..40 {
            if g.asks().is_some_and(|a| a.1 == ASK) {
                return;
            }
            let legal = g.legal();
            let c = [Choice::Stop, card(id::ROPE)].into_iter().find(|c| legal.contains(c));
            g.step(c.unwrap_or(legal[0]));
        }
        panic!("Rope never asked");
    }

    /// PL p.6: a coin and a Buy now; next turn a card, then the trash is optional.
    #[test]
    fn pays_now_and_draws_and_may_trash_next_turn() {
        let mut g = ready(&[id::ROPE, id::COPPER]);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.buys(), g.pending()), (2, 2, 1), "play all plays it");
        to_ask(&mut g);
        assert_eq!((g.turn().0, g.size(Loc::Hand(P0))), (P0, 6));
        let trash = g.size(Loc::Trash);
        let mut kept = g;
        kept.step(Choice::Stop);
        assert_eq!(kept.size(Loc::Hand(P0)), 6);
        g.step(card(id::COPPER));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Trash)), (5, trash + 1));
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P0), id::ROPE), 1);
    }

    /// Under King's Cache three times: three draws and three questions, and both stay.
    #[test]
    fn under_king_s_cache_it_draws_and_asks_three_times() {
        let mut g = ready(&[id::KINGS_CACHE, id::ROPE]);
        g.play(id::KINGS_CACHE);
        g.step(card(id::ROPE));
        assert_eq!((g.coins(), g.buys()), (3, 4));
        for hand in [6, 7, 8] {
            to_ask(&mut g);
            assert_eq!(g.size(Loc::Hand(P0)), hand);
            g.step(Choice::Stop);
        }
        assert_eq!([id::KINGS_CACHE, id::ROPE].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
        g.next_turn();
        assert_eq!([id::KINGS_CACHE, id::ROPE].map(|c| g.count(Loc::InPlay(P0), c)), [0, 0]);
    }

    /// An empty deck and discard pile draw nothing; with an empty hand nothing is trashed; in
    /// an Outpost turn and after a possessed turn it works as in any turn.
    #[test]
    fn with_nothing_to_draw_and_in_an_outpost_turn() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::ROPE], &[], &[], &[]);
        g.until(P0, Phase::Treasure);
        g.play(id::ROPE);
        g.next_turn();
        g.next_turn();
        assert_eq!((g.turn().0, g.pending()), (P0, 0));

        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::OUTPOST, id::ROPE], &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g.play(id::OUTPOST);
        g.play(id::ROPE);
        to_ask(&mut g);
        assert_eq!((g.turn().1, g.size(Loc::Hand(P0))), (TurnKind::Outpost, 4));
    }

    /// Played in a possessed turn, it pays the possessed player in their next own turn. The
    /// card drawn at the start of a turn is the drawer's secret.
    #[test]
    fn played_in_a_possessed_turn_and_the_draw_is_hidden() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[id::ROPE], &[id::COPPER; 20], &[], &[]);
        g.until(P1, Phase::Treasure);
        g.play(id::ROPE);
        to_ask(&mut g);
        assert_eq!((g.turn().0, g.turn().1, g.actor()), (P1, TurnKind::Normal, Some(P1)));

        // The two deck cards at the place the next turn's effect draws from, and far below it.
        let [mut a, mut b] = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            let mut top = [id::COPPER; 12];
            (top[5], top[11]) = (x, y);
            g.arrange(P0, &[id::ROPE], &top, &[], &[]);
            g.until(P0, Phase::Treasure);
        });
        let mut choose = playing(&[id::ROPE]);
        while a.turn().2 < 3 {
            assert!(a.s.observe(P1) == b.s.observe(P1), "turn {}", a.turn().2);
            let c = choose(&a);
            a.step(c);
            b.step(c);
        }
        assert_ne!(a.count(Loc::Hand(P0), id::GOLD), b.count(Loc::Hand(P0), id::GOLD));
        assert!(a.s.observe(P1) == b.s.observe(P1));
    }
}
