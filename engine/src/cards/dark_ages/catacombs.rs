//! Played: the player looks at the top three cards of the deck, then takes them into the hand, or
//! discards them and draws three. Trashed itself, it gains its trasher a cheaper card
//! (Dominion-Rules-DarkAges p.5).

use crate::card::prelude::*;

pub(crate) struct Catacombs;

impl Behavior for Catacombs {
    const ID: CardId = id::CATACOMBS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: trashed }];
}

const LOOKED: u8 = 3;

fn play(h: Hook<'_, Catacombs>, me: Me) {
    let mut p = h.plan();
    p.look_top(me.owner(), LOOKED);
    p.ask(Choose { owner: me.owner() });
}

fn trashed(h: Hook<'_, Catacombs>, f: Fired) {
    if let Some(this) = f.moved {
        h.plan().ask(GainCheaper { owner: f.player, this });
    }
}

modes!(
    pub(crate) enum Three {
        Take,
        Discard,
    }
);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<Catacombs> for Choose {
    type Answer = Three;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    /// The look shuffled when it had to, so taking the cards never does: with fewer than three on
    /// the deck the discard pile is empty.
    fn resume(self, h: Hook<'_, Catacombs>, a: Three) {
        let there = h.state().looked(self.owner);
        let mut p = h.plan();
        match a {
            Three::Take => {
                p.put_back(self.owner);
                p.take_looked(self.owner, there)
            }
            Three::Discard => {
                p.discard_top(self.owner, there);
                p.draw(self.owner, LOOKED)
            }
        };
    }
}

/// Less than the trashed card in every part of the cost, as the costs are now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct GainCheaper {
    owner: Player,
    this: Slot,
}

impl Decide<Catacombs> for GainCheaper {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        s.cost_of(card).lt(s.cost_of(self.this))
    }

    fn resume(self, h: Hook<'_, Catacombs>, card: Slot) {
        h.plan().gain(self.owner, card, GainTo::Discard);
    }
}

frames!(Catacombs => enum Frame {
    ask Choose(Choose),
    ask GainCheaper(GainCheaper),
});
holds!(Choose { owner });
holds!(GainCheaper { owner } cards { this });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Catacombs", "Chapel", "Hunting Grounds", "Village", "Market Square"];
    const TOP: [CardId; 6] = [id::GOLD, id::SILVER, id::ESTATE, id::DUCHY, id::DUCHY, id::DUCHY];

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[id::COPPER; 6], &[]);
        g.action_phase();
        g
    }

    /// Dominion-Rules-DarkAges p.5: the three looked at go into the hand together, or are
    /// discarded and three others are drawn.
    #[test]
    fn catacombs_takes_the_three_or_draws_three_others() {
        let mut g = ready(&[id::CATACOMBS], &TOP);
        g.play(id::CATACOMBS);
        assert_eq!((g.asks(), g.size(Loc::Hand(P0))), (Some((P0, Asker::Card(id::CATACOMBS), 0)), 0));
        g.refused(Choice::Stop);
        let mut take = g;
        take.step(Choice::Mode(0));
        assert_eq!([id::GOLD, id::SILVER, id::ESTATE].map(|c| take.count(Loc::Hand(P0), c)), [1, 1, 1]);
        g.step(Choice::Mode(1));
        assert_eq!((g.count(Loc::Hand(P0), id::DUCHY), g.size(Loc::Discard(P0))), (3, 3));
    }

    /// Taking the cards looked at is no draw: the -1 Card token stays. The three drawn after a
    /// discard are one fewer (Dominion-Adventures-Rules p.7).
    #[test]
    fn the_minus_card_token_acts_on_the_draw_alone() {
        const CARD: u8 = crate::state::Tokens::MINUS_CARD;
        for (mode, after) in [(0, (3, CARD)), (1, (2, 0))] {
            let mut g = ready(&[id::CATACOMBS], &TOP);
            g.set_tokens(P0, 0, 0, CARD);
            g.play(id::CATACOMBS);
            g.step(Choice::Mode(mode));
            assert_eq!((g.size(Loc::Hand(P0)), g.tokens(P0).2), after, "mode {mode}");
        }
    }

    /// The player who looks learns the three cards; the other player learns none.
    #[test]
    fn only_its_player_sees_the_three_cards() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::CATACOMBS], &[], &TOP, &[]);
        g.action_phase();
        g.play(id::CATACOMBS);
        assert_eq!((g.known(P0, Loc::Deck(P0)), g.known(P1, Loc::Deck(P0))), (3, 0));
    }

    /// The same page: with fewer than three cards the look takes what there is, after a shuffle;
    /// discarding then draws the same cards again.
    #[test]
    fn a_short_deck_is_looked_at_and_drawn_again() {
        for mode in [0, 1] {
            let mut g = Game::new(&PILES);
            g.arrange(P0, &[id::CATACOMBS], &[id::GOLD], &[], &[id::SILVER]);
            g.action_phase();
            g.play(id::CATACOMBS);
            assert_eq!(g.known(P0, Loc::Deck(P0)), 2);
            g.step(Choice::Mode(mode));
            assert_eq!([id::GOLD, id::SILVER].map(|c| g.count(Loc::Hand(P0), c)), [1, 1], "mode {mode}");
            assert_eq!(g.size(Loc::Deck(P0)) + g.size(Loc::Discard(P0)), 0);
        }
    }

    /// The same page: trashed, it gains a card that costs less than it, which costs 5.
    #[test]
    fn a_trashed_catacombs_gains_a_cheaper_card() {
        let mut g = ready(&[id::CHAPEL, id::CATACOMBS, id::COPPER], &[]);
        g.play(id::CHAPEL);
        g.step(card(id::CATACOMBS));
        g.close(id::CHAPEL);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::CATACOMBS), 1)));
        let legal = g.legal();
        for (c, may) in
            [(id::VILLAGE, true), (id::SILVER, true), (id::CATACOMBS, false), (id::DUCHY, false), (id::GOLD, false)]
        {
            assert_eq!(legal.contains(&card(c)), may, "{}", c.name());
        }
        g.refused(Choice::Stop);
        g.step(card(id::VILLAGE));
        assert!(g.past_actions());
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.size(Loc::Discard(P0))), (1, 1));
    }

    /// A Catacombs and a Hunting Grounds trashed at once: either order, both gains.
    #[test]
    fn with_a_hunting_grounds_trashed_beside_it_both_gain() {
        for first in [id::CATACOMBS, id::HUNTING_GROUNDS] {
            let mut g = ready(&[id::CHAPEL, id::CATACOMBS, id::HUNTING_GROUNDS], &[]);
            g.play(id::CHAPEL);
            g.step(card(id::CATACOMBS));
            g.step(card(id::HUNTING_GROUNDS));
            assert_eq!(g.legal().len(), 2);
            g.step(card(first));
            for _ in 0..2 {
                match g.asks() {
                    Some((P0, Asker::Card(c), _)) if c == id::CATACOMBS => g.step(card(id::SILVER)),
                    _ => g.step(Choice::Mode(0)),
                }
            }
            assert!(g.past_actions(), "{:?}", g.asks());
            assert_eq!([id::SILVER, id::DUCHY].map(|c| g.count(Loc::Discard(P0), c)), [1, 1]);
        }
    }

    /// The look is private: the other player learns the cards taken by neither the look nor the
    /// draw. The worlds swap a card looked at with one of the hand.
    #[test]
    fn the_cards_looked_at_and_taken_stay_hidden() {
        let asked = alike(P1, drawing(&PILES, id::CATACOMBS, 3), 1, playing(&[id::CATACOMBS]));
        assert!(asked.contains(&Asker::Card(id::CATACOMBS)), "{asked:?}");
    }

    /// Discarded, they lie under the top card, and the other player saw only that one.
    #[test]
    fn of_the_cards_discarded_the_other_player_sees_the_top() {
        let mut g = ready(&[id::CATACOMBS], &TOP);
        g.play(id::CATACOMBS);
        g.step(Choice::Mode(1));
        assert_eq!((g.known(P0, Loc::Discard(P0)), g.known(P1, Loc::Discard(P0))), (3, 1));
    }
}
