use crate::card::prelude::*;

pub(crate) struct Gear;

impl Behavior for Gear {
    const ID: CardId = id::GEAR;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const GROUP: Option<GroupFn<Self>> = Some(next_turn);
}

fn play(h: Hook<'_, Gear>, me: Me) {
    let lasts = h.lasts();
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.pick(SetAside { me, lasts });
}

/// Up to two cards of the hand, those just drawn included (Adventures p.12). With none, nothing
/// waits and the Gear goes at this turn's Clean-up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SetAside {
    me: Me,
    lasts: bool,
}

impl Selects<Gear> for SetAside {
    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn set(&self, s: &State) -> SetSpec {
        let max = s.size(Loc::Hand(self.me.owner())).min(2) as u8;
        SetSpec { from: Loc::Hand(self.me.owner()), min: 0, max }
    }

    fn take(self, h: Hook<'_, Gear>, sel: Selection) -> Spent {
        let group = h.state().free_group(self.me.owner());
        let any = sel.len() > 0;
        let mut p = h.plan();
        let spent = p.set_aside_selected(group, sel);
        if any {
            if self.lasts {
                p.keep_group(self.me, group);
            } else {
                p.strand_group(group);
            }
        }
        spent
    }
}

fn next_turn(h: Hook<'_, Gear>, group: Group) {
    h.plan().return_group(group);
}

frames!(Gear => enum Frame {
    pick SetAside(SetAside),
});
holds!(SetAside { me, lasts });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 5] = ["Gear", "Throne Room", "Royal Carriage", "Village", "Band of Misfits"];
    const SET: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::GEAR), 0));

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

    /// Adventures p.12: two cards, then up to two of the hand face down until the next turn
    /// starts.
    #[test]
    fn up_to_two_cards_wait_for_the_next_turn() {
        for (picks, waits) in [(&[id::GOLD, id::DUCHY][..], 2), (&[id::GOLD][..], 1), (&[][..], 0)] {
            let mut g = ready(&[id::GEAR, id::ESTATE], &[id::GOLD, id::DUCHY]);
            g.play(id::GEAR);
            assert_eq!(g.asks(), SET);
            for &c in picks {
                g.play(c);
            }
            g.close(id::GEAR);
            assert_eq!(g.groups(P0).iter().map(Vec::len).sum::<usize>(), waits);
            assert_eq!(g.pending(), usize::from(waits > 0));
            g.next_turn();
            assert_eq!(g.count(Loc::InPlay(P0), id::GEAR), u8::from(waits > 0));
            if waits == 0 {
                continue;
            }
            g.next_turn();
            let came: u8 = picks.iter().map(|&c| g.count(Loc::Hand(P0), c)).sum();
            assert_eq!((g.groups(P0).len(), g.pending(), usize::from(came)), (0, 0, waits));
            g.next_turn();
            assert_eq!(g.count(Loc::InPlay(P0), id::GEAR), 0);
        }
    }

    /// With an empty deck and an empty hand there is nothing to pick.
    #[test]
    fn with_no_card_it_is_discarded_this_turn() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::GEAR], &[], &[], &[]);
        g.action_phase();
        g.play(id::GEAR);
        assert_eq!((g.pending(), g.groups(P0).len(), g.past_actions()), (0, 0, true));
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::GEAR), 0);
    }

    /// Two plays keep two groups; each comes back whole.
    #[test]
    fn each_play_keeps_its_own_group() {
        for by in [id::THRONE_ROOM, id::ROYAL_CARRIAGE] {
            let mut g = Game::new(&PILES);
            let mut hand = vec![id::GEAR, id::ESTATE, id::DUCHY];
            if by == id::ROYAL_CARRIAGE {
                g.to_mat(P0, by);
            } else {
                hand.push(by);
            }
            g.arrange(
                P0,
                &hand,
                &[&[id::GOLD, id::SILVER, id::PROVINCE, id::CURSE][..], &[id::COPPER; 12]].concat(),
                &[],
                &[],
            );
            g.action_phase();
            if by == id::THRONE_ROOM {
                g.play(by);
            }
            g.play(id::GEAR);
            // A set is picked in the order of the kinds: Silver before Gold.
            g.play(id::SILVER);
            g.play(id::GOLD);
            if by == id::ROYAL_CARRIAGE {
                g.call_carriage();
            }
            g.play(id::ESTATE);
            g.play(id::DUCHY);
            let mut groups = vec![vec![id::SILVER, id::GOLD], vec![id::ESTATE, id::DUCHY]];
            groups.iter_mut().for_each(|g| g.sort_unstable());
            assert_eq!((g.groups(P0), g.pending()), (groups, 2), "{by:?}");
            to_p0(&mut g);
            assert_eq!((g.groups(P0).len(), g.pending()), (0, 0));
            assert_eq!([id::GOLD, id::SILVER, id::ESTATE, id::DUCHY].map(|c| g.count(Loc::Hand(P0), c)), [1; 4]);
            assert_eq!([id::GEAR, by].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1]);
            g.next_turn();
            assert_eq!([id::GEAR, by].map(|c| g.count(Loc::InPlay(P0), c)), [0, 0]);
        }
    }

    #[test]
    fn a_reckless_gear_keeps_two_groups() {
        let mut g = Game::traits(&["Gear"], &[], &[("Reckless", "Gear")]);
        g.arrange(P0, &[id::GEAR, id::ESTATE, id::DUCHY], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::GEAR);
        g.play(id::ESTATE);
        g.close(id::GEAR);
        g.play(id::DUCHY);
        g.close(id::GEAR);
        assert_eq!((g.groups(P0).len(), g.pending()), (2, 2));
    }

    /// A Throne Room played from the Supply keeps nothing in play: what the second play sets
    /// aside stays aside (Q-0020, Q-0066).
    #[test]
    fn a_lost_play_s_cards_stay_aside() {
        let mut g = ready(&[id::BAND_OF_MISFITS, id::GEAR, id::ESTATE, id::DUCHY], &[id::COPPER; 4]);
        g.play(id::BAND_OF_MISFITS);
        g.play(id::THRONE_ROOM);
        g.play(id::GEAR);
        g.play(id::ESTATE);
        g.close(id::GEAR);
        g.play(id::DUCHY);
        g.close(id::GEAR);
        assert_eq!((g.groups(P0), g.pending()), (vec![vec![id::ESTATE]], 1));
        assert_eq!(g.count(Loc::Stranded(P0), id::DUCHY), 1);
    }

    #[test]
    fn band_of_misfits_cannot_play_it() {
        let mut g = ready(&[id::BAND_OF_MISFITS], &[]);
        g.play(id::BAND_OF_MISFITS);
        g.refused(card(id::GEAR));
    }

    /// The possessor picks for the possessed player and sees the cards come back.
    #[test]
    fn a_possessed_player_s_gear_returns_in_that_player_s_own_turn() {
        let mut g = possessed(&PILES, &[id::GEAR, id::GOLD], &[id::COPPER; 12]);
        g.play(id::GEAR);
        assert_eq!((g.asks(), g.actor()), (Some((P1, Asker::Card(id::GEAR), 0)), Some(P0)));
        g.play(id::GOLD);
        g.close(id::GEAR);
        assert_eq!(g.groups(P1), vec![vec![id::GOLD]]);
        g.next_turn();
        while g.turn().0 != P1 {
            g.next_turn();
        }
        assert_eq!(
            (g.turn().1, g.count(Loc::Hand(P1), id::GOLD), g.seen(P0, Loc::Hand(P1), id::GOLD)),
            (TurnKind::Normal, 1, 1)
        );
    }

    /// The cards that wait when the game ends are their owner's.
    #[test]
    fn cards_that_wait_when_the_game_ends_count() {
        let mut g = ready(&[id::GEAR, id::DUCHY, id::PROVINCE], &[]);
        g.play(id::GEAR);
        g.play(id::DUCHY);
        g.play(id::PROVINCE);
        g.drain(id::PROVINCE, g.count(Loc::Supply, id::PROVINCE));
        g.next_turn();
        assert!(g.s.decision().is_none(), "the Province pile is empty");
        assert_eq!((g.groups(P0).len(), g.vp()[0]), (1, 3 + 6));
    }

    /// Two Gears and an Amulet: with the Amulet between them the owner says whose cards come
    /// first, and the other's come after it.
    #[test]
    fn the_owner_chooses_which_gear_returns_first() {
        for (answer, trashed) in [(0, id::ESTATE), (1, id::DUCHY)] {
            let mut g = Game::new(&["Gear", "Amulet", "Village"]);
            let hand = [id::VILLAGE, id::VILLAGE, id::GEAR, id::GEAR, id::AMULET, id::ESTATE, id::DUCHY];
            g.arrange(P0, &hand, &[id::COPPER; 16], &[], &[]);
            g.action_phase();
            g.play(id::VILLAGE);
            g.play(id::VILLAGE);
            for aside in [id::ESTATE, id::DUCHY] {
                g.play(id::GEAR);
                g.play(aside);
                g.close(id::GEAR);
            }
            g.play(id::AMULET);
            g.step(Choice::Mode(0));
            to_p0(&mut g);
            g.play(id::GEAR);
            g.step(Choice::Mode(answer));
            assert_eq!([id::ESTATE, id::DUCHY].map(|c| g.count(Loc::Hand(P0), c) == 1), [answer == 0, answer == 1]);
            let before = g.count(Loc::Trash, trashed);
            g.play(id::AMULET);
            g.step(Choice::Mode(1));
            g.play(trashed);
            let gone = g.count(Loc::Trash, trashed) - before;
            assert_eq!((gone, g.groups(P0).len()), (1, 0), "the other Gear returned alone");
        }
    }

    /// The other player sees how many cards wait and not which.
    #[test]
    fn the_cards_set_aside_are_hidden_from_the_other_player() {
        let w = [id::ESTATE, id::DUCHY].map(|aside| {
            let mut g = ready(&[id::GEAR, id::ESTATE, id::DUCHY], &[id::COPPER; 4]);
            g.play(id::GEAR);
            g.play(aside);
            g.close(id::GEAR);
            g
        });
        alike(P1, w, 2, playing(&[id::COPPER]));
    }

    /// Whether the order of two Gears' groups is asked tells nothing of what they hold, which the
    /// other player does not see: two Estates in one world, an Estate and a Duchy in the other.
    #[test]
    fn the_order_is_asked_of_equal_groups_as_of_different_ones() {
        let worlds = [id::ESTATE, id::DUCHY].map(|second| {
            let mut g = Game::new(&["Gear", "Caravan", "Village"]);
            let hand =
                [id::VILLAGE, id::VILLAGE, id::GEAR, id::GEAR, id::CARAVAN, id::ESTATE, id::ESTATE, id::DUCHY];
            g.arrange(P0, &hand, &[id::COPPER; 24], &[], &[]);
            g.action_phase();
            g.play(id::VILLAGE);
            g.play(id::VILLAGE);
            for card in [id::ESTATE, second] {
                g.play(id::GEAR);
                g.play(card);
                g.close(id::GEAR);
            }
            g.play(id::CARAVAN);
            to_p0(&mut g);
            g.play(id::GEAR);
            assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Start), 3)), "{second:?}");
            g
        });
        alike(P1, worlds, 3, playing(&[id::CARAVAN]));
    }

    /// `State::clone_from` writes only the live items of the two set-aside tables: the target
    /// equals the source whether it held more of them or fewer.
    #[test]
    fn a_copy_over_longer_and_shorter_tables_is_equal() {
        let empty = ready(&[id::GEAR, id::ESTATE], &[]);
        let mut full = ready(&[id::GEAR, id::ESTATE], &[]);
        full.play(id::GEAR);
        full.play(id::ESTATE);
        full.close(id::GEAR);
        for (from, over) in [(&empty, &full), (&full, &empty)] {
            let mut s = over.s;
            s.clone_from(&from.s);
            assert!(s == from.s);
        }
    }
}
