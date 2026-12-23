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
    use crate::turn::{GainTo, Step, When};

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

    /// P0 at the Buy decision with `n` Collection effects made.
    fn made(piles: &[&str], n: usize) -> Game {
        let mut g = Game::new(piles);
        g.arrange(P0, &[id::COLLECTION], &[], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(card(id::COLLECTION));
        g.until(P0, Phase::Buy);
        let one = g;
        for _ in 1..n {
            g.listen(&one, id::COLLECTION, When::Gain);
        }
        g.add_coins(9);
        g
    }

    #[test]
    fn a_gain_of_the_other_player_is_not_heard() {
        let mut g = made(&["Collection", "Village"], 1);
        let village = g.slot(id::VILLAGE);
        g.run_steps(&[Step::Gain { player: P1, card: village, to: GainTo::Discard, own: true, bought: false }]);
        assert_eq!(g.vp_tokens(), [0, 0]);
    }

    /// A byte of `Marks` holds 255 copies.
    #[test]
    #[should_panic(expected = "more copies of a listener")]
    fn an_event_that_owes_a_listener_more_than_255_times_panics() {
        made(&["Collection", "Village"], 256).step(card(id::VILLAGE));
    }

    /// `Plan::each_time`: a discard from set aside opens no window.
    #[test]
    fn a_listener_for_discards_hears_no_discard_from_set_aside() {
        let one = made(&["Collection", "Village"], 1);
        let mut g = Game::new(&["Collection", "Village"]);
        g.arrange(P0, &[id::VILLAGE; 3], &[id::VILLAGE; 2], &[], &[]);
        g.action_phase();
        g.listen(&one, id::COLLECTION, When::Discard);
        let v = g.slot(id::VILLAGE);
        g.run_steps(&[Step::Discard { player: P0, card: v, from: Loc::Hand(P0) }]);
        g.run_steps(&[Step::DiscardFromDeck { player: P0, i: 0 }]);
        assert_eq!(g.vp_tokens()[0], 2);
        g.run_steps(&[Step::SetAside { player: P0, card: v }, Step::DiscardAside { player: P0, only: None }]);
        assert_eq!((g.size(Loc::Discard(P0)), g.vp_tokens()[0]), (3, 2));
    }

    /// An entry that leaves the table while a window is open moves no place in `Marks`.
    #[test]
    fn a_once_entry_that_leaves_under_an_open_window_moves_no_mark() {
        let piles = ["Collection", "Haggler", "Merchant", "Port"];
        let made = made(&piles, 1);
        let mut g = Game::new(&piles);
        g.arrange(P0, &[id::HAGGLER, id::COLLECTION], &[], &[], &[]);
        g.action_phase();
        g.listen_once(&made, id::COLLECTION, When::Gain);
        g.play(id::HAGGLER);
        g.until(P0, Phase::Treasure);
        g.step(card(id::COLLECTION));
        g.until(P0, Phase::Buy);
        g.add_coins(9);
        assert_eq!(g.pending(), 3);
        let coppers = g.count(Loc::Supply, id::COPPER);
        g.step(card(id::PORT));
        // The last choice each time: the entry that goes is offered among the others.
        while g.turn().0 == P0 && g.asks().is_some_and(|(_, _, n)| n == 1) {
            let pick = g.asks().is_some_and(|a| a.1 == Asker::Card(id::HAGGLER));
            let c = if pick { card(id::COPPER) } else { g.legal()[g.legal().len() - 1] };
            g.step(c);
        }
        assert_eq!((g.vp_tokens()[0], coppers - g.count(Loc::Supply, id::COPPER)), (3, 1));
    }

    /// Anvil gains in the Buy phase: Collection hears that too, and only after its play.
    #[test]
    fn a_gain_by_an_anvil_is_heard_after_the_play() {
        let mut g = Game::new(&["Collection", "Anvil", "Village"]);
        g.arrange(P0, &[id::ANVIL, id::ANVIL, id::COLLECTION, id::COPPER, id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        let anvil = |g: &mut Game| {
            g.step(card(id::ANVIL));
            g.step(card(id::COPPER));
            if g.legal().contains(&card(id::VILLAGE)) {
                g.step(card(id::VILLAGE));
            }
        };
        anvil(&mut g);
        assert_eq!(g.vp_tokens(), [0, 0]);
        g.step(card(id::COLLECTION));
        anvil(&mut g);
        assert_eq!(g.vp_tokens(), [1, 0]);
    }
}
