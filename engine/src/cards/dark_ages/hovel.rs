//! A Shelter. When its holder gains a Victory card, on any player's turn, it may be trashed from hand
//! (`docs/rules/cards/dark_ages.md`, Hovel).

use crate::card::prelude::*;

pub(crate) struct Hovel;

impl Behavior for Hovel {
    const ID: CardId = id::HOVEL;
    /// `Live::Hand` offers a kind once in a window: a player has one Hovel at most, until a card can
    /// pass one to the other player (Masquerade).
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Hand, optional: true, fire: react }];
    const WANTS: Option<WantsFn> = Some(|s, f| f.moved.is_some_and(|k| s.types_of(k).has(Types::VICTORY)));
}

fn react(h: Hook<'_, Hovel>, f: Fired) {
    if let Some(hovel) = h.state().slot_of(id::HOVEL) {
        h.plan().trash(f.player, hovel, Loc::Hand(f.player));
    }
}

frames!(Hovel => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const PILES: [&str; 7] =
        ["Market Square", "Swindler", "Possession", "Watchtower", "Dame Anna", "Workshop", "Gardens"];
    const HOVEL: Choice = Choice::Card(id::HOVEL);

    fn game() -> Game {
        let k = Kingdom::from_names(&PILES, &[]).and_then(Kingdom::with_shelters).expect("runs");
        Game::of(k, Rules::default(), 17)
    }

    /// The Hovels in `p`'s hand and in the trash.
    fn hovels(g: &Game, p: Player) -> (u8, u8) {
        (g.count(Loc::Hand(p), id::HOVEL), g.count(Loc::Trash, id::HOVEL))
    }

    /// P0 at its Buy decision with six coins, `hand` in hand.
    fn buying(hand: &[CardId]) -> Game {
        let mut g = game();
        g.arrange(P0, &[&[id::GOLD, id::GOLD], hand].concat(), &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        g
    }

    /// `docs/rules/cards/dark_ages.md`, Hovel: a Victory card bought lets its holder trash it; it may
    /// be kept, and another card bought asks nothing.
    #[test]
    fn a_victory_card_gained_lets_it_be_trashed() {
        let mut g = buying(&[id::HOVEL]);
        let had = hovels(&g, P0);
        g.step(card(id::DUCHY));
        assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Buy), 1)));
        assert_eq!(offered(&g.legal()), [None, Some("Hovel")]);
        let mut kept = g;
        kept.step(Choice::Stop);
        assert_eq!((kept.count(Loc::Trash, id::HOVEL), g.count(Loc::Discard(P0), id::DUCHY)), (had.1, 1));
        g.step(HOVEL);
        assert_eq!(g.count(Loc::Trash, id::HOVEL), had.1 + 1);

        let mut g = buying(&[id::HOVEL]);
        g.step(card(id::SILVER));
        assert!(!g.legal().contains(&HOVEL));
    }

    /// The same: on the other player's turn, and by a gain that is no purchase.
    #[test]
    fn on_the_other_player_s_turn_too() {
        let mut g = game();
        g.arrange(P0, &[id::SWINDLER], &[id::COPPER; 6], &[], &[]);
        g.arrange(P1, &[id::HOVEL], &[id::ESTATE, id::COPPER], &[], &[]);
        g.action_phase();
        let had = hovels(&g, P1);
        // The Estate is the one card of its cost, which is no choice.
        g.play(id::SWINDLER);
        assert_eq!(g.asks(), Some((P1, Asker::Turn(Phase::Action), 1)));
        g.step(HOVEL);
        assert_eq!(hovels(&g, P1), (had.0 - 1, had.1 + 1));
        assert_eq!(g.count(Loc::Discard(P1), id::ESTATE), 1);
    }

    /// The same: its trash is one a Market Square answers.
    #[test]
    fn a_market_square_hears_its_trash() {
        let mut g = game();
        g.arrange(P0, &[id::WORKSHOP, id::HOVEL, id::MARKET_SQUARE], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::WORKSHOP);
        g.step(card(id::GARDENS));
        g.step(HOVEL);
        assert_eq!(offered(&g.legal()), [None, Some("Market Square")]);
        g.step(card(id::MARKET_SQUARE));
        assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 1);
        assert_eq!(g.count(Loc::Hand(P0), id::HOVEL), 0);
    }

    /// The same: a Victory card gained that a Watchtower trashes was gained all the same.
    #[test]
    fn a_watchtower_s_trash_of_the_card_leaves_the_question() {
        let mut g = game();
        g.arrange(P0, &[id::WORKSHOP, id::HOVEL, id::WATCHTOWER], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::WORKSHOP);
        g.step(card(id::GARDENS));
        assert_eq!(g.legal().len(), 3, "{:?}", g.legal());
        g.step(card(id::WATCHTOWER));
        g.step(Choice::Mode(0));
        assert_eq!(offered(&g.legal()), [None, Some("Hovel")]);
        g.step(HOVEL);
        assert_eq!((g.count(Loc::Trash, id::GARDENS), g.count(Loc::Hand(P0), id::HOVEL)), (1, 0));
    }

    /// The same: in a possessed turn the possessor gains the card, so the possessor's Hovel answers and
    /// the possessed player's does not.
    #[test]
    fn in_a_possessed_turn_the_possessor_s_hovel_answers() {
        for (mine, theirs) in [(true, false), (false, true)] {
            let mut g = game();
            g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
            g.action_phase();
            g.play(id::POSSESSION);
            let hold = |has: bool, hand: &[CardId]| [hand, if has { &[id::HOVEL] } else { &[] }].concat();
            g.arrange(P1, &hold(theirs, &[id::WORKSHOP]), &[id::COPPER; 6], &[], &[]);
            g.next_turn();
            assert_eq!((g.turn().0, g.turn().1), (P1, TurnKind::Possessed));
            g.arrange(P0, &hold(mine, &[]), &[id::COPPER; 6], &[], &[]);
            g.action_phase();
            g.play(id::WORKSHOP);
            g.step(card(id::ESTATE));
            assert_eq!(g.legal().contains(&HOVEL), mine);
            if mine {
                assert_eq!(g.asks().map(|a| a.0), Some(P0));
                g.step(HOVEL);
                assert_eq!(g.count(Loc::Hand(P0), id::HOVEL), 0);
            }
        }
    }

    /// The other player learns nothing from a Victory card gained by a player who holds one and keeps
    /// it: the hand looks as it would with an Estate there.
    #[test]
    fn a_hovel_kept_is_not_shown() {
        let [mut a, mut b] = [(id::HOVEL, id::ESTATE), (id::ESTATE, id::HOVEL)].map(|(held, below)| {
            let mut g = game();
            g.arrange(P0, &[id::WORKSHOP, held], &[id::COPPER, below], &[], &[]);
            g.action_phase();
            g
        });
        for g in [&mut a, &mut b] {
            g.play(id::WORKSHOP);
            g.step(card(id::GARDENS));
            if g.legal().contains(&HOVEL) {
                g.step(Choice::Stop);
            }
        }
        assert!(a.s.observe(P1) == b.s.observe(P1));
        assert!(a.s.observe(P0) != b.s.observe(P0));
    }
}
