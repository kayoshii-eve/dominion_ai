use crate::card::prelude::*;

pub(crate) struct Haven;

impl Behavior for Haven {
    const ID: CardId = id::HAVEN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// The next-turn half is registered with the card it returns, so a Haven that sets nothing aside
/// is discarded at this turn's Clean-up (Seaside2nd p.3, p.4). A play whose half is lost
/// (`Hook::lasts`) sets a card aside all the same, and nothing brings it back (Q-0066).
fn play(h: Hook<'_, Haven>, me: Me) {
    let lasts = h.lasts();
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.ask(SetAside { me, lasts });
}

/// Required while the hand holds a card, the card just drawn included.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SetAside {
    me: Me,
    lasts: bool,
}

impl Decide<Haven> for SetAside {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.me.owner())
    }

    fn resume(self, h: Hook<'_, Haven>, card: Slot) {
        let mut p = h.plan();
        if self.lasts {
            p.set_aside_down(Group::haven(self.me.owner()), card);
            p.at_next_turn_for(self.me, NextTurn, card);
        } else {
            p.strand(self.me.owner(), card);
        }
    }
}

/// One card for each half: `f.player` picks which of the cards their Havens hold, which is to
/// resolve the Havens in any order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<Haven> for NextTurn {
    fn resume(self, h: Hook<'_, Haven>, f: Fired) {
        h.plan().ask(Return { owner: f.player });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Return {
    owner: Player,
}

impl Decide<Haven> for Return {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Waiting(Group::haven(self.owner)))
    }

    fn resume(self, h: Hook<'_, Haven>, card: Slot) {
        h.plan().return_to_hand(Group::haven(self.owner), card);
    }
}

frames!(Haven => enum Frame {
    ask SetAside(SetAside),
    later NextTurn(NextTurn),
    ask Return(Return),
});
holds!(SetAside { me, lasts });
holds!(NextTurn {});
holds!(Return { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Haven", "Throne Room", "Outpost", "Possession", "Royal Carriage", "Vassal"];
    const HELD: [Loc; 2] = [Loc::Waiting(Group::haven(P0)), Loc::Waiting(Group::haven(P1))];

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// To P0's next turn, whose Clean-up hand is `next`.
    fn to_p0(g: &mut Game) {
        g.next_turn();
        while g.turn().0 != P0 {
            g.next_turn();
        }
    }

    /// Seaside2nd p.4: a card, an Action, then a card from hand face down until the owner's next
    /// turn starts. The other player sees that a card lies there, and not which returned. Haven
    /// stays in play until that turn's Clean-up.
    #[test]
    fn a_card_waits_face_down_and_comes_back_at_the_start_of_the_next_turn() {
        let mut g = ready(
            &[id::HAVEN, id::COPPER],
            &[id::PROVINCE, id::SILVER, id::SILVER, id::SILVER, id::SILVER, id::SILVER],
        );
        g.play(id::HAVEN);
        assert_eq!((g.actions(), g.asks()), (1, Some((P0, Asker::Card(id::HAVEN), 0))));
        g.refused(Choice::Stop);
        g.play(id::PROVINCE);
        assert_eq!(HELD.map(|at| g.size(at)), [1, 0]);
        assert_eq!((g.known(P0, HELD[0]), g.known(P1, HELD[0]), g.vp()[0]), (1, 0, 6), "it is still P0's card");
        g.next_turn();
        assert_eq!((g.turn().0, g.size(HELD[0]), g.count(Loc::InPlay(P0), id::HAVEN)), (P1, 1, 1));
        g.next_turn();
        assert_eq!((g.size(HELD[0]), g.count(Loc::Hand(P0), id::PROVINCE), g.size(Loc::Hand(P0))), (0, 1, 6));
        assert_eq!((g.known(P1, Loc::Hand(P0)), g.count(Loc::InPlay(P0), id::HAVEN)), (0, 1));
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::HAVEN), 0);
    }

    /// With no card to set aside nothing waits, and the Haven goes at this turn's Clean-up.
    #[test]
    fn with_no_card_to_set_aside_it_is_discarded_this_turn() {
        let mut g = ready(&[id::HAVEN], &[]);
        g.play(id::HAVEN);
        assert_eq!((g.pending(), g.size(HELD[0]), g.past_actions()), (0, 0, true));
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::HAVEN), 0);
    }

    /// Two plays hold two cards under one entry; each comes back by itself, in the order P0
    /// picks. By Throne Room, by a Royal Carriage, and by two Havens.
    #[test]
    fn two_plays_return_two_cards_one_at_a_time() {
        for (hand, rc) in
            [([id::THRONE_ROOM, id::HAVEN], false), ([id::HAVEN, id::COPPER], true), ([id::HAVEN; 2], false)]
        {
            let mut g = Game::new(&PILES);
            if rc {
                g.to_mat(P0, id::ROYAL_CARRIAGE);
            }
            g.arrange(
                P0,
                &hand,
                &[id::GOLD, id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
                &[],
                &[],
            );
            g.action_phase();
            if hand[0] == id::THRONE_ROOM {
                g.play(id::THRONE_ROOM);
            }
            // A required pick of one card alone is taken by the run loop.
            let aside = |g: &mut Game, c| {
                if matches!(g.asks(), Some((_, Asker::Card(id::HAVEN), 0))) {
                    g.play(c);
                }
            };
            g.play(id::HAVEN);
            aside(&mut g, id::GOLD);
            if rc {
                g.step(card(id::ROYAL_CARRIAGE));
            } else if hand[0] == id::HAVEN {
                g.play(id::HAVEN);
            }
            aside(&mut g, id::ESTATE);
            assert_eq!((g.pending(), g.count(HELD[0], id::GOLD), g.count(HELD[0], id::ESTATE)), (1, 1, 1), "{hand:?}");
            to_p0(&mut g);
            let asks = g.asks().expect("P0 picks");
            assert_eq!((asks, g.legal()), ((P0, Asker::Card(id::HAVEN), 2), vec![card(id::GOLD), card(id::ESTATE)]));
            g.play(id::GOLD);
            assert_eq!([id::GOLD, id::ESTATE].map(|c| g.count(Loc::Hand(P0), c)), [1, 1]);
            assert_eq!((g.size(HELD[0]), g.pending()), (0, 0));
        }
    }

    #[test]
    fn a_reckless_haven_holds_two_cards_and_goes_back_to_its_pile() {
        let mut g = Game::traits(&["Haven"], &[], &[("Reckless", "Haven")]);
        g.arrange(P0, &[id::HAVEN, id::GOLD], &[id::ESTATE, id::SILVER], &[], &[]);
        g.action_phase();
        let pile = g.count(Loc::Supply, id::HAVEN);
        g.play(id::HAVEN);
        g.play(id::GOLD);
        g.play(id::ESTATE);
        assert_eq!(g.size(HELD[0]), 2);
        to_p0(&mut g);
        g.play(id::ESTATE);
        assert_eq!((g.size(HELD[0]), g.count(Loc::Hand(P0), id::GOLD)), (0, 1));
        g.next_turn();
        assert_eq!(g.count(Loc::Supply, id::HAVEN), pile + 1);
    }

    #[test]
    fn vassal_plays_it_from_the_discard_pile() {
        let mut g = ready(&[id::VASSAL, id::GOLD], &[id::HAVEN, id::COPPER]);
        g.play(id::VASSAL);
        g.play(id::HAVEN);
        g.play(id::GOLD);
        assert_eq!((g.count(HELD[0], id::GOLD), g.pending()), (1, 1));
    }

    /// An Outpost turn is the owner's next turn.
    #[test]
    fn it_returns_in_an_outpost_turn() {
        let mut g = ready(&[id::HAVEN, id::OUTPOST, id::GOLD], &[id::COPPER; 9]);
        g.play(id::HAVEN);
        g.play(id::GOLD);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P0, TurnKind::Outpost));
        assert_eq!((g.size(HELD[0]), g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Hand(P0))), (0, 1, 4));
    }

    /// A possessed turn is the possessed player's next turn: the card comes back in it, and the
    /// possessor sees it. The possessor's own turn returns nothing.
    #[test]
    fn it_returns_in_a_possessed_turn_before_the_possessor() {
        let mut g = ready(&[id::HAVEN, id::GOLD], &[id::COPPER; 12]);
        g.arrange(P1, &[id::POSSESSION], &[id::COPPER; 5], &[], &[]);
        g.play(id::HAVEN);
        g.play(id::GOLD);
        g.next_turn();
        g.play(id::POSSESSION);
        assert_eq!((g.turn().0, g.size(HELD[0]), g.known(P1, HELD[0])), (P1, 1, 0));
        g.next_turn();
        assert_eq!((g.turn().0, g.actor(), g.size(HELD[0])), (P0, Some(P1), 0));
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.seen(P1, Loc::Hand(P0), id::GOLD)), (1, 1));
    }

    /// Played in a possessed turn, it holds the possessed player's card until that player's next
    /// turn, not the possessor's; the possessor picked the card and knows it when it returns.
    #[test]
    fn a_possessed_player_s_haven_waits_for_that_player_s_next_turn() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.arrange(P1, &[id::HAVEN, id::GOLD], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        g.play(id::HAVEN);
        g.play(id::GOLD);
        assert_eq!((HELD.map(|at| g.size(at)), g.known(P0, HELD[1])), ([0, 1], 1));
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Normal));
        assert_eq!((g.size(HELD[1]), g.seen(P0, Loc::Hand(P1), id::GOLD)), (0, 1));
    }

    /// Which card waits is its owner's alone to know, at the pick and after it returns: the worlds
    /// pick differently from one hand.
    #[test]
    fn which_card_waits_is_hidden_from_the_other_player() {
        let w = [id::ESTATE, id::DUCHY].map(|aside| {
            let mut g = ready(&[id::HAVEN, id::ESTATE, id::DUCHY], &[id::COPPER; 12]);
            g.play(id::HAVEN);
            g.play(aside);
            g
        });
        alike(P1, w, 2, playing(&[]));
    }

    /// The cards of both players' mats and Havens are theirs when the game ends.
    #[test]
    fn cards_that_wait_when_the_game_ends_are_their_owner_s() {
        let mut g = Game::new(&["Haven", "Island", "Native Village", "Village"]);
        let hand = [id::VILLAGE, id::VILLAGE, id::HAVEN, id::NATIVE_VILLAGE, id::ISLAND, id::DUCHY, id::ESTATE];
        let hand = [&hand[..], &[id::GOLD, id::GOLD, id::SILVER]].concat();
        g.arrange(P0, &hand, &[id::COPPER, id::COPPER, id::COPPER, id::PROVINCE, id::COPPER], &[], &[]);
        g.action_phase();
        for c in [id::VILLAGE, id::VILLAGE, id::HAVEN, id::DUCHY, id::NATIVE_VILLAGE] {
            g.play(c);
        }
        g.step(Choice::Mode(0));
        g.play(id::ISLAND);
        g.play(id::ESTATE);
        let census = g.s.owned(P0);
        g.drain(id::PROVINCE, g.count(Loc::Supply, id::PROVINCE) - 1);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.play(id::PROVINCE);
        g.next_turn();
        assert!(g.s.decision().is_none(), "the last Province ends the game");
        assert_eq!((g.size(HELD[0]), g.size(Loc::IslandMat(P0)), g.size(Loc::VillageMat(P0))), (1, 2, 1));
        assert_eq!(g.s.owned(P0), census + 1);
        assert_eq!(g.count(Loc::VillageMat(P0), id::PROVINCE), 1);
        assert_eq!(g.vp()[0], 3 + 2 + 1 + 6 + 6, "Haven's Duchy, Island and its Estate, the mat's Province, the last");
    }

    /// No card plays a Duration where it lies (the February 2025 errata), so only Haven itself
    /// holds a card.
    #[test]
    fn band_of_misfits_and_overlord_cannot_play_it() {
        let mut g = Game::new(&["Haven", "Band of Misfits", "Overlord", "Village", "Smithy"]);
        g.arrange(P0, &[id::VILLAGE, id::BAND_OF_MISFITS, id::OVERLORD], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        for by in [id::BAND_OF_MISFITS, id::OVERLORD] {
            g.play(by);
            g.refused(card(id::HAVEN));
            g.play(id::VILLAGE);
        }
    }

    /// A Throne Room played from the Supply keeps nothing in play and its second play's half is
    /// lost (Q-0020): the second card is set aside with nothing to bring it back (Q-0066). It is
    /// its owner's to the end, who may look at it; the other player sees only that it lies there.
    #[test]
    fn a_card_whose_return_is_lost_stays_aside_to_the_end_and_is_its_owner_s() {
        let lost = Loc::Stranded(P0);
        let mut g = Game::new(&["Haven", "Band of Misfits", "Throne Room", "Village"]);
        let hand = [id::BAND_OF_MISFITS, id::HAVEN, id::GOLD, id::DUCHY];
        g.arrange(P0, &hand, &[id::COPPER; 14], &[], &[]);
        g.action_phase();
        let owned = g.s.owned(P0);
        g.play(id::BAND_OF_MISFITS);
        g.play(id::THRONE_ROOM);
        for c in [id::HAVEN, id::GOLD, id::DUCHY] {
            g.play(c);
        }
        assert_eq!((g.count(HELD[0], id::GOLD), g.count(lost, id::DUCHY), g.pending()), (1, 1, 1));
        assert_eq!((g.known(P0, lost), g.known(P1, lost), g.s.owned(P0)), (1, 0, owned));
        to_p0(&mut g);
        assert_eq!((g.size(HELD[0]), g.count(Loc::Hand(P0), id::GOLD), g.size(lost)), (0, 1, 1));
        to_p0(&mut g);
        assert_eq!((g.size(lost), g.vp()[0]), (1, 3), "it does not come back, and counts");
        g.drain(id::PROVINCE, g.count(Loc::Supply, id::PROVINCE));
        g.next_turn();
        assert!(g.s.decision().is_none(), "the Province pile is empty");
        assert_eq!((g.count(lost, id::DUCHY), g.vp()[0], g.known(P1, lost)), (1, 3, 0));
        assert_eq!(g.s.owned(P0), owned);
    }

    /// The other player is not told which card was set aside for good.
    #[test]
    fn which_card_stays_aside_is_hidden_from_the_other_player() {
        let w = [id::ESTATE, id::DUCHY].map(|aside| {
            let mut g = Game::new(&["Haven", "Band of Misfits", "Throne Room", "Village"]);
            let hand = [id::BAND_OF_MISFITS, id::HAVEN, id::GOLD, id::ESTATE, id::DUCHY];
            g.arrange(P0, &hand, &[id::COPPER; 14], &[], &[]);
            g.action_phase();
            for c in [id::BAND_OF_MISFITS, id::THRONE_ROOM, id::HAVEN, id::GOLD, aside] {
                g.play(c);
            }
            assert_eq!(g.count(Loc::Stranded(P0), aside), 1);
            g
        });
        alike(P1, w, 2, playing(&[]));
    }

    /// The same in a possessed turn: the possessor picked the card and knows it.
    #[test]
    fn a_possessor_sees_a_card_whose_return_is_lost() {
        let lost = Loc::Stranded(P1);
        let mut g = Game::new(&["Haven", "Band of Misfits", "Throne Room", "Possession", "Village"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.arrange(P1, &[id::BAND_OF_MISFITS, id::HAVEN, id::GOLD, id::DUCHY], &[id::COPPER; 14], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        for c in [id::BAND_OF_MISFITS, id::THRONE_ROOM, id::HAVEN, id::GOLD, id::DUCHY] {
            g.play(c);
        }
        assert_eq!((g.size(lost), g.known(P0, lost), g.known(P1, lost)), (1, 1, 1));
    }

    /// The possessor sees a card its owner's own earlier turn left there, from the start of the
    /// possessed turn (Q-0062).
    #[test]
    fn a_possessor_looks_at_a_card_stranded_in_an_earlier_turn() {
        let lost = Loc::Stranded(P0);
        let mut g = Game::new(&["Haven", "Band of Misfits", "Throne Room", "Possession", "Village"]);
        let hand = [id::BAND_OF_MISFITS, id::HAVEN, id::GOLD, id::DUCHY];
        g.arrange(P0, &hand, &[id::COPPER; 14], &[], &[]);
        g.arrange(P1, &[id::POSSESSION], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        for c in [id::BAND_OF_MISFITS, id::THRONE_ROOM, id::HAVEN, id::GOLD, id::DUCHY] {
            g.play(c);
        }
        g.next_turn();
        g.play(id::POSSESSION);
        assert_eq!((g.size(lost), g.known(P1, lost)), (1, 0));
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1, g.actor()), (P0, TurnKind::Possessed, Some(P1)));
        assert_eq!((g.size(lost), g.seen(P1, lost, id::DUCHY)), (1, 1));
    }

    /// The possessor who picks which card returns sees it, so goes on knowing the other two.
    #[test]
    fn a_possessor_who_picks_the_return_keeps_knowing_the_others() {
        let cards = [id::HAVEN, id::HAVEN, id::HAVEN, id::GOLD, id::DUCHY, id::ESTATE];
        let mut g = ready(&cards, &[id::COPPER; 12]);
        g.arrange(P1, &[id::POSSESSION], &[id::COPPER; 5], &[], &[]);
        for aside in [id::GOLD, id::DUCHY, id::ESTATE] {
            g.play(id::HAVEN);
            g.play(aside);
        }
        g.next_turn();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!((g.turn().1, g.actor()), (TurnKind::Possessed, Some(P1)));
        assert_eq!((g.size(HELD[0]), g.known(P1, HELD[0])), (3, 3));
        g.play(id::GOLD);
        assert_eq!((g.size(HELD[0]), g.known(P1, HELD[0])), (2, 2));
    }

    /// The possessor saw both cards of one Haven go aside. In its owner's next turn they come back
    /// in the order the owner picks, with Tide Pools' discard between them, and the possessor is
    /// not told which came first: the worlds differ in that pick alone.
    #[test]
    fn which_of_two_seen_cards_returned_first_is_its_owner_s_to_know() {
        let w = [id::GOLD, id::DUCHY].map(|first| {
            let piles = ["Haven", "Possession", "Tide Pools", "Village"];
            let mut g = Game::traits(&piles, &[], &[("Reckless", "Haven")]);
            g.arrange(P1, &[id::POSSESSION], &[id::COPPER; 6], &[], &[]);
            g.next_turn();
            g.play(id::POSSESSION);
            let hand = [id::HAVEN, id::TIDE_POOLS, id::GOLD, id::DUCHY, id::ESTATE];
            g.arrange(P0, &hand, &[id::COPPER; 20], &[], &[]);
            g.next_turn();
            for c in [id::HAVEN, id::GOLD, id::DUCHY, id::TIDE_POOLS] {
                g.play(c);
            }
            assert_eq!(g.known(P1, HELD[0]), 2);
            g.next_turn();
            assert_eq!((g.turn().0, g.turn().1), (P0, TurnKind::Normal));
            g.play(id::HAVEN);
            g.play(first);
            assert_eq!((g.size(HELD[0]), g.count(Loc::Hand(P0), first)), (1, 1));
            g
        });
        let asked = alike(P1, w, 3, playing(&[id::TIDE_POOLS, id::COPPER, id::HAVEN]));
        assert!(asked.contains(&Asker::Card(id::TIDE_POOLS)), "{asked:?}");
    }
}
