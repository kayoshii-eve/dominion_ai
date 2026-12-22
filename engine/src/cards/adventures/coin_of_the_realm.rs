//! Played: one coin, then onto the Tavern mat. Right after one of its owner's Actions has
//! resolved, in play still or not, it may be called for two more Actions
//! (Dominion-Adventures-Rules p.11).

use crate::card::prelude::*;

pub(crate) struct CoinOfTheRealm;

impl Behavior for CoinOfTheRealm {
    const ID: CardId = id::COIN_OF_THE_REALM;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    /// "Play all Treasures" would take it out of the deck unasked.
    const AUTOPLAY: Autoplay = Autoplay::Unsafe;
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::ActionResolved, live: Live::Tavern, optional: true, fire: call }];
}

fn play(h: Hook<'_, CoinOfTheRealm>, me: Me) {
    let mut p = h.plan();
    p.add_coins(1);
    p.to_tavern(me);
}

fn call(h: Hook<'_, CoinOfTheRealm>, _f: Fired) {
    h.plan().add_actions(2);
}

frames!(CoinOfTheRealm => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const PILES: [&str; 8] = [
        "Coin of the Realm",
        "Royal Carriage",
        "Ratcatcher",
        "Village",
        "Smithy",
        "Treasure Map",
        "Throne Room",
        "Band of Misfits",
    ];
    const COIN: Choice = Choice::Card(id::COIN_OF_THE_REALM);
    /// The question of a window in P0's Action phase.
    const WINDOW: Option<(Player, Asker, u8)> = Some((P0, Asker::Turn(Phase::Action), 1));

    /// P0 with `coins` Coins of the Realm on its mat and `hand`, at its Action decision.
    fn ready(coins: usize, hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        for _ in 0..coins {
            g.to_mat(P0, id::COIN_OF_THE_REALM);
        }
        g.arrange(P0, hand, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g
    }

    fn mat(g: &Game) -> u8 {
        g.count(Loc::Tavern(P0), id::COIN_OF_THE_REALM)
    }

    /// Dominion-Adventures-Rules p.11: played as a Treasure it gives a coin and goes to the mat.
    #[test]
    fn coin_of_the_realm_gives_a_coin_and_goes_to_the_mat() {
        let mut g = ready(0, &[id::COIN_OF_THE_REALM]);
        g.until(P0, Phase::Treasure);
        g.step(COIN);
        assert_eq!((g.coins(), mat(&g), g.size(Loc::InPlay(P0))), (1, 1, 0));
    }

    /// The same page: called right after an Action, for two more Actions; the called card is in
    /// play and is discarded at Clean-up. Declined, it stays.
    #[test]
    fn called_after_an_action_in_play_it_gives_two_actions() {
        let mut g = ready(1, &[id::SMITHY, id::VILLAGE]);
        g.play(id::SMITHY);
        assert_eq!((g.asks(), offered(&g.legal())), (WINDOW, vec![None, Some("Coin of the Realm")]));
        let mut kept = g;
        kept.step(Choice::Stop);
        assert_eq!((mat(&kept), kept.actions()), (1, 0));
        g.step(COIN);
        assert_eq!((mat(&g), g.actions(), g.asks()), (0, 2, Some((P0, Asker::Turn(Phase::Action), 0))));
        assert_eq!(g.count(Loc::InPlay(P0), id::COIN_OF_THE_REALM), 1);
        g.next_turn();
        assert_eq!(g.count(Loc::Discard(P0), id::COIN_OF_THE_REALM), 1);
    }

    /// Two on the mat answer one Action, one after another.
    #[test]
    fn two_answer_one_action() {
        let mut g = ready(2, &[id::SMITHY, id::VILLAGE]);
        g.play(id::SMITHY);
        g.step(COIN);
        assert_eq!((g.asks(), offered(&g.legal())), (WINDOW, vec![None, Some("Coin of the Realm")]));
        g.step(COIN);
        assert_eq!((g.actions(), mat(&g), g.asks()), (4, 0, Some((P0, Asker::Turn(Phase::Action), 0))));
    }

    /// The same page, and the pages of the two cards: an Action that left play is resolved too, so
    /// the Coin is offered after it, and a Royal Carriage, which would play it again, is not:
    /// after a Ratcatcher on the mat and after two Treasure Maps in the trash.
    #[test]
    fn it_is_called_after_an_action_that_left_play_and_a_royal_carriage_is_not() {
        for c in [id::RATCATCHER, id::TREASURE_MAP, id::ROYAL_CARRIAGE] {
            let mut g = ready(1, &[c, id::TREASURE_MAP, id::SMITHY]);
            g.to_mat(P0, id::ROYAL_CARRIAGE);
            g.play(c);
            assert_eq!(g.count(Loc::InPlay(P0), c), 0, "{} left play", c.name());
            assert_eq!(
                (g.asks(), offered(&g.legal())),
                (WINDOW, vec![None, Some("Coin of the Realm")]),
                "{}",
                c.name()
            );
            let actions = g.actions();
            g.step(COIN);
            assert_eq!((g.actions(), mat(&g)), (actions + 2, 0));
        }
        let mut g = ready(1, &[id::SMITHY]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::SMITHY);
        assert_eq!((g.asks(), g.legal().len()), (WINDOW, 3), "both, after one in play");
    }

    /// A Royal Carriage and a Coin at one play, in both orders: the Village is played again once.
    #[test]
    fn beside_a_royal_carriage_both_are_called_in_either_order() {
        for first in [id::ROYAL_CARRIAGE, id::COIN_OF_THE_REALM] {
            let mut g = ready(1, &[id::VILLAGE]);
            g.to_mat(P0, id::ROYAL_CARRIAGE);
            g.play(id::VILLAGE);
            g.step(card(first));
            let other = if first == id::ROYAL_CARRIAGE { id::COIN_OF_THE_REALM } else { id::ROYAL_CARRIAGE };
            assert_eq!((g.asks(), offered(&g.legal())), (WINDOW, vec![None, Some(other.name())]));
            g.step(card(other));
            assert_eq!((g.actions(), g.size(Loc::Hand(P0)), g.past_actions()), (6, 2, true));
        }
    }

    /// Dominion-Rules-DarkAges p.4: under Throne Room each play is resolved apart, the second one
    /// of a Ratcatcher after it left play, and then Throne Room itself.
    #[test]
    fn under_throne_room_each_play_offers_it() {
        for c in [id::SMITHY, id::RATCATCHER] {
            let mut g = ready(1, &[id::THRONE_ROOM, c]);
            g.play(id::THRONE_ROOM);
            g.step(card(c));
            let mut offers = 0;
            while g.asks() == WINDOW {
                offers += 1;
                g.step(Choice::Stop);
            }
            assert_eq!((offers, mat(&g)), (3, 1), "{}", c.name());
        }
    }

    /// A card played where it lies opens no window of its own; the card that played it does
    /// (Q-0140). One Coin gives the same two Actions at either.
    #[test]
    fn after_a_play_in_place_the_host_s_window_offers_it() {
        let mut g = ready(1, &[id::BAND_OF_MISFITS]);
        g.play(id::BAND_OF_MISFITS);
        g.step(card(id::SMITHY));
        assert_eq!((g.asks(), offered(&g.legal())), (WINDOW, vec![None, Some("Coin of the Realm")]));
        g.step(Choice::Stop);
        assert!(g.past_actions(), "{:?}", g.asks());
    }

    /// Dominion-Menagerie-Rules p.5: an Action used for the Way is resolved all the same.
    #[test]
    fn it_is_offered_after_an_action_used_for_the_way() {
        let k = Kingdom::from_names(&["Coin of the Realm", "Smithy"], &["Way of the Mouse"]);
        let mut g = Game::of(k.and_then(|k| k.with_mouse("Village")).expect("runs"), Rules::default(), 17);
        g.to_mat(P0, id::COIN_OF_THE_REALM);
        g.arrange(P0, &[id::SMITHY], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::SMITHY);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!(g.asks(), WINDOW);
        g.step(COIN);
        assert_eq!(g.actions(), 4);
    }

    /// The mat is public, and the offer shows nothing of the hand.
    #[test]
    fn the_call_shows_nothing_of_the_hand() {
        let pair = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
            g.to_mat(P0, id::COIN_OF_THE_REALM);
            g.arrange(P0, &[id::VILLAGE, x], &[id::COPPER, id::COPPER, id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        alike(P1, pair, 0, playing(&[id::VILLAGE, id::COIN_OF_THE_REALM]));
    }
}
