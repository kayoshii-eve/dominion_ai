//! Played: three Coppers into the hand. When another player plays an Attack, it may be discarded
//! from hand for two Silvers, the first onto the deck (Dominion-Rules-DarkAges p.5). It does not
//! stop the Attack.

use crate::card::prelude::*;

pub(crate) struct Beggar;

impl Behavior for Beggar {
    const ID: CardId = id::BEGGAR;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::AttackPlayed, live: Live::HandDiscard, optional: true, fire: react }];
}

fn play(h: Hook<'_, Beggar>, me: Me) {
    let Some(copper) = h.state().slot_of(id::COPPER) else { return };
    let mut p = h.plan();
    for _ in 0..3 {
        p.gain(me.owner(), copper, GainTo::Hand);
    }
}

/// Runs over the discard of this card, which the window makes (`Live::HandDiscard`). A last
/// Silver goes onto the deck.
fn react(h: Hook<'_, Beggar>, f: Fired) {
    let Some(silver) = h.state().slot_of(id::SILVER) else { return };
    let mut p = h.plan();
    p.gain(f.player, silver, GainTo::DeckTop);
    p.gain(f.player, silver, GainTo::Discard);
}

frames!(Beggar => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const PILES: [&str; 6] = ["Beggar", "Moat", "Militia", "Witch", "Throne Room", "Squire"];
    const BEGGAR: Choice = Choice::Card(id::BEGGAR);
    const WINDOW: Option<(Player, Asker, u8)> = Some((P1, Asker::Turn(Phase::Action), 1));

    /// P0 plays `attack` at P1, who holds `hand` over two Estates.
    fn attacked(attack: CardId, hand: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[attack], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, hand, &[id::ESTATE; 2], &[], &[]);
        g.action_phase();
        g.play(attack);
        g
    }

    /// Dominion-Rules-DarkAges p.5: three Coppers into the hand; a short pile gives what it has.
    #[test]
    fn beggar_gains_three_coppers_to_the_hand() {
        for left in [3, 1] {
            let mut g = Game::new(&PILES);
            g.arrange(P0, &[id::BEGGAR], &[id::ESTATE; 5], &[], &[]);
            g.action_phase();
            g.drain(id::COPPER, g.count(Loc::Supply, id::COPPER) - left);
            g.play(id::BEGGAR);
            assert_eq!((g.count(Loc::Hand(P0), id::COPPER), g.size(Loc::Discard(P0))), (left, 0));
        }
    }

    /// The same page: discarded for two Silvers, one onto the deck; the Attack still reaches its
    /// holder.
    #[test]
    fn discarded_at_an_attack_it_gains_two_silvers_and_does_not_stop_it() {
        let mut g = attacked(id::WITCH, &[id::BEGGAR, id::COPPER]);
        assert_eq!((g.asks(), offered(&g.legal())), (WINDOW, vec![None, Some("Beggar")]));
        g.step(BEGGAR);
        assert_eq!((g.count(Loc::Deck(P1), id::SILVER), g.size(Loc::Deck(P1))), (1, 3));
        let discard = [id::BEGGAR, id::SILVER, id::CURSE].map(|c| g.count(Loc::Discard(P1), c));
        assert_eq!((discard, g.size(Loc::Hand(P1))), ([1, 1, 1], 1));
        assert_eq!((g.seen(P0, Loc::Deck(P1), id::SILVER), g.seen(P1, Loc::Deck(P1), id::SILVER)), (1, 1));
    }

    /// The same page: with one Silver left it goes onto the deck; with none it is discarded for
    /// nothing.
    #[test]
    fn a_last_silver_goes_onto_the_deck() {
        for left in [1, 0] {
            let mut g = attacked(id::WITCH, &[id::BEGGAR, id::COPPER]);
            g.drain(id::SILVER, g.count(Loc::Supply, id::SILVER) - left);
            g.step(BEGGAR);
            assert_eq!((g.count(Loc::Deck(P1), id::SILVER), g.count(Loc::Discard(P1), id::SILVER)), (left, 0));
            assert_eq!(g.count(Loc::Discard(P1), id::BEGGAR), 1);
        }
    }

    /// Two answer one Attack, one after another, and a hand of three leaves Militia nothing to
    /// take.
    #[test]
    fn two_answer_one_attack() {
        let mut g = attacked(id::MILITIA, &[id::BEGGAR, id::BEGGAR, id::COPPER, id::COPPER, id::COPPER]);
        g.step(BEGGAR);
        assert_eq!((g.asks(), offered(&g.legal())), (WINDOW, vec![None, Some("Beggar")]));
        g.step(BEGGAR);
        assert_eq!((g.count(Loc::Deck(P1), id::SILVER), g.count(Loc::Discard(P1), id::SILVER)), (2, 2));
        assert_eq!((g.size(Loc::Hand(P1)), g.past_actions()), (3, true));
    }

    /// Beside a Moat, in both orders: the Moat stops the Attack and stays, and is offered once.
    #[test]
    fn beside_a_moat_both_answer_in_either_order() {
        for first in [id::BEGGAR, id::MOAT] {
            let mut g = attacked(id::WITCH, &[id::BEGGAR, id::MOAT]);
            assert_eq!((g.asks(), g.legal().len()), (WINDOW, 3));
            g.step(card(first));
            let other = if first == id::BEGGAR { id::MOAT } else { id::BEGGAR };
            assert_eq!((g.asks(), offered(&g.legal())), (WINDOW, vec![None, Some(other.name())]));
            g.step(card(other));
            assert_ne!(g.asks(), WINDOW);
            assert_eq!([id::CURSE, id::SILVER].map(|c| g.count(Loc::Discard(P1), c)), [0, 1]);
            assert_eq!((g.size(Loc::Hand(P1)), g.count(Loc::Hand(P1), id::MOAT)), (1, 1));
        }
    }

    /// Dominion-Rules-DarkAges p.4: an Attack under Throne Room is played twice, and a Beggar kept
    /// at the first play may answer the second.
    #[test]
    fn it_may_answer_the_second_play_of_an_attack() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::THRONE_ROOM, id::WITCH], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[id::BEGGAR], &[id::ESTATE; 2], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::WITCH));
        g.step(Choice::Stop);
        assert_eq!((g.asks(), g.count(Loc::Discard(P1), id::CURSE)), (WINDOW, 1));
        g.step(BEGGAR);
        assert_eq!([id::CURSE, id::SILVER].map(|c| g.count(Loc::Discard(P1), c)), [2, 1]);
    }

    /// Its own holder's Attack offers it to nobody.
    #[test]
    fn it_does_not_answer_its_holder_s_own_attack() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::WITCH, id::BEGGAR], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[id::COPPER], &[], &[], &[]);
        g.action_phase();
        g.play(id::WITCH);
        assert!(g.past_actions(), "{:?}", g.asks());
    }

    /// The attacker learns of the Beggar and the Silvers and of no other card of the hand.
    #[test]
    fn the_answer_shows_the_beggar_and_no_other_card() {
        let pair = worlds(&PILES, id::GOLD, id::DUCHY, |g, x, y| {
            g.arrange(P0, &[id::WITCH, id::COPPER], &[id::COPPER; 5], &[], &[]);
            g.arrange(P1, &[id::BEGGAR, x], &[y, id::ESTATE], &[], &[]);
            g.action_phase();
        });
        let mut n = 0;
        alike(P0, pair, 0, |g| {
            n += 1;
            if n == 1 {
                card(id::WITCH)
            } else if g.legal().contains(&BEGGAR) {
                BEGGAR
            } else {
                Choice::Stop
            }
        });
    }
}
