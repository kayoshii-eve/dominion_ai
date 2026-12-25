use crate::card::prelude::*;

pub(crate) struct Crypt;

impl Behavior for Crypt {
    const ID: CardId = id::CRYPT;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const GROUP: Option<GroupFn<Self>> = Some(next_turn);
}

fn play(h: Hook<'_, Crypt>, me: Me) {
    h.plan().pick(Hide { me });
}

/// Any number of the non-Duration Treasures in play, none included (the 2022 errata). With none,
/// nothing waits and the Crypt goes at this turn's Clean-up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hide {
    me: Me,
}

impl Selects<Crypt> for Hide {
    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn set(&self, s: &State) -> SetSpec {
        let max = s.size(Loc::InPlay(self.me.owner())).min(u8::MAX as u16) as u8;
        SetSpec { from: Loc::InPlay(self.me.owner()), min: 0, max }
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        let types = s.types_of(card);
        types.has(Types::TREASURE) && !types.has(Types::DURATION)
    }

    fn take(self, h: Hook<'_, Crypt>, sel: Selection) -> Spent {
        let group = h.state().free_group(self.me.owner());
        let any = sel.len() > 0;
        let mut p = h.plan();
        let spent = p.set_aside_selected(group, sel);
        if any {
            p.keep_group(self.me, group);
        }
        spent
    }
}

/// One card to hand at the start of each of its owner's turns while any is left.
fn next_turn(h: Hook<'_, Crypt>, group: Group) {
    h.plan().ask(Take { group });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Take {
    group: Group,
}

impl Decide<Crypt> for Take {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.group.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Waiting(self.group))
    }

    fn resume(self, h: Hook<'_, Crypt>, card: Slot) {
        h.plan().return_to_hand(self.group, card);
    }
}

frames!(Crypt => enum Frame {
    pick Hide(Hide),
    ask Take(Take),
});
holds!(Hide { me });
holds!(Take { group });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 3] = ["Crypt", "Astrolabe", "Village"];
    const HIDE: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::CRYPT), 0));
    const TAKE: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::CRYPT), 1));

    /// P0 has played every Treasure of `hand` and is at its Night decision.
    fn night(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 16], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Night);
        g
    }

    fn to_p0(g: &mut Game) {
        g.next_turn();
        while g.turn().0 != P0 {
            g.next_turn();
        }
    }

    /// Nocturne p.5 and the 2022 errata: any number of the non-Duration Treasures in play, then
    /// one a turn back to hand. The coins they gave stay.
    #[test]
    fn treasures_wait_under_it_and_come_back_one_a_turn() {
        // The second Crypt keeps the Night phase open after the first one's pick.
        let mut g = night(&[id::CRYPT, id::CRYPT, id::GOLD, id::SILVER, id::COPPER, id::ASTROLABE]);
        let coins = g.coins();
        g.play(id::CRYPT);
        assert_eq!(g.asks(), HIDE);
        g.refused(card(id::ASTROLABE));
        g.refused(card(id::CRYPT));
        // A set is picked in the order of the kinds: Silver before Gold.
        g.play(id::SILVER);
        g.play(id::GOLD);
        let mut under = vec![id::GOLD, id::SILVER];
        under.sort_unstable();
        assert_eq!((g.groups(P0), g.coins(), g.count(Loc::InPlay(P0), id::COPPER)), (vec![under], coins, 1));
        assert_eq!(g.count(Loc::InPlay(P0), id::GOLD), 0);
        to_p0(&mut g);
        // Astrolabe's half waits too, and the owner orders the two.
        g.play(id::CRYPT);
        assert_eq!(g.asks(), TAKE);
        g.play(id::GOLD);
        assert_eq!((g.groups(P0), g.count(Loc::Hand(P0), id::GOLD), g.pending()), (vec![vec![id::SILVER]], 1, 1));
        to_p0(&mut g);
        assert_eq!((g.groups(P0).len(), g.pending(), g.count(Loc::Hand(P0), id::SILVER)), (0, 0, 1));
        assert_eq!(g.count(Loc::InPlay(P0), id::CRYPT), 1, "until this turn's Clean-up");
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::CRYPT), 0);
    }

    #[test]
    fn with_nothing_under_it_it_is_discarded_this_turn() {
        for hand in [&[id::CRYPT, id::GOLD][..], &[id::CRYPT][..]] {
            let mut g = night(hand);
            g.play(id::CRYPT);
            g.close(id::CRYPT);
            assert_eq!((g.pending(), g.groups(P0).len()), (0, 0));
            g.next_turn();
            assert_eq!(g.count(Loc::InPlay(P0), id::CRYPT), 0);
        }
    }

    /// Two Crypts keep two groups, and each gives one card a turn.
    #[test]
    fn two_crypts_never_mix() {
        let mut g = night(&[id::CRYPT, id::CRYPT, id::GOLD, id::GOLD, id::SILVER, id::SILVER]);
        g.play(id::CRYPT);
        g.play(id::GOLD);
        g.play(id::GOLD);
        g.close(id::CRYPT);
        g.play(id::CRYPT);
        g.play(id::SILVER);
        g.play(id::SILVER);
        g.close(id::CRYPT);
        assert_eq!((g.groups(P0), g.pending()), (vec![vec![id::GOLD; 2], vec![id::SILVER; 2]], 2));
        to_p0(&mut g);
        // Each pick is of one card alone, so both are taken without a decision.
        assert_eq!((g.groups(P0), g.pending()), (vec![vec![id::GOLD], vec![id::SILVER]], 2));
        assert_eq!([id::GOLD, id::SILVER].map(|c| g.count(Loc::Hand(P0), c)), [1, 1]);
        to_p0(&mut g);
        assert_eq!((g.groups(P0).len(), g.pending()), (0, 0));
    }

    /// A King's Cache that plays an Astrolabe stays with it, and is no Duration itself: a Crypt
    /// may take it. It is not in play then as the turn ends, so the two plays it repeated are lost
    /// (`docs/rules/cards/seaside.md`) and the Astrolabe's half comes once.
    #[test]
    fn a_king_s_cache_it_takes_loses_the_repeats_of_its_duration() {
        let mut g = Game::new(&["Crypt", "Astrolabe", "King's Cache"]);
        g.arrange(P0, &[id::CRYPT, id::KINGS_CACHE, id::ASTROLABE], &[id::COPPER; 16], &[], &[]);
        g.until(P0, Phase::Treasure);
        g.play(id::KINGS_CACHE);
        g.play(id::ASTROLABE);
        g.until(P0, Phase::Night);
        g.play(id::CRYPT);
        g.play(id::KINGS_CACHE);
        assert_eq!(g.groups(P0), vec![vec![id::KINGS_CACHE]]);
        to_p0(&mut g);
        g.play(id::CRYPT);
        assert_eq!((g.coins(), g.count(Loc::Hand(P0), id::KINGS_CACHE), g.pending()), (1, 1, 0));
        assert_eq!([id::CRYPT, id::ASTROLABE].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
        g.next_turn();
        assert_eq!([id::CRYPT, id::ASTROLABE].map(|c| g.count(Loc::InPlay(P0), c)), [0, 0]);
    }

    /// Q-0351: of two King's Caches, the one that played the Astrolabe stays with it, and the
    /// Crypt takes the other, whichever was played first.
    #[test]
    fn of_two_copies_it_takes_first_the_one_nothing_keeps() {
        for treasures in [[id::ASTROLABE, id::GOLD], [id::GOLD, id::ASTROLABE]] {
            let mut g = Game::new(&["Crypt", "Astrolabe", "King's Cache"]);
            let hand = [id::CRYPT, id::KINGS_CACHE, id::KINGS_CACHE, id::ASTROLABE, id::GOLD];
            g.arrange(P0, &hand, &[id::COPPER; 16], &[], &[]);
            g.until(P0, Phase::Treasure);
            for t in treasures {
                g.play(id::KINGS_CACHE);
                g.play(t);
            }
            g.until(P0, Phase::Night);
            g.play(id::CRYPT);
            g.play(id::KINGS_CACHE);
            g.close(id::CRYPT);
            g.next_turn();
            assert_eq!(g.count(Loc::InPlay(P0), id::KINGS_CACHE), 1, "{treasures:?}");
        }
    }

    /// Which Treasures went under is public, and which comes back is not: the worlds take
    /// different cards.
    #[test]
    fn which_card_came_back_is_hidden_from_the_other_player() {
        let w = [id::GOLD, id::SILVER].map(|first| {
            let mut g = night(&[id::CRYPT, id::GOLD, id::SILVER]);
            g.play(id::CRYPT);
            g.play(id::SILVER);
            g.play(id::GOLD);
            g.close(id::CRYPT);
            assert_eq!(g.known(P1, Loc::Hand(P0)), 0);
            to_p0(&mut g);
            g.play(first);
            g
        });
        alike(P1, w, 3, playing(&[id::COPPER]));
    }

    /// Three Golds went under in public: whichever comes back, the other player knows a Gold.
    #[test]
    fn of_one_seen_kind_the_card_that_comes_back_stays_known() {
        let mut g = night(&[id::CRYPT, id::GOLD, id::GOLD, id::GOLD]);
        g.play(id::CRYPT);
        for _ in 0..3 {
            g.play(id::GOLD);
        }
        g.close(id::CRYPT);
        to_p0(&mut g);
        assert_eq!((g.groups(P0), g.seen(P1, Loc::Hand(P0), id::GOLD)), (vec![vec![id::GOLD; 2]], 1));
    }

    /// In a possessed turn the possessor picks, and the cards are the possessed player's.
    #[test]
    fn a_possessed_player_s_crypt_is_the_possessed_player_s() {
        let mut g = possessed(&PILES, &[id::CRYPT, id::GOLD, id::SILVER], &[id::COPPER; 12]);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P1, Phase::Night);
        g.play(id::CRYPT);
        assert_eq!((g.asks(), g.actor()), (Some((P1, Asker::Card(id::CRYPT), 0)), Some(P0)));
        g.play(id::SILVER);
        // The pick ends with no kind left, and with it the possessed turn.
        g.play(id::GOLD);
        assert_eq!(
            (g.turn().1, g.actor(), g.asks()),
            (TurnKind::Normal, Some(P1), Some((P1, Asker::Card(id::CRYPT), 1)))
        );
    }

    #[test]
    fn cards_under_it_when_the_game_ends_count() {
        let mut g = night(&[id::CRYPT, id::GOLD]);
        let owned = g.s.owned(P0);
        g.play(id::CRYPT);
        g.play(id::GOLD);
        g.drain(id::PROVINCE, g.count(Loc::Supply, id::PROVINCE));
        g.next_turn();
        assert!(g.s.decision().is_none(), "the Province pile is empty");
        assert_eq!((g.groups(P0), g.s.owned(P0)), (vec![vec![id::GOLD]], owned));
    }
}
