//! A Way. At setup a kingdom Action left out of this game's kingdom, priced at two or three
//! coins, is put aside. Choosing this Way in place of a played card's own instructions plays the card put
//! aside, which does not move and cannot move itself (Dominion-Menagerie-Rules p.14).

use crate::card::prelude::*;

pub(crate) struct WayOfTheMouse;

impl Behavior for WayOfTheMouse {
    const ID: CardId = id::WAY_OF_THE_MOUSE;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

/// Its hooks play a card.
impl PlaysCards for WayOfTheMouse {}

fn way(h: Hook<'_, WayOfTheMouse>, me: Me) {
    let card = h.state().mouse_card().expect("setup sets Way of the Mouse's card aside");
    h.plan().play_aside(me, card);
}

frames!(WayOfTheMouse => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::{Kingdom, SetupError};

    const WAY: Choice = Choice::Card(id::WAY_OF_THE_MOUSE);

    /// `mouse` set aside for the Way; P0 holds `hand` over `top`, at the Action phase.
    fn game(piles: &[&str], mouse: &str, hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = Game::mouse(piles, mouse, Rules::default(), 17);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g
    }

    fn way_choice(g: &Game) -> bool {
        matches!(g.asks(), Some((_, Asker::Turn(Phase::Action), 2)))
    }

    /// Setup refuses a Mouse card in the kingdom, of another cost, a Duration, not an Action,
    /// one the engine does not run, a card without the Way, and the Way without a card; it
    /// accepts a Kingdom Action of 2 or 3 coins out of the kingdom (Dominion-Menagerie-Rules
    /// p.14, the February 2025 errata).
    #[test]
    fn setup_refuses_a_mouse_card_the_way_cannot_take() {
        let way =
            |piles: &[&str], m: &str| Kingdom::from_names(piles, &["Way of the Mouse"]).and_then(|k| k.with_mouse(m));
        let why = |r: Result<Kingdom, SetupError>| match r {
            Err(SetupError::Mouse { why, .. }) => why,
            other => panic!("{other:?}"),
        };
        assert_eq!(why(way(&["Village", "Smithy"], "Village")), "in the kingdom");
        assert_eq!(why(way(&["Smithy"], "Smithy")), "in the kingdom");
        assert_eq!(why(way(&["Village"], "Smithy")), "does not cost 2 or 3 coins");
        assert_eq!(why(way(&["Village"], "Caravan")), "does not cost 2 or 3 coins");
        assert_eq!(why(way(&["Village"], "Gardens")), "not a Kingdom Action card");
        assert_eq!(why(way(&["Village"], "Copper")), "not a Kingdom Action card");
        // No Duration of 2 or 3 coins runs yet: Lighthouse has no card file, refused first.
        assert_eq!(way(&["Village"], "Lighthouse").err(), Some(SetupError::NotImplemented(id::LIGHTHOUSE)));
        let k = Kingdom::from_names(&["Village"], &["Way of the Mouse"]).expect("a kingdom");
        assert_eq!(k.mouse_refusal(id::LIGHTHOUSE), Some("a Duration card"));
        let alone = Kingdom::from_names(&["Smithy"], &[]).and_then(|k| k.with_mouse("Village"));
        assert_eq!(why(alone), "named without the Way");
        let none = Kingdom::from_names(&["Smithy"], &["Way of the Mouse"]).expect("the Way alone is a kingdom");
        let started = none.start(Rules::default(), &mut crate::chance::Rng::new(1));
        assert_eq!(started.err(), Some(SetupError::Mouse { card: None, why: "the Way has no card named" }));
        for m in ["Cellar", "Chapel", "Moat", "Harbinger", "Merchant", "Vassal", "Village", "Workshop", "Ratcatcher"] {
            assert!(way(&["Smithy"], m).is_ok(), "{m}");
        }
    }

    /// The Way choice: the card's own instructions (Stop) or the Way, by its card number; never
    /// answered by the rules alone; asked for an Action and not for a Treasure; and not for the
    /// play of the set-aside card (Q-0019).
    #[test]
    fn each_action_play_asks_the_way_and_the_set_aside_card_s_play_does_not() {
        let mut g = Game::mouse(&["Smithy"], "Village", Rules { auto_single: true }, 17);
        g.arrange(P0, &[id::SMITHY, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::SMITHY);
        assert!(way_choice(&g));
        assert_eq!(g.legal(), vec![Choice::Stop, WAY]);
        g.step(WAY);
        // The set-aside play shows in the counts: two Actions left and one Copper drawn, and
        // the next decision is the Treasure phase, not another Way choice.
        assert_eq!((g.actions(), g.count(Loc::Hand(P0), id::COPPER)), (2, 5));
        assert_eq!(g.played(id::VILLAGE), 1);
        assert_eq!(g.played(id::SMITHY), 1);
        assert_eq!(g.count(Loc::InPlay(P0), id::SMITHY), 1, "the card that used the Way is in play");
        assert!(matches!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 0))), "{:?}", g.asks());
        assert_eq!(g.set_aside_for_game(id::VILLAGE), 1, "the Village stays set aside");
    }

    /// A Caravan played by the Way follows none of its instructions: nothing waits for the next
    /// turn, and it is discarded at Clean-up (Dominion-Menagerie-Rules p.3).
    #[test]
    fn a_duration_played_only_by_the_way_is_discarded_at_clean_up() {
        let mut g = game(
            &["Caravan"],
            "Village",
            &[id::CARAVAN, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
            &[id::COPPER; 12],
        );
        g.play(id::CARAVAN);
        g.step(WAY);
        g.next_turn();
        g.next_turn();
        assert_eq!(g.count(Loc::InPlay(P0), id::CARAVAN), 0);
    }

    /// Throne Room plays a Caravan twice, once by the Way and once by its instructions: one play
    /// followed them, so both stay, and the next turn draws one card, not two.
    #[test]
    fn throne_room_on_a_caravan_with_one_play_each_way_stays() {
        for first_way in [true, false] {
            let hand = [id::THRONE_ROOM, id::CARAVAN, id::COPPER, id::COPPER, id::COPPER];
            let mut g = game(&["Throne Room", "Caravan"], "Village", &hand, &[id::COPPER; 12]);
            g.play(id::THRONE_ROOM);
            g.step(Choice::Stop);
            g.play(id::CARAVAN);
            assert!(way_choice(&g), "the first play asks");
            g.step(if first_way { WAY } else { Choice::Stop });
            assert!(way_choice(&g), "the second play asks again");
            g.step(if first_way { Choice::Stop } else { WAY });
            g.next_turn();
            assert_eq!([id::THRONE_ROOM, id::CARAVAN].map(|c| g.count(Loc::InPlay(P0), c)), [1, 1], "{first_way}");
            assert_eq!(g.pending(), 1, "{first_way}: one Caravan draw waits");
        }
    }

    /// The set-aside Ratcatcher cannot move itself to the Tavern mat; the card that used the Way
    /// stays in play (Dominion-Menagerie-Rules p.14).
    #[test]
    fn a_set_aside_ratcatcher_does_not_go_to_the_mat() {
        let mut g = game(
            &["Smithy"],
            "Ratcatcher",
            &[id::SMITHY, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
            &[id::COPPER; 5],
        );
        g.play(id::SMITHY);
        g.step(WAY);
        assert_eq!(g.count(Loc::Tavern(P0), id::RATCATCHER), 0);
        assert_eq!(g.set_aside_for_game(id::RATCATCHER), 1);
        assert_eq!(g.count(Loc::InPlay(P0), id::SMITHY), 1);
    }

    /// A Ratcatcher from the hand played by the Way follows none of its instructions: it stays
    /// in play, and its `ActionResolved` window offers a Royal Carriage on the mat, whose replay
    /// asks the Way again.
    #[test]
    fn royal_carriage_replays_a_ratcatcher_that_used_the_way() {
        let mut g = game(
            &["Ratcatcher", "Royal Carriage"],
            "Village",
            &[id::RATCATCHER, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
            &[id::COPPER; 12],
        );
        g.set_actions(1);
        let mut h = g;
        h.to_mat(P0, id::ROYAL_CARRIAGE);
        h.play(id::RATCATCHER);
        h.step(WAY);
        assert_eq!(h.count(Loc::InPlay(P0), id::RATCATCHER), 1);
        assert!(h.legal().contains(&card(id::ROYAL_CARRIAGE)), "{:?}", h.asks());
        h.step(card(id::ROYAL_CARRIAGE));
        assert!(way_choice(&h), "the replay asks the Way");
        h.step(Choice::Stop);
        assert_eq!(h.count(Loc::Tavern(P0), id::RATCATCHER), 1, "the replay followed its instructions");
        assert_eq!(h.played(id::RATCATCHER), 2);
        assert_eq!(h.played(id::VILLAGE), 1);
    }

    /// A replay that moves its card to the mat (the Ratcatcher following its instructions)
    /// closes the window it was called in: a second Carriage on the mat is not offered for a
    /// card no longer in play (Dominion-Adventures-Rules p.14).
    #[test]
    fn a_replay_that_moves_the_card_to_the_mat_closes_its_window() {
        let mut g = game(
            &["Ratcatcher", "Royal Carriage"],
            "Village",
            &[id::RATCATCHER, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
            &[id::COPPER; 12],
        );
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::RATCATCHER);
        g.step(WAY);
        g.step(card(id::ROYAL_CARRIAGE));
        g.step(Choice::Stop);
        assert_eq!(g.count(Loc::Tavern(P0), id::RATCATCHER), 1);
        assert_eq!(g.count(Loc::Tavern(P0), id::ROYAL_CARRIAGE), 1, "the second Carriage stays on the mat");
        assert!(!g.legal().contains(&card(id::ROYAL_CARRIAGE)), "{:?}", g.asks());
    }

    /// Band of Misfits plays a Supply card where it lies; that play may use the Way too
    /// (Dominion-Menagerie-Rules p.3): then the Supply card's instructions do nothing and the
    /// set-aside card is played.
    #[test]
    fn a_supply_card_band_of_misfits_plays_can_use_the_way() {
        for by in [id::BAND_OF_MISFITS, id::OVERLORD] {
            let hand = [by, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
            let mut g = game(&[by.name(), "Smithy"], "Village", &hand, &[id::COPPER; 12]);
            g.play(by);
            g.step(Choice::Stop);
            // The only Supply card it can play is the Smithy: the rules pick it.
            assert!(way_choice(&g), "{by:?}: the Smithy's play asks");
            g.step(WAY);
            assert_eq!(
                (g.actions(), g.count(Loc::Hand(P0), id::COPPER)),
                (2, 5),
                "{by:?}: the Village, not the Smithy"
            );
            assert_eq!(g.played(id::SMITHY), 1, "{by:?}");
            assert_eq!(g.played(id::VILLAGE), 1, "{by:?}");
        }
    }

    /// The set-aside Moat reacts to nothing: P1's Militia finds no Moat to reveal.
    #[test]
    fn a_set_aside_moat_does_not_react() {
        let mut g = Game::mouse(&["Militia"], "Moat", Rules::default(), 17);
        g.arrange(P0, &[id::MILITIA, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[id::COPPER; 5], &[], &[], &[]);
        g.action_phase();
        g.play(id::MILITIA);
        assert!(way_choice(&g), "no reaction window before the Way choice");
        g.step(Choice::Stop);
        assert_eq!(g.size(Loc::Hand(P1)), 3, "P1 discarded down to three");
    }

    /// In a possessed turn the possessor answers the Way choice of the possessed player's play.
    #[test]
    fn in_a_possessed_turn_the_possessor_chooses_the_way() {
        let mut g = Game::mouse(&["Possession", "Smithy"], "Village", Rules::default(), 17);
        g.arrange(P0, &[id::POSSESSION, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, &[id::SMITHY, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.step(Choice::Stop);
        g.next_turn();
        assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
        g.play(id::SMITHY);
        let d = g.s.decision().expect("the Way choice");
        assert_eq!((d.subject, d.actor, d.kind.step), (P1, P0, 2));
        g.step(WAY);
        assert_eq!(g.actions(), 2);
    }

    /// The set-aside Vassal plays an Action it turns up; that play asks the Way, the Vassal's
    /// own play does not, and nothing keeps the card it played.
    #[test]
    fn a_set_aside_vassal_plays_a_card_that_can_use_the_way() {
        let mut g = game(
            &["Smithy", "Festival"],
            "Vassal",
            &[id::SMITHY, id::COPPER, id::COPPER, id::COPPER, id::COPPER],
            &[id::FESTIVAL, id::COPPER, id::COPPER],
        );
        g.play(id::SMITHY);
        g.step(WAY);
        g.step(card(id::FESTIVAL));
        assert!(way_choice(&g), "the Festival's play asks");
        g.step(WAY);
        assert_eq!(g.played(id::VASSAL), 2);
        assert_eq!(g.played(id::FESTIVAL), 1);
        assert_eq!(g.count(Loc::InPlay(P0), id::FESTIVAL), 1);
    }

    /// The set-aside Merchant's later effect works for its player: the turn's first Silver is
    /// worth one coin more.
    #[test]
    fn a_set_aside_merchant_adds_a_coin_to_the_first_silver() {
        let mut g = game(
            &["Smithy"],
            "Merchant",
            &[id::SMITHY, id::SILVER, id::COPPER, id::COPPER, id::COPPER],
            &[id::COPPER; 5],
        );
        g.play(id::SMITHY);
        g.step(WAY);
        g.play(id::SILVER);
        assert_eq!(g.coins(), 3);
    }
}
