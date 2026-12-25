//! Up to two cards of the hand may be trashed, then the attack of the Knights. This card names
//! the pile of the ten Knights
//! (`docs/rules/cards/dark_ages.md`).

use crate::card::prelude::*;

pub(crate) struct DameAnna;

impl Behavior for DameAnna {
    const ID: CardId = id::DAME_ANNA;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, DameAnna>, me: Me) {
    let mut p = h.plan();
    p.pick(Trash { owner: me.owner() });
    p.attack_others(me, Hit);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Trash {
    owner: Player,
}

impl Selects<DameAnna> for Trash {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.owner), min: 0, max: 2 }
    }

    fn take(self, h: Hook<'_, DameAnna>, sel: Selection) -> Spent {
        h.plan().trash_selected(sel)
    }
}

knight!(DameAnna);

frames!(DameAnna => enum Frame {
    then Each(EachOther<Hit>),
    ask TrashOne(TrashOne),
    pick Trash(Trash),
});
holds!(Trash { owner });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;

    const KNIGHTS: [CardId; 10] = [
        id::DAME_ANNA,
        id::DAME_JOSEPHINE,
        id::DAME_MOLLY,
        id::DAME_NATALIE,
        id::DAME_SYLVIA,
        id::SIR_BAILEY,
        id::SIR_DESTRY,
        id::SIR_MARTIN,
        id::SIR_MICHAEL,
        id::SIR_VANDER,
    ];
    const M: CardId = id::DAME_MOLLY;

    /// P0 holds `hand`; P1's deck is `deck`, from the top.
    fn ready(piles: &[&str], hand: &[CardId], deck: &[CardId]) -> Game {
        let mut g = Game::new(&[&["Dame Anna"][..], piles].concat());
        g.arrange(P0, hand, &[id::COPPER; 5], &[], &[]);
        g.arrange(P1, &[], deck, &[], &[]);
        g.action_phase();
        g
    }

    /// Whether `c` is in the trash.
    fn out(g: &Game, c: CardId) -> bool {
        g.count(Loc::Trash, c) > 0
    }

    /// Up to two cards of the hand, trashed together before the attack; a Knight of her own does
    /// not take her with it.
    #[test]
    fn dame_anna_trashes_up_to_two_cards_first() {
        for n in 0..=2 {
            let mut g = ready(&[], &[id::DAME_ANNA, M, id::ESTATE, id::ESTATE], &[id::GOLD, id::COPPER]);
            g.play(id::DAME_ANNA);
            assert_eq!((g.asks(), out(&g, id::GOLD)), (Some((P0, Asker::Card(id::DAME_ANNA), 2)), false));
            for c in [id::ESTATE, M].into_iter().take(n) {
                g.step(card(c));
            }
            if n < 2 {
                g.step(Choice::Stop);
            }
            assert_eq!(g.size(Loc::Hand(P0)) as usize, 3 - n);
            assert!(out(&g, id::GOLD) && g.count(Loc::InPlay(P0), id::DAME_ANNA) == 1);
        }
    }

    /// Dominion-Rules-DarkAges p.7: of the two cards shown one that costs three to six goes to the
    /// trash and the other is discarded; the victim chooses only between two that fit; with none
    /// both are discarded. Both players see all of it.
    #[test]
    fn one_card_of_three_to_six_is_trashed() {
        for (deck, gone) in [
            ([id::GOLD, id::COPPER], Some(id::GOLD)),
            ([id::ESTATE, id::SILVER], Some(id::SILVER)),
            ([id::PROVINCE, id::ESTATE], None),
        ] {
            let mut g = ready(&[], &[M], &deck);
            let had = g.size(Loc::Trash);
            g.play(M);
            let n = u16::from(gone.is_some());
            assert_eq!((g.size(Loc::Trash) - had, g.size(Loc::Discard(P1))), (n, 2 - n));
            assert!(gone.is_none_or(|c| out(&g, c)));
        }
        let mut g = ready(&[], &[M], &[id::GOLD, id::SILVER, id::DUCHY]);
        g.play(M);
        assert_eq!(
            (g.asks(), offered(&g.legal())),
            (Some((P1, Asker::Card(M), 1)), vec![Some("Silver"), Some("Gold")])
        );
        g.refused(Choice::Stop);
        g.step(card(id::SILVER));
        assert!(out(&g, id::SILVER));
        assert_eq!((g.top_of_discard(P1), g.size(Loc::Deck(P1))), (Some(id::GOLD), 1));
    }

    /// The cost is the one of now: with Cheap on them, cards of three cost two. One card in all is
    /// shown alone, and with none nothing happens.
    #[test]
    fn the_cost_is_the_present_one_and_fewer_cards_do() {
        let mut g = Game::traits(&["Dame Anna", "Village"], &[], &[("Cheap", "Village")]);
        g.arrange(P0, &[M], &[], &[], &[]);
        g.arrange(P1, &[], &[id::VILLAGE, id::COPPER], &[], &[]);
        g.action_phase();
        let had = g.size(Loc::Trash);
        g.play(M);
        assert_eq!((g.size(Loc::Trash) - had, g.size(Loc::Discard(P1))), (0, 2));
        let mut g = ready(&[], &[M], &[id::GOLD]);
        g.play(M);
        assert_eq!((out(&g, id::GOLD), g.size(Loc::Discard(P1))), (true, 0));
        let mut g = ready(&[], &[M], &[]);
        let had = g.size(Loc::Trash);
        g.play(M);
        assert_eq!((g.size(Loc::Trash), g.size(Loc::Discard(P1))), (had, 0));
    }

    /// A Knight trashed takes the one played with it, after the rest is discarded; a Knight that the
    /// victim keeps, or one that stays in the deck, does not.
    #[test]
    fn a_knight_that_trashes_a_knight_goes_too() {
        let mut g = ready(&[], &[M], &[id::SIR_DESTRY, id::COPPER]);
        g.play(M);
        assert!(out(&g, M) && out(&g, id::SIR_DESTRY));
        assert_eq!((g.count(Loc::Discard(P1), id::COPPER), g.size(Loc::InPlay(P0)), g.actions()), (1, 0, 2));
        let mut g = ready(&[], &[M], &[id::SIR_DESTRY, id::GOLD]);
        g.play(M);
        g.step(card(id::GOLD));
        assert!(!out(&g, M) && g.count(Loc::Discard(P1), id::SIR_DESTRY) == 1);
    }

    /// Under Throne Room the second attack is made all the same when the first took the Knight out
    /// of play, and has none to trash then.
    #[test]
    fn under_throne_room_the_second_attack_comes_whatever_became_of_the_knight() {
        let deck = [id::SIR_DESTRY, id::COPPER, id::SIR_BAILEY, id::COPPER, id::GOLD];
        let mut g = ready(&["Throne Room"], &[id::THRONE_ROOM, M], &deck);
        g.play(id::THRONE_ROOM);
        g.step(card(M));
        assert!([M, id::SIR_DESTRY, id::SIR_BAILEY].into_iter().all(|c| g.count(Loc::Trash, c) == 1));
        assert_eq!((g.actions(), g.size(Loc::Deck(P1)), g.count(Loc::InPlay(P0), id::THRONE_ROOM)), (4, 1, 1));
    }

    /// Band of Misfits and Overlord play the Knight on top where it lies: the attack is made, and a
    /// Knight trashed takes neither with it.
    #[test]
    fn played_from_the_pile_it_stays_there() {
        for by in [id::BAND_OF_MISFITS, id::OVERLORD] {
            let mut g = ready(&["Band of Misfits", "Overlord", "Village"], &[by], &[id::SIR_DESTRY, id::COPPER]);
            g.show_on_pile(id::SIR_MARTIN);
            let pile = g.s.observe(P0).pile(M);
            g.play(by);
            assert_eq!(
                KNIGHTS.into_iter().filter(|&c| g.legal().contains(&card(c))).collect::<Vec<_>>(),
                [id::SIR_MARTIN]
            );
            g.step(card(id::SIR_MARTIN));
            assert_eq!((g.buys(), g.count(Loc::InPlay(P0), by), g.count(Loc::Trash, id::SIR_DESTRY)), (3, 1, 1));
            assert_eq!(g.s.observe(P0).pile(M), pile);
        }
    }

    /// Royal Carriage plays it again only while it is in play.
    #[test]
    fn royal_carriage_cannot_play_a_knight_that_is_gone() {
        for (first, again) in [(id::SIR_DESTRY, false), (id::GOLD, true)] {
            let mut g = ready(&["Royal Carriage"], &[M], &[first, id::COPPER, id::SILVER, id::COPPER]);
            g.to_mat(P0, id::ROYAL_CARRIAGE);
            g.play(M);
            assert_eq!(g.legal().contains(&card(id::ROYAL_CARRIAGE)), again);
            if again {
                g.step(card(id::ROYAL_CARRIAGE));
                assert_eq!((out(&g, id::SILVER), g.actions()), (true, 4));
            }
        }
    }

    /// A possessed player's Knight attacks the possessor, who decides for both; it is trashed
    /// for the turn and comes back to its owner's discard pile at the end.
    #[test]
    fn in_a_possessed_turn_the_possessor_is_the_victim() {
        let mut g = ready(&["Possession"], &[id::POSSESSION], &[]);
        g.arrange(
            P0,
            &[id::POSSESSION],
            &[id::GOLD, id::GOLD, id::GOLD, id::GOLD, id::GOLD, id::SILVER, id::SIR_DESTRY],
            &[],
            &[],
        );
        g.arrange(P1, &[M], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        while g.turn().1 != TurnKind::Possessed {
            g.step(Choice::Stop);
        }
        g.play(M);
        assert_eq!((g.asks(), g.actor()), (Some((P0, Asker::Card(M), 1)), Some(P0)));
        g.step(card(id::SIR_DESTRY));
        assert!(out(&g, id::SIR_DESTRY) && g.count(Loc::InPlay(P1), M) == 0);
        while g.turn().1 == TurnKind::Possessed {
            g.step(Choice::Stop);
        }
        assert!(!out(&g, M), "back with its owner");
    }

    /// Ten different cards: all are known to be there, the top one alone by its place. A purchase
    /// turns the next up, and what is left is counted without it.
    #[test]
    fn the_ten_are_known_and_their_order_is_not() {
        let mut g = Game::new(&["Dame Anna"]);
        let obs = g.s.observe(P1);
        assert_eq!(KNIGHTS.map(|c| obs.known(crate::Zone::Supply, c)), [1; 10]);
        let (top, (hidden, of)) = (obs.pile(M), obs.face_down(M));
        assert_eq!((top.len(), hidden, of.len()), (1, 9, 9));
        assert!(of.iter().all(|&(c, n)| n == 1 && c != top[0]));
        g.buy_phase(P0, &[id::GOLD, id::GOLD]);
        g.step(card(top[0]));
        let obs = g.s.observe(P1);
        assert_eq!((obs.pile(M).len(), obs.face_down(M).0, obs.known(crate::Zone::Supply, top[0])), (1, 8, 0));
        for _ in 0..9 {
            assert_eq!(g.s.empty_supply_piles(), 0);
            g.drain(g.s.observe(P1).pile(M)[0], 1);
        }
        assert_eq!(g.s.empty_supply_piles(), 1);
    }

    /// A Trait is on every Knight. Reckless follows each twice, the second time without the Knight
    /// that the first one lost, and sends one back on top.
    #[test]
    fn a_trait_is_on_every_knight() {
        let g = Game::traits(&["Dame Anna"], &[], &[("Cheap", "Dame Anna")]);
        assert!(KNIGHTS.iter().all(|&c| g.s.cost_of(g.slot(c)).coins == if c == id::SIR_MARTIN { 3 } else { 4 }));
        for (first, stays) in [(id::GOLD, true), (id::SIR_DESTRY, false)] {
            let mut g = Game::traits(&["Dame Anna"], &[], &[("Reckless", "Dame Anna")]);
            g.arrange(P0, &[M], &[id::COPPER; 5], &[], &[]);
            g.arrange(P1, &[], &[first, id::COPPER, id::SILVER, id::COPPER, id::COPPER], &[], &[]);
            let hidden = g.s.observe(P1).face_down(M).0;
            g.action_phase();
            g.play(M);
            assert_eq!((g.actions(), out(&g, first), out(&g, id::SILVER), out(&g, M)), (4, true, true, !stays));
            g.next_turn();
            let obs = g.s.observe(P1);
            assert_eq!(
                (obs.pile(M)[0] == M, obs.pile(M).len(), obs.face_down(M).0),
                (stays, 1 + usize::from(stays), hidden)
            );
        }
    }

    /// Each play of a Throne Room gives the Knight's own part, before the attack of that play.
    #[test]
    fn under_throne_room_every_own_ability_comes_twice() {
        let twice = |knight: CardId, hand: &[CardId], theirs: &[CardId]| {
            let mut g = Game::new(&["Dame Anna", "Throne Room", "Village"]);
            g.arrange(P0, &[&[id::THRONE_ROOM, knight], hand].concat(), &[id::COPPER; 5], &[], &[]);
            g.arrange(P1, theirs, &[id::COPPER; 6], &[], &[]);
            g.action_phase();
            g.play(id::THRONE_ROOM);
            g.step(card(knight));
            g
        };
        // Actions, Buys, coins and cards in hand.
        for (knight, gives) in [
            (id::DAME_JOSEPHINE, (0, 1, 0, 0)),
            (M, (4, 1, 0, 0)),
            (id::DAME_SYLVIA, (0, 1, 4, 0)),
            (id::SIR_BAILEY, (2, 1, 0, 2)),
            (id::SIR_DESTRY, (0, 1, 0, 4)),
            (id::SIR_MARTIN, (0, 5, 0, 0)),
            (id::SIR_VANDER, (0, 1, 0, 0)),
        ] {
            let g = twice(knight, &[], &[]);
            let has = (g.actions(), g.buys(), g.coins(), g.size(Loc::Hand(P0)));
            assert_eq!((has, g.size(Loc::Discard(P1))), (gives, 4), "{}", knight.name());
        }

        let mut g = twice(id::DAME_ANNA, &[id::ESTATE; 5], &[]);
        for shown in [0, 2] {
            assert_eq!((g.asks(), g.size(Loc::Discard(P1))), (Some((P0, Asker::Card(id::DAME_ANNA), 2)), shown));
            g.step(card(id::ESTATE));
            g.step(card(id::ESTATE));
        }
        assert_eq!((g.count(Loc::Hand(P0), id::ESTATE), g.size(Loc::Discard(P1))), (1, 4));

        let mut g = twice(id::DAME_NATALIE, &[], &[]);
        for shown in [0, 2] {
            assert_eq!((g.asks(), g.size(Loc::Discard(P1))), (Some((P0, Asker::Card(id::DAME_NATALIE), 2)), shown));
            g.step(card(id::VILLAGE));
        }
        assert_eq!((g.count(Loc::Discard(P0), id::VILLAGE), g.size(Loc::Discard(P1))), (2, 4));

        let mut g = twice(id::SIR_MICHAEL, &[], &[id::GOLD, id::SILVER, id::COPPER, id::COPPER, id::COPPER]);
        g.step(card(id::SILVER)); // the Gold is the one card left to pick after it
        assert_eq!((g.size(Loc::Hand(P1)), g.size(Loc::Discard(P1))), (3, 6), "the second finds three in hand");
    }

    /// Sir Martin costs four, so Inheritance can set him aside while he is on top, which turns up the
    /// next. The Estate that plays him attacks, and a Knight trashed takes neither with it.
    #[test]
    fn an_estate_can_play_sir_martin() {
        let bought = |top: CardId| {
            let mut g = Game::traits(&["Dame Anna", "Village", "Moat"], &["Inheritance"], &[]);
            g.show_on_pile(top);
            g.buy_phase(P0, &[id::GOLD, id::GOLD, id::COPPER]);
            g.step(card(id::INHERITANCE));
            g
        };
        let g = bought(M);
        assert!(g.legal().contains(&card(id::VILLAGE)) && KNIGHTS.iter().all(|&c| !g.legal().contains(&card(c))));
        let mut g = bought(id::SIR_MARTIN);
        let hidden = g.s.observe(P1).face_down(M).0;
        g.step(card(id::SIR_MARTIN));
        let obs = g.s.observe(P1);
        assert_eq!((obs.inherited(P0), obs.face_down(M).0), (Some(Some(id::SIR_MARTIN)), hidden - 1));
        assert!(obs.pile(M).len() == 1 && obs.pile(M)[0] != id::SIR_MARTIN);
        while g.turn().2 < 3 {
            g.next_turn();
        }
        g.arrange(P0, &[id::ESTATE], &[], &[], &[]);
        g.arrange(P1, &[], &[id::SIR_DESTRY, id::COPPER], &[], &[]);
        g.action_phase();
        g.play(id::ESTATE);
        assert_eq!((g.buys(), out(&g, id::SIR_DESTRY), g.count(Loc::InPlay(P0), id::ESTATE)), (3, true, 1));
        assert_eq!(g.s.observe(P1).inherited(P0), Some(Some(id::SIR_MARTIN)));
    }

    /// Played as Way of the Mouse a Knight does what the Mouse's card does and attacks nobody; a
    /// Workshop there gains Sir Martin off the pile. No Knight and no Looter costs what the
    /// Mouse's card must.
    #[test]
    fn a_knight_played_as_the_mouse_does_not_attack() {
        let mut g = Game::mouse(&["Dame Anna", "Village"], "Workshop", Rules::default(), 17);
        g.arrange(P0, &[id::DAME_SYLVIA], &[], &[], &[]);
        g.arrange(P1, &[], &[id::GOLD, id::COPPER], &[], &[]);
        g.show_on_pile(id::SIR_MARTIN);
        g.action_phase();
        let hidden = g.s.observe(P1).face_down(M).0;
        g.play(id::DAME_SYLVIA);
        g.step(card(id::WAY_OF_THE_MOUSE));
        g.step(card(id::SIR_MARTIN));
        assert_eq!((g.count(Loc::Discard(P0), id::SIR_MARTIN), g.coins(), out(&g, id::GOLD)), (1, 0, false));
        assert_eq!((g.s.observe(P1).pile(M).len(), g.s.observe(P1).face_down(M).0), (1, hidden - 1));
        for c in ["Dame Anna", "Sir Martin", "Cultist", "Survivors"] {
            let k = crate::setup::Kingdom::from_names(&["Village"], &["Way of the Mouse"]);
            assert!(k.and_then(|k| k.with_mouse(c)).is_err(), "{c}");
        }
    }

    /// Swindler gives the Knight on top for one it trashed, and under Throne Room the one turned up
    /// by that; for a Copper, of the Ruins, the one on top.
    #[test]
    fn swindler_gives_the_card_on_top_of_a_pile() {
        let mut g = Game::new(&["Dame Anna", "Cultist", "Swindler", "Throne Room"]);
        g.ask_everything();
        g.arrange(P0, &[id::THRONE_ROOM, id::SWINDLER], &[], &[], &[]);
        g.arrange(P1, &[], &[id::SIR_DESTRY, id::SIR_BAILEY, id::COPPER], &[], &[]);
        g.show_on_pile(M);
        g.action_phase();
        let given = |g: &Game| KNIGHTS.into_iter().filter(|&c| g.legal().contains(&card(c))).collect::<Vec<_>>();
        g.play(id::THRONE_ROOM);
        g.step(card(id::SWINDLER));
        assert_eq!((given(&g), g.legal().contains(&card(id::CULTIST))), (vec![M], true));
        g.step(card(M));
        let top = g.s.observe(P0).pile(M)[0];
        assert_eq!(given(&g), if top == id::SIR_MARTIN { vec![] } else { vec![top] });
        assert_eq!((out(&g, id::SIR_BAILEY), g.top_of_discard(P1)), (true, Some(M)));

        let mut g = Game::new(&["Cultist", "Swindler"]);
        g.ask_everything();
        g.arrange(P0, &[id::SWINDLER], &[], &[], &[]);
        g.arrange(P1, &[], &[id::COPPER], &[], &[]);
        g.show_on_pile(id::SURVIVORS);
        g.action_phase();
        g.play(id::SWINDLER);
        let mut legal = g.legal();
        legal.sort_by_key(|c| c.index());
        let mut want = [id::COPPER, id::CURSE, id::SURVIVORS].map(card);
        want.sort_by_key(|c| c.index());
        assert_eq!(legal, want);
    }

    /// Way of the Butterfly lays a Knight back on top before its player gains: Sir Martin covers the
    /// Knight of five that he would bring.
    #[test]
    fn a_knight_put_back_covers_the_one_it_would_bring() {
        let mut g = Game::traits(&["Dame Anna", "Market"], &["Way of the Butterfly"], &[]);
        g.arrange(P0, &[id::SIR_MARTIN], &[], &[], &[]);
        g.show_on_pile(M);
        g.action_phase();
        g.play(id::SIR_MARTIN);
        g.step(card(id::WAY_OF_THE_BUTTERFLY));
        g.step(Choice::Mode(0));
        assert_eq!(g.s.observe(P1).pile(M), [id::SIR_MARTIN, M]);
        assert!(g.legal().contains(&card(id::MARKET)) && !g.legal().contains(&card(M)));
    }

    /// What the trash of the victim's Knight starts is over before the rest is discarded and before
    /// the Knight played goes: Sir Vander's Gold meets a Watchtower first.
    #[test]
    fn a_watchtower_over_the_gold_of_a_knight_trashed_by_a_knight() {
        let mut g = ready(&["Watchtower"], &[M], &[]);
        g.arrange(P1, &[id::WATCHTOWER], &[id::SIR_VANDER, id::COPPER], &[], &[]);
        g.play(M);
        assert!(g.asks().is_some_and(|a| a.0 == P1) && g.legal().contains(&card(id::WATCHTOWER)));
        assert_eq!((out(&g, id::SIR_VANDER), out(&g, M), g.count(Loc::Discard(P1), id::COPPER)), (true, false, 0));
        g.step(card(id::WATCHTOWER));
        g.step(Choice::Mode(1));
        assert_eq!((out(&g, M), g.top_of_discard(P1)), (true, Some(id::COPPER)));
        assert_eq!(g.s.known_top(P1, 0), Some(g.slot(id::GOLD)));
    }

    /// Only the trash of the attack counts: a Knight the victim's Sewers trashes leaves the one
    /// played where it is. The attacker's Sewers hears the Knight played go.
    #[test]
    fn sewers_beside_the_attack_of_a_knight() {
        let ready = |owner: Player, hand: &[CardId], theirs: &[CardId], first: CardId| {
            let mut g = Game::traits(&["Dame Anna"], &["Sewers"], &[]);
            g.own(owner, id::SEWERS);
            g.arrange(P0, hand, &[], &[], &[]);
            g.arrange(P1, theirs, &[first, id::COPPER], &[], &[]);
            g.action_phase();
            g.play(M);
            g
        };
        let mut g = ready(P1, &[M], &[id::SIR_DESTRY, id::ESTATE], id::GOLD);
        g.step(card(id::SEWERS));
        g.step(card(id::SIR_DESTRY));
        assert!(out(&g, id::GOLD) && out(&g, id::SIR_DESTRY) && g.count(Loc::InPlay(P0), M) == 1);

        let mut g = ready(P0, &[M, id::ESTATE, id::SILVER], &[], id::SIR_DESTRY);
        assert_eq!((out(&g, M), g.asks().map(|a| a.0)), (true, Some(P0)));
        g.step(card(id::SEWERS));
        g.step(card(id::SILVER));
        assert!(out(&g, id::SILVER) && g.count(Loc::Hand(P0), id::ESTATE) == 1);
    }

    /// Two worlds that differ only in the two cards under the top one of the victim's deck look the
    /// same to the attacker until they are shown.
    #[test]
    fn the_attacker_learns_the_cards_when_they_are_shown() {
        let world = |under: CardId, last: CardId| ready(&[], &[M], &[id::COPPER, under, last]);
        let (mut a, mut b) = (world(id::GOLD, id::SILVER), world(id::SILVER, id::GOLD));
        assert_eq!(a.s.observe(P0), b.s.observe(P0));
        a.play(M);
        b.play(M);
        assert_ne!(a.s.observe(P0), b.s.observe(P0));
    }
}
