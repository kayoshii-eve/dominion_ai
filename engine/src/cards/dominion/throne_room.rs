use crate::card::prelude::*;

pub(crate) struct ThroneRoom;

impl Behavior for ThroneRoom {
    const ID: CardId = id::THRONE_ROOM;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for ThroneRoom {}

fn play(h: Hook<'_, ThroneRoom>, me: Me) {
    h.plan().ask(Choose { me });
}

/// An optional pick of an Action card from hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    me: Me,
}

impl Decide<ThroneRoom> for Choose {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.me.owner())
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.types_of(card).has(Types::ACTION) && !s.barred(self.me.owner(), card))
    }

    /// Two plays in a row, the second after the first has resolved completely. The Throne Room
    /// passes itself, so it leaves play no earlier than the played card.
    fn resume(self, h: Hook<'_, ThroneRoom>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let owner = self.me.owner();
        h.plan().play(owner, card, Loc::Hand(owner), Some(self.me), 2);
    }
}

frames!(ThroneRoom => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { me });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 9] =
        ["Throne Room", "Village", "Smithy", "Cellar", "Militia", "Moat", "Library", "Sentry", "Vassal"];

    fn throne_room_ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    fn plays(g: &Game, c: CardId) -> u8 {
        g.s.played_this_turn(g.slot(c))
    }

    /// Dominion2nd p.14: an Action from hand played twice, using no Action: on Village, two
    /// cards and four Actions, the rulebook's example.
    #[test]
    fn throne_room_plays_an_action_twice_without_using_actions() {
        let mut g = throne_room_ready(&[id::THRONE_ROOM, id::VILLAGE, id::SILVER], &[id::COPPER, id::COPPER]);
        g.play(id::THRONE_ROOM);
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::THRONE_ROOM), 0)));
        g.step(card(id::VILLAGE));
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::COPPER), plays(&g, id::VILLAGE)), (4, 2, 2));
    }

    /// Dominion2nd p.14: optional, and only an Action in hand: Stop plays nothing; a Treasure, a
    /// card not in hand and the Throne Room in play are refused.
    #[test]
    fn throne_room_offers_stop_and_the_actions_in_hand() {
        let mut g = throne_room_ready(&[id::THRONE_ROOM, id::VILLAGE, id::SMITHY, id::SILVER], &[]);
        g.play(id::THRONE_ROOM);
        assert_eq!(offered(&g.legal()), [None, Some("Village"), Some("Smithy")]);
        for c in [card(id::SILVER), card(id::CELLAR), card(id::THRONE_ROOM), Choice::Mode(0)] {
            g.refused(c);
        }
        g.accepted(&g.legal());
        g.step(Choice::Stop);
        assert_eq!((plays(&g, id::VILLAGE), g.size(Loc::Hand(P0))), (0, 3));
        let g = throne_room_ready(&[id::THRONE_ROOM, id::SILVER], &[]);
        let mut g2 = g;
        g2.play(id::THRONE_ROOM);
        assert!(g2.past_actions(), "no Action in hand: Stop only, which the engine takes");
    }

    /// Dominion2nd p.14: the first play resolves completely before the second starts: on
    /// Cellar, the first play's pick ends before the second play is made.
    #[test]
    fn throne_room_resolves_the_first_play_before_the_second() {
        let hand = [id::THRONE_ROOM, id::CELLAR, id::ESTATE, id::ESTATE];
        let mut g = throne_room_ready(&hand, &[id::COPPER, id::COPPER, id::COPPER]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::CELLAR));
        assert_eq!((g.asks(), plays(&g, id::CELLAR)), (Some((P0, Asker::Card(id::CELLAR), 0)), 1));
        g.step(card(id::ESTATE));
        g.step(card(id::ESTATE));
        assert_eq!(plays(&g, id::CELLAR), 2, "the second play follows the first");
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::CELLAR), 0)));
    }

    /// Dominion2nd p.14: Throne Room on Throne Room plays one Action twice, then another Action
    /// twice; not one Action four times.
    #[test]
    fn throne_room_on_throne_room_plays_two_actions_twice_each() {
        let hand = [id::THRONE_ROOM, id::THRONE_ROOM, id::VILLAGE, id::SMITHY];
        let mut g = throne_room_ready(&hand, &[id::COPPER; 8]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::THRONE_ROOM));
        assert_eq!(offered(&g.legal()), [None, Some("Village"), Some("Smithy")]);
        g.step(card(id::VILLAGE));
        assert_eq!(plays(&g, id::VILLAGE), 2);
        assert_eq!(offered(&g.legal()), [None, Some("Smithy")], "the second Throne Room play chooses again");
        g.step(card(id::SMITHY));
        assert_eq!([id::THRONE_ROOM, id::VILLAGE, id::SMITHY].map(|c| plays(&g, c)), [3, 2, 2]);
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::COPPER)), (4, 8));
        let (stack, _, pinned) = g.bounds(&PILES);
        assert!(g.max.stack <= stack && g.max.pinned <= pinned, "{:?}", g.max);
    }

    /// Dominion2nd p.14, p.13: on Militia, two Attacks: each opens the reaction window, so Moat
    /// is offered again for the second play; shown only to the first, the second reaches its
    /// holder (an inference from those pages, assumption Q-0013).
    #[test]
    fn throne_room_on_militia_attacks_twice_and_moat_answers_each_play() {
        let mut g = throne_room_ready(&[id::THRONE_ROOM, id::MILITIA], &[]);
        g.arrange(P1, &[id::MOAT, id::COPPER, id::COPPER, id::ESTATE, id::ESTATE], &[], &[], &[]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::MILITIA));
        let window = Some((P1, Asker::Turn(Phase::Action), 1));
        assert_eq!(g.asks(), window);
        let mut both = g;
        both.step(card(id::MOAT));
        assert_eq!(both.asks(), window, "the second play opens the window again");
        both.step(card(id::MOAT));
        assert_eq!((both.coins(), both.size(Loc::Hand(P1))), (4, 5));
        g.step(card(id::MOAT));
        g.step(Choice::Stop);
        assert_eq!(g.asks(), Some((P1, Asker::Card(id::MILITIA), 1)), "unaffected by the first play only");
        assert_eq!(g.coins(), 4);
    }

    /// Dominion2nd p.13, p.14: on Library, the first play draws up to seven and the second
    /// draws nothing.
    #[test]
    fn throne_room_on_library_draws_to_seven_once() {
        let mut g = throne_room_ready(&[id::THRONE_ROOM, id::LIBRARY], &[id::COPPER; 10]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::LIBRARY));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0)), plays(&g, id::LIBRARY)), (7, 3, 2));
    }

    /// Dominion2nd p.14: on Sentry, two plays: each draws, gives an Action and looks at the
    /// next two.
    #[test]
    fn throne_room_on_sentry_looks_twice() {
        let top = [id::COPPER, id::ESTATE, id::CURSE, id::SILVER, id::ESTATE, id::CURSE];
        let mut g = throne_room_ready(&[id::THRONE_ROOM, id::SENTRY], &top);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SENTRY));
        for _ in 0..2 {
            assert_eq!(g.asks(), Some((P0, Asker::Card(id::SENTRY), 0)));
            g.step(Choice::Mode(0));
            g.step(Choice::Mode(0));
        }
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::COPPER), g.count(Loc::Hand(P0), id::SILVER)), (2, 1, 1));
        assert_eq!(g.size(Loc::Deck(P0)), 0, "four cards trashed");
    }

    /// Dominion2nd p.14: on Vassal, two plays, each turning up a card: a non-Action the first
    /// time, an Action played the second.
    #[test]
    fn throne_room_on_vassal_turns_up_two_cards() {
        let top = [id::ESTATE, id::SMITHY, id::COPPER, id::COPPER, id::COPPER];
        let mut g = throne_room_ready(&[id::THRONE_ROOM, id::VASSAL], &top);
        g.play(id::THRONE_ROOM);
        g.step(card(id::VASSAL));
        assert_eq!(g.asks(), Some((P0, Asker::Card(id::VASSAL), 1)), "the second play turned up Smithy");
        g.step(card(id::SMITHY));
        assert_eq!((g.coins(), g.count(Loc::Hand(P0), id::COPPER), g.count(Loc::Discard(P0), id::ESTATE)), (4, 3, 1));
    }

    /// Dominion2nd p.13, p.14: on Moat, four cards.
    #[test]
    fn throne_room_on_moat_draws_four() {
        let mut g = throne_room_ready(&[id::THRONE_ROOM, id::MOAT], &[id::COPPER; 5]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::MOAT));
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Deck(P0))), (4, 1));
    }

    /// Dominion2nd p.5: Throne Room and the card it played leave play in Clean-up like any
    /// other.
    #[test]
    fn throne_room_and_its_card_are_discarded_in_cleanup() {
        let mut g = throne_room_ready(&[id::THRONE_ROOM, id::VILLAGE], &[id::COPPER; 7]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::VILLAGE));
        g.until(P0, Phase::Buy);
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::InPlay(P0)), g.count(Loc::Discard(P0), id::THRONE_ROOM)), (0, 1));
    }
}
