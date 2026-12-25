use crate::card::prelude::*;

pub(crate) struct KingsCache;

/// A choice, so "play all" leaves it.
impl Behavior for KingsCache {
    const ID: CardId = id::KINGS_CACHE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

/// Its hooks play a card.
impl PlaysCards for KingsCache {}

fn play(h: Hook<'_, KingsCache>, me: Me) {
    h.plan().ask(Choose { me });
}

/// An optional Treasure of the hand, played three times.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<KingsCache> for Choose {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.me.owner())
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::TREASURE) && !s.barred(self.me.owner(), c))
    }

    /// Passes itself, as Throne Room does, so it leaves play no earlier than a Duration
    /// Treasure it played.
    fn resume(self, h: Hook<'_, KingsCache>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let owner = self.me.owner();
        h.plan().play(owner, card, Loc::Hand(owner), Some(self.me), 3);
    }
}

frames!(KingsCache => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { me });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["King's Cache", "Astrolabe", "Crucible", "Silver Mine", "Possession"];
    const CACHE: CardId = id::KINGS_CACHE;

    fn ready(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 20], &[], &[]);
        g.until(P0, Phase::Treasure);
        g
    }

    /// PL p.5: a Treasure of the hand three times, or none.
    #[test]
    fn plays_a_treasure_three_times() {
        let mut g = ready(&[CACHE, id::SILVER, id::ESTATE]);
        g.play(CACHE);
        assert_eq!(offered(&g.legal()), [None, Some("Silver")]);
        let mut none = g;
        none.step(Choice::Stop);
        assert_eq!((none.coins(), none.count(Loc::Hand(P0), id::SILVER)), (0, 1));
        g.step(card(id::SILVER));
        assert_eq!((g.coins(), g.played(id::SILVER), g.count(Loc::InPlay(P0), id::SILVER)), (6, 3, 1));
    }

    /// PL p.5: King's Cache on King's Cache plays three Treasures three times each.
    #[test]
    fn on_itself_it_plays_three_treasures_three_times() {
        let mut g = ready(&[CACHE, CACHE, id::GOLD, id::SILVER, id::COPPER]);
        g.play(CACHE);
        g.step(card(CACHE));
        for c in [id::GOLD, id::SILVER, id::COPPER] {
            if g.asks().map(|a| a.1) == Some(Asker::Card(CACHE)) && g.legal().contains(&card(c)) {
                g.step(card(c));
            }
        }
        assert_eq!(g.coins(), 3 * (3 + 2 + 1));
        let (stack, _, pinned) = g.bounds(&PILES);
        assert!(g.max.stack <= stack && g.max.pinned <= pinned, "{:?}", g.max);
    }

    /// PL p.3, p.5: it stays with a Duration Treasure, which pays three times next turn.
    #[test]
    fn stays_with_a_duration_treasure() {
        let mut g = ready(&[CACHE, id::ASTROLABE, id::COPPER]);
        g.play(CACHE);
        g.step(card(id::ASTROLABE));
        assert_eq!((g.coins(), g.buys()), (3, 4));
        g.next_turn();
        assert_eq!([CACHE, id::ASTROLABE].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
        g.next_turn();
        assert_eq!((g.turn().0, g.coins(), g.buys()), (P0, 3, 4));
        assert_eq!([CACHE, id::ASTROLABE].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
        g.next_turn();
        assert_eq!([CACHE, id::ASTROLABE].map(|c| g.count(Loc::Discard(P0), c)), [1, 1]);
    }

    /// A Treasure that asks asks three times; an empty hand has nothing to trash or gain.
    #[test]
    fn a_treasure_with_a_decision_asks_each_time() {
        let mut g = ready(&[CACHE, id::CRUCIBLE, id::ESTATE, id::DUCHY]);
        g.play(CACHE);
        g.step(card(id::CRUCIBLE));
        g.step(card(id::ESTATE));
        assert_eq!((g.coins(), g.size(Loc::Hand(P0))), (7, 0));

        let mut g = ready(&[CACHE]);
        g.play(CACHE);
        assert_eq!((g.coins(), g.size(Loc::Hand(P0))), (0, 0));
    }

    /// The possessor chooses, and gains what the Treasure gains.
    #[test]
    fn under_possession_the_possessor_chooses() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[CACHE, id::SILVER], &[id::COPPER; 12], &[], &[]);
        g.until(P1, Phase::Treasure);
        g.play(CACHE);
        assert_eq!(g.actor(), Some(P0));
        g.step(card(id::SILVER));
        assert_eq!(g.coins(), 6);
    }
}
