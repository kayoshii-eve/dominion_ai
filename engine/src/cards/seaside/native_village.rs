use crate::card::prelude::*;

pub(crate) struct NativeVillage;

impl Behavior for NativeVillage {
    const ID: CardId = id::NATIVE_VILLAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, NativeVillage>, me: Me) {
    let mut p = h.plan();
    p.add_actions(2);
    p.ask(Choose { owner: me.owner() });
}

modes!(
    pub(crate) enum Mat {
        PutTop,
        TakeAll,
    }
);

/// Both are offered with an empty deck and an empty mat too (Seaside2nd p.5). Everybody sees
/// which was chosen and how many cards moved, not which (Q-0064).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    owner: Player,
}

impl Decide<NativeVillage> for Choose {
    type Answer = Mat;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, NativeVillage>, a: Mat) {
        match a {
            Mat::PutTop => h.plan().top_to_village(self.owner),
            Mat::TakeAll => h.plan().village_to_hand(self.owner),
        };
    }
}

frames!(NativeVillage => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] =
        ["Native Village", "Throne Room", "Overlord", "Possession", "Bureaucrat", "Royal Carriage"];
    const PUT: Choice = Choice::Mode(0);
    const TAKE: Choice = Choice::Mode(1);
    const MAT: Loc = Loc::VillageMat(P0);

    fn ready(hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], discard);
        g.action_phase();
        g
    }

    /// Seaside2nd p.5: two Actions, then the top card face down on the mat, or the mat into the
    /// hand. The other player sees sizes alone; the cards count for their owner at the end.
    #[test]
    fn the_top_card_waits_on_the_mat_and_comes_to_the_hand_unseen() {
        let hand = [id::NATIVE_VILLAGE, id::NATIVE_VILLAGE, id::NATIVE_VILLAGE];
        let mut g = ready(&hand, &[id::PROVINCE, id::GOLD, id::COPPER], &[]);
        g.play(id::NATIVE_VILLAGE);
        assert_eq!((g.actions(), g.legal()), (2, vec![PUT, TAKE]));
        g.step(PUT);
        g.play(id::NATIVE_VILLAGE);
        g.step(PUT);
        assert_eq!((g.size(MAT), g.known(P0, MAT), g.known(P1, MAT), g.vp()[0]), (2, 2, 0, 6));
        g.play(id::NATIVE_VILLAGE);
        g.step(TAKE);
        assert_eq!((g.size(MAT), g.size(Loc::Hand(P0)), g.known(P1, Loc::Hand(P0))), (0, 2, 0));
        assert_eq!([id::PROVINCE, id::GOLD].map(|c| g.count(Loc::Hand(P0), c)), [1, 1]);
    }

    /// Either choice with nothing to move does nothing; an empty deck is shuffled first.
    #[test]
    fn both_choices_stand_with_nothing_to_move() {
        for pick in [PUT, TAKE] {
            let mut g = ready(&[id::NATIVE_VILLAGE], &[], &[]);
            g.play(id::NATIVE_VILLAGE);
            assert_eq!(g.legal(), [PUT, TAKE]);
            g.step(pick);
            assert_eq!((g.size(MAT), g.size(Loc::Hand(P0))), (0, 0));
        }
        let mut g = ready(&[id::NATIVE_VILLAGE], &[], &[id::GOLD]);
        g.play(id::NATIVE_VILLAGE);
        g.step(PUT);
        assert_eq!((g.count(MAT, id::GOLD), g.size(Loc::Discard(P0))), (1, 0));
    }

    /// Two plays are two choices, and the second can take what the first put there.
    #[test]
    fn throne_room_puts_and_then_takes() {
        let mut g = ready(&[id::THRONE_ROOM, id::NATIVE_VILLAGE], &[id::GOLD], &[]);
        g.play(id::THRONE_ROOM);
        g.play(id::NATIVE_VILLAGE);
        g.step(PUT);
        g.step(TAKE);
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::GOLD), g.size(MAT)), (4, 1, 0));
    }

    #[test]
    fn a_royal_carriage_brings_one_more_choice() {
        let mut g = ready(&[id::NATIVE_VILLAGE], &[id::GOLD, id::SILVER], &[]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::NATIVE_VILLAGE);
        g.step(PUT);
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(PUT);
        assert_eq!((g.actions(), g.size(MAT)), (4, 2));
    }

    #[test]
    fn overlord_plays_it_from_the_supply_onto_its_own_player_s_mat() {
        let mut g = ready(&[id::OVERLORD], &[id::GOLD], &[]);
        g.play(id::OVERLORD);
        g.play(id::NATIVE_VILLAGE);
        g.step(PUT);
        assert_eq!((g.count(MAT, id::GOLD), g.actions()), (1, 2));
    }

    #[test]
    fn vassal_and_band_of_misfits_play_it() {
        let mut g = Game::new(&["Native Village", "Vassal", "Band of Misfits"]);
        g.arrange(P0, &[id::VASSAL, id::BAND_OF_MISFITS], &[id::NATIVE_VILLAGE, id::GOLD, id::SILVER], &[], &[]);
        g.action_phase();
        g.play(id::VASSAL);
        g.play(id::NATIVE_VILLAGE);
        g.step(PUT);
        g.play(id::BAND_OF_MISFITS);
        g.play(id::NATIVE_VILLAGE);
        g.step(PUT);
        assert_eq!([id::GOLD, id::SILVER].map(|c| g.count(MAT, c)), [1, 1]);
    }

    #[test]
    fn way_of_the_mouse_plays_it_for_the_card_s_player() {
        let mut g = Game::mouse(&["Smithy"], "Native Village", Rules::default(), 17);
        g.arrange(P0, &[id::SMITHY], &[id::GOLD], &[], &[]);
        g.action_phase();
        g.play(id::SMITHY);
        g.step(Choice::Card(id::WAY_OF_THE_MOUSE));
        g.step(PUT);
        assert_eq!((g.count(MAT, id::GOLD), g.actions()), (1, 2));
    }

    /// A card the other player saw go onto the deck is one they know on the mat, and in the hand
    /// once the mat is taken.
    #[test]
    fn the_other_player_keeps_what_they_saw_before() {
        let mut g = ready(&[id::NATIVE_VILLAGE, id::NATIVE_VILLAGE, id::NATIVE_VILLAGE], &[id::GOLD, id::SILVER], &[]);
        g.show_top(P0, 1);
        for pick in [PUT, PUT, TAKE] {
            g.play(id::NATIVE_VILLAGE);
            g.step(pick);
            let at = if pick == PUT { MAT } else { Loc::Hand(P0) };
            assert_eq!((g.seen(P1, at, id::GOLD), g.known(P1, at)), (1, 1));
        }
    }

    /// The worlds swap the top card with the one under it, so the mats differ: the other player
    /// is told apart neither while the card waits nor when the mat goes into the hand. Past that
    /// Clean-up the discard pile's top may show the card, by the public rule.
    #[test]
    fn the_card_on_the_mat_is_hidden_from_the_other_player() {
        let build = |hand: &'static [CardId]| {
            worlds(&PILES, id::ESTATE, id::DUCHY, move |g, x, y| {
                g.arrange(P0, hand, &[x, y, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[], &[]);
                g.action_phase();
            })
        };
        alike(P1, build(&[id::NATIVE_VILLAGE]), 1, playing(&[id::NATIVE_VILLAGE]));
        let mut w = build(&[id::NATIVE_VILLAGE, id::NATIVE_VILLAGE]);
        for pick in [PUT, TAKE] {
            for g in &mut w {
                g.play(id::NATIVE_VILLAGE);
                g.step(pick);
            }
            assert_eq!(w[0].s.observe(P1), w[1].s.observe(P1), "after {pick:?}");
        }
        assert_eq!([&w[0], &w[1]].map(|g| g.count(Loc::Hand(P0), id::ESTATE)), [1, 0], "the worlds differ");
    }

    /// Q-0062: the possessor sees the whole mat, what an earlier turn put there included, uses
    /// the possessed player's mat, and still knows its cards after the turn.
    #[test]
    fn the_possessor_sees_the_possessed_player_s_mat() {
        let mut g = Game::new(&PILES);
        let village = [id::NATIVE_VILLAGE, id::NATIVE_VILLAGE];
        g.arrange(
            P0,
            &village[..1],
            &[id::GOLD, id::NATIVE_VILLAGE, id::COPPER, id::COPPER, id::COPPER, id::COPPER, id::SILVER],
            &[],
            &[],
        );
        g.arrange(P1, &[id::POSSESSION], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::NATIVE_VILLAGE);
        g.step(PUT);
        assert_eq!(g.known(P1, MAT), 0);
        g.next_turn();
        g.play(id::POSSESSION);
        assert_eq!(g.known(P1, MAT), 0);
        g.next_turn();
        assert_eq!((g.turn().0, g.actor(), g.seen(P1, MAT, id::GOLD)), (P0, Some(P1), 1));
        g.play(id::NATIVE_VILLAGE);
        g.step(PUT);
        assert_eq!((g.size(MAT), g.known(P1, MAT), g.size(Loc::VillageMat(P1))), (2, 2, 0));
        g.next_turn();
        assert_eq!((g.turn().0, g.known(P1, MAT)), (P0, 2), "still known in P0's own turn");
    }
}
