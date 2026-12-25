use crate::card::prelude::*;

pub(crate) struct FirstMate;

impl Behavior for FirstMate {
    const ID: CardId = id::FIRST_MATE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

/// Its hooks play a card.
impl PlaysCards for FirstMate {}

fn play(h: Hook<'_, FirstMate>, me: Me) {
    h.plan().ask(First { me });
}

/// The name, and its first card: an Action of the hand, or none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct First {
    me: Me,
}

impl Decide<FirstMate> for First {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.me.owner())
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| s.types_of(c).has(Types::ACTION) && !s.barred(self.me.owner(), c))
    }

    fn resume(self, h: Hook<'_, FirstMate>, a: Option<Slot>) {
        let owner = self.me.owner();
        let mut p = h.plan();
        match a {
            Some(name) => {
                p.play(owner, name, Loc::Hand(owner), None, 1);
                p.ask(Next { me: self.me, name });
            }
            None => p.then(DrawUp { owner }),
        }
    }
}

/// Another card of that name, one drawn in the meantime included, or no more. One play each, so
/// First Mate stays for none of them (`docs/rules/cards/plunder.md`, First Mate).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Next {
    me: Me,
    name: Slot,
}

impl Decide<FirstMate> for Next {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.me.owner()
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.me.owner())
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|c| c == self.name && s.types_of(c).has(Types::ACTION) && !s.barred(self.me.owner(), c))
    }

    fn resume(self, h: Hook<'_, FirstMate>, a: Option<Slot>) {
        let owner = self.me.owner();
        let mut p = h.plan();
        match a {
            Some(card) => {
                p.play(owner, card, Loc::Hand(owner), None, 1);
                p.ask(self);
            }
            None => p.then(DrawUp { owner }),
        }
    }
}

/// Draws until the hand holds six cards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DrawUp {
    owner: Player,
}

impl Then<FirstMate> for DrawUp {
    fn resume(self, h: Hook<'_, FirstMate>) {
        let n = 6u16.saturating_sub(h.hand_size(self.owner)) as u8;
        h.plan().draw_up(self.owner, n);
    }
}

frames!(FirstMate => enum Frame {
    ask First(First),
    ask Next(Next),
    then DrawUp(DrawUp),
});
holds!(First { me });
holds!(Next { me } cards { name });
holds!(DrawUp { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 8] =
        ["First Mate", "Village", "Smithy", "Caravan", "Throne Room", "Overlord", "Royal Carriage", "Possession"];
    const MATE: Asker = Asker::Card(id::FIRST_MATE);

    #[test]
    fn under_the_card_token_still_draws_to_six() {
        let mut g = ready(&[id::FIRST_MATE], &[id::COPPER; 10]);
        g.set_tokens(P0, 0, 0, crate::state::Tokens::MINUS_CARD);
        g.play(id::FIRST_MATE);
        assert_eq!((g.size(Loc::Hand(P0)), g.tokens(P0).2), (6, 0));
    }

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// PL p.4: cards of one name, one at a time, no Action used, then up to six in hand.
    #[test]
    fn plays_cards_of_one_name_then_draws_to_six() {
        let hand = [id::FIRST_MATE, id::VILLAGE, id::VILLAGE, id::SMITHY];
        let mut g = ready(&hand, &[id::COPPER; 12]);
        g.play(id::FIRST_MATE);
        assert_eq!(offered(&g.legal()), [None, Some("Village"), Some("Smithy")]);
        g.step(card(id::VILLAGE));
        assert_eq!(offered(&g.legal()), [None, Some("Village")], "that name only");
        g.refused(card(id::SMITHY));
        g.step(card(id::VILLAGE));
        assert_eq!((g.actions(), g.played(id::VILLAGE), g.size(Loc::Hand(P0))), (4, 2, 6));
        assert_eq!(g.count(Loc::Hand(P0), id::SMITHY), 1);
    }

    /// PL p.4: with no card played it still draws to six; six or more draw nothing; an empty
    /// deck and discard pile give what there is.
    #[test]
    fn draws_to_six_with_no_card_played() {
        let mut g = ready(&[id::FIRST_MATE, id::VILLAGE], &[id::COPPER; 12]);
        g.play(id::FIRST_MATE);
        g.step(Choice::Stop);
        assert_eq!((g.size(Loc::Hand(P0)), g.played(id::VILLAGE)), (6, 0));

        let mut g = ready(&[id::FIRST_MATE; 8], &[id::COPPER; 3]);
        g.play(id::FIRST_MATE);
        g.step(Choice::Stop);
        assert_eq!(g.size(Loc::Hand(P0)), 7);

        let mut g = ready(&[id::FIRST_MATE], &[]);
        g.play(id::FIRST_MATE);
        assert_eq!(g.size(Loc::Hand(P0)), 0);
    }

    /// A First Mate played by First Mate chooses its own name, and each draws up on its own.
    /// The inner one's stack stays within setup's bound.
    #[test]
    fn a_first_mate_played_by_first_mate_keeps_its_own_name() {
        let hand = [id::FIRST_MATE, id::FIRST_MATE, id::VILLAGE, id::VILLAGE, id::SMITHY];
        let mut g = ready(&hand, &[id::COPPER; 20]);
        g.play(id::FIRST_MATE);
        g.step(card(id::FIRST_MATE));
        g.step(card(id::VILLAGE));
        g.step(card(id::VILLAGE));
        // The inner one drew to six; the outer one's name is First Mate, of which none is left.
        assert_eq!((g.played(id::VILLAGE), g.size(Loc::Hand(P0))), (2, 6));
        let (stack, _, pinned) = g.bounds(&PILES);
        assert!(g.max.stack <= stack && g.max.pinned <= pinned, "{:?}", g.max);
    }

    /// A Duration it plays stays; First Mate does not.
    #[test]
    fn it_does_not_stay_for_a_duration() {
        let mut g = ready(&[id::FIRST_MATE, id::CARAVAN], &[id::COPPER; 20]);
        g.play(id::FIRST_MATE);
        g.step(card(id::CARAVAN));
        g.next_turn();
        assert_eq!([id::FIRST_MATE, id::CARAVAN].map(|c| g.count(Loc::InPlay(P0), c)), [0, 1]);
    }

    /// Under Throne Room twice, again by Royal Carriage, and by Overlord in place.
    #[test]
    fn under_throne_room_carriage_and_overlord() {
        let mut g = ready(&[id::THRONE_ROOM, id::FIRST_MATE, id::VILLAGE], &[id::COPPER; 20]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::FIRST_MATE));
        g.step(card(id::VILLAGE));
        g.step(Choice::Stop);
        assert_eq!((g.played(id::FIRST_MATE), g.size(Loc::Hand(P0))), (2, 6));

        let mut g = Game::new(&PILES);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.arrange(P0, &[id::FIRST_MATE], &[id::COPPER; 20], &[], &[]);
        g.action_phase();
        g.play(id::FIRST_MATE);
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.played(id::FIRST_MATE), g.size(Loc::Hand(P0))), (2, 6));

        let mut g = ready(&[id::OVERLORD, id::VILLAGE], &[id::COPPER; 20]);
        g.play(id::OVERLORD);
        g.step(card(id::FIRST_MATE));
        g.step(card(id::VILLAGE));
        assert_eq!((g.played(id::VILLAGE), g.size(Loc::Hand(P0))), (1, 6));
        let (stack, _, _) = g.bounds(&PILES);
        assert!(g.max.stack <= stack, "{:?}", g.max);
    }

    /// In a possessed turn the possessor chooses; the cards it draws are hidden from no one who
    /// should see them: the other player does not.
    #[test]
    fn the_possessor_chooses_and_the_draw_is_hidden() {
        let mut g = ready(&[id::POSSESSION], &[id::COPPER; 12]);
        g.play(id::POSSESSION);
        g.next_turn();
        g.arrange(P1, &[id::FIRST_MATE, id::VILLAGE], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::FIRST_MATE);
        assert_eq!((g.actor(), g.asks().map(|a| a.1)), (Some(P0), Some(MATE)));

        let worlds = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[id::FIRST_MATE, x], &[y, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[], &[]);
            g.action_phase();
        });
        alike(P1, worlds, 1, playing(&[id::FIRST_MATE]));
    }

    /// Ten First Mates one inside the other: the stack stays within its bound, which the frames
    /// each keeps below the play it starts are part of.
    #[test]
    fn a_chain_of_first_mates_stays_within_the_bound() {
        const PILES: [&str; 2] = ["First Mate", "Moat"];
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::FIRST_MATE; 10], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::FIRST_MATE);
        for _ in 0..9 {
            g.step(card(id::FIRST_MATE));
        }
        assert_eq!(g.count(Loc::InPlay(P0), id::FIRST_MATE), 10);
        let (stack, ..) = g.bounds(&PILES);
        assert!(g.max.stack <= stack, "{} frames, bound {stack}", g.max.stack);
        println!("{} frames, bound {stack}", g.max.stack);
    }
}
