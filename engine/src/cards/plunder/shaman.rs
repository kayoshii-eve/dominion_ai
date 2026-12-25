//! Played: one Action, one coin, and a card of the hand may be trashed. In a game with its pile each
//! player, at the start of each of their turns, gains a card from the trash that costs up to 6
//! (`docs/rules/cards/plunder.md`, Shaman).

use crate::card::prelude::*;

pub(crate) struct Shaman;

impl Behavior for Shaman {
    const ID: CardId = id::SHAMAN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::StartOfTurn, live: Live::Pile, optional: false, fire: turn_starts }];
}

fn play(h: Hook<'_, Shaman>, me: Me) {
    let mut p = h.plan();
    p.add_actions(1);
    p.add_coins(1);
    p.ask(TrashOne { owner: me.owner() });
}

/// With no such card in the trash it does nothing, and its player may have it do so before another
/// effect of the window trashes one.
fn turn_starts(h: Hook<'_, Shaman>, f: Fired) {
    h.plan().ask(Regain { owner: f.player });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TrashOne {
    owner: Player,
}

impl Decide<Shaman> for TrashOne {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.owner)
    }

    fn resume(self, h: Hook<'_, Shaman>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().trash(self.owner, card, Loc::Hand(self.owner));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Regain {
    owner: Player,
}

impl Decide<Shaman> for Regain {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Trash)
    }

    /// A cost with a Potion or Debt in it is not one up to 6.
    fn allows(&self, s: &State, card: Slot) -> bool {
        let c = s.cost_of(card);
        c.coins <= 6 && !c.potion && c.debt == 0
    }

    fn resume(self, h: Hook<'_, Shaman>, card: Slot) {
        h.plan().gain_from_trash(self.owner, card, GainTo::Discard);
    }
}

frames!(Shaman => enum Frame {
    ask TrashOne(TrashOne),
    ask Regain(Regain),
});
holds!(TrashOne { owner });
holds!(Regain { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::{GainTo, Step};

    const REGAIN: Asker = Asker::Card(id::SHAMAN);
    const ACTION: Asker = Asker::Turn(Phase::Action);

    /// P0's Action decision with `hand` over Coppers; the trash holds `trash`.
    fn ready(piles: &[&str], hand: &[CardId], trash: &[CardId]) -> Game {
        let mut g = Game::new(&[&["Shaman"], piles].concat());
        g.arrange(P0, hand, &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[], &[id::COPPER; 5], &[], &[]);
        g.empty_the_trash();
        for &c in trash {
            g.drain(c, 1);
        }
        g.action_phase();
        g
    }

    #[test]
    fn played_it_gives_an_action_and_a_coin_and_may_trash_a_card() {
        let mut g = ready(&[], &[id::SHAMAN, id::ESTATE, id::CURSE], &[]);
        g.play(id::SHAMAN);
        assert_eq!((g.actions(), g.coins()), (1, 1));
        assert_eq!(offered(&g.legal()), [None, Some("Estate"), Some("Curse")]);
        let mut kept = g;
        kept.step(Choice::Stop);
        assert_eq!((kept.size(Loc::Trash), kept.size(Loc::Hand(P0))), (0, 2));
        g.step(card(id::CURSE));
        assert_eq!((g.count(Loc::Trash, id::CURSE), g.size(Loc::Hand(P0))), (1, 1));
        for &host in Host::of(id::SHAMAN) {
            let mut g = hosted(host, id::SHAMAN, &[id::GOLD, id::GOLD, id::ESTATE], &[]);
            for play in 0..host.plays() {
                if play > 0 {
                    host.again(&mut g);
                }
                g.step(card(id::GOLD));
            }
            assert_eq!(
                (g.count(Loc::Hand(P0), id::GOLD), g.coins()),
                (2 - host.plays() as u8, host.plays()),
                "{host:?}"
            );
        }
    }

    /// Each player's every turn, whoever has a Shaman, and the player says which card: up to 6, with
    /// neither a Potion nor Debt in its cost.
    #[test]
    fn at_the_start_of_each_turn_its_player_gains_a_card_from_the_trash() {
        let mut g = ready(&["Vineyard", "City Quarter"], &[], &[id::GOLD, id::SILVER, id::PROVINCE]);
        for c in [id::VINEYARD, id::CITY_QUARTER] {
            g.drain(c, 1);
        }
        g.next_turn();
        assert_eq!((g.turn().0, g.asks()), (P1, Some((P1, REGAIN, 1))));
        assert_eq!(offered(&g.legal()), [Some("Silver"), Some("Gold")]);
        g.step(card(id::GOLD));
        assert_eq!((g.count(Loc::Discard(P1), id::GOLD), g.count(Loc::Trash, id::GOLD)), (1, 0));
        assert_eq!(g.seen(P0, Loc::Discard(P1), id::GOLD), 1);
        // One left of those: no choice.
        g.next_turn();
        assert_eq!((g.turn().0, g.count(Loc::Discard(P0), id::SILVER)), (P0, 1));
        // None left: nothing is asked and nothing gained.
        g.next_turn();
        assert_eq!((g.turn().0, g.size(Loc::Trash)), (P1, 3));
    }

    /// Extra turns too. In a possessed turn the possessor picks and gains it.
    #[test]
    fn a_possessed_turn_has_it_too() {
        let mut g = Game::new(&["Shaman", "Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[], &[id::COPPER; 5], &[], &[]);
        g.empty_the_trash();
        for c in [id::GOLD, id::SILVER] {
            g.drain(c, 1);
        }
        g.action_phase();
        g.play(id::POSSESSION);
        g.next_turn();
        assert_eq!((g.turn().1, g.asks(), g.actor()), (TurnKind::Possessed, Some((P1, REGAIN, 1)), Some(P0)));
        g.step(card(id::GOLD));
        assert_eq!((g.count(Loc::Discard(P0), id::GOLD), g.count(Loc::Discard(P1), id::GOLD)), (1, 0));
    }

    /// Among the other effects of the start its player picks the place: before a Ratcatcher's trash it
    /// finds nothing, after it the card just trashed.
    #[test]
    fn its_player_puts_it_before_or_after_the_other_effects() {
        for first in [id::SHAMAN, id::RATCATCHER] {
            let mut g = ready(&["Ratcatcher"], &[], &[]);
            g.next_turn();
            g.arrange(P0, &[id::CURSE], &[id::COPPER; 5], &[], &[]);
            g.empty_the_trash();
            g.to_mat(P0, id::RATCATCHER);
            g.next_turn();
            assert_eq!((g.turn().0, g.asks()), (P0, Some((P0, Asker::Turn(Phase::Start), 1))));
            assert_eq!(offered(&g.legal()), [Some("Shaman"), Some("Ratcatcher")]);
            g.step(card(first));
            if first == id::SHAMAN {
                g.step(card(id::RATCATCHER));
            }
            let back = u8::from(first == id::RATCATCHER);
            assert_eq!((g.count(Loc::Discard(P0), id::CURSE), g.count(Loc::Trash, id::CURSE)), (back, 1 - back));
            assert_ne!(g.asks().map(|a| a.1), Some(REGAIN), "once a turn");
        }
    }

    /// The gain is a gain: its card's own trigger acts, Watchtower and Tracker's like answer it.
    #[test]
    fn it_is_a_gain_like_any() {
        let mut g = ready(&["Watchtower", "Border Village"], &[], &[id::BORDER_VILLAGE]);
        g.to_hand(P1, id::WATCHTOWER);
        g.next_turn();
        assert_eq!((g.turn().0, g.asks()), (P1, Some((P1, Asker::Turn(Phase::Start), 1))));
        assert_eq!(offered(&g.legal()), [Some("Border Village"), Some("Watchtower")]);
        g.step(card(id::WATCHTOWER));
        g.step(Choice::Mode(0));
        assert_eq!(g.count(Loc::Trash, id::BORDER_VILLAGE), 1);
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::BORDER_VILLAGE), 0)));
    }

    /// A Villa among them comes to the hand with an Action.
    #[test]
    fn a_villa_gained_so_gives_its_action() {
        let mut g = ready(&["Villa"], &[], &[id::VILLA]);
        g.next_turn();
        assert_eq!((g.asks().map(|a| a.1), g.actions()), (Some(ACTION), 2));
        assert_eq!(g.count(Loc::Hand(P1), id::VILLA), 1);
    }

    /// Q-0133: the rule is the pile's. With Shaman only the card of Way of the Mouse nobody gains.
    #[test]
    fn the_mouse_s_card_has_no_such_rule() {
        let mut g = Game::mouse(&["Village"], "Shaman", Rules::default(), 3);
        g.arrange(P0, &[id::VILLAGE, id::CURSE], &[id::COPPER; 5], &[], &[]);
        g.empty_the_trash();
        g.drain(id::GOLD, 1);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.asks(), g.actions(), g.coins()), (Some((P0, REGAIN, 0)), 1, 1));
        g.step(card(id::CURSE));
        g.next_turn();
        assert_eq!((g.turn().0, g.size(Loc::Trash)), (P1, 2));
        assert_ne!(g.asks().map(|a| a.1), Some(REGAIN));
    }

    /// The pile's last card gone, the rule stays.
    #[test]
    fn an_empty_pile_keeps_its_rule() {
        let mut g = ready(&[], &[], &[id::GOLD]);
        g.drain(id::SHAMAN, g.count(Loc::Supply, id::SHAMAN));
        g.next_turn();
        assert_eq!(g.asks().map(|a| a.1), Some(REGAIN));
        assert_eq!(offered(&g.legal()), [Some("Gold"), Some("Shaman")]);
    }

    #[test]
    fn a_step_that_gains_from_the_trash_works_for_both_players() {
        for p in [P0, P1] {
            let mut g = ready(&["Village"], &[id::VILLAGE], &[id::GOLD]);
            let gold = g.slot(id::GOLD);
            for (to, at) in [(GainTo::Discard, Loc::Discard(p)), (GainTo::DeckTop, Loc::Deck(p))] {
                let mut h = g;
                h.run_steps(&[Step::GainFromTrash { player: p, card: gold, to }]);
                assert_eq!((h.count(at, id::GOLD), h.count(Loc::Trash, id::GOLD)), (1, 0));
            }
            let silver = g.slot(id::SILVER);
            g.run_steps(&[Step::GainFromTrash { player: p, card: silver, to: GainTo::Hand }]);
            assert_eq!(g.count(Loc::Hand(p), id::SILVER), 0, "none lies in the trash");
        }
    }
}
