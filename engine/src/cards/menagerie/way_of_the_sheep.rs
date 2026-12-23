//! A Way. Two coins in place of the played card's own instructions
//! (Menagerie rulebook 2025 p.3).

use crate::card::prelude::*;

pub(crate) struct WayOfTheSheep;

impl Behavior for WayOfTheSheep {
    const ID: CardId = id::WAY_OF_THE_SHEEP;
    const WAY: Option<PlayFn<Self>> = Some(way);
}

fn way(h: Hook<'_, WayOfTheSheep>, _me: Me) {
    h.plan().add_coins(2);
}

frames!(WayOfTheSheep => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const WAY: Choice = Choice::Card(id::WAY_OF_THE_SHEEP);

    /// A game with this Way alone; P0 holds `hand` over `top`, at the Action phase.
    fn game(piles: &[&str], hand: &[CardId], top: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::traits(piles, &["Way of the Sheep"], &[]);
        g.arrange(P0, hand, top, discard, &[]);
        g.action_phase();
        g
    }

    #[test]
    fn gives_two_coins_and_nothing_of_the_card() {
        let mut g = game(&["Smithy"], &[id::SMITHY], &[id::COPPER; 5], &[]);
        g.play(id::SMITHY);
        assert_eq!(g.legal(), vec![Choice::Stop, WAY]);
        g.step(WAY);
        assert_eq!((g.coins(), g.actions(), g.size(Loc::Hand(P0))), (2, 0, 0));
    }

    /// The Way of Band of Misfits' play, or else of the Supply card it plays.
    #[test]
    fn is_offered_again_to_the_supply_card_band_of_misfits_plays() {
        let mut g = game(&["Village", "Band of Misfits"], &[id::BAND_OF_MISFITS], &[id::COPPER; 5], &[]);
        g.play(id::BAND_OF_MISFITS);
        g.step(Choice::Stop);
        g.step(WAY);
        assert_eq!((g.coins(), g.actions(), g.size(Loc::Hand(P0))), (2, 0, 0));
    }
}

/// Every plain Way that leaves the played card where it is, under each card or rule that plays
/// another: the Smithy, or the Estate, gives what the Way gives and none of its own, each time it
/// is played. Way of the Horse and Way of the Butterfly move the card, and have their own tests.
#[cfg(test)]
mod every_way {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const WAYS: [CardId; 11] = [
        id::WAY_OF_THE_OTTER,
        id::WAY_OF_THE_PIG,
        id::WAY_OF_THE_MONKEY,
        id::WAY_OF_THE_MULE,
        id::WAY_OF_THE_GOAT,
        id::WAY_OF_THE_MOLE,
        id::WAY_OF_THE_OWL,
        id::WAY_OF_THE_OX,
        id::WAY_OF_THE_SHEEP,
        id::WAY_OF_THE_SQUIRREL,
        id::WAY_OF_THE_RAT,
    ];
    const HAND: [CardId; 3] = [id::COPPER, id::COPPER, id::ESTATE];

    fn game(piles: &[&str], landscapes: &[&str]) -> Game {
        let k = Kingdom::from_names(piles, landscapes).expect("a kingdom");
        Game::of(k, Rules::default(), 17)
    }

    fn way_choice(g: &Game) -> bool {
        matches!(g.asks(), Some((_, Asker::Turn(Phase::Action), 2)))
    }

    /// Answers the Way choice with `way`, then what the Way itself asks.
    fn by_way(g: &mut Game, way: CardId) {
        assert!(way_choice(g), "{}: {:?}", way.name(), g.asks());
        g.step(card(way));
        while g.asks().is_some_and(|a| a.1 == Asker::Card(way)) {
            g.step(if way == id::WAY_OF_THE_RAT { card(id::COPPER) } else { g.legal()[0] });
        }
    }

    /// Holding `HAND` with no Action and no coin left and one Buy, `p` used `way` `times` times: what it has
    /// now, and at its next hand for the Squirrel. `gains`: whose discard pile the Rat's copies
    /// of `of` reach.
    fn gave(mut g: Game, way: CardId, times: u8, p: Player, gains: Player, of: CardId) {
        let (mut actions, mut coins, mut buys, mut hand) = (0, 0, 1, 3);
        match way {
            id::WAY_OF_THE_OTTER => hand = 3 + 2 * u16::from(times),
            id::WAY_OF_THE_PIG => (actions, hand) = (times, 3 + u16::from(times)),
            id::WAY_OF_THE_MONKEY => (coins, buys) = (u16::from(times), 1 + times),
            id::WAY_OF_THE_MULE => (actions, coins) = (times, u16::from(times)),
            id::WAY_OF_THE_GOAT => hand = 3 - u16::from(times),
            id::WAY_OF_THE_MOLE => actions = times,
            id::WAY_OF_THE_OWL => hand = 6,
            id::WAY_OF_THE_OX => actions = 2 * times,
            id::WAY_OF_THE_SHEEP => coins = 2 * u16::from(times),
            id::WAY_OF_THE_RAT => {
                hand = 3 - u16::from(times);
                assert_eq!(g.count(Loc::Discard(gains), of), times, "the copies gained");
            }
            _ => {}
        }
        let name = way.name();
        let has = (g.actions(), g.coins(), g.buys(), g.size(Loc::Hand(p)));
        assert_eq!(has, (actions, coins, buys, hand), "{name}");
        if way == id::WAY_OF_THE_SQUIRREL {
            g.next_turn();
            assert_eq!(g.size(Loc::Hand(p)), 5 + 2 * u16::from(times), "{name}");
        }
    }

    fn holding(mut g: Game, first: CardId) -> Game {
        let hand = [&[first][..], &HAND].concat();
        g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g
    }

    #[test]
    fn royal_carriage_s_replay_asks_the_way_again() {
        for way in WAYS {
            let mut g = holding(game(&["Smithy", "Royal Carriage"], &[way.name()]), id::SMITHY);
            g.to_mat(P0, id::ROYAL_CARRIAGE);
            g.play(id::SMITHY);
            by_way(&mut g, way);
            g.step(card(id::ROYAL_CARRIAGE));
            by_way(&mut g, way);
            assert_eq!(g.played(id::SMITHY), 2);
            gave(g, way, 2, P0, P0, id::SMITHY);
        }
    }

    #[test]
    fn a_supply_card_overlord_plays_may_use_the_way() {
        for way in WAYS {
            let mut g = holding(game(&["Smithy", "Overlord"], &[way.name()]), id::OVERLORD);
            g.play(id::OVERLORD);
            g.step(Choice::Stop);
            by_way(&mut g, way);
            assert_eq!(g.count(Loc::InPlay(P0), id::OVERLORD), 1);
            gave(g, way, 1, P0, P0, id::SMITHY);
        }
    }

    /// Way of the Rat is refused with Inheritance (Q-0128). Without the Way, the card under the
    /// token is played, and its play is offered none.
    #[test]
    fn an_inherited_estate_may_use_the_way() {
        for way in WAYS.into_iter().filter(|&w| w != id::WAY_OF_THE_RAT) {
            let mut g = game(&["Smithy"], &[way.name(), "Inheritance"]);
            g.arrange(P0, &[id::GOLD, id::GOLD, id::COPPER], &[id::COPPER; 5], &[], &[]);
            g.action_phase();
            g.until(P0, Phase::Treasure);
            g.step(Choice::Mode(0));
            g.until(P0, Phase::Buy);
            g.step(card(id::INHERITANCE));
            while g.turn().0 != P0 || g.turn().2 == 1 {
                g.next_turn();
            }
            let g = holding(g, id::ESTATE);
            let (mut by, mut own) = (g, g);
            by.play(id::ESTATE);
            by_way(&mut by, way);
            gave(by, way, 1, P0, P0, id::ESTATE);
            own.play(id::ESTATE);
            own.step(Choice::Stop);
            assert!(!way_choice(&own), "the card under the token is offered no Way");
            assert_eq!(own.size(Loc::Hand(P0)), 6);
        }
    }

    /// The Horse stays in play and in no pile, the Barge waits for no turn and Scrap trashes
    /// nothing: all are discarded in that turn. A Horse is not in the Supply, so the Rat gains none
    /// (Q-0129).
    #[test]
    fn a_menagerie_card_that_moves_itself_or_waits_may_use_the_way() {
        for way in WAYS {
            for of in [id::HORSE, id::BARGE, id::SCRAP] {
                for times in [1, 2] {
                    let mut g = game(&["Scrap", "Barge", "Throne Room"], &[way.name()]);
                    let first = if times == 2 { id::THRONE_ROOM } else { of };
                    let mut hand = [&[first][..], &HAND].concat();
                    if times == 2 {
                        hand.push(of);
                    }
                    g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[]);
                    g.action_phase();
                    let (horses, trashed) = (g.count(Loc::Supply, id::HORSE), g.size(Loc::Trash));
                    g.play(first);
                    if times == 2 {
                        // Throne Room's own play uses no Way.
                        g.step(Choice::Stop);
                        g.step(card(of));
                    }
                    for _ in 0..times {
                        by_way(&mut g, way);
                    }
                    let name = format!("{} on {} {times} times", way.name(), of.name());
                    let stayed = (g.count(Loc::InPlay(P0), of), g.count(Loc::Supply, id::HORSE), g.size(Loc::Trash));
                    let by_goat = if way == id::WAY_OF_THE_GOAT { u16::from(times) } else { 0 };
                    assert_eq!(stayed, (1, horses, trashed + by_goat), "{name}");
                    assert_eq!(g.played(of), times, "{name}");
                    let mut later = g;
                    later.next_turn();
                    let left = later.count(Loc::InPlay(P0), of) + later.count(Loc::InPlay(P0), id::THRONE_ROOM);
                    assert_eq!(left, 0, "{name}");
                    let gains = if of == id::HORSE { 0 } else { times };
                    if way == id::WAY_OF_THE_RAT {
                        assert_eq!(g.count(Loc::Discard(P0), of), gains, "{name}");
                        assert_eq!(g.size(Loc::Hand(P0)), 3 - u16::from(times), "{name}");
                    } else {
                        gave(g, way, times, P0, P0, of);
                    }
                }
            }
        }
    }

    /// The possessed player has the effect; a card the Rat gains goes to the possessor
    /// (Dominion-Alchemy-Rules p.5).
    #[test]
    fn a_possessed_player_may_use_the_way() {
        for way in WAYS {
            let mut g = game(&["Smithy", "Possession"], &[way.name()]);
            g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 12], &[], &[]);
            g.arrange(P1, &[id::SMITHY, id::COPPER, id::COPPER, id::ESTATE], &[id::COPPER; 12], &[], &[]);
            g.action_phase();
            g.play(id::POSSESSION);
            g.step(Choice::Stop);
            g.next_turn();
            assert_eq!(g.turn(), (P1, TurnKind::Possessed, 2));
            g.play(id::SMITHY);
            by_way(&mut g, way);
            gave(g, way, 1, P1, P0, id::SMITHY);
        }
    }
}
