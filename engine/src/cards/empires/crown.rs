//! In its owner's Action phase it plays an Action card of the hand twice, in their Buy phase a
//! Treasure. The phase decides, and not how the Crown was played (EM p.8); outside both it does
//! nothing.

use crate::card::prelude::*;

pub(crate) struct Crown;

impl Behavior for Crown {
    const ID: CardId = id::CROWN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

/// Its hooks play a card.
impl PlaysCards for Crown {}

/// The type of the cards a Crown of `p` plays now.
fn plays(s: &State, p: Player) -> Option<Types> {
    match s.phase() {
        _ if s.turn_player() != p => None,
        Phase::Action => Some(Types::ACTION),
        Phase::Treasure | Phase::Buy => Some(Types::TREASURE),
        Phase::Start | Phase::Night | Phase::Cleanup => None,
    }
}

fn play(h: Hook<'_, Crown>, me: Me) {
    if plays(h.state(), me.owner()).is_some() {
        h.plan().ask(Choose { me });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<Crown> for Choose {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.me.owner())
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        let of = plays(s, self.me.owner());
        a.is_none_or(|card| of.is_some_and(|t| s.types_of(card).has(t)))
    }

    fn resume(self, h: Hook<'_, Crown>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let owner = self.me.owner();
        h.plan().play(owner, card, Loc::Hand(owner), Some(self.me), 2);
    }
}

frames!(Crown => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { me });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 9] = [
        "Crown",
        "Village",
        "Smithy",
        "Crystal Ball",
        "Specialist",
        "Astrolabe",
        "Royal Carriage",
        "Possession",
        "Enchantress",
    ];

    fn ready(piles: &[&str], ways: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::traits(piles, ways, &[]);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    fn treasures(piles: &[&str], ways: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = ready(piles, ways, hand, top);
        g.until(P0, Phase::Treasure);
        g
    }

    /// EM p.8: in the Action phase an Action of the hand twice, for the one Action the Crown took.
    #[test]
    fn plays_an_action_twice_in_the_action_phase() {
        let mut g = ready(&PILES, &[], &[id::CROWN, id::VILLAGE, id::SILVER], &[id::COPPER; 2]);
        g.play(id::CROWN);
        assert_eq!(offered(&g.legal()), [None, Some("Village")]);
        g.step(card(id::VILLAGE));
        assert_eq!((g.actions(), g.played(id::VILLAGE), g.size(Loc::Hand(P0))), (4, 2, 3));
    }

    /// EM p.8: in the Buy phase a Treasure of the hand twice, an Action never, and no Action used.
    /// "Play all" leaves the Crown in the hand, and Stop leaves the phase without it.
    #[test]
    fn plays_a_treasure_twice_in_the_buy_phase() {
        let hand = [id::CROWN, id::VILLAGE, id::GOLD, id::SILVER];
        let g = treasures(&PILES, &[], &hand, &[]);
        assert!(g.legal().contains(&card(id::CROWN)) && !g.legal().contains(&card(id::VILLAGE)));
        let mut all = g;
        all.step(Choice::Mode(0));
        assert_eq!((all.coins(), all.count(Loc::Hand(P0), id::CROWN)), (5, 1));
        let mut stop = g;
        stop.step(Choice::Stop);
        assert_eq!(stop.asks(), Some((P0, Asker::Turn(Phase::Buy), 0)));
        let mut g = g;
        let actions = g.actions();
        g.play(id::CROWN);
        assert_eq!(offered(&g.legal()), [None, Some("Silver"), Some("Gold")]);
        g.step(card(id::GOLD));
        assert_eq!((g.coins(), g.played(id::GOLD), g.actions()), (6, 2, actions));
    }

    /// EM p.8: a Crown on a Crown plays two cards, each twice.
    #[test]
    fn a_crown_on_a_crown_plays_two_treasures_twice_each() {
        let mut g = treasures(&PILES, &[], &[id::CROWN, id::CROWN, id::GOLD, id::SILVER], &[]);
        for c in [id::CROWN, id::CROWN, id::GOLD, id::SILVER] {
            g.step(card(c));
        }
        assert_eq!((g.coins(), g.played(id::CROWN)), (10, 3));
    }

    /// EM p.8: the phase decides, not how it was played: from the deck by a Crystal Ball in the Buy
    /// phase it takes a Treasure, by a Specialist in the Action phase an Action.
    #[test]
    fn an_effect_that_plays_it_does_not_change_what_it_takes() {
        let mut g = treasures(&PILES, &[], &[id::CRYSTAL_BALL, id::SMITHY, id::GOLD], &[id::CROWN]);
        g.play(id::CRYSTAL_BALL);
        g.step(Choice::Mode(2));
        assert_eq!(offered(&g.legal()), [None, Some("Gold")]);
        let mut g = ready(&PILES, &[], &[id::SPECIALIST, id::CROWN, id::SMITHY, id::GOLD], &[]);
        g.play(id::SPECIALIST);
        g.step(card(id::CROWN));
        assert_eq!(offered(&g.legal()), [None, Some("Smithy")]);
    }

    /// EM p.8: at Night and in a turn that is not its player's it does nothing.
    #[test]
    fn does_nothing_outside_its_players_two_phases() {
        use crate::turn::Step;
        let g = treasures(&PILES, &[], &[id::CROWN, id::SMITHY, id::GOLD], &[]);
        for (owner, phase) in [(P0, Phase::Night), (P0, Phase::Start), (P1, Phase::Treasure)] {
            let mut g = g;
            g.arrange(P1, &[id::CROWN, id::SMITHY, id::GOLD], &[], &[], &[]);
            g.set_phase(phase);
            let crown = g.slot(id::CROWN);
            let from = Loc::Hand(owner);
            g.run_steps(&[Step::Play { owner, card: crown, from, by: None, times: 1, repeats_last: true }]);
            assert_eq!(g.played(id::CROWN), 1);
            assert!(!matches!(g.asks(), Some((_, Asker::Card(_), _))), "{phase:?}: {:?}", g.asks());
        }
    }

    /// EM p.9: played in the Buy phase it is still an Action: a Way may take its place, the
    /// Enchantress of the other player replaces it when it is the turn's first Action, and a Royal
    /// Carriage called after it plays it again, for another Treasure.
    #[test]
    fn is_an_action_in_the_buy_phase_too() {
        let mut g = treasures(&["Crown"], &["Way of the Ox"], &[id::CROWN, id::GOLD], &[]);
        g.play(id::CROWN);
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 2)));
        let mut way = g;
        way.step(card(id::WAY_OF_THE_OX));
        assert_eq!((way.actions(), way.asks()), (3, Some((P0, Asker::Turn(Phase::Treasure), 0))));
        g.step(Choice::Stop);
        g.step(card(id::GOLD));
        assert_eq!(g.coins(), 6);

        let mut g = ready(&PILES, &[], &[id::ENCHANTRESS], &[id::COPPER; 5]);
        g.arrange(P1, &[id::CROWN, id::GOLD], &[id::SILVER, id::COPPER], &[], &[]);
        g.play(id::ENCHANTRESS);
        g.until(P1, Phase::Treasure);
        g.play(id::CROWN);
        assert_eq!((g.asks(), g.actions()), (Some((P1, Asker::Turn(Phase::Treasure), 0)), 2));
        assert_eq!((g.count(Loc::Hand(P1), id::SILVER), g.coins()), (1, 0));

        let mut g = ready(&PILES, &[], &[id::CROWN, id::GOLD, id::SILVER], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.until(P0, Phase::Treasure);
        g.play(id::CROWN);
        g.step(card(id::GOLD));
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(offered(&g.legal()), [None, Some("Silver")]);
        g.step(card(id::SILVER));
        assert_eq!((g.coins(), g.played(id::CROWN)), (10, 2));
    }

    /// EM p.8, Seaside's rule for a card that repeats a Duration: it stays with the Astrolabe it
    /// played twice, and is discarded when it played a Gold.
    #[test]
    fn stays_in_play_with_a_duration_it_played() {
        for (c, stays) in [(id::ASTROLABE, 1), (id::GOLD, 0)] {
            let mut g = treasures(&PILES, &[], &[id::CROWN, c], &[]);
            g.play(id::CROWN);
            g.step(card(c));
            g.next_turn();
            assert_eq!([id::CROWN, c].map(|k| g.count(Loc::InPlay(P0), k)), [stays; 2]);
        }
    }

    /// EM p.10: an Overlord may play a Crown of the Supply, in the Action phase, so it takes an Action.
    /// No Crown is in play: nothing stays for the Caravan it played twice, whose second play sets
    /// nothing up (Q-0020).
    #[test]
    fn from_the_supply_an_overlord_plays_an_action_twice() {
        let piles = ["Crown", "Overlord", "Smithy", "Caravan"];
        for (picked, left, hand) in [(id::SMITHY, 0, 7), (id::CARAVAN, 1, 3)] {
            let mut g = ready(&piles, &[], &[id::OVERLORD, picked, id::GOLD], &[id::COPPER; 12]);
            g.play(id::OVERLORD);
            g.step(card(id::CROWN));
            assert_eq!(offered(&g.legal()), [None, Some(picked.name())]);
            g.step(card(picked));
            let there = [Loc::InPlay(P0), Loc::Supply].map(|at| g.count(at, id::CROWN));
            assert_eq!((g.played(picked), g.size(Loc::Hand(P0)), there), (2, hand, [0, 10]));
            g.next_turn();
            assert_eq!([picked, id::OVERLORD].map(|c| g.count(Loc::InPlay(P0), c)), [left, 0]);
            g.until(P0, Phase::Treasure);
            assert_eq!(g.size(Loc::Hand(P0)), 5 + u16::from(left));
        }
    }

    /// In a possessed turn the possessor picks the card.
    #[test]
    fn the_possessor_picks_in_a_possessed_turn() {
        let mut g = ready(&PILES, &[], &[id::POSSESSION], &[]);
        g.arrange(P1, &[id::CROWN, id::GOLD], &[], &[], &[]);
        g.play(id::POSSESSION);
        g.until(P1, Phase::Treasure);
        assert_eq!(g.turn().1, TurnKind::Possessed);
        g.play(id::CROWN);
        assert_eq!((g.asks(), g.actor()), (Some((P1, Asker::Card(id::CROWN), 0)), Some(P0)));
        g.step(card(id::GOLD));
        assert_eq!(g.coins(), 6);
    }
}
