//! Three coins; the opponent gains a Curse. In a game with it a Curse is a Treasure too, whoever has it
//! and wherever it is (Prosperity-2022 p.4).

use crate::card::prelude::*;

pub(crate) struct Charlatan;

impl Behavior for Charlatan {
    const ID: CardId = id::CHARLATAN;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const MAKES: Option<(CardId, Types)> = Some((id::CURSE, Types::TREASURE));
}

fn play(h: Hook<'_, Charlatan>, me: Me) {
    let mut p = h.plan();
    p.add_coins(3);
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<Charlatan> for Hit {
    fn hit(self, h: Hook<'_, Charlatan>, _attacker: Me, victim: Player) {
        if let Some(curse) = h.state().slot_of(id::CURSE) {
            h.plan().gain(victim, curse, GainTo::Discard);
        }
    }
}

frames!(Charlatan => enum Frame {
    then Each(EachOther<Hit>),
});
holds!(Hit {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    /// `by` with a Charlatan in the game or without one, `landscapes` beside.
    fn game(by: &str, landscapes: &[&str], charlatan: bool) -> Game {
        let with: &[&str] = if charlatan { &["Charlatan"] } else { &["Village"] };
        let piles: Vec<&str> = [by].iter().chain(with).copied().filter(|n| !n.is_empty()).collect();
        Game::traits(&piles, landscapes, &[])
    }

    fn holding(by: &str, charlatan: bool, hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = game(by, &[], charlatan);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    /// Prosperity-2022 p.4: three coins, and the opponent gains a Curse while one is left.
    #[test]
    fn gives_three_coins_and_a_curse() {
        for (left, gained) in [(10, 1), (0, 0)] {
            let mut g = game("", &[], true);
            g.drain(id::CURSE, 10 - left);
            g.arrange(P0, &[id::CHARLATAN], &[id::COPPER; 5], &[], &[]);
            g.action_phase();
            g.play(id::CHARLATAN);
            assert_eq!((g.coins(), g.count(Loc::Discard(P1), id::CURSE)), (3, gained));
        }
    }

    /// A Moat keeps the Curse away.
    #[test]
    fn a_moat_keeps_the_curse_away() {
        let mut g = game("Moat", &[], true);
        g.arrange(P0, &[id::CHARLATAN], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[id::MOAT], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::CHARLATAN);
        g.step(card(id::MOAT));
        while g.asks().is_some_and(|a| a.0 == P1) {
            g.step(Choice::Stop);
        }
        assert_eq!((g.coins(), g.count(Loc::Discard(P1), id::CURSE)), (3, 0));
    }

    /// A Curse is played as a Treasure for a coin, by itself and by "all Treasures", with a Charlatan
    /// in the game that nobody owns; it stays a Curse of -1 point. Without one it is no Treasure.
    #[test]
    fn a_curse_is_played_for_a_coin_and_costs_a_point_still() {
        for charlatan in [true, false] {
            let mut g = holding("", charlatan, &[id::CURSE, id::CURSE, id::COPPER], &[id::COPPER; 5]);
            g.until(P0, Phase::Treasure);
            let mut all = g.clone();
            assert_eq!(g.legal().contains(&card(id::CURSE)), charlatan);
            if charlatan {
                g.step(card(id::CURSE));
                assert_eq!((g.coins(), g.count(Loc::InPlay(P0), id::CURSE)), (1, 1));
            }
            all.step(Choice::Mode(0));
            assert_eq!(all.coins(), if charlatan { 3 } else { 1 });
            assert_eq!(all.vp()[0], -2);
        }
    }

    /// It is played as a Treasure, so no Way is offered for it.
    #[test]
    fn no_way_is_offered_for_a_curse() {
        let mut g = game("", &["Way of the Ox"], true);
        g.arrange(P0, &[id::CURSE, id::ESTATE], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(card(id::CURSE));
        assert_eq!((g.coins(), g.actions()), (1, 1));
        assert!(g.asks().is_none_or(|a| a.1 != Asker::Card(id::WAY_OF_THE_OX)));
        assert_eq!(g.count(Loc::InPlay(P0), id::CURSE), 1);
    }

    /// Every question that lets a Treasure of the hand be trashed, discarded or played takes a Curse,
    /// and the one for a card that is no Treasure does not.
    #[test]
    fn a_question_for_a_treasure_of_the_hand_takes_a_curse() {
        for by in [id::MINE, id::POOKA, id::SPICE_MERCHANT, id::STABLES, id::ANVIL, id::KINGS_CACHE] {
            for charlatan in [true, false] {
                let mut g = holding(by.name(), charlatan, &[by, id::CURSE, id::COPPER, id::ESTATE], &[id::GOLD; 6]);
                if [id::ANVIL, id::KINGS_CACHE].contains(&by) {
                    g.until(P0, Phase::Treasure);
                }
                g.step(card(by));
                assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(by)));
                assert!(g.legal().contains(&card(id::COPPER)), "{}", by.name());
                assert_eq!(g.legal().contains(&card(id::CURSE)), charlatan, "{}", by.name());
            }
        }
        for charlatan in [true, false] {
            let hand = [id::JACK_OF_ALL_TRADES, id::CURSE, id::ESTATE, id::COPPER, id::COPPER, id::COPPER];
            let mut g = holding("Jack of All Trades", charlatan, &hand, &[id::COPPER; 6]);
            g.play(id::JACK_OF_ALL_TRADES);
            for _ in 0..4 {
                if g.legal().contains(&card(id::ESTATE)) {
                    break;
                }
                let first = g.legal()[0];
                g.step(first);
            }
            assert!(g.legal().contains(&card(id::ESTATE)));
            assert_eq!(g.legal().contains(&card(id::CURSE)), !charlatan);
        }
    }

    /// Mine trashes a Copper and may bring a Curse to the hand.
    #[test]
    fn mine_gains_a_curse() {
        for charlatan in [true, false] {
            let mut g = holding("Mine", charlatan, &[id::MINE, id::COPPER, id::SILVER], &[id::GOLD; 6]);
            g.play(id::MINE);
            g.step(card(id::COPPER));
            assert!(g.legal().contains(&card(id::SILVER)));
            assert_eq!(g.legal().contains(&card(id::CURSE)), charlatan);
        }
    }

    /// What counts Treasures counts a Curse: in hand (Magnate, Poor House), in play (Bank, and Pendant
    /// its name), in the trash (Forager), and by the types of one card (Courtier, Sacrifice).
    #[test]
    fn a_count_of_treasures_has_the_curses_in_it() {
        let magnate = |charlatan| {
            let mut g = holding("Magnate", charlatan, &[id::MAGNATE, id::CURSE, id::COPPER], &[id::ESTATE; 6]);
            g.play(id::MAGNATE);
            g.size(Loc::Hand(P0))
        };
        assert_eq!((magnate(true), magnate(false)), (4, 3));
        let poor_house = |charlatan| {
            let mut g = holding("Poor House", charlatan, &[id::POOR_HOUSE, id::CURSE, id::COPPER], &[id::ESTATE; 6]);
            g.play(id::POOR_HOUSE);
            g.coins()
        };
        assert_eq!((poor_house(true), poor_house(false)), (2, 3));
        for by in [id::BANK, id::PENDANT] {
            let got = [true, false].map(|charlatan| {
                let mut g = holding(by.name(), charlatan, &[by, id::CURSE, id::CURSE], &[id::ESTATE; 6]);
                g.until(P0, Phase::Treasure);
                if charlatan {
                    g.step(card(id::CURSE));
                }
                g.step(card(by));
                g.coins()
            });
            assert_eq!(got, [3, 1], "{}", by.name());
        }
        let forager = |charlatan| {
            let mut g = holding("Forager", charlatan, &[id::FORAGER, id::CURSE, id::ESTATE], &[id::ESTATE; 6]);
            g.play(id::FORAGER);
            let before = g.count(Loc::Trash, id::COPPER).min(1);
            g.step(card(id::CURSE));
            g.coins() - u16::from(before)
        };
        assert_eq!(forager(true), forager(false) + 1);
        let sacrifice = |charlatan| {
            let mut g = holding("Sacrifice", charlatan, &[id::SACRIFICE, id::CURSE, id::ESTATE], &[id::ESTATE; 6]);
            g.play(id::SACRIFICE);
            g.step(card(id::CURSE));
            g.coins()
        };
        assert_eq!((sacrifice(true), sacrifice(false)), (2, 0));
    }

    /// Two types: Courtier lets its player choose twice.
    #[test]
    fn courtier_finds_two_types_on_a_curse() {
        let asked = [true, false].map(|charlatan| {
            let mut g = holding("Courtier", charlatan, &[id::COURTIER, id::CURSE, id::ESTATE], &[id::ESTATE; 6]);
            g.play(id::COURTIER);
            g.step(card(id::CURSE));
            let mut n = 0;
            while g.asks().is_some_and(|a| a.1 == Asker::Card(id::COURTIER)) {
                let first = g.legal()[0];
                g.step(first);
                n += 1;
            }
            n
        });
        assert_eq!(asked, [2, 1]);
    }

    /// A card turned up on a deck: Rabble discards a Curse and Bandit trashes it.
    #[test]
    fn a_curse_on_a_deck_is_a_treasure() {
        for (by, at) in [(id::RABBLE, Loc::Discard(P1)), (id::BANDIT, Loc::Trash)] {
            let found = [true, false].map(|charlatan| {
                let mut g = game(by.name(), &[], charlatan);
                g.arrange(P1, &[], &[id::CURSE, id::ESTATE, id::ESTATE], &[], &[]);
                g.arrange(P0, &[by], &[id::COPPER; 8], &[], &[]);
                g.action_phase();
                g.play(by);
                g.count(at, id::CURSE)
            });
            assert_eq!(found, [1, 0], "{}", by.name());
        }
    }

    /// At the end of the game too: Keep counts the Curses of the player who has more.
    #[test]
    fn keep_counts_curses_at_the_end() {
        let points = [true, false].map(|charlatan| {
            let mut g = game("", &["Keep"], charlatan);
            g.arrange(P0, &[id::CURSE], &[], &[], &[]);
            g.landmark_vp()[0]
        });
        assert_eq!(points, [5, 0]);
    }

    /// Three coins and a Curse for each play, however it is played.
    #[test]
    fn each_play_counts() {
        for &host in Host::of(id::CHARLATAN) {
            let mut g = hosted(host, id::CHARLATAN, &[], &[]);
            host.again(&mut g);
            let plays = host.plays();
            assert_eq!((g.coins(), g.size(Loc::Discard(P1))), (3 * plays, plays), "{host:?}");
        }
    }

    /// In a possessed turn the other player is the possessor.
    #[test]
    fn a_possessed_player_curses_the_possessor() {
        let mut g = possessed(&["Charlatan"], &[id::CHARLATAN, id::ESTATE], &[id::COPPER; 5]);
        let had = g.count(Loc::Discard(P0), id::CURSE);
        g.play(id::CHARLATAN);
        assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::CURSE)), (3, had + 1));
    }

    /// Transmute brings a Transmute for it, Barbarian offers it for a Silver, whose type it shares,
    /// and Crypt sets one aside from play.
    #[test]
    fn a_curse_shares_the_treasures_type() {
        let transmuted = [true, false].map(|charlatan| {
            let mut g = holding("Transmute", charlatan, &[id::TRANSMUTE, id::CURSE, id::ESTATE], &[id::COPPER; 6]);
            g.play(id::TRANSMUTE);
            g.step(card(id::CURSE));
            g.count(Loc::Discard(P0), id::TRANSMUTE)
        });
        assert_eq!(transmuted, [1, 0]);
        let mut g = game("Barbarian", &[], true);
        g.arrange(P0, &[id::BARBARIAN], &[id::COPPER; 6], &[], &[]);
        g.arrange(P1, &[], &[id::SILVER], &[], &[]);
        g.action_phase();
        g.play(id::BARBARIAN);
        assert_eq!(g.asks().map(|a| a.0), Some(P1));
        g.accepted(&[card(id::COPPER), card(id::CURSE)]);
        let mut g = holding("Crypt", true, &[id::CRYPT, id::CURSE], &[id::COPPER; 6]);
        g.until(P0, Phase::Treasure);
        g.step(card(id::CURSE));
        g.until(P0, Phase::Night);
        g.play(id::CRYPT);
        g.step(card(id::CURSE));
        assert_eq!(g.count(Loc::InPlay(P0), id::CURSE), 0);
    }
}
