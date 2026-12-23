//! Two coins and a Buy; for the rest of the turn its player gets a victory token for each Action
//! card they gain, however they gain it (Prosperity-2022 p.4).

use crate::card::prelude::*;

pub(crate) struct Collection;

impl Behavior for Collection {
    const ID: CardId = id::COLLECTION;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const AUTOPLAY: Autoplay = Autoplay::Safe;
}

fn play(h: Hook<'_, Collection>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.add_buys(1);
    p.each_time(me.owner(), When::Gain, ActionGained);
}

/// The type is the one the card has when it is gained: an Estate is an Action too in the turn of
/// a player who bought Inheritance.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ActionGained;

impl Later<Collection> for ActionGained {
    fn wants(&self, s: &State, f: &Fired) -> bool {
        f.moved.is_some_and(|card| s.types_of(card).has(Types::ACTION))
    }

    fn resume(self, h: Hook<'_, Collection>, f: Fired) {
        h.plan().add_vp(f.player, 1);
    }
}

frames!(Collection => enum Frame {
    each ActionGained(ActionGained),
});
holds!(ActionGained {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Collection", "Village", "Port", "Lost City", "Squire", "Rats"];

    fn ready(n: usize, more: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[vec![id::COLLECTION; n], more.to_vec()].concat(), &[], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g
    }

    /// Prosperity-2022 p.4: two coins, a Buy, and a token for each Action gained after it; each
    /// copy counts, and a Treasure or Victory card brings none. "Play all" plays it.
    #[test]
    fn each_copy_brings_a_token_for_each_action_gained() {
        let mut g = ready(2, &[id::COPPER]);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        assert_eq!((g.coins(), g.buys(), g.vp_tokens()), (5, 3, [0, 0]));
        g.step(card(id::VILLAGE));
        assert_eq!(g.vp_tokens(), [2, 0]);
        g.step(card(id::ESTATE));
        assert_eq!(g.vp_tokens(), [2, 0]);
        g.next_turn();
        g.buy_phase(P1, &[id::GOLD]);
        g.step(card(id::VILLAGE));
        assert_eq!(g.vp_tokens(), [2, 0], "it ended with P0's turn");
    }

    /// However it is gained, and not for a card gained before the play.
    #[test]
    fn a_gain_before_the_play_brings_none_and_any_gain_after_it_one() {
        let mut g = ready(2, &[]);
        let gain = |g: &Game| crate::turn::Step::Gain {
            player: P0,
            card: g.slot(id::VILLAGE),
            to: crate::turn::GainTo::Hand,
            own: true,
            bought: false,
        };
        g.step(card(id::COLLECTION));
        let st = gain(&g);
        g.run_steps(&[st]);
        assert_eq!(g.vp_tokens(), [1, 0]);
        g.step(card(id::COLLECTION));
        assert_eq!(g.vp_tokens(), [1, 0]);
        g.run_steps(&[st, st]);
        assert_eq!(g.vp_tokens(), [5, 0]);
    }

    /// An Estate is an Action in the turn of a player who bought Inheritance.
    #[test]
    fn an_estate_counts_under_inheritance() {
        let mut g = Game::traits(&PILES, &["Inheritance"], &[]);
        g.set_heir(P0, id::VILLAGE);
        g.arrange(P0, &[id::COLLECTION], &[], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(card(id::COLLECTION));
        g.until(P0, Phase::Buy);
        g.step(card(id::ESTATE));
        assert_eq!(g.vp_tokens(), [1, 0]);
    }

    /// The kernel's `each_time` over a trash of several cards at once, which no accepted card
    /// asks for: every copy acts once on every card, in every order the own triggers of the cards
    /// allow, two cards of one kind too (`EngineFrame::WindowEach`).
    #[test]
    fn two_copies_act_once_on_each_card_of_a_bulk_trash() {
        let made = {
            let mut g = ready(1, &[]);
            g.step(card(id::COLLECTION));
            g
        };
        let mut g = Game::new(&PILES);
        g.ask_everything();
        let hand = [id::RATS, id::RATS, id::SQUIRE, id::VILLAGE, id::VILLAGE, id::COPPER];
        g.arrange(P0, &hand, &[], &[], &[]);
        g.action_phase();
        g.listen(&made, id::COLLECTION, crate::turn::When::Trash);
        g.listen(&made, id::COLLECTION, crate::turn::When::Trash);
        g.run_steps(&[crate::turn::Step::TrashHand { player: P0 }]);
        let (mut open, mut ends, mut seen) = (vec![g], 0, Vec::new());
        while let Some(g) = open.pop() {
            if g.asks().is_some_and(|(_, _, step)| step == 0) && g.legal().contains(&Choice::Stop) {
                assert_eq!(g.vp_tokens(), [10, 0], "five Actions, two copies");
                ends += 1;
                continue;
            }
            for c in g.legal() {
                let mut next = g;
                next.step(c);
                if !seen.contains(&next.s) {
                    seen.push(next.s);
                    open.push(next);
                }
            }
        }
        assert!(ends > 0 && seen.len() > 30, "{ends} ends of {} states", seen.len());
    }
}
