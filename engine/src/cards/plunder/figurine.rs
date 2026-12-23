use crate::card::prelude::*;

pub(crate) struct Figurine;

/// It draws and asks, so "play all" leaves it.
impl Behavior for Figurine {
    const ID: CardId = id::FIGURINE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, Figurine>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.ask(DiscardAction { owner: me.owner() });
}

/// An optional Action of the hand, a card just drawn included.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardAction {
    owner: Player,
}

impl Decide<Figurine> for DiscardAction {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::ACTION))
    }

    fn resume(self, h: Hook<'_, Figurine>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let mut p = h.plan();
        p.discard(self.owner, card, Loc::Hand(self.owner));
        p.add_buys(1);
        p.add_coins(1);
    }
}

frames!(Figurine => enum Frame {
    ask DiscardAction(DiscardAction),
});
holds!(DiscardAction { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 3] = ["Figurine", "Village", "Possession"];

    fn ready(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], discard);
        g.until(P0, Phase::Treasure);
        g
    }

    /// PL p.4: two cards, then an Action may be discarded for a Buy and a coin; a card just
    /// drawn may be the one.
    #[test]
    fn draws_two_and_may_discard_an_action_for_a_buy_and_a_coin() {
        let mut g = ready(&[id::FIGURINE], &[id::VILLAGE, id::COPPER], &[]);
        g.play(id::FIGURINE);
        assert_eq!(offered(&g.legal()), [None, Some("Village")]);
        g.refused(card(id::COPPER));
        let mut kept = g;
        kept.step(Choice::Stop);
        assert_eq!((kept.coins(), kept.buys(), kept.size(Loc::Hand(P0))), (0, 1, 2));
        g.step(card(id::VILLAGE));
        assert_eq!((g.coins(), g.buys(), g.count(Loc::Discard(P0), id::VILLAGE)), (1, 2, 1));
        assert_eq!(g.top_of_discard(P0), Some(id::VILLAGE));
    }

    /// A short deck is shuffled in the middle of the draw; an empty deck and discard pile draw
    /// nothing.
    #[test]
    fn a_short_deck_is_shuffled_and_an_empty_one_draws_nothing() {
        let mut g = ready(&[id::FIGURINE], &[id::GOLD], &[id::SILVER]);
        g.play(id::FIGURINE);
        assert_eq!(g.size(Loc::Hand(P0)), 2);
        let mut g = ready(&[id::FIGURINE], &[], &[]);
        g.play(id::FIGURINE);
        assert_eq!((g.size(Loc::Hand(P0)), g.coins()), (0, 0));
    }

    /// The other player does not see the cards drawn; in a possessed turn the possessor does
    /// and chooses.
    #[test]
    fn the_draw_is_hidden_and_the_possessor_chooses() {
        let worlds = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::FIGURINE, x], &[y, id::COPPER, id::COPPER], &[], &[]);
            g.until(P0, Phase::Treasure);
        });
        alike(P1, worlds, 1, playing(&[id::FIGURINE]));

        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[id::FIGURINE, id::VILLAGE], &[id::COPPER; 12], &[], &[]);
        g.until(P1, Phase::Treasure);
        g.play(id::FIGURINE);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::VILLAGE));
        assert_eq!((g.coins(), g.buys()), (1, 2));
    }
}
