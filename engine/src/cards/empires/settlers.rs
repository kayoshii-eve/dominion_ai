//! A card and an Action; then the player looks through the discard pile and may take a Copper from it
//! into the hand, revealed (Dominion-Empires-Rules p.10). The other player is not told whether the
//! pile holds one: that a Copper is kept from it is the player's to say or not, and the engine asks
//! only when there is one, as it does for every choice.

use crate::card::prelude::*;

pub(crate) struct Settlers;

impl Behavior for Settlers {
    const ID: CardId = id::SETTLERS;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, Settlers>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 1);
    p.add_actions(1);
    p.look_discard(me.owner());
    p.ask(Find { owner: me.owner() });
}

/// A Copper of the discard pile, or none.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Find {
    owner: Player,
}

impl Decide<Settlers> for Find {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) -> Among {
        Among::zone(Loc::Discard(self.owner))
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.id(card) == id::COPPER)
    }

    fn resume(self, h: Hook<'_, Settlers>, a: Option<Slot>) {
        if let Some(card) = a {
            h.plan().discard_to_hand(self.owner, card);
        }
    }
}

frames!(Settlers => enum Frame {
    ask Find(Find),
});
holds!(Find { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;

    const PILES: [&str; 8] = [
        "Settlers",
        "Throne Room",
        "Overlord",
        "Band of Misfits",
        "Royal Carriage",
        "Haggler",
        "Possession",
        "Workshop",
    ];
    const TAKE: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::SETTLERS), 0));

    fn ready(hand: &[CardId], discard: &[CardId]) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, &[id::SILVER; 6], &[], discard);
        g.arrange(P1, &[id::COPPER; 5], &[id::SILVER; 6], &[], &[]);
        g.action_phase();
        g
    }

    /// The pile of Settlers in `g`, from the top down.
    fn pile(g: &Game) -> Vec<CardId> {
        g.s.observe(P1).pile(id::BUSTLING_VILLAGE)
    }

    /// Empires p.10: a card, an Action, and a Copper of the discard pile to the hand, which the
    /// other player sees there; or none.
    #[test]
    fn a_copper_comes_back_from_the_discard_pile_or_none() {
        let mut g = ready(&[id::SETTLERS], &[id::COPPER, id::GOLD]);
        g.play(id::SETTLERS);
        assert_eq!((g.asks(), g.actions(), g.size(Loc::Hand(P0))), (TAKE, 1, 1));
        g.accepted(&[Choice::Stop, card(id::COPPER)]);
        let mut none = g;
        none.step(Choice::Stop);
        assert_eq!((none.size(Loc::Hand(P0)), none.size(Loc::Discard(P0))), (1, 2));
        g.step(card(id::COPPER));
        assert_eq!((g.count(Loc::Hand(P0), id::COPPER), g.seen(P1, Loc::Hand(P0), id::COPPER)), (1, 1));
        assert_eq!((g.top_of_discard(P0), g.size(Loc::Discard(P0))), (Some(id::GOLD), 1));
    }

    /// With no Copper in the pile, or no pile, nothing is asked: no other Treasure will do.
    #[test]
    fn without_a_copper_nothing_is_asked() {
        for discard in [&[id::SILVER, id::GOLD][..], &[]] {
            let mut g = ready(&[id::SETTLERS, id::SETTLERS], discard);
            g.play(id::SETTLERS);
            assert_eq!((g.asks(), g.actions()), (Some((P0, Asker::Turn(Phase::Action), 0)), 1));
        }
    }

    /// The other player reads the same of two worlds that differ in what lies under the top of the
    /// discard pile, until a Copper is shown.
    #[test]
    fn the_other_player_learns_only_the_copper_taken() {
        let world = |under: CardId, below: CardId| {
            let mut g = ready(&[], &[]);
            let top = [id::SILVER, id::SILVER, below];
            g.arrange(P0, &[id::SETTLERS], &top, &[], &[id::COPPER, under, id::GOLD]);
            g.hide_discard(P0);
            g.action_phase();
            g.play(id::SETTLERS);
            g
        };
        let (a, b) = (world(id::ESTATE, id::DUCHY), world(id::DUCHY, id::ESTATE));
        assert_eq!(a.s.observe(P1), b.s.observe(P1));
        assert_ne!(a.s.observe(P0), b.s.observe(P0), "its owner looks through the pile");
        let after = |mut g: Game| {
            g.step(card(id::COPPER));
            g
        };
        assert_eq!(after(a).s.observe(P1), after(b).s.observe(P1));
    }

    #[test]
    fn under_throne_room_twice() {
        let mut g = ready(&[id::THRONE_ROOM, id::SETTLERS], &[id::COPPER, id::COPPER]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SETTLERS));
        g.step(card(id::COPPER));
        assert_eq!((g.asks(), g.actions()), (TAKE, 2));
        g.step(card(id::COPPER));
        assert_eq!((g.count(Loc::Hand(P0), id::COPPER), g.actions()), (2, 2));
    }

    /// The possessor looks and decides, and the Copper goes to the possessed player's hand.
    #[test]
    fn in_a_possessed_turn_the_possessor_decides() {
        let mut g = ready(&[id::POSSESSION], &[]);
        g.arrange(P1, &[id::SETTLERS], &[id::SILVER; 6], &[], &[id::COPPER]);
        g.action_phase();
        g.play(id::POSSESSION);
        while g.turn().1 != TurnKind::Possessed {
            g.step(Choice::Stop);
        }
        g.play(id::SETTLERS);
        assert_eq!((g.asks(), g.actor()), (Some((P1, Asker::Card(id::SETTLERS), 0)), Some(P0)));
        g.step(card(id::COPPER));
        assert_eq!(g.count(Loc::Hand(P1), id::COPPER), 1);
    }

    /// Empires p.5: five Settlers lie on five Bustling Villages, only the top card is for sale, and
    /// the last Settlers uncovers the first Village.
    #[test]
    fn only_the_card_on_top_is_for_sale() {
        let mut g = ready(&[id::GOLD, id::GOLD, id::GOLD], &[]);
        assert_eq!(pile(&g), [[id::SETTLERS; 5], [id::BUSTLING_VILLAGE; 5]].concat());
        g.buy_phase(P0, &[id::GOLD, id::GOLD, id::GOLD]);
        g.set_buys(2);
        let sold = |g: &Game| [id::SETTLERS, id::BUSTLING_VILLAGE].map(|c| g.legal().contains(&card(c)));
        assert_eq!(sold(&g), [true, false]);
        g.drain(id::SETTLERS, 4);
        g.step(card(id::SETTLERS));
        assert_eq!((sold(&g), pile(&g)), ([false, true], vec![id::BUSTLING_VILLAGE; 5]));
        g.step(card(id::BUSTLING_VILLAGE));
        assert_eq!(pile(&g).len(), 4);
    }

    /// A Haggler reads the pile as the purchase left it: the last Settlers bought, a Bustling
    /// Village costs more and is no answer; a Village bought, no Settlers is left to bring.
    #[test]
    fn a_card_gained_uncovers_the_next_in_the_same_step() {
        let mut g = ready(&[id::HAGGLER, id::GOLD, id::GOLD], &[]);
        g.play(id::HAGGLER);
        g.until(P0, Phase::Treasure);
        g.play(id::GOLD);
        g.play(id::GOLD);
        g.until(P0, Phase::Buy);
        g.drain(id::SETTLERS, 4);
        let mut duchy = g;
        duchy.step(card(id::HAGGLER));
        assert!(duchy.legal().contains(&card(id::SETTLERS)) && !duchy.legal().contains(&card(id::BUSTLING_VILLAGE)));
        g.step(card(id::OVERLORD));
        assert!(!g.legal().contains(&card(id::BUSTLING_VILLAGE)), "still under the last Settlers");
    }

    /// Empires p.5: a pile is empty when all its cards are gone, and counts once.
    #[test]
    fn the_pile_is_empty_when_both_halves_are_gone_and_counts_once() {
        let mut g = ready(&[], &[]);
        g.drain(id::SETTLERS, 5);
        assert_eq!(g.s.empty_supply_piles(), 0);
        g.drain(id::BUSTLING_VILLAGE, 5);
        assert_eq!((g.s.empty_supply_piles(), pile(&g)), (1, vec![]));
        assert!(g.s.from_empty_pile(g.slot(id::SETTLERS)) && g.s.from_empty_pile(g.slot(id::BUSTLING_VILLAGE)));
    }

    /// Band of Misfits and Overlord play the card on top alone, where it lies; the Copper comes all
    /// the same and the pile keeps its cards.
    #[test]
    fn played_from_the_pile_only_the_top_can_be() {
        for (by, top) in
            [(id::BAND_OF_MISFITS, id::SETTLERS), (id::OVERLORD, id::SETTLERS), (id::OVERLORD, id::BUSTLING_VILLAGE)]
        {
            let mut g = ready(&[by], &[id::COPPER, id::SETTLERS]);
            let under = if top == id::SETTLERS { id::BUSTLING_VILLAGE } else { id::SETTLERS };
            if top == id::BUSTLING_VILLAGE {
                g.drain(id::SETTLERS, g.count(Loc::Supply, id::SETTLERS));
            }
            let before = pile(&g);
            g.play(by);
            assert!(g.legal().contains(&card(top)) && !g.legal().contains(&card(under)), "{}", by.name());
            g.step(card(top));
            let brings = if top == id::SETTLERS { id::COPPER } else { id::SETTLERS };
            g.step(card(brings));
            assert_eq!((g.count(Loc::Hand(P0), brings), pile(&g)), (1, before));
        }
    }

    /// Way of the Horse sends each card to the top of its pile, whatever lies there: a Settlers onto
    /// the Villages, a Village onto that Settlers, which can then not be had.
    #[test]
    fn a_card_sent_back_lies_on_top_of_whatever_is_there() {
        let k = Kingdom::from_names(&["Settlers", "Workshop"], &["Way of the Horse"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::SETTLERS, id::BUSTLING_VILLAGE, id::WORKSHOP], &[id::COPPER; 9], &[], &[]);
        g.drain(id::SETTLERS, 4);
        g.action_phase();
        for c in [id::SETTLERS, id::BUSTLING_VILLAGE] {
            g.play(c);
            g.step(card(id::WAY_OF_THE_HORSE));
        }
        let want = [&[id::BUSTLING_VILLAGE, id::SETTLERS][..], &[id::BUSTLING_VILLAGE; 4]].concat();
        assert_eq!(pile(&g), want);
        g.play(id::WORKSHOP);
        g.step(Choice::Stop);
        assert!(!g.legal().contains(&card(id::SETTLERS)), "under the Village");
    }

    /// DomPlunder p.4: a Trait is on the pile, so both its cards have it. Cheap lowers both costs;
    /// Reckless follows both twice and sends both back.
    #[test]
    fn a_trait_is_on_both_cards_of_the_pile() {
        let g = Game::traits(&["Settlers"], &[], &[("Cheap", "Settlers")]);
        let cost = |c| g.s.cost_of(g.slot(c)).coins;
        assert_eq!([id::SETTLERS, id::BUSTLING_VILLAGE].map(cost), [1, 4]);

        let mut g = Game::traits(&["Settlers"], &[], &[("Reckless", "Settlers")]);
        g.arrange(P0, &[id::BUSTLING_VILLAGE, id::SETTLERS], &[id::SILVER; 12], &[], &[]);
        g.drain(id::SETTLERS, 4);
        g.action_phase();
        g.play(id::BUSTLING_VILLAGE);
        assert_eq!((g.actions(), g.size(Loc::Hand(P0))), (6, 3), "its instructions twice");
        g.play(id::SETTLERS);
        g.next_turn();
        assert_eq!(pile(&g), [&[id::SETTLERS][..], &[id::BUSTLING_VILLAGE; 5]].concat());
        assert_eq!(g.count(Loc::Discard(P0), id::SETTLERS), 0);
    }

    const S: CardId = id::SETTLERS;
    const B: CardId = id::BUSTLING_VILLAGE;

    /// A game with Reckless on the pile, a hand of `hand`, and every other Settlers gone, so that
    /// Bustling Villages are left on the pile.
    fn reckless(piles: &[&str], way: &[&str], hand: &[CardId], deck: &[CardId]) -> Game {
        let k = Kingdom::from_names(piles, way).expect("a kingdom");
        let k = if way.contains(&"Way of the Mouse") { k.with_mouse("Vassal").expect("its card") } else { k };
        let mut g = Game::of(k.with_trait("Reckless", "Settlers").expect("an Action pile"), Rules::default(), 17);
        g.arrange(P0, hand, &[deck, &[id::SILVER; 12]].concat(), &[], &[]);
        g.drain(S, g.count(Loc::Supply, S));
        g.action_phase();
        g
    }

    /// The top `n` cards of the pile after the turn's Clean-up.
    fn back(mut g: Game, n: usize) -> Vec<CardId> {
        g.next_turn();
        assert_eq!([S, B].map(|c| g.count(Loc::Discard(P0), c)), [0, 0]);
        pile(&g)[..n].to_vec()
    }

    /// Q-0420: the cards go back in the order of play, so that the last played lies on top.
    #[test]
    fn reckless_cards_go_back_in_the_order_of_play() {
        for plays in [&[S, B][..], &[B, S], &[B, S, B], &[S, B, S], &[S, S, B, B, S]] {
            let mut g = reckless(&["Settlers"], &[], plays, &[]);
            plays.iter().for_each(|&c| g.play(c));
            let last_on_top: Vec<CardId> = plays.iter().rev().copied().collect();
            assert_eq!(back(g, plays.len()), last_on_top);
        }
    }

    /// The order is that of the plays also when a card left play in between: the second play of
    /// the Vassal is a Way of the Horse, and the Settlers played next takes the Vassal's record,
    /// which lies before that of the Village played by the Vassal's first play.
    #[test]
    fn a_card_that_left_play_does_not_change_the_order_of_the_rest() {
        let way = card(id::WAY_OF_THE_HORSE);
        let piles = ["Settlers", "Throne Room", "Vassal"];
        let mut g = reckless(&piles, &["Way of the Horse"], &[id::THRONE_ROOM, id::VASSAL, S], &[B]);
        g.play(id::THRONE_ROOM);
        for c in [Choice::Stop, card(id::VASSAL), Choice::Stop, card(B), Choice::Stop, way] {
            g.step(c);
        }
        assert_eq!(g.count(Loc::InPlay(P0), id::VASSAL), 0, "back on its pile");
        g.play(S);
        g.step(Choice::Stop);
        assert_eq!(back(g, 2), [S, B]);

        // Of two Settlers around a Village, the last is sent back: the first keeps its place.
        let mut g = reckless(&["Settlers"], &["Way of the Horse"], &[S, B, S], &[]);
        for (c, answer) in [(S, Choice::Stop), (B, Choice::Stop), (S, way)] {
            g.play(c);
            g.step(answer);
        }
        assert_eq!(back(g, 3), [B, S, S]);
    }

    /// A card played again keeps the place of its first play (a reading, Q-0420): Throne Room's
    /// first play of the Settlers is a Way of the Mouse, whose Vassal plays the Village, and the
    /// Settlers played again after it still goes back first.
    #[test]
    fn a_card_played_again_goes_back_by_its_first_play() {
        let piles = ["Settlers", "Throne Room"];
        let mut g = reckless(&piles, &["Way of the Mouse"], &[id::THRONE_ROOM, S], &[B]);
        g.play(id::THRONE_ROOM);
        for c in [Choice::Stop, card(S), card(id::WAY_OF_THE_MOUSE), card(B), Choice::Stop, Choice::Stop] {
            g.step(c);
        }
        assert_eq!((g.count(Loc::InPlay(P0), S), g.count(Loc::InPlay(P0), B)), (1, 1));
        assert_eq!(back(g, 2), [B, S]);
    }

    /// The order of play decides how the pile will lie, so with Reckless on the pile two worlds
    /// that differ in it look different, and a world sampled from either plays on as it does.
    /// Without Reckless nothing depends on it, and the two look the same.
    #[test]
    fn the_order_of_play_is_observed_only_where_it_decides() {
        let world = |plays: [CardId; 2], on: &[(&str, &str)]| {
            let mut g = Game::traits(&["Settlers"], &[], on);
            g.arrange(P0, &plays, &[id::SILVER; 12], &[], &[]);
            g.action_phase();
            plays.iter().for_each(|&c| g.play(c));
            g
        };
        for viewer in [P0, P1] {
            let plain = [[S, B], [B, S]].map(|o| world(o, &[]).s.observe(viewer));
            assert_eq!(plain[0], plain[1]);
            let worlds = [[S, B], [B, S]].map(|o| world(o, &[("Reckless", "Settlers")]));
            assert_ne!(worlds[0].s.observe(viewer), worlds[1].s.observe(viewer));
            for g in worlds {
                let mut sampled = g;
                sampled.s = g.s.observe(viewer).determinize(&mut crate::Rng::new(3));
                assert_eq!(back(sampled, 2), back(g, 2));
            }
        }
    }

    /// Inheritance takes the card on top and no other; the Estates go on playing it when the pile's
    /// top has changed.
    #[test]
    fn an_estate_plays_the_card_under_the_token_whatever_the_pile_shows() {
        let k = Kingdom::from_names(&["Settlers", "Village"], &["Inheritance"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.buy_phase(P0, &[id::GOLD, id::GOLD, id::GOLD]);
        g.drain(id::SETTLERS, 4);
        g.step(card(id::INHERITANCE));
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Card(id::INHERITANCE)));
        assert!(!g.legal().contains(&card(id::BUSTLING_VILLAGE)), "still under the Settlers");
        g.step(card(id::SETTLERS));
        assert_eq!(pile(&g), [id::BUSTLING_VILLAGE; 5]);
        g.next_turn();
        while g.turn().0 != P0 {
            g.next_turn();
        }
        g.arrange(P0, &[id::ESTATE], &[id::SILVER; 3], &[], &[id::COPPER]);
        g.action_phase();
        g.play(id::ESTATE);
        assert_eq!((g.asks(), g.actions(), g.size(Loc::Hand(P0))), (TAKE, 1, 1), "a Settlers' play");
    }

    /// Royal Carriage has the card in play followed again, whatever its pile shows then.
    #[test]
    fn royal_carriage_plays_it_again() {
        let mut g = ready(&[id::SETTLERS], &[id::COPPER, id::COPPER]);
        g.to_mat(P0, id::ROYAL_CARRIAGE);
        g.play(id::SETTLERS);
        g.step(card(id::COPPER));
        g.step(card(id::ROYAL_CARRIAGE));
        assert_eq!(g.asks(), TAKE);
        g.step(card(id::COPPER));
        assert_eq!((g.count(Loc::Hand(P0), id::COPPER), g.actions()), (2, 2));
    }

    /// Populate takes one card of the pile, the one on top, though both kinds are Actions.
    #[test]
    fn populate_takes_one_card_of_the_pile() {
        let k = Kingdom::from_names(&["Settlers"], &["Populate"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.buy_phase(P0, &[id::GOLD; 4]);
        g.drain(id::SETTLERS, 4);
        g.set_buys(2);
        g.step(card(id::POPULATE));
        let got = [id::SETTLERS, id::BUSTLING_VILLAGE].map(|c| g.count(Loc::Discard(P0), c));
        assert_eq!((got, pile(&g)), ([1, 0], vec![id::BUSTLING_VILLAGE; 5]));
    }

    /// Way of the Butterfly puts the Settlers onto the pile before it reads what can be gained.
    #[test]
    fn way_of_the_butterfly_puts_it_on_top_of_the_pile() {
        let k = Kingdom::from_names(&["Settlers", "Workshop"], &["Way of the Butterfly"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::SETTLERS], &[id::SILVER; 6], &[], &[]);
        g.drain(id::SETTLERS, 4);
        g.action_phase();
        g.play(id::SETTLERS);
        g.step(card(id::WAY_OF_THE_BUTTERFLY));
        g.step(Choice::Mode(0));
        if g.asks().is_some_and(|(_, by, _)| by == Asker::Card(id::WAY_OF_THE_BUTTERFLY)) {
            g.step(card(id::WORKSHOP));
        }
        assert_eq!(g.count(Loc::Discard(P0), id::WORKSHOP), 1);
        assert_eq!(pile(&g), [&[id::SETTLERS][..], &[id::BUSTLING_VILLAGE; 5]].concat());
    }

    /// Way of the Mouse's Settlers has no pile, and brings none.
    #[test]
    fn as_the_mouse_s_card_it_is_alone() {
        let mut g = Game::mouse(&["Village"], "Settlers", Rules::default(), 3);
        assert_eq!(g.s.slot_of(id::BUSTLING_VILLAGE), None);
        assert_eq!(g.s.observe(P0).pile(id::SETTLERS), []);
        g.arrange(P0, &[id::VILLAGE], &[id::SILVER; 6], &[], &[id::COPPER]);
        g.action_phase();
        g.play(id::VILLAGE);
        g.step(card(id::WAY_OF_THE_MOUSE));
        assert_eq!(g.asks(), TAKE);
        g.step(card(id::COPPER));
        assert_eq!((g.count(Loc::Hand(P0), id::COPPER), g.actions()), (1, 1));
        let twice = Kingdom::from_names(&["Settlers"], &["Way of the Mouse"]).and_then(|k| k.with_mouse("Settlers"));
        assert!(twice.is_err(), "in the kingdom");
    }

    /// A pile of several kinds goes by its first card, and the encoding refuses its order.
    #[test]
    fn setup_names_the_pile_by_its_first_card_and_the_encoding_refuses_it() {
        use crate::setup::SetupError;
        assert_eq!(
            Kingdom::from_names(&["Bustling Village"], &[]),
            Err(SetupError::NotAKingdomPile(id::BUSTLING_VILLAGE))
        );
        let g = Game::new(&["Settlers"]);
        // By that name also when another card lies on top, or none.
        let refused = |g: &Game| {
            let refused = crate::encode::check_setup(&g.s.observe(P0));
            assert!(matches!(refused, Err(SetupError::NotEncoded { card: id::SETTLERS, .. })), "{refused:?}");
        };
        let mut g = g;
        refused(&g);
        for c in [id::SETTLERS, id::BUSTLING_VILLAGE] {
            g.drain(c, 5);
            refused(&g);
        }
    }

    /// A Village sent back over a Settlers lies apart from the other Villages: the one on top is
    /// had first, then the Settlers, then the rest.
    #[test]
    fn two_villages_with_a_settlers_between_are_had_one_at_a_time() {
        let k = Kingdom::from_names(&["Settlers", "Workshop"], &["Way of the Horse"]).expect("a kingdom");
        let mut g = Game::of(k, Rules::default(), 17);
        g.arrange(P0, &[id::SETTLERS, id::BUSTLING_VILLAGE], &[id::COPPER; 9], &[], &[]);
        g.drain(id::SETTLERS, 4);
        g.action_phase();
        for c in [id::SETTLERS, id::BUSTLING_VILLAGE] {
            g.play(c);
            g.step(card(id::WAY_OF_THE_HORSE));
        }
        g.buy_phase(P0, &[id::GOLD; 4]);
        g.set_buys(3);
        for top in [id::BUSTLING_VILLAGE, id::SETTLERS, id::BUSTLING_VILLAGE] {
            assert_eq!(pile(&g)[0], top);
            g.step(card(top));
        }
        assert_eq!(pile(&g), [id::BUSTLING_VILLAGE; 3]);
    }

    /// Two empty piles and this one half gone go on; its last card ends the game.
    #[test]
    fn the_last_card_of_the_pile_is_the_third_empty_pile() {
        for left in [1, 0] {
            let mut g = ready(&[], &[]);
            g.drain(id::ESTATE, g.count(Loc::Supply, id::ESTATE));
            g.drain(id::DUCHY, g.count(Loc::Supply, id::DUCHY));
            g.drain(id::SETTLERS, 5);
            g.drain(id::BUSTLING_VILLAGE, 4);
            g.buy_phase(P0, &[id::GOLD, id::GOLD]);
            if left == 0 {
                g.step(card(id::BUSTLING_VILLAGE));
            }
            while g.asks().is_some() && g.turn().0 == P0 {
                g.step(Choice::Stop);
            }
            assert_eq!(g.asks().is_none(), left == 0);
        }
    }
}
