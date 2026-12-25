//! A coin; for the rest of the turn a card that is an Action costs two coins less, never below 0. Each
//! play counts, also once the Quarry has left play (Prosperity-2022 p.6).

use crate::card::prelude::*;

pub(crate) struct Quarry;

impl Behavior for Quarry {
    const ID: CardId = id::QUARRY;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Quarry>, _me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.lower_action_costs(2);
}

frames!(Quarry => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 9] =
        ["Quarry", "King's Court", "Moat", "Bank", "Overlord", "University", "Highway", "Anvil", "Grand Market"];

    fn cost(g: &Game, c: CardId) -> u8 {
        g.s.cost_of(g.slot(c)).coins
    }

    /// P0 at its Treasure decision with `hand`.
    fn ready(mut g: Game, hand: &[CardId]) -> Game {
        g.arrange(P0, hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g
    }

    /// Prosperity-2022 p.6: two coins off each Action a play, none off another card, never below 0;
    /// Debt and Potion stay. The turn's end ends it.
    #[test]
    fn each_play_takes_two_off_every_action_until_the_turn_ends() {
        let mut g = ready(Game::new(&PILES), &[id::QUARRY; 2]);
        assert_eq!(cost(&g, id::KINGS_COURT), 7);
        g.step(card(id::QUARRY));
        assert_eq!((g.coins(), cost(&g, id::KINGS_COURT), cost(&g, id::MOAT)), (1, 5, 0));
        g.step(card(id::QUARRY));
        assert_eq!((g.coins(), cost(&g, id::KINGS_COURT), cost(&g, id::MOAT)), (2, 3, 0));
        for (c, printed) in [(id::BANK, 7), (id::QUARRY, 4), (id::PROVINCE, 8), (id::ESTATE, 2), (id::CURSE, 0)] {
            assert_eq!(cost(&g, c), printed, "{}", c.name());
        }
        let [overlord, university] = [id::OVERLORD, id::UNIVERSITY].map(|c| g.s.cost_of(g.slot(c)));
        assert_eq!((overlord.coins, overlord.debt), (0, 8));
        assert_eq!((university.coins, university.potion), (0, true));
        g.next_turn();
        assert_eq!(cost(&g, id::KINGS_COURT), 7);
    }

    /// The other reductions add to it, and the purchase pays what is left.
    #[test]
    fn a_purchase_pays_the_cost_after_every_reduction() {
        let g = Game::traits(&PILES, &[], &[("Cheap", "King's Court")]);
        let mut g = ready(g, &[id::QUARRY, id::QUARRY]);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        assert_eq!((g.coins(), cost(&g, id::KINGS_COURT)), (2, 2), "played by \"all Treasures\"");
        g.step(card(id::KINGS_COURT));
        assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::KINGS_COURT)), (0, 1));

        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::HIGHWAY, id::QUARRY], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::HIGHWAY);
        g.until(P0, Phase::Treasure);
        g.step(card(id::QUARRY));
        assert_eq!((cost(&g, id::KINGS_COURT), cost(&g, id::BANK)), (4, 6));
    }

    /// King's Cache plays it three times.
    #[test]
    fn each_play_of_a_king_s_cache_counts() {
        let mut g = ready(Game::new(&["Quarry", "King's Cache", "King's Court"]), &[id::KINGS_CACHE, id::QUARRY]);
        g.step(card(id::KINGS_CACHE));
        g.step(card(id::QUARRY));
        assert_eq!((g.coins(), cost(&g, id::KINGS_COURT)), (3, 1));
    }

    /// What is an Action now: an Estate in the turns of a player who bought Inheritance, and in the
    /// other player's turn not.
    #[test]
    fn an_estate_that_is_an_action_costs_less() {
        for (turn_of, want) in [(P0, 0), (P1, 2)] {
            let mut g = Game::new(&PILES);
            g.set_inherited(P0);
            if turn_of == P1 {
                g.next_turn();
            }
            g.arrange(turn_of, &[id::QUARRY], &[id::COPPER; 5], &[], &[]);
            g.action_phase();
            g.until(turn_of, Phase::Treasure);
            assert_eq!(cost(&g, id::ESTATE), 2);
            g.step(card(id::QUARRY));
            assert_eq!(cost(&g, id::ESTATE), want, "the turn of {turn_of:?}");
        }
    }

    /// A Treasure that gains reads the cost as it is then: Anvil offers a card of six coins only after
    /// a Quarry.
    #[test]
    fn a_limit_reads_the_cost_after_the_quarries_played() {
        for (hand, offered) in [(vec![id::ANVIL], false), (vec![id::QUARRY, id::ANVIL], true)] {
            let mut g = ready(Game::new(&PILES), &[&hand[..], &[id::COPPER]].concat());
            hand.iter().for_each(|&c| g.step(card(c)));
            g.step(card(id::COPPER));
            assert_eq!(g.legal().contains(&card(id::GRAND_MARKET)), offered, "{hand:?}");
        }
    }

    /// In a possessed turn it lowers the costs the possessor buys at.
    #[test]
    fn it_works_in_a_possessed_turn() {
        let mut g = possessed(&["Quarry", "King's Court"], &[id::QUARRY; 3], &[id::COPPER; 5]);
        g.set_buys(2);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P1, Phase::Buy);
        assert_eq!((g.coins(), cost(&g, id::KINGS_COURT)), (3, 1));
        g.step(card(id::KINGS_COURT));
        assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::KINGS_COURT)), (2, 1));
    }

    /// On a Reckless pile one play follows its instructions twice.
    #[test]
    fn a_reckless_quarry_takes_four_off() {
        let g = Game::traits(&PILES, &["Reckless"], &[("Reckless", "Quarry")]);
        let mut g = ready(g, &[id::QUARRY]);
        g.step(card(id::QUARRY));
        assert_eq!((g.coins(), cost(&g, id::KINGS_COURT)), (2, 3));
    }
}
