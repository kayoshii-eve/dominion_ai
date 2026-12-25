//! An Event a player can buy once per game. The player must pick a Supply Action card that is
//! not a Command or a Duration, costing at most 4 coins and no Potion or Debt; it is set aside
//! for the game under the player's Estate token. From then on, during that player's turns,
//! every Estate is an Action and Command card whose play plays that card (`Estate`,
//! `State::types_of`). Buying it gains nothing (`docs/rules/cards/adventures.md`, Inheritance).

use crate::card::prelude::*;

pub(crate) struct Inheritance;

impl Behavior for Inheritance {
    const ID: CardId = id::INHERITANCE;
    const BUY: Option<BuyFn<Self>> = Some(buy);
    const ONCE_PER_GAME: bool = true;
}

/// The purchase is marked first: with no card that qualifies the ask ends unanswered, and the
/// player still cannot buy it again and has Estates that are Actions on their turns.
fn buy(h: Hook<'_, Inheritance>, buyer: Player) {
    let mut p = h.plan();
    p.inherit(buyer, None);
    p.ask(Choose { buyer });
}

/// Types and cost as the Supply card has them now (G6): during the buyer's turn the Estates
/// are Commands, so the Estate pile never qualifies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Choose {
    buyer: Player,
}

impl Decide<Inheritance> for Choose {
    type Answer = Slot;

    fn subject(&self) -> Player {
        self.buyer
    }

    fn among(&self, _s: &State) -> Among {
        Among::supply()
    }

    fn allows(&self, s: &State, card: Slot) -> bool {
        let t = s.types_of(card);
        let cost = s.cost_of(card);
        let plain = !cost.potion && cost.debt == 0;
        t.has(Types::ACTION)
            && !t.has(Types::COMMAND)
            && !t.has(Types::DURATION)
            && plain
            && cost.coins <= 4
            && s.in_supply(card)
    }

    fn resume(self, h: Hook<'_, Inheritance>, card: Slot) {
        h.plan().inherit(self.buyer, Some(card));
    }
}

frames!(Inheritance => enum Frame {
    ask Choose(Choose),
});
holds!(Choose { buyer });

#[cfg(test)]
mod tests {
    use crate::ids::Types;
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;
    use crate::state::Heir;

    const EVENT: Choice = Choice::Card(id::INHERITANCE);

    fn game(piles: &[&str], landscapes: &[&str]) -> Game {
        Game::of(Kingdom::from_names(piles, landscapes).expect("a kingdom"), Rules::default(), 17)
    }

    /// The first turn of `p` from the turn in progress on.
    fn to_turn(g: &mut Game, p: Player) {
        for _ in 0..4 {
            if g.turn().0 == p {
                return;
            }
            g.next_turn();
        }
        panic!("no turn of {p:?}");
    }

    /// `p` at its Buy decision, with `hand` played as Treasures.
    fn to_buy(g: &mut Game, p: Player, hand: &[CardId]) {
        to_turn(g, p);
        g.arrange(p, hand, &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.until(p, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(p, Phase::Buy);
    }

    /// Seven coins: two Golds and a Copper.
    const SEVEN: [CardId; 5] = [id::GOLD, id::GOLD, id::COPPER, id::ESTATE, id::ESTATE];

    /// `p` buys Inheritance in its next turn and sets `heir` aside, or nothing when none
    /// qualifies.
    fn buy(g: &mut Game, p: Player, heir: Option<CardId>) {
        to_buy(g, p, &SEVEN);
        g.step(EVENT);
        if g.asks().is_some_and(|a| a.1 == Asker::Card(id::INHERITANCE)) {
            g.step(card(heir.expect("a card qualifies")));
        }
        assert_eq!(g.s.inherited(p), Heir::Bought(heir.map(|c| g.slot(c))));
    }

    /// `p`'s next turn at its Action decision, with `hand` over `top`.
    fn turn(g: &mut Game, p: Player, hand: &[CardId], top: &[CardId]) {
        g.next_turn();
        to_turn(g, p);
        g.arrange(p, hand, top, &[], &[]);
        g.action_phase();
    }

    /// P0 bought Inheritance with `heir` set aside in turn 1; turn 3 is P0's, at its Action
    /// decision with `hand` over `top`.
    fn heir(piles: &[&str], heir: &str, hand: &[CardId], top: &[CardId]) -> Game {
        let mut g = game(piles, &["Inheritance"]);
        buy(&mut g, P0, CardId::by_name(heir));
        turn(&mut g, P0, hand, top);
        g
    }

    /// Buying uses a Buy and 7 coins; nothing is gained: the card leaves the Supply to be set
    /// aside under P0's token, not to the discard pile, and counts as P0's card.
    #[test]
    fn buying_uses_a_buy_and_seven_coins_and_gains_nothing() {
        let mut g = game(&["Village", "Market"], &["Inheritance"]);
        g.arrange(P0, &[id::MARKET, id::GOLD, id::GOLD, id::COPPER, id::COPPER], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::MARKET);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.until(P0, Phase::Buy);
        let (discard, cards) = (g.size(Loc::Discard(P0)), g.s.owned(P0));
        assert!(g.legal().contains(&EVENT));
        g.step(EVENT);
        let village = g.slot(id::VILLAGE);
        assert_eq!(g.s.inherited(P0), Heir::Bought(Some(village)));
        assert_eq!((g.coins(), g.buys()), (3, 1), "ten coins and two Buys before");
        assert_eq!(g.count(Loc::Supply, id::VILLAGE), 9);
        assert_eq!(g.size(Loc::Discard(P0)), discard, "nothing gained");
        assert_eq!(g.s.owned(P0), cards + 1, "the set-aside card is P0's");
        assert_eq!(g.s.inherited(P1), Heir::NotBought);
    }

    /// Offered only with a Buy, 7 coins and no Debt, once per game per player.
    #[test]
    fn the_event_is_offered_only_when_it_can_be_bought() {
        let mut g = game(&["Village"], &["Inheritance"]);
        to_buy(&mut g, P0, &[id::GOLD, id::GOLD, id::ESTATE, id::ESTATE, id::ESTATE]);
        assert!(!g.legal().contains(&EVENT), "six coins");
        let mut g = game(&["Village"], &["Inheritance"]);
        to_buy(&mut g, P0, &SEVEN);
        g.set_debt(P0, 1);
        assert!(!g.legal().contains(&EVENT), "Debt outstanding");
        g.set_debt(P0, 0);
        assert!(g.legal().contains(&EVENT));
        let mut g = game(&["Village"], &["Inheritance"]);
        buy(&mut g, P0, Some(id::VILLAGE));
        g.next_turn();
        to_buy(&mut g, P0, &[id::GOLD, id::GOLD, id::GOLD, id::COPPER, id::COPPER]);
        assert!(!g.legal().contains(&EVENT), "bought already");
        to_buy(&mut g, P1, &SEVEN);
        assert!(g.legal().contains(&EVENT), "the other player has not");
    }

    /// The cards that qualify: Supply Actions of at most 4 coins that are not Commands or
    /// Durations, Victory Actions included. With none, the purchase sets nothing aside, and the
    /// buyer's Estates are still Actions on the buyer's turns, whose play does nothing.
    #[test]
    fn with_no_card_that_qualifies_estates_are_actions_that_play_nothing() {
        let mut g = game(&["Market", "Band of Misfits", "Caravan", "Gardens"], &["Inheritance"]);
        buy(&mut g, P0, None);
        turn(&mut g, P0, &[id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 5]);
        assert!(g.legal().contains(&card(id::ESTATE)));
        g.play(id::ESTATE);
        assert_eq!((g.actions(), g.played(id::ESTATE)), (0, 1));
        assert_eq!(g.count(Loc::InPlay(P0), id::ESTATE), 1);
        let mut g = game(&["Throne Room", "Caravan", "Village"], &["Inheritance"]);
        to_buy(&mut g, P0, &SEVEN);
        g.step(EVENT);
        let mut picks: Vec<Choice> = g.legal();
        picks.sort_by_key(|c| c.index());
        let mut want = vec![card(id::THRONE_ROOM), card(id::VILLAGE)];
        want.sort_by_key(|c| c.index());
        assert_eq!(picks, want, "no Caravan, Estate or Copper");
    }

    /// Estates are Actions and Commands in every zone during the buyer's turns only: not in the
    /// other player's turn, whoever owns them.
    #[test]
    fn estates_are_actions_only_in_the_buyer_s_turns() {
        let mut g = game(&["Village"], &["Inheritance"]);
        buy(&mut g, P0, Some(id::VILLAGE));
        let estate = g.slot(id::ESTATE);
        turn(&mut g, P1, &[id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 5]);
        assert_eq!(g.s.types_of(estate), Types::VICTORY);
        assert!(!g.legal().contains(&card(id::ESTATE)), "P1 has not bought it");
        turn(&mut g, P0, &[id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 5]);
        assert_eq!(g.s.types_of(estate), Types::VICTORY.with(Types::ACTION).with(Types::COMMAND));
        assert!(g.legal().contains(&card(id::ESTATE)));
    }

    /// Playing an Estate uses an Action and plays the set-aside card, which stays set aside;
    /// the Estate stays in play. Each counts as a play.
    #[test]
    fn an_estate_plays_the_set_aside_card_which_stays() {
        let mut g = heir(
            &["Village"],
            "Village",
            &[id::ESTATE, id::ESTATE, id::COPPER, id::COPPER, id::COPPER],
            &[id::COPPER; 5],
        );
        g.play(id::ESTATE);
        assert_eq!(g.actions(), 2);
        assert_eq!((g.played(id::ESTATE), g.played(id::VILLAGE)), (1, 1));
        assert_eq!(g.count(Loc::InPlay(P0), id::ESTATE), 1);
        assert_eq!(g.count(Loc::InPlay(P0), id::VILLAGE), 0);
    }

    /// Throne Room plays an Estate twice: the set-aside card twice.
    #[test]
    fn throne_room_plays_an_estate_twice() {
        let hand = [id::THRONE_ROOM, id::ESTATE, id::COPPER, id::COPPER, id::COPPER];
        let mut g = heir(&["Village", "Throne Room"], "Village", &hand, &[id::COPPER; 5]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::ESTATE));
        assert_eq!((g.played(id::ESTATE), g.played(id::VILLAGE)), (2, 2));
        assert_eq!(g.actions(), 4);
    }

    /// Royal Carriage can be called after the Estate's play, whose card stays in play, and
    /// not after the set-aside card's: the replay plays the set-aside card again
    /// (`Window::sources`: the Estate is in play).
    #[test]
    fn royal_carriage_replays_an_estate() {
        let hand = [id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        let mut g = heir(&["Village", "Royal Carriage"], "Village", &hand, &[id::COPPER; 5]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::ESTATE);
        assert_eq!(g.played(id::VILLAGE), 1, "the window after the Estate's play, not the Village's");
        assert!(g.legal().contains(&card(id::ROYAL_CARRIAGE)), "{:?}", g.asks());
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!((g.played(id::ESTATE), g.played(id::VILLAGE)), (2, 2));
        assert_eq!(g.actions(), 4);
    }

    /// The cards that play a card again take an Estate of the buyer as the Action it is, a Crystal
    /// Ball from the deck too. Each play plays the Village under the token, which stays there. The
    /// Procession trashes the Estate, for an Action of three; the Specialist's copy is an Estate.
    #[test]
    fn the_cards_that_play_again_or_from_the_deck_play_an_estate() {
        let piles = ["Village", "Crown", "Procession", "Specialist", "Crystal Ball", "Workshop"];
        for by in [id::CROWN, id::PROCESSION, id::SPECIALIST] {
            let mut g = heir(&piles, "Village", &[by, id::ESTATE], &[id::COPPER; 6]);
            let trash = g.count(Loc::Trash, id::ESTATE);
            g.play(by);
            g.step(card(id::ESTATE));
            if by == id::SPECIALIST {
                let mut copy = g;
                copy.step(Choice::Mode(1));
                assert_eq!((copy.count(Loc::Discard(P0), id::ESTATE), copy.actions()), (1, 2));
                g.step(Choice::Mode(0));
            }
            assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (4, 2), "{}", by.name());
            let gone = u8::from(by == id::PROCESSION);
            assert_eq!(g.count(Loc::Trash, id::ESTATE) - trash, gone);
            assert_eq!(g.count(Loc::InPlay(P0), id::ESTATE), 1 - gone);
            if gone > 0 {
                let mut names = offered(&g.legal());
                names.sort_unstable();
                assert_eq!(names, [Some("Village"), Some("Workshop")]);
            }
        }
        let mut g = heir(&piles, "Village", &[id::CRYSTAL_BALL], &[id::ESTATE, id::SILVER, id::COPPER]);
        g.until(P0, Phase::Treasure);
        g.play(id::CRYSTAL_BALL);
        g.step(Choice::Mode(2));
        assert_eq!((g.count(Loc::InPlay(P0), id::ESTATE), g.count(Loc::Hand(P0), id::SILVER)), (1, 1));
    }

    /// Vassal plays an Estate it discards; the Estate plays the set-aside card.
    #[test]
    fn vassal_plays_an_estate() {
        let hand = [id::VASSAL, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        let mut g = heir(&["Village", "Vassal"], "Village", &hand, &[id::ESTATE, id::COPPER]);
        g.play(id::VASSAL);
        g.step(card(id::ESTATE));
        assert_eq!((g.played(id::ESTATE), g.played(id::VILLAGE)), (1, 1));
        assert_eq!(g.actions(), 2);
    }

    /// Band of Misfits and Overlord play no Estate: it is a Command in the buyer's turns.
    #[test]
    fn band_of_misfits_and_overlord_cannot_play_an_estate() {
        for by in [id::BAND_OF_MISFITS, id::OVERLORD] {
            let hand = [by, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
            let mut g = heir(&[by.name(), "Village", "Smithy"], "Village", &hand, &[id::COPPER; 5]);
            g.play(by);
            let picks = g.legal();
            assert!(picks.contains(&card(id::SMITHY)) && picks.contains(&card(id::VILLAGE)), "{by:?}: {picks:?}");
            assert!(!picks.contains(&card(id::ESTATE)), "{by:?}");
        }
    }

    /// A possessed turn is the possessed player's: P1 bought it, so P1's Estates are Actions
    /// in the turn P0 controls and play P1's card; in P0's own turn they are not.
    #[test]
    fn a_possessed_turn_of_the_buyer_makes_estates_actions() {
        let mut g = game(&["Possession", "Village"], &["Inheritance"]);
        buy(&mut g, P1, Some(id::VILLAGE));
        let hand = [id::POSSESSION, id::ESTATE, id::COPPER, id::COPPER, id::COPPER];
        turn(&mut g, P0, &hand, &[id::COPPER; 5]);
        assert!(!g.legal().contains(&card(id::ESTATE)), "P0's own turn");
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 5], &[], &[]);
        g.next_turn();
        assert_eq!(g.turn().1, TurnKind::Possessed);
        g.until(P1, Phase::Action);
        assert_eq!(g.actor(), Some(P0), "the possessor decides");
        g.play(id::ESTATE);
        assert_eq!((g.played(id::ESTATE), g.played(id::VILLAGE), g.actions()), (1, 1, 2));
    }

    /// With Way of the Mouse, the Estate's play asks the Way like any Action's, and the
    /// set-aside card's play does not.
    #[test]
    fn an_estate_asks_the_way_and_its_set_aside_card_does_not() {
        let k = Kingdom::from_names(&["Smithy"], &["Way of the Mouse", "Inheritance"])
            .and_then(|k| k.with_mouse("Village"));
        let mut g = Game::of(k.expect("a kingdom"), Rules::default(), 17);
        buy(&mut g, P0, Some(id::SMITHY));
        let hand = [id::ESTATE, id::ESTATE, id::COPPER, id::COPPER, id::COPPER];
        turn(&mut g, P0, &hand, &[id::COPPER; 8]);
        g.set_actions(2);
        g.play(id::ESTATE);
        assert!(matches!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 2))), "{:?}", g.asks());
        g.step(Choice::Stop);
        assert_eq!(g.played(id::SMITHY), 1);
        assert!(matches!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0))), "no Way choice for the Smithy");
        g.play(id::ESTATE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!((g.played(id::SMITHY), g.played(id::VILLAGE)), (1, 1));
    }

    /// An Estate gains none of the set-aside card's abilities: with a Moat under P0's token,
    /// P0's Estates do not react to P1's Militia.
    #[test]
    fn an_estate_does_not_react_as_its_set_aside_moat() {
        let mut g = game(&["Moat", "Militia"], &["Inheritance"]);
        buy(&mut g, P0, Some(id::MOAT));
        g.arrange(P0, &[id::ESTATE, id::ESTATE, id::ESTATE, id::COPPER, id::COPPER], &[], &[], &[]);
        turn(&mut g, P1, &[id::MILITIA, id::COPPER, id::COPPER, id::COPPER, id::COPPER], &[id::COPPER; 5]);
        g.play(id::MILITIA);
        assert_ne!(g.asks().map(|a| a.1), Some(Asker::Card(id::MOAT)));
    }

    /// Nor do they act as the set-aside card when trashed or gained: with a Rats under the token an
    /// Estate trashed draws nothing, and its play is a Rats' play.
    #[test]
    fn an_estate_does_not_act_as_its_set_aside_rats_when_trashed() {
        let hand = [id::ESTATE, id::ESTATE, id::COPPER, id::COPPER, id::COPPER];
        let mut g = heir(&["Rats", "Village"], "Rats", &hand, &[id::COPPER, id::GOLD, id::GOLD]);
        g.play(id::ESTATE);
        assert_eq!((g.asks(), g.count(Loc::Discard(P0), id::RATS)), (Some((P0, Asker::Card(id::RATS), 1)), 1));
        g.step(card(id::ESTATE));
        assert_eq!((g.count(Loc::Hand(P0), id::GOLD), g.size(Loc::Hand(P0))), (0, 4));
    }

    /// The set-aside card's own instructions run, and cards it plays enter play: a Throne
    /// Room under the token plays a Village twice; a Militia attacks.
    #[test]
    fn set_aside_throne_room_and_militia_follow_their_instructions() {
        let hand = [id::ESTATE, id::VILLAGE, id::COPPER, id::COPPER, id::COPPER];
        let mut g = heir(&["Throne Room", "Village"], "Throne Room", &hand, &[id::COPPER; 5]);
        g.play(id::ESTATE);
        g.step(card(id::VILLAGE));
        assert_eq!((g.played(id::THRONE_ROOM), g.played(id::VILLAGE), g.actions()), (1, 2, 4));
        assert_eq!(g.count(Loc::InPlay(P0), id::VILLAGE), 1);
        let hand = [id::ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        let mut g = heir(&["Militia"], "Militia", &hand, &[id::COPPER; 5]);
        g.arrange(P1, &[id::COPPER; 5], &[], &[], &[]);
        g.play(id::ESTATE);
        assert_eq!((g.coins(), g.size(Loc::Hand(P1))), (2, 3));
    }

    /// Q-0020 B with an Estate as the host, as Band of Misfits' and Overlord's tests: the Estate
    /// plays the set-aside Throne Room, which plays a Caravan from the hand twice. The Throne
    /// Room is not in play, so the Estate does not stay for the Caravan and is discarded at
    /// Clean-up, and the second play's draw at the next turn is lost. The Caravan stays and
    /// draws one card.
    #[test]
    fn a_set_aside_throne_room_s_second_caravan_play_is_lost_and_the_estate_leaves() {
        let hand = [id::ESTATE, id::CARAVAN, id::COPPER, id::COPPER, id::COPPER];
        let mut g = heir(&["Throne Room", "Caravan"], "Throne Room", &hand, &[id::COPPER; 14]);
        g.play(id::ESTATE);
        g.step(card(id::CARAVAN));
        assert_eq!((g.size(Loc::Hand(P0)), g.actions(), g.played(id::CARAVAN)), (5, 2, 2));
        g.next_turn();
        let stay = [id::CARAVAN, id::ESTATE, id::THRONE_ROOM].map(|c| g.count(Loc::InPlay(P0), c));
        assert_eq!((stay, g.count(Loc::Discard(P0), id::ESTATE)), ([1, 0, 0], 1));
        g.next_turn();
        assert_eq!(g.turn().0, P0);
        assert_eq!(g.size(Loc::Hand(P0)), 6, "one card: the first play's");
        g.next_turn();
        assert_eq!((g.size(Loc::InPlay(P0)), g.count(Loc::Discard(P0), id::CARAVAN)), (0, 1));
    }
    /// Library, drawing an Estate in the buyer's turn, may set it aside as an Action; in the
    /// turn of the other player, who did not buy, the Estate is drawn with no choice.
    #[test]
    fn library_may_set_aside_an_estate_only_in_the_buyer_s_turns() {
        let hand = [id::LIBRARY, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        let top = [id::ESTATE, id::COPPER, id::COPPER, id::COPPER];
        let mut g = heir(&["Village", "Library"], "Village", &hand, &top);
        g.play(id::LIBRARY);
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::LIBRARY)), "the Estate is an Action");
        let mut g = game(&["Village", "Library"], &["Inheritance"]);
        buy(&mut g, P0, Some(id::VILLAGE));
        turn(&mut g, P1, &hand, &top);
        g.play(id::LIBRARY);
        assert_ne!(g.asks().map(|a| a.1), Some(Asker::Card(id::LIBRARY)), "P1 has not bought it");
        assert_eq!(g.count(Loc::Hand(P1), id::ESTATE), 1);
    }

    /// A player who may not buy Actions this turn (Deluded) may not buy an Estate in the
    /// buyer's turns, and may in the other player's.
    #[test]
    fn no_action_buys_refuses_an_estate_only_in_the_buyer_s_turns() {
        let mut g = game(&["Village"], &["Inheritance"]);
        buy(&mut g, P0, Some(id::VILLAGE));
        g.next_turn();
        to_buy(&mut g, P0, &[id::COPPER; 5]);
        g.no_action_buys();
        assert!(!g.legal().contains(&card(id::ESTATE)), "an Action in P0's turn");
        assert!(g.legal().contains(&card(id::COPPER)));
        to_buy(&mut g, P1, &[id::COPPER; 5]);
        g.no_action_buys();
        assert!(g.legal().contains(&card(id::ESTATE)), "not an Action in P1's turn");
    }

    /// An Estate that plays the card under the token leaves "this" where it is: Island puts the
    /// card from hand alone on the mat, and Treasure Map trashes the copy from hand for no Gold.
    /// The Estate stays in play. Seaside2nd p.4, p.6, `docs/rules/cards/seaside.md`.
    #[test]
    fn an_estate_moves_neither_itself_nor_the_card_it_plays() {
        let mut g = heir(&["Island"], "Island", &[id::ESTATE, id::SILVER, id::COPPER], &[]);
        g.play(id::ESTATE);
        g.play(id::SILVER);
        assert_eq!((g.size(Loc::IslandMat(P0)), g.count(Loc::IslandMat(P0), id::SILVER)), (1, 1));
        assert_eq!(g.count(Loc::InPlay(P0), id::ESTATE), 1);
        let map = id::TREASURE_MAP;
        let mut g = heir(&["Treasure Map"], "Treasure Map", &[id::ESTATE, map, map], &[]);
        let trash = g.count(Loc::Trash, map);
        g.play(id::ESTATE);
        assert_eq!((g.count(Loc::Trash, map) - trash, g.size(Loc::Deck(P0))), (1, 0));
        assert_eq!([g.count(Loc::InPlay(P0), id::ESTATE), g.count(Loc::Hand(P0), map)], [1, 1]);
    }

    /// Native Village leaves no "this" behind to move, so an Estate plays it in full.
    #[test]
    fn an_estate_plays_native_village_onto_the_mat() {
        let mut g = heir(&["Native Village"], "Native Village", &[id::ESTATE], &[id::GOLD]);
        g.play(id::ESTATE);
        g.step(Choice::Mode(0));
        assert_eq!((g.actions(), g.count(Loc::VillageMat(P0), id::GOLD)), (2, 1));
    }

    /// Discarding the Actions of the open set-aside group (Famine) discards an Estate in the
    /// buyer's turn, whoever owns it, and keeps it in the other player's turn.
    #[test]
    fn discarding_the_actions_set_aside_takes_an_estate_only_in_the_buyer_s_turns() {
        use crate::turn::Step;
        let only = Some([Types::ACTION.lowest(); 2]);
        let top = [id::ESTATE, id::VILLAGE, id::COPPER, id::COPPER, id::COPPER];
        for (p, estates) in [(P0, 1), (P1, 0)] {
            let mut g = game(&["Village"], &["Inheritance"]);
            buy(&mut g, P0, Some(id::VILLAGE));
            turn(&mut g, p, &[id::COPPER; 5], &top);
            let discard = g.count(Loc::Discard(p), id::ESTATE);
            g.run_steps(&[
                Step::RevealTop { player: p, n: 3 },
                Step::DiscardAside { player: p, only },
                Step::ShuffleAsideIntoDeck { player: p },
            ]);
            assert_eq!(g.count(Loc::Discard(p), id::ESTATE) - discard, estates, "{p:?}");
            assert_eq!(g.count(Loc::Discard(p), id::VILLAGE), 1, "{p:?}");
        }
    }
}
