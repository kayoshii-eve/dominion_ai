use crate::card::prelude::*;

pub(crate) struct Archive;

impl Behavior for Archive {
    const ID: CardId = id::ARCHIVE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const GROUP: Option<GroupFn<Self>> = Some(next_turn);
}

/// The three cards come one at a time, so a reshuffle in the middle leaves the ones already set
/// aside out of the new deck (Empires p.7).
fn play(h: Hook<'_, Archive>, me: Me) {
    let lasts = h.lasts();
    let group = h.state().free_group(me.owner());
    let mut p = h.plan();
    p.add_actions(1);
    for _ in 0..3 {
        p.set_aside_top(group);
    }
    p.then(First { me, lasts, group });
}

/// One card goes to hand at once; the rest of the group waits, one for each turn (Empires p.7).
/// With one card or none set aside nothing waits, and the Archive goes at this turn's Clean-up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct First {
    me: Me,
    lasts: bool,
    group: Group,
}

impl Then<Archive> for First {
    fn resume(self, h: Hook<'_, Archive>) {
        let held = h.state().size(Loc::Waiting(self.group));
        if held == 0 {
            return;
        }
        let mut p = h.plan();
        p.ask(Take { group: self.group });
        if held > 1 {
            if self.lasts {
                p.keep_group(self.me, self.group);
            } else {
                p.strand_group(self.group);
            }
        }
    }
}

fn next_turn(h: Hook<'_, Archive>, group: Group) {
    h.plan().ask(Take { group });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Take {
    group: Group,
}

impl Decide<Archive> for Take {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.group.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Waiting(self.group))
    }

    fn resume(self, h: Hook<'_, Archive>, card: Slot) {
        h.plan().return_to_hand(self.group, card);
    }
}

frames!(Archive => enum Frame {
    then First(First),
    ask Take(Take),
});
holds!(First { me, lasts, group });
holds!(Take { group });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const PILES: [&str; 5] = ["Archive", "Throne Room", "Royal Carriage", "Village", "Band of Misfits"];
    const TAKE: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::ARCHIVE), 1));
    const SIX: [CardId; 6] = [id::GOLD, id::SILVER, id::DUCHY, id::ESTATE, id::PROVINCE, id::CURSE];

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[top, &[id::COPPER; 12]].concat(), &[], &[]);
        g.action_phase();
        g
    }

    fn to_p0(g: &mut Game) {
        g.next_turn();
        while g.turn().0 != P0 {
            g.next_turn();
        }
    }

    fn sorted(cards: &[CardId]) -> Vec<CardId> {
        let mut cards = cards.to_vec();
        cards.sort_unstable();
        cards
    }

    fn offered(g: &Game) -> Vec<CardId> {
        let cards = g.legal().into_iter().map(|c| match c {
            Choice::Card(c) => c,
            _ => panic!("a required pick offers {c:?}"),
        });
        sorted(&cards.collect::<Vec<_>>())
    }

    /// Empires p.7: +1 Action, three cards aside, one to hand at once and one at the start of
    /// each of the next two turns; the Archive stays in play until the Clean-up of the turn that
    /// takes the last.
    #[test]
    fn one_card_comes_at_once_and_one_at_each_of_the_next_two_turns() {
        let mut g = ready(&[id::ARCHIVE], &[id::GOLD, id::DUCHY, id::ESTATE]);
        g.play(id::ARCHIVE);
        assert_eq!((g.actions(), g.asks()), (1, TAKE));
        assert_eq!(offered(&g), sorted(&[id::GOLD, id::DUCHY, id::ESTATE]));
        g.play(id::GOLD);
        assert_eq!((g.groups(P0), g.pending()), (vec![sorted(&[id::DUCHY, id::ESTATE])], 1));
        to_p0(&mut g);
        assert_eq!((g.asks(), offered(&g)), (TAKE, sorted(&[id::DUCHY, id::ESTATE])));
        g.play(id::DUCHY);
        assert_eq!((g.groups(P0), g.pending()), (vec![vec![id::ESTATE]], 1));
        assert_eq!(g.count(Loc::Hand(P0), id::DUCHY), 1);
        to_p0(&mut g);
        assert_eq!((g.groups(P0).len(), g.pending(), g.count(Loc::Hand(P0), id::ESTATE)), (0, 0, 1));
        assert_eq!(g.count(Loc::InPlay(P0), id::ARCHIVE), 1, "until this turn's Clean-up");
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::ARCHIVE), 0);
    }

    /// The other two cards come from the reshuffled discard pile. With one card to set aside it
    /// goes to hand at once, and with none nothing happens: the Archive goes this turn.
    #[test]
    fn a_short_deck_reshuffles_and_an_empty_group_registers_nothing() {
        for (top, discard, waits) in [
            (&[id::GOLD][..], &[id::DUCHY, id::ESTATE][..], 2),
            (&[id::GOLD][..], &[id::DUCHY][..], 1),
            (&[id::GOLD][..], &[][..], 0),
            (&[][..], &[][..], 0),
        ] {
            let mut g = Game::new(&PILES);
            g.arrange(P0, &[id::ARCHIVE], top, &[], discard);
            g.action_phase();
            g.play(id::ARCHIVE);
            if g.asks() == TAKE {
                g.play(id::GOLD);
            }
            assert_eq!(g.groups(P0).iter().map(Vec::len).sum::<usize>(), waits, "{top:?} {discard:?}");
            assert_eq!(g.pending(), usize::from(waits > 0));
            g.next_turn();
            assert_eq!(g.count(Loc::InPlay(P0), id::ARCHIVE), usize::from(waits > 0) as u8);
        }
    }

    /// Two plays of one Archive, by Throne Room or a Royal Carriage, keep two groups that are
    /// never mixed; each gives one card a turn, and the Archive and what played it stay until
    /// both are empty.
    #[test]
    fn each_play_keeps_its_own_group() {
        for by in [id::THRONE_ROOM, id::ROYAL_CARRIAGE] {
            let mut g = Game::new(&PILES);
            let mut hand = vec![id::ARCHIVE];
            if by == id::ROYAL_CARRIAGE {
                g.to_mat(P0, by);
            } else {
                hand.push(by);
            }
            g.arrange(P0, &hand, &[&SIX[..], &[id::COPPER; 12]].concat(), &[], &[]);
            g.action_phase();
            if by == id::THRONE_ROOM {
                g.play(by);
            }
            g.play(id::ARCHIVE);
            g.play(id::GOLD);
            if by == id::ROYAL_CARRIAGE {
                g.call_carriage();
            }
            assert_eq!((g.asks(), offered(&g)), (TAKE, sorted(&[id::ESTATE, id::PROVINCE, id::CURSE])));
            g.play(id::ESTATE);
            let groups = [sorted(&[id::SILVER, id::DUCHY]), sorted(&[id::PROVINCE, id::CURSE])];
            assert_eq!((g.groups(P0), g.pending()), (groups.to_vec(), 2));
            to_p0(&mut g);
            assert_eq!(offered(&g), groups[0]);
            g.play(id::SILVER);
            assert_eq!((g.asks(), offered(&g)), (TAKE, groups[1].clone()), "{by:?}");
            g.play(id::CURSE);
            assert_eq!([id::ARCHIVE, by].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
            to_p0(&mut g);
            assert_eq!((g.groups(P0).len(), g.pending()), (0, 0));
            assert_eq!([id::DUCHY, id::PROVINCE].map(|c| g.count(Loc::Hand(P0), c)), [1, 1]);
            assert_eq!(g.count(Loc::InPlay(P0), id::ARCHIVE), 1, "both empty in this turn");
            g.next_turn();
            assert_eq!([id::ARCHIVE, by].map(|c| g.count(Loc::InPlay(P0), c)), [0, 0]);
        }
    }

    /// Two groups that come back at one start of a turn are two effects (W1). With something else
    /// to do between them their owner says which goes first, here the second play's, sees what the
    /// Caravan draws, and picks from the other.
    #[test]
    fn the_owner_chooses_which_group_gives_its_card_first() {
        const FIRST: Option<(Player, Asker, u8)> = Some((P0, Asker::Turn(Phase::Start), 3));
        let start = || {
            let mut g = Game::new(&["Archive", "Throne Room", "Caravan"]);
            let top = [&SIX[..], &[id::COPPER; 6]].concat();
            g.arrange(P0, &[id::THRONE_ROOM, id::ARCHIVE, id::CARAVAN], &top, &[], &[]);
            g.action_phase();
            for c in [id::THRONE_ROOM, id::ARCHIVE, id::GOLD, id::ESTATE, id::CARAVAN] {
                g.play(c);
            }
            to_p0(&mut g);
            g.play(id::ARCHIVE);
            assert_eq!((g.asks(), g.legal()), (FIRST, vec![Choice::Mode(0), Choice::Mode(1)]));
            g
        };
        let (first, second) = (sorted(&[id::SILVER, id::DUCHY]), sorted(&[id::PROVINCE, id::CURSE]));
        let mut g = start();
        g.step(Choice::Mode(1));
        assert_eq!((g.asks(), offered(&g)), (TAKE, second.clone()));
        g.play(id::CURSE);
        let hand = g.s.size(Loc::Hand(P0));
        g.play(id::CARAVAN);
        assert_eq!(g.s.size(Loc::Hand(P0)), hand + 1);
        assert_eq!((g.asks(), offered(&g)), (TAKE, first.clone()));
        let mut g = start();
        g.step(Choice::Mode(0));
        assert_eq!((g.asks(), offered(&g)), (TAKE, first));
    }

    /// The question goes over the groups one by one, and the last goes unasked.
    #[test]
    fn the_last_of_three_groups_goes_unasked() {
        for (answers, left) in [(&[1, 1][..], 2), (&[1, 0][..], 1), (&[0][..], 0)] {
            let mut g = Game::new(&["Archive", "Caravan", "Village"]);
            let top = [id::GOLD, id::SILVER, id::DUCHY].repeat(3);
            let hand = [id::ARCHIVE, id::ARCHIVE, id::ARCHIVE, id::CARAVAN];
            g.arrange(P0, &hand, &[&top[..], &[id::COPPER; 6]].concat(), &[], &[]);
            g.action_phase();
            for taken in [id::GOLD, id::SILVER, id::DUCHY] {
                g.play(id::ARCHIVE);
                g.play(taken);
            }
            g.play(id::CARAVAN);
            let groups = g.groups(P0);
            to_p0(&mut g);
            g.play(id::ARCHIVE);
            for &a in answers {
                g.step(Choice::Mode(a));
            }
            assert_eq!((g.asks(), offered(&g)), (TAKE, groups[left].clone()), "{answers:?}");
        }
    }

    /// Which effects wait is public, so the question is no news to the other player, and which
    /// group is asked about shows how many cards it holds and no more.
    #[test]
    fn the_question_of_the_order_tells_the_other_player_nothing() {
        let w = worlds(&["Archive", "Caravan", "Village"], id::ESTATE, id::DUCHY, |g, x, y| {
            let top = [&[id::GOLD, id::SILVER, x, id::GOLD, id::SILVER, y][..], &[id::COPPER; 12]].concat();
            g.arrange(P0, &[id::ARCHIVE, id::ARCHIVE, id::CARAVAN], &top, &[], &[]);
            g.action_phase();
            for c in [id::ARCHIVE, id::GOLD, id::ARCHIVE, id::GOLD, id::CARAVAN] {
                g.play(c);
            }
        });
        let asked = alike(P1, w, 2, playing(&[id::SILVER, id::ARCHIVE]));
        assert!(asked.contains(&Asker::Turn(Phase::Start)));
    }

    /// Reckless follows the instructions twice, so one play has two groups.
    #[test]
    fn a_reckless_archive_keeps_two_groups() {
        let mut g = Game::traits(&["Archive"], &[], &[("Reckless", "Archive")]);
        g.arrange(P0, &[id::ARCHIVE], &[&SIX[..], &[id::COPPER; 12]].concat(), &[], &[]);
        g.action_phase();
        g.play(id::ARCHIVE);
        g.play(id::GOLD);
        g.play(id::ESTATE);
        assert_eq!((g.groups(P0).len(), g.pending(), g.actions()), (2, 2, 2));
    }

    /// A Throne Room played from the Supply keeps nothing in play, and what its second play sets
    /// up for later turns is lost (Q-0020): that group gives its first card and no more.
    #[test]
    fn a_lost_play_s_group_stays_aside() {
        let mut g = ready(&[id::BAND_OF_MISFITS, id::ARCHIVE], &SIX);
        g.play(id::BAND_OF_MISFITS);
        g.play(id::THRONE_ROOM);
        g.play(id::ARCHIVE);
        g.play(id::GOLD);
        g.play(id::ESTATE);
        assert_eq!((g.groups(P0), g.pending()), (vec![sorted(&[id::SILVER, id::DUCHY])], 1));
        assert_eq!([id::PROVINCE, id::CURSE].map(|c| g.count(Loc::Stranded(P0), c)), [1, 1]);
    }

    /// No card plays a Duration where it lies.
    #[test]
    fn band_of_misfits_cannot_play_it() {
        let mut g = ready(&[id::BAND_OF_MISFITS], &[]);
        g.play(id::BAND_OF_MISFITS);
        g.refused(card(id::ARCHIVE));
    }

    /// Nor does Overlord, an Estate under Inheritance, or Way of the Mouse.
    #[test]
    fn overlord_inheritance_and_the_mouse_cannot_play_a_card_that_keeps_a_group() {
        let mut g = Game::new(&["Archive", "Gear", "Overlord", "Village"]);
        g.arrange(P0, &[id::OVERLORD], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::OVERLORD);
        g.refused(card(id::ARCHIVE));
        g.refused(card(id::GEAR));
        let k = Kingdom::from_names(&["Archive", "Gear", "Village"], &["Inheritance"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::GOLD, id::GOLD, id::COPPER], &[id::COPPER; 5], &[], &[]);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        g.step(card(id::INHERITANCE));
        // Village is the one card it may set aside, so nothing is asked.
        assert_eq!(g.s.inherited(P0), crate::state::Heir::Bought(Some(g.slot(id::VILLAGE))));
        let mouse = Kingdom::from_names(&["Village"], &["Way of the Mouse"]).expect("a kingdom");
        assert!(mouse.with_mouse("Gear").is_err());
    }

    /// An Archive that has left play when a turn ends gives no more cards (the February 2025
    /// errata): its group stays aside, and is its owner's at the end. In the turn it leaves, a
    /// card already due has come.
    #[test]
    fn the_group_of_an_archive_that_left_play_stays_aside() {
        for later in [false, true] {
            let mut g = ready(&[id::ARCHIVE], &[id::GOLD, id::DUCHY, id::ESTATE]);
            let owned = g.s.owned(P0);
            g.play(id::ARCHIVE);
            g.play(id::GOLD);
            if later {
                to_p0(&mut g);
                g.play(id::DUCHY);
            }
            g.group_host_leaves(Loc::Trash);
            assert_eq!(g.pending(), 1, "until the turn ends");
            g.next_turn();
            let aside = [id::DUCHY, id::ESTATE].map(|c| g.count(Loc::Stranded(P0), c));
            assert_eq!((aside, g.pending(), g.groups(P0).len()), ([u8::from(!later), 1], 0, 0));
            assert_eq!(g.s.owned(P0), owned - 1, "all but the Archive in the trash");
        }
    }

    /// In a possessed turn the possessor picks, and sees the cards of the group; in the possessed
    /// player's own turn that player picks.
    #[test]
    fn a_possessed_player_s_archive_is_picked_by_the_possessor() {
        let mut g = possessed(&PILES, &[id::ARCHIVE], &[&SIX[..3], &[id::COPPER; 12]].concat());
        g.play(id::ARCHIVE);
        assert_eq!((g.asks(), g.actor()), (Some((P1, Asker::Card(id::ARCHIVE), 1)), Some(P0)));
        g.play(id::GOLD);
        let at = Loc::Hand(P1);
        assert_eq!((g.groups(P1), g.seen(P0, at, id::GOLD)), (vec![sorted(&[id::SILVER, id::DUCHY])], 1));
        g.next_turn();
        while g.turn().0 != P1 {
            g.next_turn();
        }
        assert_eq!(
            (g.turn().1, g.actor(), g.asks()),
            (TurnKind::Normal, Some(P1), Some((P1, Asker::Card(id::ARCHIVE), 1)))
        );
    }

    /// The cards that wait when the game ends are their owner's.
    #[test]
    fn cards_that_wait_when_the_game_ends_count() {
        let mut g = ready(&[id::ARCHIVE], &[id::COPPER, id::DUCHY, id::PROVINCE]);
        let vp = g.vp()[0];
        g.play(id::ARCHIVE);
        g.play(id::COPPER);
        g.drain(id::PROVINCE, g.count(Loc::Supply, id::PROVINCE));
        g.next_turn();
        assert!(g.s.decision().is_none(), "the Province pile is empty");
        assert_eq!((g.groups(P0).len(), g.vp()[0], vp), (1, 3 + 6, 3 + 6), "the Duchy and the Province wait");
    }

    /// The other player sees how many cards wait and not which: the worlds differ in the card set
    /// aside and in the card left in the deck.
    #[test]
    fn the_cards_of_the_group_are_hidden_from_the_other_player() {
        let w = worlds(&PILES, id::ESTATE, id::DUCHY, |g, x, y| {
            let top = [&[x, id::GOLD, id::SILVER, y][..], &[id::COPPER; 12]].concat();
            g.arrange(P0, &[id::ARCHIVE], &top, &[], &[]);
            g.action_phase();
            g.play(id::ARCHIVE);
        });
        alike(P1, w, 2, playing(&[id::GOLD, id::SILVER]));
    }

    /// Which card was taken is its owner's to know, at once and in a later turn. (The one taken
    /// first is the same in both worlds: it has been discarded by then, face up.)
    #[test]
    fn the_card_taken_is_hidden_from_the_other_player() {
        let told_apart = |w: &[Game; 2]| [P0, P1].map(|p| w[0].s.observe(p) != w[1].s.observe(p));
        let start = || {
            let mut g = ready(&[id::ARCHIVE], &[id::GOLD, id::SILVER, id::DUCHY]);
            g.play(id::ARCHIVE);
            g
        };
        let at_once = [id::GOLD, id::SILVER].map(|taken| {
            let mut g = start();
            g.play(taken);
            g
        });
        assert_eq!(told_apart(&at_once), [true, false]);
        let later = [id::SILVER, id::DUCHY].map(|taken| {
            let mut g = start();
            g.play(id::GOLD);
            to_p0(&mut g);
            g.play(taken);
            g
        });
        assert_eq!(told_apart(&later), [true, false]);
    }
}
