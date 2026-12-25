//! Until its player's next turn, each time another player gains a card they bought, they gain a
//! Curse; at the start of that turn, three coins (`docs/rules/cards/adventures.md`, Swamp Hag).

use crate::card::prelude::*;

pub(crate) struct SwampHag;

impl Behavior for SwampHag {
    const ID: CardId = id::SWAMP_HAG;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Whether the Attack affects a player is settled as it is played: what comes later is not heard for
/// one it does not.
fn play(h: Hook<'_, SwampHag>, me: Me) {
    let lasts = h.lasts();
    let mut p = h.plan();
    if lasts {
        p.attack_others(me, Hit);
    }
    p.at_next_turn(me, NextTurn);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<SwampHag> for Hit {
    fn hit(self, h: Hook<'_, SwampHag>, attacker: Me, _victim: Player) {
        h.plan().each_time_for_others(attacker, When::Gain, Bought);
    }
}

/// Not in a possessed turn: the player whose turn it is buys, and the other gains (Q-0102).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Bought;

impl Later<SwampHag> for Bought {
    fn wants(&self, _s: &State, f: &Fired) -> bool {
        f.bought
    }

    fn resume(self, h: Hook<'_, SwampHag>, f: Fired) {
        if let Some(curse) = h.state().slot_of(id::CURSE) {
            h.plan().gain(f.subject, curse, GainTo::Discard);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct NextTurn;

impl Later<SwampHag> for NextTurn {
    fn resume(self, h: Hook<'_, SwampHag>, _f: Fired) {
        h.plan().add_coins(3);
    }
}

frames!(SwampHag => enum Frame {
    then Each(EachOther<Hit>),
    each Bought(Bought),
    later NextTurn(NextTurn),
});
holds!(Hit {});
holds!(Bought {});
holds!(NextTurn {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::state::Policy;
    use crate::turn::When;

    const COPPERS: [CardId; 5] = [id::COPPER; 5];
    const WINDOW: Option<(Player, Asker, u8)> = Some((P1, Asker::Turn(Phase::Buy), 1));

    /// P0 plays `hand` in order, the first with the Action of the turn; P1 comes to its Buy decision
    /// with five Gold played and three Buys.
    fn hags(piles: &[&str], hand: &[CardId]) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, hand, &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.set_actions(hand.len() as u8);
        for &c in hand {
            g.step(card(c));
        }
        g.buy_phase(P1, &[id::GOLD; 5]);
        g.set_buys(3);
        g
    }

    /// `p` is at its Buy decision with two Buys: one purchase does not end the turn.
    fn shop(g: &mut Game, p: Player, treasures: &[CardId]) {
        g.buy_phase(p, treasures);
        g.set_buys(2);
    }

    fn curses(g: &Game, p: Player) -> u8 {
        g.count(Loc::Discard(p), id::CURSE)
    }

    /// Dominion-Adventures-Rules p.15, E22: a Curse with each card bought, none with an Event, and
    /// none any more once the owner's next turn starts, which gives three coins.
    #[test]
    fn each_card_another_player_buys_brings_a_curse_until_the_owner_s_next_turn() {
        let mut g = hags(&["Swamp Hag", "Village"], &[id::SWAMP_HAG]);
        g.step(card(id::VILLAGE));
        assert_eq!((curses(&g, P1), curses(&g, P0)), (1, 0));
        g.step(card(id::SILVER));
        assert_eq!((curses(&g, P1), g.count(Loc::InPlay(P0), id::SWAMP_HAG)), (2, 1));
        g.next_turn();
        assert_eq!((g.turn().0, g.coins(), g.pending()), (P0, 3, 0));
        shop(&mut g, P0, &[id::COPPER]);
        g.step(card(id::COPPER));
        assert_eq!((curses(&g, P0), curses(&g, P1)), (0, 2), "the owner's own purchase");
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::SWAMP_HAG), 0);
        shop(&mut g, P1, &[id::GOLD]);
        let before = g.count(Loc::Supply, id::CURSE);
        g.step(card(id::SILVER));
        assert_eq!(g.count(Loc::Supply, id::CURSE), before, "its effect is over");
    }

    /// Two Swamp Hags, and one a Throne Room plays twice, bring two Curses each time, as far as the
    /// pile has them; six coins, for a Throne Room too.
    #[test]
    fn two_plays_bring_two_curses_as_far_as_the_pile_has_them() {
        for hand in [&[id::SWAMP_HAG, id::SWAMP_HAG][..], &[id::THRONE_ROOM, id::SWAMP_HAG]] {
            let mut g = hags(&["Swamp Hag", "Throne Room"], hand);
            g.drain(id::CURSE, g.count(Loc::Supply, id::CURSE) - 3);
            assert_eq!(g.pending(), 2, "{hand:?}");
            g.step(card(id::SILVER));
            assert_eq!(curses(&g, P1), 2, "{hand:?}");
            g.step(card(id::SILVER));
            assert_eq!((curses(&g, P1), g.count(Loc::Supply, id::CURSE)), (3, 0), "{hand:?}");
            g.next_turn();
            assert_eq!((g.turn().0, g.coins()), (P0, 6), "{hand:?}");
        }
    }

    /// The buyer picks the order of the Curse among their own effects (Haggler), and what one of
    /// those gains is not bought.
    #[test]
    fn the_curse_stands_among_the_buyer_s_own_effects() {
        for hag_first in [true, false] {
            let mut g = Game::new(&["Swamp Hag", "Haggler"]);
            g.arrange(P0, &[id::SWAMP_HAG], &[id::COPPER; 10], &[], &[]);
            g.action_phase();
            g.play(id::SWAMP_HAG);
            g.next_turn();
            g.arrange(P1, &[id::HAGGLER, id::GOLD, id::GOLD], &[id::COPPER; 5], &[], &[]);
            g.action_phase();
            g.play(id::HAGGLER);
            g.until(P1, Phase::Treasure);
            g.step(Choice::Mode(0));
            g.until(P1, Phase::Buy);
            g.set_buys(2);
            g.step(card(id::GOLD));
            assert_eq!(g.asks(), WINDOW);
            g.accepted(&[id::SWAMP_HAG, id::HAGGLER].map(card));
            g.step(card(if hag_first { id::SWAMP_HAG } else { id::HAGGLER }));
            assert_eq!(curses(&g, P1), u8::from(hag_first));
            if !hag_first {
                assert_eq!(g.asks(), Some((P1, Asker::Card(id::HAGGLER), 1)));
            }
            g.step(card(id::SILVER));
            assert_eq!([id::CURSE, id::SILVER, id::GOLD].map(|c| g.count(Loc::Discard(P1), c)), [1, 1, 1]);
        }
    }

    /// A Moat shown as it is played keeps it off for good: nothing is heard. The coins come.
    #[test]
    fn a_moat_shown_to_the_play_keeps_every_curse_off() {
        for shown in [true, false] {
            let mut g = Game::new(&["Swamp Hag", "Moat"]);
            g.arrange(P0, &[id::SWAMP_HAG], &[id::COPPER; 10], &[], &[]);
            g.arrange(P1, &[id::MOAT], &COPPERS, &[], &[]);
            g.action_phase();
            g.play(id::SWAMP_HAG);
            g.step(if shown { card(id::MOAT) } else { Choice::Stop });
            g.close(id::MOAT);
            shop(&mut g, P1, &[id::GOLD]);
            g.step(card(id::SILVER));
            assert_eq!(curses(&g, P1), u8::from(!shown));
            g.next_turn();
            assert_eq!(g.coins(), 3);
        }
    }

    /// Q-0102: in a possessed turn the possessor gains what the possessed player buys, so nobody
    /// gains a card they bought. P0 played the Swamp Hag; and in P1's own turn after it, it acts.
    #[test]
    fn a_purchase_in_a_possessed_turn_brings_no_curse() {
        let mut g = Game::new(&["Swamp Hag", "Possession"]);
        g.arrange(P0, &[id::SWAMP_HAG, id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.set_actions(2);
        g.play(id::SWAMP_HAG);
        g.play(id::POSSESSION);
        for (kind, n) in [(TurnKind::Possessed, 0), (TurnKind::Normal, 1)] {
            g.next_turn();
            assert_eq!((g.turn().0, g.turn().1), (P1, kind));
            shop(&mut g, P1, &[id::GOLD]);
            g.step(card(id::SILVER));
            assert_eq!([P0, P1].map(|p| curses(&g, p)), [0, n], "{kind:?}");
        }
    }

    /// An Outpost turn of the other player is one of their turns: the Curses go on. One of the owner's
    /// own is the owner's next turn: it brings the coins and ends them.
    #[test]
    fn an_extra_turn_of_the_buyer_brings_curses_and_one_of_the_owner_ends_them() {
        let piles = ["Swamp Hag", "Outpost"];
        let mut g = hags(&piles, &[id::SWAMP_HAG]);
        g.step(card(id::OUTPOST));
        g.next_turn();
        assert_eq!((g.turn().0, g.pending()), (P0, 0));
        let mut g = Game::new(&piles);
        g.arrange(P0, &[id::SWAMP_HAG], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::SWAMP_HAG);
        g.next_turn();
        g.arrange(P1, &[id::OUTPOST], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Outpost));
        shop(&mut g, P1, &[id::GOLD]);
        g.step(card(id::SILVER));
        assert_eq!(curses(&g, P1), 1);

        let mut g = Game::new(&piles);
        g.arrange(P0, &[id::SWAMP_HAG, id::OUTPOST], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.set_actions(2);
        g.play(id::SWAMP_HAG);
        g.play(id::OUTPOST);
        g.next_turn();
        assert_eq!((g.turn().0, g.turn().1, g.coins(), g.pending()), (P0, TurnKind::Outpost, 3, 0));
        shop(&mut g, P1, &[id::GOLD]);
        g.step(card(id::SILVER));
        assert_eq!(curses(&g, P1), 0);
    }

    /// The mechanism alone (`Plan::watch_others`), with Haggler's effect in place of a card's: P0 hears
    /// P1's purchases in a window of its own after P1's (W2), and is asked in P1's turn. P1's Swamp Hag
    /// Curse comes first. Only P0's effect stands there: P0's Moat and P1's own Haggler do not.
    #[test]
    fn a_player_who_watches_the_others_is_asked_in_their_turn() {
        let piles = ["Swamp Hag", "Haggler", "Moat", "Watchtower"];
        let mut of = Game::new(&piles);
        of.arrange(P0, &[id::HAGGLER], &[], &[], &[]);
        of.action_phase();
        of.play(id::HAGGLER);
        let mut g = hags(&piles, &[id::SWAMP_HAG]);
        g.arrange(P0, &[id::MOAT, id::WATCHTOWER], &COPPERS, &[], &[]);
        let asked = Some((P0, Asker::Card(id::HAGGLER), 1));
        g.listen_as(&of, id::HAGGLER, (P0, When::Gain, Policy::WATCH_OTHERS));
        g.step(card(id::GOLD));
        assert_eq!((g.asks(), g.actor(), curses(&g, P1)), (asked, Some(P0), 1));
        for p in [P0, P1] {
            let o = g.s.observe(p);
            assert_eq!(o.legal().is_some(), p == P0, "{p:?}");
        }
        g.step(card(id::SILVER));
        // P0's own gain in P1's turn opens P0's window, where the Watchtower stands.
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Buy), 1)));
        g.step(Choice::Stop);
        assert_eq!((g.count(Loc::Discard(P0), id::SILVER), g.asks()), (1, Some((P1, Asker::Turn(Phase::Buy), 0))));
        g.next_turn();
        assert_eq!((g.turn().0, g.pending()), (P0, 0));
    }

    /// The mechanism alone: "the next time", kept over the turns until its event, then gone
    /// (`Plan::next_time`), and "at the start of each of your turns", for good (`Plan::each_turn`).
    #[test]
    fn an_effect_can_wait_for_its_event_over_turns_and_one_can_act_at_each_start() {
        let mut g = Game::new(&["Swamp Hag", "Village"]);
        let of = hags(&["Swamp Hag", "Village"], &[id::SWAMP_HAG]);
        // The first entry a Swamp Hag registers is its coins.
        let three = |g: &mut Game, policy| g.listen_as(&of, id::SWAMP_HAG, (P0, When::StartOfTurn, policy));
        g.action_phase();
        three(&mut g, Policy::EACH_TURN);
        three(&mut g, Policy::EACH_TURN);
        three(&mut g, Policy::NEXT_TIME);
        for coins in [9, 6, 6] {
            g.next_turn();
            assert_eq!((g.turn().0, g.coins()), (P1, 0));
            g.next_turn();
            assert_eq!((g.turn().0, g.coins()), (P0, coins));
        }
        assert_eq!(g.pending(), 1);
    }
}
