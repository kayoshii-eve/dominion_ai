//! A Treasure worth three coins that goes back to its pile, once however often it is played
//! (Dominion-Rules-DarkAges p.11). Its 15 cards lie beside the Supply: only a card that names it
//! gains one. "Play all Treasures" leaves it in hand, since playing it gives it up
//! (`docs/rules/cards/dark_ages.md`, Spoils).

use crate::card::prelude::*;

pub(crate) struct Spoils;

/// The `COMPANIONS` of every card that gains a Spoils.
pub(crate) const BRINGS: &[Companion] = &[Companion::Pile(id::SPOILS)];

/// The pile's slot, for a card that declares `BRINGS`. A gain from the emptied pile does nothing.
pub(crate) fn pile(s: &State) -> Slot {
    s.slot_of(id::SPOILS).expect("a card that gains a Spoils declares BRINGS")
}

impl Behavior for Spoils {
    const ID: CardId = id::SPOILS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
}

fn play(h: Hook<'_, Spoils>, me: Me) {
    let mut p = h.plan();
    p.add_coins(3);
    p.to_pile(me);
}

frames!(Spoils => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const PILES: [&str; 5] = ["Bandit Camp", "King's Cache", "Workshop", "Chapel", "Possession"];

    fn at_treasures(hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g
    }

    /// The Spoils in the pile, in P0's hand and in play.
    fn places(g: &Game) -> [u8; 3] {
        [Loc::Supply, Loc::Hand(P0), Loc::InPlay(P0)].map(|at| g.count(at, id::SPOILS))
    }

    /// Dominion-Rules-DarkAges p.11: three coins and back to the pile. "Play all" leaves it in hand.
    #[test]
    fn played_it_goes_back_and_play_all_leaves_it() {
        let mut g = at_treasures(&[id::SPOILS, id::SPOILS, id::COPPER]);
        assert_eq!(places(&g), [13, 2, 0]);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), places(&g)), (1, [13, 2, 0]));
        assert_eq!(g.legal(), [Choice::Stop, card(id::SPOILS)], "offered by name");
        g.play(id::SPOILS);
        assert_eq!((g.coins(), places(&g)), (4, [14, 1, 0]));
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P0), id::SPOILS), 1, "the one not played is discarded");
    }

    /// The same page: played three times it gives its coins each time and goes back once.
    #[test]
    fn played_again_it_goes_back_once() {
        let mut g = at_treasures(&[id::KINGS_CACHE, id::SPOILS, id::SPOILS]);
        g.play(id::KINGS_CACHE);
        g.step(card(id::SPOILS));
        assert_eq!((g.coins(), places(&g)), (9, [14, 1, 0]));
        assert_eq!(g.count(Loc::InPlay(P0), id::KINGS_CACHE), 1);
    }

    /// The pile is beside the Supply: neither bought nor gained by a card that names none, no kingdom
    /// pile, and only there with a card that gains one. Trashed, a Spoils stays in the trash.
    #[test]
    fn the_pile_is_not_in_the_supply() {
        let mut g = Game::new(&PILES);
        g.buy_phase(P0, &[id::GOLD, id::GOLD]);
        assert!(!g.legal().contains(&card(id::SPOILS)));
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::WORKSHOP], &[], &[], &[]);
        g.action_phase();
        g.play(id::WORKSHOP);
        assert!(!g.legal().contains(&card(id::SPOILS)));
        assert!(Kingdom::from_names(&["Spoils"], &[]).is_err());
        assert_eq!(Game::new(&["Village"]).s.slot_of(id::SPOILS), None);

        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::CHAPEL, id::SPOILS], &[], &[], &[]);
        g.action_phase();
        g.play(id::CHAPEL);
        g.step(card(id::SPOILS));
        g.close(id::CHAPEL);
        assert_eq!((places(&g), g.count(Loc::Trash, id::SPOILS)), ([14, 0, 0], 1));
    }

    /// In a possessed turn the coins are the turn's, and the Spoils goes back all the same.
    #[test]
    fn in_a_possessed_turn_it_goes_back() {
        let mut g = possessed(&PILES[..4], &[id::SPOILS], &[id::COPPER; 6]);
        g.until(P1, Phase::Treasure);
        let left = g.count(Loc::Supply, id::SPOILS);
        g.play(id::SPOILS);
        assert_eq!((g.coins(), g.count(Loc::Supply, id::SPOILS)), (3, left + 1));
    }
}
