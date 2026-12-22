//! A Trait. Cards from its pile cost one coin less for the whole game, wherever they are, never
//! below zero; other cost parts are unchanged, and setup reads the printed cost (DomPlunder p.7).

use crate::card::prelude::*;

pub(crate) struct Cheap;

impl Behavior for Cheap {
    const ID: CardId = id::CHEAP;
    const TRAIT: Option<TraitRule> = Some(TraitRule { follow: 1, cheaper: 1, return_from_play: false });
}

frames!(Cheap => enum Frame {});

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::{Kingdom, SetupError};

    fn coins(g: &Game, c: CardId) -> u8 {
        g.s.cost_of(g.slot(c)).coins
    }

    /// DomPlunder p.7: one coin less for the cards of the pile and no others, also when the pile
    /// is empty; a cost of 0 stays 0, and Debt and Potion parts stay as printed.
    #[test]
    fn the_cards_of_the_pile_cost_one_less_and_never_below_zero() {
        let mut g = Game::traits(&["Smithy", "Village"], &[], &[("Cheap", "Smithy")]);
        assert_eq!((coins(&g, id::SMITHY), coins(&g, id::VILLAGE)), (3, 3));
        g.drain(id::SMITHY, 10);
        assert_eq!((g.count(Loc::Supply, id::SMITHY), coins(&g, id::SMITHY)), (0, 3));

        let g = Game::traits(&["Overlord"], &[], &[("Cheap", "Overlord")]);
        let cost = g.s.cost_of(g.slot(id::OVERLORD));
        assert_eq!((cost.coins, cost.debt), (0, 8));
        let g = Game::traits(&["Possession"], &[], &[("Cheap", "Possession")]);
        let cost = g.s.cost_of(g.slot(id::POSSESSION));
        assert_eq!((cost.coins, cost.potion), (5, true));

        // No Action or Treasure kingdom pile the engine runs costs 0 coins and nothing else, so
        // the Trait is put on Copper past setup's checks.
        let mut g = Game::traits(&["Smithy"], &[], &[("Cheap", "Smithy")]);
        let copper = g.slot(id::COPPER);
        g.s.move_trait(0, copper);
        assert_eq!((coins(&g, id::COPPER), coins(&g, id::SMITHY)), (0, 4));
    }

    /// The buy pays the lower cost.
    #[test]
    fn a_buy_pays_the_lower_cost() {
        let mut g = Game::traits(&["Smithy", "Village"], &[], &[("Cheap", "Smithy")]);
        g.arrange(P0, &[id::COPPER; 3], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        g.step(card(id::SMITHY));
        assert_eq!((g.coins(), g.count(Loc::Discard(P0), id::SMITHY)), (0, 1));
    }

    /// The cost limits read the lower cost: Workshop's (up to 4), Band of Misfits' (less than
    /// itself, so its own Trait lowers the limit) and Overlord's (up to 5).
    #[test]
    fn the_cost_limits_of_other_cards_read_the_lower_cost() {
        let piles = ["Workshop", "Band of Misfits", "Overlord", "Laboratory", "Artisan", "Smithy", "Village"];
        let offered = |on: &[(&str, &str)], by: CardId, c: CardId| {
            let mut g = Game::traits(&piles, &[], on);
            g.arrange(P0, &[by], &[id::COPPER; 5], &[], &[]);
            g.action_phase();
            g.play(by);
            assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(by)));
            g.legal().contains(&card(c))
        };
        for (by, pile, c) in [
            (id::WORKSHOP, "Laboratory", id::LABORATORY),
            (id::BAND_OF_MISFITS, "Laboratory", id::LABORATORY),
            (id::OVERLORD, "Artisan", id::ARTISAN),
        ] {
            assert!(!offered(&[], by, c), "{} without the Trait", by.name());
            assert!(offered(&[("Cheap", pile)], by, c), "{} with it", by.name());
        }
        assert!(offered(&[], id::BAND_OF_MISFITS, id::SMITHY));
        let own = [("Cheap", "Band of Misfits")];
        assert!(!offered(&own, id::BAND_OF_MISFITS, id::SMITHY), "4 is not less than 4");
        assert!(offered(&own, id::BAND_OF_MISFITS, id::VILLAGE));
    }

    /// Setup accepts a Trait only on an Action or Treasure pile of the kingdom, one a pile, with
    /// a pile named for each (DomPlunder p.3, p.4).
    #[test]
    fn setup_refuses_a_pile_the_trait_cannot_take() {
        let on = |ts: &[(&str, &str)]| {
            let k = Kingdom::from_names(&["Smithy", "Village", "Gardens"], &[]).expect("runs");
            ts.iter().try_fold(k, |k, (t, pile)| k.with_trait(t, pile))
        };
        let why = |r: Result<Kingdom, SetupError>| match r {
            Err(SetupError::Trait { why, .. }) => why,
            other => panic!("{other:?}"),
        };
        assert_eq!(why(on(&[("Cheap", "Market")])), "not a pile of this kingdom");
        assert_eq!(why(on(&[("Cheap", "Silver")])), "not a pile of this kingdom");
        assert_eq!(why(on(&[("Cheap", "Gardens")])), "not an Action or Treasure pile");
        assert_eq!(why(on(&[("Cheap", "Smithy"), ("Reckless", "Smithy")])), "has a Trait already");
        assert_eq!(on(&[("Cheap", "Smithy"), ("Cheap", "Village")]).err(), Some(SetupError::Duplicate(id::CHEAP)));
        assert!(on(&[("Cheap", "Smithy"), ("Reckless", "Village")]).is_ok());
        let alone = Kingdom::from_names(&["Smithy"], &["Cheap"]).expect("a pile can follow");
        let started = alone.start(Rules::default(), &mut crate::chance::Rng::new(1));
        assert_eq!(started.err(), Some(SetupError::Trait { card: id::CHEAP, why: "no pile is named for it" }));
        let way = Kingdom::from_names(&["Smithy", "Village"], &["Way of the Mouse"]).expect("runs");
        assert_eq!(why(way.with_trait("Way of the Mouse", "Smithy")), "not a Trait");
    }
}
