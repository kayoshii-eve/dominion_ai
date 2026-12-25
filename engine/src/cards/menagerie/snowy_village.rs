//! Played: one card, four Actions, one Buy; no Action comes to the turn after that
//! (`docs/rules/cards/menagerie.md`, Snowy Village).

use crate::card::prelude::*;

pub(crate) struct SnowyVillage;

impl Behavior for SnowyVillage {
    const ID: CardId = id::SNOWY_VILLAGE;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, SnowyVillage>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(4);
    p.add_buys(1);
    p.set_flag(Flag::NoMoreActions);
}

frames!(SnowyVillage => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::turn::{GainTo, Step};

    fn ready(piles: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::traits(&[&["Snowy Village"], piles].concat(), &[], &[]);
        g.arrange(P0, hand, top, &[id::COPPER; 6], &[]);
        g.action_phase();
        g
    }

    /// The Actions the turn had stay.
    #[test]
    fn played_it_gives_a_card_four_actions_and_a_buy() {
        let mut g = ready(&[], &[id::SNOWY_VILLAGE], &[id::GOLD]);
        g.set_actions(3);
        g.play(id::SNOWY_VILLAGE);
        assert_eq!((g.actions(), g.buys(), g.count(Loc::Hand(P0), id::GOLD)), (6, 2, 1));
    }

    /// No Action comes after it: from a card, a second one of itself, each way of playing it again, a
    /// Villagers spent for nothing. Buys and cards still come.
    #[test]
    fn no_action_comes_after_it() {
        let hand = [id::SNOWY_VILLAGE, id::SNOWY_VILLAGE, id::VILLAGE, id::VILLAGE];
        let mut g = ready(&["Village"], &hand, &[]);
        g.play(id::SNOWY_VILLAGE);
        g.play(id::SNOWY_VILLAGE);
        assert_eq!((g.actions(), g.buys()), (3, 3));
        g.play(id::VILLAGE);
        assert_eq!(g.actions(), 2);
        g.set_tokens(P0, 0, 1, 0);
        g.step(Choice::SPEND_VILLAGER);
        assert_eq!((g.actions(), g.tokens(P0).1), (2, 0));

        for &host in Host::of(id::SNOWY_VILLAGE) {
            let mut g = hosted(host, id::SNOWY_VILLAGE, &[], &[]);
            host.again(&mut g);
            let plays = host.plays() as u8;
            assert_eq!((g.actions(), g.buys()), (4, 1 + plays), "{host:?}");
        }
        for (by, g) in commanded(id::SNOWY_VILLAGE, &[], &[]) {
            assert_eq!((g.actions(), g.buys()), (4, 2), "{by:?}");
        }
        let mut g = Game::traits(&["Snowy Village"], &[], &[("Reckless", "Snowy Village")]);
        g.arrange(P0, &[id::SNOWY_VILLAGE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::SNOWY_VILLAGE);
        assert_eq!((g.actions(), g.buys()), (4, 3));
    }

    /// A Throne Room uses none, so it plays its card twice; the Villages it plays give no Action.
    #[test]
    fn a_throne_room_after_it_still_plays_twice() {
        let hand = [id::SNOWY_VILLAGE, id::THRONE_ROOM, id::VILLAGE];
        let mut g = ready(&["Throne Room", "Village"], &hand, &[id::COPPER, id::GOLD, id::GOLD]);
        g.play(id::SNOWY_VILLAGE);
        g.play(id::THRONE_ROOM);
        g.step(card(id::VILLAGE));
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::GOLD)), (3, 2));
    }

    /// Way of the Ox gives none after it. Played by the Way itself, it follows none of its own text, and
    /// the turn still gets Actions.
    #[test]
    fn a_way_gives_none_after_it_and_one_in_its_place_forbids_none() {
        let game = || {
            let mut g = Game::traits(&["Snowy Village", "Village"], &["Way of the Ox"], &[]);
            g.arrange(P0, &[id::SNOWY_VILLAGE, id::VILLAGE], &[id::COPPER; 5], &[], &[]);
            g.action_phase();
            g.play(id::SNOWY_VILLAGE);
            g
        };
        let mut g = game();
        g.step(Choice::Stop);
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_OX));
        assert_eq!(g.actions(), 3);
        let mut g = game();
        g.step(card(id::WAY_OF_THE_OX));
        g.play(id::VILLAGE);
        g.step(Choice::Stop);
        assert_eq!(g.actions(), 3, "two of the Way, one used, two of the Village");
    }

    /// A Villa gained after it still brings the Action phase back, and no Action; a Boon gives its coin
    /// alone.
    #[test]
    fn a_villa_and_a_boon_give_none_after_it() {
        let mut g = ready(&["Villa"], &[id::SNOWY_VILLAGE], &[]);
        g.play(id::SNOWY_VILLAGE);
        g.until(P0, Phase::Buy);
        g.add_coins(4);
        g.step(card(id::VILLA));
        assert_eq!((g.asks(), g.actions()), (Some((P0, Asker::Turn(Phase::Action), 0)), 4));

        let mut g = ready(&["Bard"], &[id::SNOWY_VILLAGE], &[]);
        g.play(id::SNOWY_VILLAGE);
        let coins = g.coins();
        g.set_boons(&[id::THE_FIELDS_GIFT], &[]);
        g.run_steps(&[Step::ReceiveBoon { player: P0, held: None }]);
        assert_eq!((g.actions(), g.coins()), (4, coins + 1));
    }

    /// It lasts for the turn it was played in and no longer, a possessed one's too.
    #[test]
    fn the_next_turn_has_its_actions() {
        let mut g = ready(&["Village"], &[id::SNOWY_VILLAGE], &[]);
        g.play(id::SNOWY_VILLAGE);
        g.next_turn();
        g.arrange(P1, &[id::VILLAGE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        assert_eq!((g.turn().0, g.actions()), (P1, 2));

        let mut g = possessed(&["Snowy Village", "Village"], &[id::SNOWY_VILLAGE, id::VILLAGE], &[id::COPPER; 9]);
        g.play(id::SNOWY_VILLAGE);
        g.play(id::VILLAGE);
        assert_eq!(g.actions(), 3);
        let gold = g.slot(id::GOLD);
        g.run_steps(&[Step::Gain { player: P0, card: gold, to: GainTo::Discard, own: true, bought: false }]);
        g.next_turn();
        g.arrange(g.turn().0, &[id::VILLAGE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::VILLAGE);
        assert_eq!(g.actions(), 2);
    }
}
