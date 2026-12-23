//! An Action for two coins. Gained or trashed, on any turn, it gives its gainer or trasher the Flag
//! (Dominion-Renaissance-Rules p.5).

use crate::card::prelude::*;

pub(crate) struct FlagBearer;

impl Behavior for FlagBearer {
    const ID: CardId = id::FLAG_BEARER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const COMPANIONS: &'static [Companion] = &[Companion::Artifact(Artifact::Flag)];
    const TRIGGERS: &'static [Trigger<Self>] = &[
        Trigger { when: When::Gain, live: Live::Moved, optional: false, fire: moved },
        Trigger { when: When::Trash, live: Live::Moved, optional: false, fire: moved },
    ];
}

fn play(h: Hook<'_, FlagBearer>, _: Me) {
    h.plan().add_coins(2);
}

fn moved(h: Hook<'_, FlagBearer>, f: Fired) {
    h.plan().take_artifact(f.player, Artifact::Flag);
}

frames!(FlagBearer => enum Frame {});

#[cfg(test)]
mod tests {
    use super::Artifact;
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;
    use crate::state::Tokens;
    use crate::turn::Step;
    use crate::view::Entry;
    use crate::view::{Journal, Watched};

    fn holder(g: &Game) -> Option<Player> {
        let seen = [P0, P1].map(|p| g.s.observe(p).holder(Artifact::Flag));
        assert_eq!(seen, [g.s.holder(Artifact::Flag); 2], "public");
        seen[0]
    }

    /// P0 at its Buy decision with four coins.
    fn buying(piles: &[&str]) -> Game {
        let mut g = Game::new(&[piles, &["Flag Bearer"]].concat());
        assert_eq!(holder(&g), None, "nobody's at first");
        g.buy_phase(P0, &[id::SILVER, id::SILVER]);
        g
    }

    /// Played it is two coins, and no Flag.
    #[test]
    fn played_it_gives_two_coins_and_no_flag() {
        let mut g = Game::new(&["Flag Bearer", "Throne Room"]);
        g.arrange(P0, &[id::THRONE_ROOM, id::FLAG_BEARER], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::FLAG_BEARER));
        assert_eq!((g.coins(), holder(&g)), (4, None));
    }

    /// Bought, it brings the Flag before that turn's Clean-up, which draws six. The other player
    /// takes the Flag by gaining one in turn: then their hand is the longer one.
    #[test]
    fn a_gained_one_takes_the_flag_from_whoever_holds_it() {
        let mut g = buying(&[]);
        g.step(card(id::FLAG_BEARER));
        assert_eq!(holder(&g), Some(P0));
        g.next_turn();
        assert_eq!((g.size(Loc::Hand(P0)), g.size(Loc::Hand(P1))), (6, 5));
        g.buy_phase(P1, &[id::SILVER, id::SILVER]);
        g.step(card(id::FLAG_BEARER));
        assert_eq!(holder(&g), Some(P1));
        g.next_turn();
        assert_eq!(g.size(Loc::Hand(P1)), 6);
        g.next_turn();
        assert_eq!(g.size(Loc::Hand(P0)), 5, "P0 has it no more");
    }

    /// Trashed, it gives the Flag to its trasher: from P0's hand to P0, and one the other player
    /// trashes on P0's turn to that player.
    #[test]
    fn a_trashed_one_gives_its_trasher_the_flag() {
        let mut g = Game::new(&["Flag Bearer", "Remodel"]);
        g.give(P1, Artifact::Flag);
        g.arrange(P0, &[id::REMODEL, id::FLAG_BEARER], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::REMODEL);
        g.step(card(id::DUCHY));
        assert_eq!(holder(&g), Some(P0));

        // Bishop lets the other player trash and gain nothing: a Swindler would have them gain a
        // Flag Bearer, and take the Flag by that.
        let mut g = Game::new(&["Flag Bearer", "Bishop"]);
        g.arrange(P0, &[id::BISHOP, id::ESTATE], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::FLAG_BEARER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::BISHOP);
        assert_eq!(holder(&g), None);
        g.step(card(id::FLAG_BEARER));
        assert_eq!((g.turn().0, holder(&g)), (P0, Some(P1)));
    }

    /// Taking it again changes nothing and is no line of the log; taking it from the other player
    /// is one.
    #[test]
    fn the_log_says_when_the_flag_changes_hands() {
        let mut g = buying(&[]);
        let take = |player| Step::TakeArtifact { player, artifact: Artifact::Flag };
        let took = |player| vec![Entry::Took { player, artifact: Artifact::Flag }];
        assert_eq!(g.log_of(take(P0), P1), took(P0));
        g.give(P0, Artifact::Flag);
        assert_eq!(g.log_of(take(P0), P1), []);
        assert_eq!(g.log_of(take(P1), P0), took(P1));
    }

    /// The Flag adds one to whatever the hand is to be: under the -1 Card token five, in the
    /// Clean-up before an Outpost turn four, and with both three.
    #[test]
    fn the_flag_adds_one_card_to_a_shorter_hand_too() {
        for (outpost, token, hand) in [(false, false, 6), (false, true, 5), (true, false, 4), (true, true, 3)] {
            let mut g = Game::new(&["Flag Bearer", "Outpost", "Relic"]);
            g.give(P0, Artifact::Flag);
            g.arrange(P0, &[id::OUTPOST], &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            g.set_tokens(P0, 0, 0, if token { Tokens::MINUS_CARD } else { 0 });
            if outpost {
                g.play(id::OUTPOST);
            }
            g.next_turn();
            assert_eq!(g.size(Loc::Hand(P0)), hand, "Outpost {outpost}, token {token}");
            assert_eq!(g.tokens(P0).2, 0);
        }
    }

    /// The River's Gift draws its card after the hand of six.
    #[test]
    fn the_river_s_gift_comes_on_top_of_the_flag() {
        let mut g = Game::new(&["Flag Bearer", "Druid"]);
        g.deal_boons([id::THE_RIVERS_GIFT, id::THE_SEAS_GIFT, id::THE_SUNS_GIFT]);
        g.give(P0, Artifact::Flag);
        g.arrange(P0, &[id::DRUID], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::DRUID);
        g.step(card(id::THE_RIVERS_GIFT));
        g.next_turn();
        assert_eq!(g.size(Loc::Hand(P0)), 7);
    }

    /// In a possessed turn the possessor gains the Flag Bearer and so takes the Flag: the possessed
    /// player's Clean-up draws five. One the possessed player trashes gives the Flag to them
    /// (Q-0203), and that Clean-up draws six.
    #[test]
    fn in_a_possessed_turn_the_gainer_or_the_trasher_takes_it() {
        let mut g = possessed(&["Flag Bearer"], &[id::SILVER, id::SILVER], &[id::COPPER; 12]);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.step(card(id::FLAG_BEARER));
        assert_eq!(holder(&g), Some(P0));
        g.next_turn();
        assert_eq!(g.size(Loc::Hand(P1)), 5);

        let mut g = possessed(&["Flag Bearer", "Remodel"], &[id::REMODEL, id::FLAG_BEARER], &[id::COPPER; 12]);
        g.give(P0, Artifact::Flag);
        g.play(id::REMODEL);
        g.step(card(id::SILVER));
        assert_eq!(holder(&g), Some(P1));
        g.next_turn();
        assert_eq!((g.turn().0, g.size(Loc::Hand(P1))), (P1, 6));
    }

    /// In the kingdom or not: a game without the card has no Flag, and one with it no more kinds.
    #[test]
    fn the_flag_is_no_kind_of_the_game() {
        let g = Game::new(&["Flag Bearer"]);
        assert!(g.s.slot_of(id::FLAG).is_none());
        assert!(Kingdom::from_names(&["Flag"], &[]).is_err());
    }

    /// One effect that has both players gain one, the player of the turn first: the Flag ends with
    /// the other (Q-0431), and the log shows it change hands twice.
    #[test]
    fn gained_by_both_in_turn_the_second_keeps_the_flag() {
        for order in [[P0, P1], [P1, P0]] {
            let mut g = buying(&[]);
            let mut watched = Watched { inner: g.rng, journal: Journal::default() };
            g.gain_in_turn(id::FLAG_BEARER, &order, &mut watched);
            assert_eq!(holder(&g), Some(order[1]));
            let log = watched.journal.seen_by(P0);
            let took = |player| Entry::Took { player, artifact: Artifact::Flag };
            let takes: Vec<&Entry> = log.iter().filter(|e| matches!(e, Entry::Took { .. })).collect();
            assert_eq!(takes, [&took(order[0]), &took(order[1])]);
        }
    }

    /// What the holder is stands in both players' observations; nothing else of the two games
    /// differs.
    #[test]
    fn each_player_sees_who_holds_the_flag() {
        let [mut a, b] = worlds(&["Flag Bearer"], id::GOLD, id::SILVER, |g, x, y| {
            g.arrange(P0, &[x], &[&[y][..], &[id::COPPER; 8]].concat(), &[], &[]);
        });
        for viewer in [P0, P1] {
            assert_eq!(a.s.observe(viewer) == b.s.observe(viewer), viewer == P1);
        }
        let nobody = a.s.observe(P1);
        for holder in [P0, P1] {
            a.give(holder, Artifact::Flag);
            for viewer in [P0, P1] {
                assert_eq!(a.s.observe(viewer).holder(Artifact::Flag), Some(holder));
            }
            assert!(a.s.observe(P1) != nobody, "{holder:?}");
        }
    }

    /// Played by a card that plays it, from hand or where it lies, or through the Way, it is never
    /// gained or trashed: nobody takes the Flag. A card under the Estate token gives the Estate its
    /// play and not its other abilities.
    #[test]
    fn however_it_is_played_it_gives_no_flag() {
        let plain = |other: &str| Kingdom::from_names(&["Flag Bearer", other], &[]).expect("runs");
        let reckless = Kingdom::from_names(&["Flag Bearer"], &["Reckless"])
            .and_then(|k| k.with_trait("Reckless", "Flag Bearer"))
            .expect("runs");
        let heir = Kingdom::from_names(&["Flag Bearer"], &["Inheritance"]).expect("runs");
        let mouse = Kingdom::from_names(&["Flag Bearer"], &["Way of the Mouse"])
            .and_then(|k| k.with_mouse("Village"))
            .expect("a card the Way takes");
        let ways: [(&str, Kingdom, CardId, Vec<CardId>, u16); 6] = [
            ("Reckless", reckless, id::FLAG_BEARER, vec![], 4),
            ("Royal Carriage", plain("Royal Carriage"), id::FLAG_BEARER, vec![id::ROYAL_CARRIAGE], 4),
            ("Band of Misfits", plain("Band of Misfits"), id::BAND_OF_MISFITS, vec![id::FLAG_BEARER], 2),
            ("Overlord", plain("Overlord"), id::OVERLORD, vec![id::FLAG_BEARER], 2),
            ("Inheritance", heir, id::ESTATE, vec![], 2),
            ("Way of the Mouse", mouse, id::FLAG_BEARER, vec![id::WAY_OF_THE_MOUSE], 0),
        ];
        for (name, kingdom, play, then, coins) in ways {
            let mut g = Game::of(kingdom, Rules::default(), 17);
            g.arrange(P0, &[play], &[id::COPPER; 12], &[], &[]);
            if name == "Inheritance" {
                g.set_heir(P0, id::FLAG_BEARER);
            }
            if name == "Royal Carriage" {
                g.to_mat(P0, id::ROYAL_CARRIAGE);
            }
            g.action_phase();
            assert!(g.legal().contains(&card(play)), "{name}: {:?} {:?}", g.asks(), g.legal());
            g.play(play);
            // With one card to choose the run loop has taken it.
            for c in then {
                if g.legal().contains(&card(c)) {
                    g.step(card(c));
                }
            }
            assert_eq!((g.coins(), holder(&g)), (coins, None), "{name}");
        }
        let k = Kingdom::from_names(&["Flag Bearer"], &["Way of the Mouse"]).expect("runs");
        assert!(k.with_mouse("Flag Bearer").is_err(), "four coins are more than the Way takes");
    }

    /// Trashed as an Estate under the token it gives nothing: the card set aside is not trashed.
    #[test]
    fn a_trashed_estate_with_it_under_the_token_gives_no_flag() {
        let k = Kingdom::from_names(&["Flag Bearer", "Chapel"], &["Inheritance"]).expect("runs");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::CHAPEL, id::ESTATE], &[id::COPPER; 12], &[], &[]);
        g.set_heir(P0, id::FLAG_BEARER);
        g.action_phase();
        let trashed = g.count(Loc::Trash, id::ESTATE);
        g.play(id::CHAPEL);
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Trash, id::ESTATE) - trashed, holder(&g)), (1, None));
    }
}
