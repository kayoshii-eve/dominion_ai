//! An Ally: when a player gains a card, on any turn, a Favor puts it onto their deck, while it still
//! lies where it was gained (Allies-2023 p.11).

use crate::card::prelude::*;

pub(crate) struct TrappersLodge;

impl Behavior for TrappersLodge {
    const ID: CardId = id::TRAPPERS_LODGE;
    const TRIGGERS: &'static [Trigger<Self>] = &[Trigger { when: When::Gain, live: Live::Table, optional: true, fire }];
    const WANTS: Option<WantsFn> = Some(|s, f| f.lies && s.favors(f.player) > 0);
}

fn fire(h: Hook<'_, TrappersLodge>, f: Fired) {
    let mut p = h.plan();
    p.spend_favors(f.player, 1);
    p.take_moved(TakeTo::DeckTop);
}

frames!(TrappersLodge => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const LODGE: Choice = Choice::Card(id::TRAPPERS_LODGE);

    fn game(piles: &[&str]) -> Game {
        let k =
            Kingdom::from_names(&[&["Underling"], piles].concat(), &["Trappers' Lodge"]).expect("cards the loop runs");
        Game::of(k, Rules::default(), 29)
    }

    fn top(g: &Game, p: Player) -> Option<CardId> {
        g.s.known_top(p, 0).map(|k| g.s.id(k))
    }

    /// Once for each gain while a Favor is left.
    #[test]
    fn a_favor_puts_the_card_gained_onto_the_deck() {
        let mut g = game(&["Village"]);
        g.buy_phase(P0, &[id::GOLD, id::GOLD]);
        g.set_buys(4);
        g.set_favors(P0, 1);
        g.step(card(id::SILVER));
        g.accepted(&[LODGE, Choice::Stop]);
        g.step(Choice::Stop);
        assert_eq!((g.top_of_discard(P0), g.favors()), (Some(id::SILVER), [1, 1]));
        g.step(card(id::VILLAGE));
        g.step(LODGE);
        assert_eq!((top(&g, P0), g.top_of_discard(P0), g.favors()), (Some(id::VILLAGE), Some(id::SILVER), [0, 1]));
        g.step(card(id::COPPER));
        assert_eq!(g.top_of_discard(P0), Some(id::COPPER), "without a Favor nothing is asked");
    }

    /// The card is the only one of an empty deck: the discard pile is not shuffled.
    #[test]
    fn an_empty_deck_gets_one_card() {
        let mut g = game(&["Village"]);
        g.buy_phase(P0, &[id::GOLD]);
        g.set_buys(2);
        g.arrange(P0, &[], &[], &[], &[id::ESTATE; 2]);
        g.step(card(id::SILVER));
        g.step(LODGE);
        assert_eq!((g.size(Loc::Deck(P0)), g.count(Loc::Discard(P0), id::ESTATE)), (1, 2));
    }

    /// What the gained card itself does when it is gained comes also after the Favor moved the card.
    #[test]
    fn the_card_moved_still_does_what_its_gain_does() {
        for lodge_first in [false, true] {
            let mut g = game(&["Lost City"]);
            g.buy_phase(P0, &[id::GOLD, id::GOLD]);
            g.set_buys(2);
            let before = g.size(Loc::Hand(P1));
            g.step(card(id::LOST_CITY));
            g.accepted(&[LODGE, card(id::LOST_CITY)]);
            for c in if lodge_first { [LODGE, card(id::LOST_CITY)] } else { [card(id::LOST_CITY), LODGE] } {
                if g.asks().is_some_and(|a| a.2 == 1) {
                    g.step(c);
                }
            }
            assert_eq!((top(&g, P0), g.favors()), (Some(id::LOST_CITY), [0, 1]), "{lodge_first}");
            assert_eq!(g.size(Loc::Hand(P1)), before + 1, "{lodge_first}");
        }
    }

    /// An Inn that shuffled itself into the deck no longer lies where it was gained; one that stayed
    /// in the discard pile does.
    #[test]
    fn a_card_that_has_moved_on_is_not_offered() {
        for (back, offered) in [(true, false), (false, true)] {
            let mut g = game(&["Inn"]);
            g.buy_phase(P0, &[id::GOLD, id::GOLD]);
            g.set_buys(2);
            g.step(card(id::INN));
            g.accepted(&[LODGE, card(id::INN)]);
            g.step(card(id::INN));
            g.step(if back { card(id::INN) } else { Choice::Stop });
            if g.asks().is_some_and(|a| a.1 == Asker::Card(id::INN)) {
                g.step(Choice::Stop);
            }
            assert_eq!(g.legal().contains(&LODGE), offered, "{back}");
        }
    }

    /// In the other player's turn the player who gains is asked, and pays.
    #[test]
    fn a_gain_in_the_other_player_s_turn_is_heard() {
        let mut g = game(&["Witch"]);
        g.arrange(P0, &[id::WITCH], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::WITCH);
        assert_eq!((g.asks().map(|a| a.0), g.actor()), (Some(P1), Some(P1)));
        g.accepted(&[LODGE, Choice::Stop]);
        g.step(LODGE);
        assert_eq!((top(&g, P1), g.favors()), (Some(id::CURSE), [1, 0]));
    }

    /// Q-0219: what a possessed player would gain the possessor gains, and pays for with their own
    /// Favors.
    #[test]
    fn in_a_possessed_turn_the_possessor_gains_and_pays() {
        let mut g = game(&["Possession"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::GOLD], &[id::COPPER; 10], &[], &[]);
        g.next_turn();
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.step(card(id::SILVER));
        assert_eq!(g.asks().map(|a| a.0), Some(P0));
        g.step(LODGE);
        assert_eq!((top(&g, P0), g.favors()), (Some(id::SILVER), [0, 1]));
    }
}
