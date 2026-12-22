//! Played: one card, one more Action, one more Buy. When a card of its holder's is trashed, on
//! any player's turn, it may be discarded from hand for a Gold (Dominion-Rules-DarkAges p.8).

use crate::card::prelude::*;

pub(crate) struct MarketSquare;

impl Behavior for MarketSquare {
    const ID: CardId = id::MARKET_SQUARE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Trash, live: Live::HandDiscard, optional: true, fire: react }];
}

fn play(h: Hook<'_, MarketSquare>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.add_buys(1);
}

/// Runs over the discard of this card, which the window makes (`Live::HandDiscard`).
fn react(h: Hook<'_, MarketSquare>, f: Fired) {
    if let Some(gold) = h.state().slot_of(id::GOLD) {
        h.plan().gain(f.player, gold, GainTo::Discard);
    }
}

frames!(MarketSquare => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Market Square", "Chapel", "Bandit", "Rats", "Village", "Remodel"];
    const SQUARE: Choice = Choice::Card(id::MARKET_SQUARE);
    /// The question of a window in P0's Action phase.
    const WINDOW: Option<(Player, Asker, u8)> = Some((P0, Asker::Turn(Phase::Action), 1));

    fn ready(hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[id::COPPER; 6], &[]);
        g.action_phase();
        g
    }

    #[test]
    fn market_square_gives_a_card_an_action_and_a_buy() {
        let mut g = ready(&[id::MARKET_SQUARE], &[id::GOLD]);
        g.play(id::MARKET_SQUARE);
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.actions(), g.buys()), (1, 1, 2));
    }

    /// Dominion-Rules-DarkAges p.8: discarded for a Gold when a card of its holder's is trashed;
    /// it may be kept. The discard and the gain are both seen.
    #[test]
    fn a_trash_lets_its_holder_discard_it_for_a_gold() {
        let mut g = ready(&[id::CHAPEL, id::MARKET_SQUARE, id::COPPER], &[]);
        g.play(id::CHAPEL);
        g.step(card(id::COPPER));
        g.close(id::CHAPEL);
        assert_eq!((g.asks(), offered(&g.legal())), (WINDOW, vec![None, Some("Market Square")]));
        let mut kept = g;
        kept.step(Choice::Stop);
        assert_eq!((kept.count(Loc::Hand(P0), id::MARKET_SQUARE), kept.size(Loc::Discard(P0))), (1, 0));
        g.step(SQUARE);
        assert!(g.past_actions(), "{:?}", g.asks());
        assert_eq!([id::MARKET_SQUARE, id::GOLD].map(|c| g.count(Loc::Discard(P0), c)), [1, 1]);
        assert_eq!((g.known(P1, Loc::Discard(P0)), g.top_of_discard(P0)), (2, Some(id::GOLD)));
    }

    /// The same page: any number of them answer one trash, each for a Gold, one after another.
    #[test]
    fn two_answer_one_trash() {
        for uses in 0..3 {
            let mut g = ready(&[id::CHAPEL, id::MARKET_SQUARE, id::MARKET_SQUARE, id::COPPER], &[]);
            g.play(id::CHAPEL);
            g.step(card(id::COPPER));
            g.close(id::CHAPEL);
            for _ in 0..uses {
                assert_eq!((g.asks(), offered(&g.legal())), (WINDOW, vec![None, Some("Market Square")]));
                g.step(SQUARE);
            }
            if uses < 2 {
                g.step(Choice::Stop);
            }
            assert!(g.past_actions(), "{:?}", g.asks());
            assert_eq!([id::MARKET_SQUARE, id::GOLD].map(|c| g.count(Loc::Discard(P0), c)), [uses, uses]);
        }
    }

    /// Two cards trashed at once are two trashes: one Market Square may answer either, and two
    /// Market Squares give two Golds, not four.
    #[test]
    fn one_answers_once_however_many_cards_are_trashed() {
        for squares in [1, 2] {
            let mut hand = vec![id::CHAPEL, id::COPPER, id::COPPER, id::ESTATE];
            hand.extend(vec![id::MARKET_SQUARE; squares]);
            let mut g = ready(&hand, &[]);
            g.play(id::CHAPEL);
            for c in [id::COPPER, id::COPPER, id::ESTATE] {
                g.step(card(c));
            }
            for _ in 0..8 {
                if g.past_actions() {
                    break;
                }
                g.step(if g.legal().contains(&SQUARE) && g.asks() == WINDOW { SQUARE } else { Choice::Stop });
            }
            assert!(g.past_actions(), "{:?}", g.asks());
            assert_eq!(usize::from(g.count(Loc::Discard(P0), id::GOLD)), squares);
        }
    }

    /// The same page: it answers on another player's turn, for its holder's cards only. P0's
    /// Bandit trashes a Silver of P1's.
    #[test]
    fn it_answers_a_trash_of_its_holder_s_cards_on_the_other_player_s_turn() {
        let mut g = ready(&[id::BANDIT, id::MARKET_SQUARE], &[]);
        g.arrange(P1, &[id::MARKET_SQUARE], &[id::SILVER, id::COPPER], &[], &[]);
        g.play(id::BANDIT);
        assert_eq!(g.asks(), Some((P1, Asker::Turn(Phase::Action), 1)));
        g.step(SQUARE);
        assert_eq!(g.count(Loc::Discard(P1), id::GOLD), 1);
        assert_eq!((g.count(Loc::Hand(P0), id::MARKET_SQUARE), g.count(Loc::Discard(P0), id::GOLD)), (1, 1));
        assert!(g.past_actions() || g.asks() == Some((P0, Asker::Turn(Phase::Action), 0)), "{:?}", g.asks());
    }

    /// With no Gold left it may still be discarded.
    #[test]
    fn with_no_gold_left_it_is_discarded_for_nothing() {
        let mut g = ready(&[id::CHAPEL, id::MARKET_SQUARE, id::COPPER], &[]);
        g.drain(id::GOLD, g.count(Loc::Supply, id::GOLD));
        g.play(id::CHAPEL);
        g.step(card(id::COPPER));
        g.close(id::CHAPEL);
        g.step(SQUARE);
        assert_eq!((g.size(Loc::Discard(P0)), g.count(Loc::Discard(P0), id::MARKET_SQUARE)), (1, 1));
    }

    /// The other player learns of the Market Square that is discarded and nothing more: the worlds
    /// differ in the card beside it in the hand and one of the deck.
    #[test]
    fn the_answer_shows_the_market_square_and_no_other_card() {
        let pair = worlds(&PILES, id::DUCHY, id::PROVINCE, |g, x, y| {
            let hand = [id::CHAPEL, id::MARKET_SQUARE, id::COPPER, x];
            g.arrange(P0, &hand, &[id::COPPER, id::COPPER, id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        let asked = alike(P1, pair, 0, |g| {
            let phase = g.asks().map(|a| (a.1, a.2));
            let want = if phase == Some((Asker::Turn(Phase::Action), 1)) { SQUARE } else { card(id::COPPER) };
            let legal = g.legal();
            *[card(id::CHAPEL), want, Choice::Stop].iter().find(|&c| legal.contains(c)).unwrap_or(&legal[0])
        });
        assert!(asked.contains(&Asker::Card(id::CHAPEL)), "{asked:?}");
    }
}
