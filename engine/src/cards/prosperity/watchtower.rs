//! Played: its player draws up to six cards in hand. When its holder gains a card, on any player's
//! turn, it may be shown from hand to trash that card or put it on top of the deck; it stays in
//! hand (Prosperity-2022 p.7).

use crate::card::prelude::*;

pub(crate) struct Watchtower;

impl Behavior for Watchtower {
    const ID: CardId = id::WATCHTOWER;
    const PLAY: Option<PlayFn<Self>> = Some(play);
    const TRIGGERS: &'static [Trigger<Self>] =
        &[Trigger { when: When::Gain, live: Live::Hand, optional: true, fire: react }];
    /// Showing it once the card has gone would do nothing, so it is not offered (Q-0410).
    const WANTS: Option<WantsFn> = Some(|_, f| f.lies);
}

fn play(h: Hook<'_, Watchtower>, me: Me) {
    let short = 6u16.saturating_sub(h.hand_size(me.owner()));
    if short > 0 {
        h.plan().draw_up(me.owner(), short as u8);
    }
}

fn react(h: Hook<'_, Watchtower>, f: Fired) {
    let Some(tower) = f.card() else { return };
    let mut p = h.plan();
    p.reveal(f.player, tower);
    p.ask(Send { owner: f.player });
}

modes!(
    pub(crate) enum Where {
        Trash,
        DeckTop,
    }
);

/// Where the gained card goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Send {
    owner: Player,
}

impl Decide<Watchtower> for Send {
    type Answer = Where;

    fn subject(&self) -> Player {
        self.owner
    }

    fn among(&self, _s: &State) {}

    fn resume(self, h: Hook<'_, Watchtower>, a: Where) {
        h.plan().take_moved(match a {
            Where::Trash => TakeTo::Trash,
            Where::DeckTop => TakeTo::DeckTop,
        });
    }
}

frames!(Watchtower => enum Frame {
    ask Send(Send),
});
holds!(Send { owner });

#[cfg(test)]
mod tests {
    use super::Watchtower;
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;
    use crate::turn::{GainTo, Step, TakeTo};

    const PILES: [&str; 10] = [
        "Watchtower",
        "Workshop",
        "Artisan",
        "Haggler",
        "Collection",
        "Port",
        "Squire",
        "Den of Sin",
        "Tunnel",
        "Witch",
    ];
    const TOWER: Choice = Choice::Card(id::WATCHTOWER);
    const TRASH: Choice = Choice::Mode(0);
    const DECK: Choice = Choice::Mode(1);
    const WINDOW: Asker = Asker::Turn(Phase::Action);
    const WHERE: Option<(Player, Asker, u8)> = Some((P0, Asker::Card(id::WATCHTOWER), 0));

    /// P0 has played Workshop beside `hand` and gained `c` with it.
    fn gained(hand: &[CardId], c: CardId) -> Game {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[&[id::WORKSHOP], hand].concat(), &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::WORKSHOP);
        g.step(card(c));
        g
    }

    /// Prosperity-2022 p.7: up to six in hand; with six or more nothing is drawn, and a short deck
    /// ends it.
    #[test]
    fn it_draws_up_to_six_in_hand() {
        for (others, deck, end) in [(4, 9, 6), (0, 9, 6), (6, 9, 6), (8, 9, 8), (1, 3, 4)] {
            let mut g = Game::new(&PILES);
            let hand = [vec![id::WATCHTOWER], vec![id::COPPER; others]].concat();
            g.arrange(P0, &hand, &[], &vec![id::SILVER; deck], &[]);
            g.action_phase();
            g.play(id::WATCHTOWER);
            assert_eq!(g.size(Loc::Hand(P0)), end, "{others} others");
        }
    }

    /// The same page: shown when a card is gained, it trashes the card or puts it on the deck, and
    /// stays in hand. Not shown, the card stays where it is. Everybody sees where it goes.
    #[test]
    fn a_gained_card_goes_to_the_trash_or_onto_the_deck() {
        let g = gained(&[id::WATCHTOWER], id::SILVER);
        assert_eq!((g.asks(), offered(&g.legal())), (Some((P0, WINDOW, 1)), vec![None, Some("Watchtower")]));
        for (a, at) in [(None, Loc::Discard(P0)), (Some(TRASH), Loc::Trash), (Some(DECK), Loc::Deck(P0))] {
            let mut g = g;
            let before = g.count(Loc::Trash, id::SILVER);
            match a {
                None => g.step(Choice::Stop),
                Some(a) => {
                    g.step(TOWER);
                    assert_eq!((g.asks(), g.seen(P1, Loc::Hand(P0), id::WATCHTOWER)), (WHERE, 1));
                    g.step(a);
                }
            }
            let want = if at == Loc::Trash { before + 1 } else { 1 };
            assert_eq!((g.count(at, id::SILVER), g.count(Loc::Hand(P0), id::WATCHTOWER)), (want, 1), "{a:?}");
            assert_eq!(g.size(Loc::Discard(P0)), u16::from(a.is_none()));
            assert!(g.past_actions(), "{a:?}: {:?}", g.asks());
            assert_eq!(g.known(P1, Loc::Deck(P0)), u16::from(a == Some(DECK)), "{a:?}");
        }
    }

    /// A second one would find the card gone: neither copy is offered again.
    #[test]
    fn a_card_moved_once_is_moved_no_more() {
        for a in [TRASH, DECK] {
            let mut g = gained(&[id::WATCHTOWER; 2], id::SILVER);
            g.step(TOWER);
            g.step(a);
            assert!(g.past_actions(), "{a:?}");
        }
    }

    /// The effects of a window that move its card, run one after another on one gain: the first
    /// finds it, the others do nothing, though the pile and the hand hold another of its kind.
    #[test]
    fn two_effects_that_want_the_card_the_second_finds_it_gone() {
        let takes = [TakeTo::Trash, TakeTo::DeckTop, TakeTo::Hand].map(|to| Step::TakeMoved { to });
        for first in takes {
            for second in takes.into_iter().chain([Step::PlayMoved, Step::RevealMoved]) {
                let mut g = Game::new(&PILES);
                g.arrange(P0, &[id::WORKSHOP, id::WATCHTOWER, id::SILVER], &[id::COPPER; 6], &[], &[id::SILVER]);
                g.action_phase();
                g.play(id::WORKSHOP);
                g.step(card(id::SILVER));
                assert_eq!(g.count(Loc::Discard(P0), id::SILVER), 2);
                g.run_steps(&[first]);
                let once = g;
                g.run_steps(&[second]);
                for p in [P0, P1] {
                    assert!(g.s.observe(p) == once.s.observe(p), "{first:?} then {second:?}");
                }
                assert_eq!(g.count(Loc::Discard(P0), id::SILVER), 1, "the other Silver stays");
            }
        }
    }

    /// Played twice or by another card or Way, up to six in hand.
    #[test]
    fn every_way_of_playing_it_draws_up_to_six() {
        for &host in Host::of(id::WATCHTOWER) {
            let mut g = hosted(host, id::WATCHTOWER, &[id::COPPER], &[]);
            host.again(&mut g);
            assert_eq!(g.size(Loc::Hand(P0)), 6, "{host:?}");
        }
        let played = commanded(id::WATCHTOWER, &[id::COPPER], &[id::COPPER; 12]);
        assert_eq!(played.len(), 4);
        for (by, g) in played {
            assert_eq!(g.size(Loc::Hand(P0)), 6, "{by:?}");
        }
    }

    /// A gain made by a card that another card or Way plays opens the window, once for each of the
    /// plays, and the Watchtower stays in hand.
    #[test]
    fn it_answers_each_gain_of_a_card_played_by_another() {
        let answer = |g: &mut Game, how: &str| {
            g.step(card(id::SILVER));
            assert_eq!(offered(&g.legal()), vec![None, Some("Watchtower")], "{how}");
            g.step(TOWER);
            g.step(TRASH);
        };
        let beside = ["Watchtower"];
        for &host in Host::of(id::WORKSHOP) {
            let mut g = hosted_beside(&beside, host, id::WORKSHOP, &[id::WATCHTOWER], &[]);
            for n in 0..host.plays() {
                if n == 1 {
                    host.again(&mut g);
                }
                answer(&mut g, &format!("{host:?}"));
            }
            assert_eq!(u16::from(g.count(Loc::Trash, id::SILVER)), host.plays(), "{host:?}");
        }
        for (by, mut g) in commanded_beside(&beside, id::WORKSHOP, &[id::WATCHTOWER], &[]) {
            answer(&mut g, by.name());
            assert_eq!(g.count(Loc::Trash, id::SILVER), 1, "{by:?}");
        }
    }

    /// A Reckless Workshop gains twice and the window opens twice; a Reckless Watchtower draws up
    /// to six and goes back to its pile.
    #[test]
    fn beside_reckless() {
        let mut g = Game::traits(&["Watchtower", "Workshop"], &["Reckless"], &[("Reckless", "Workshop")]);
        g.arrange(P0, &[id::WORKSHOP, id::WATCHTOWER], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::WORKSHOP);
        for _ in 0..2 {
            g.step(card(id::SILVER));
            g.step(TOWER);
            g.step(DECK);
        }
        assert_eq!(g.count(Loc::Deck(P0), id::SILVER), 2);

        let mut g = Game::traits(&["Watchtower"], &["Reckless"], &[("Reckless", "Watchtower")]);
        g.arrange(P0, &[id::WATCHTOWER], &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        let pile = g.count(Loc::Supply, id::WATCHTOWER);
        g.play(id::WATCHTOWER);
        assert_eq!(g.size(Loc::Hand(P0)), 6);
        g.next_turn();
        assert_eq!(g.count(Loc::Supply, id::WATCHTOWER), pile + 1);
    }

    /// An Estate that inherited it plays it (`hosted`), and in hand is no Watchtower: Estates get
    /// its play alone (`docs/rules/cards/adventures.md`, Inheritance).
    #[test]
    fn an_estate_that_inherited_it_does_not_react() {
        let mut g = Game::inheriting(id::WATCHTOWER, &[id::ESTATE], &[id::COPPER; 6]);
        let silver = g.slot(id::SILVER);
        g.run_steps(&[Step::Gain { player: P0, card: silver, to: GainTo::Discard, own: true, bought: false }]);
        assert_eq!(g.asks(), Some((P0, WINDOW, 0)), "no window");
        assert_eq!(g.count(Loc::Discard(P0), id::SILVER), 1);
    }

    /// The windows of a moved card stack one over another: a Market Square for each Gold trashed,
    /// and a Tunnel's window for each copy discarded at once, under setup's bound.
    #[test]
    fn the_stacked_windows_stay_under_the_bound() {
        let piles = ["Watchtower", "Market Square", "Forge", "Tunnel", "Cellar"];
        let bound = Kingdom::from_names(&piles, &[]).expect("a kingdom").stack_bound();
        let mut g = Game::new(&piles);
        let mut hand = [id::MARKET_SQUARE; 9];
        hand[..2].copy_from_slice(&[id::FORGE, id::WATCHTOWER]);
        g.arrange(P0, &hand, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::FORGE);
        g.step(card(id::MARKET_SQUARE));
        g.close(id::FORGE);
        while g.turn().2 == 1 && g.asks().is_some_and(|a| a.2 > 0 || a.1 == Asker::Card(id::WATCHTOWER)) {
            let legal = g.legal();
            let next = [TOWER, card(id::MARKET_SQUARE), TRASH].into_iter().find(|c| legal.contains(c));
            g.step(next.unwrap_or(legal[0]));
        }
        assert!(g.max.stack > 12, "{}", g.max.stack);
        assert!(usize::from(g.max.stack) <= bound, "{} frames over {bound}", g.max.stack);

        let mut g = Game::new(&piles);
        let mut hand = [id::TUNNEL; 9];
        hand[0] = id::CELLAR;
        g.arrange(P0, &hand, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.play(id::CELLAR);
        for _ in 0..8 {
            g.step(card(id::TUNNEL));
        }
        g.close(id::CELLAR);
        while g.legal().contains(&card(id::TUNNEL)) {
            g.step(card(id::TUNNEL));
        }
        assert_eq!(g.count(Loc::Discard(P0), id::GOLD), 8);
        assert!(usize::from(g.max.stack) <= bound, "{} frames over {bound}", g.max.stack);
    }

    /// A card gained to the hand and played from there has left the place, like any other: its window
    /// offers nothing though another copy comes to the hand, by a gain or by a draw of the card itself.
    #[test]
    fn a_card_played_from_where_it_was_gained_is_out_of_reach() {
        for (c, again) in [(id::SILVER, true), (id::LABORATORY, false)] {
            let mut g = Game::new(&["Watchtower", "Laboratory"]);
            g.arrange(P0, &[id::WATCHTOWER], &[id::LABORATORY, id::COPPER, id::COPPER], &[], &[]);
            g.action_phase();
            let card = g.slot(c);
            let gain = Step::Gain { player: P0, card, to: GainTo::Hand, own: true, bought: false };
            g.run_steps(&[gain]);
            assert!(g.legal().contains(&TOWER));
            let from = Loc::Hand(P0);
            g.run_steps(&[Step::Play { owner: P0, card, from, by: None, times: 1, repeats_last: true }]);
            if again {
                g.run_steps(&[gain]);
                g.step(Choice::Stop);
            }
            assert_eq!((g.count(from, c), g.count(Loc::InPlay(P0), c)), (1, 1), "{c:?}");
            assert_eq!(g.asks(), Some((P0, WINDOW, 0)), "{c:?}: no window asks");
        }
    }

    /// The verbs for the cards to come: into the hand, played, set aside, and a gain from the trash.
    #[test]
    fn the_card_goes_to_the_hand_or_into_play() {
        let mut g = gained(&[id::WATCHTOWER], id::SILVER);
        let coins = g.coins();
        let mut hand = g;
        hand.run_plan::<Watchtower>(|mut p| {
            p.take_moved(TakeTo::Hand);
        });
        assert_eq!((hand.count(Loc::Hand(P0), id::SILVER), hand.size(Loc::Discard(P0))), (1, 0));
        assert_eq!(hand.seen(P1, Loc::Hand(P0), id::SILVER), 1, "in sight of both");
        g.run_plan::<Watchtower>(|mut p| {
            p.play_moved();
        });
        assert_eq!((g.count(Loc::InPlay(P0), id::SILVER), g.coins()), (1, coins + 2));
        assert_eq!((g.size(Loc::Discard(P0)), g.played(id::SILVER)), (0, 1));

        let mut g = gained(&[id::WATCHTOWER], id::SILVER);
        let group = g.s.free_group(P0);
        g.run_plan::<Watchtower>(|mut p| {
            p.take_moved(TakeTo::Aside(group));
        });
        assert_eq!((g.count(Loc::Waiting(group), id::SILVER), g.size(Loc::Discard(P0))), (1, 0));
        assert_eq!(g.seen(P1, Loc::Waiting(group), id::SILVER), 1, "face up");
    }

    /// A gain from the trash is a gain: the window opens, and the card's own trigger acts.
    #[test]
    fn a_gain_from_the_trash_opens_the_window() {
        let mut g = Game::new(&PILES);
        g.arrange(P0, &[id::WATCHTOWER], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.drain(id::PORT, 2);
        let port = g.slot(id::PORT);
        let left = g.count(Loc::Supply, id::PORT);
        g.run_plan::<Watchtower>(|mut p| {
            p.gain_from_trash(P0, port, GainTo::Hand);
        });
        assert_eq!((g.count(Loc::Trash, id::PORT), g.count(Loc::Hand(P0), id::PORT)), (1, 1));
        assert_eq!(offered(&g.legal()), vec![Some("Port"), Some("Watchtower")]);
        g.step(card(id::PORT));
        assert_eq!(g.count(Loc::Supply, id::PORT), left - 1, "the second one comes from the pile");
        for c in [id::GOLD, id::WITCH] {
            let k = g.slot(c);
            let mut none = g;
            none.run_plan::<Watchtower>(|mut p| {
                p.gain_from_trash(P0, k, GainTo::Hand);
            });
            assert_eq!(none.count(Loc::Hand(P0), c), 0, "none there");
        }
    }

    /// Prosperity-2022 p.2: the listeners that move nothing act on a card that has gone. Haggler and
    /// Watchtower act on one purchase in either order.
    #[test]
    fn the_listeners_act_on_a_card_that_has_gone() {
        for tower_first in [true, false] {
            let mut g = Game::new(&PILES);
            g.arrange(P0, &[id::HAGGLER, id::COLLECTION, id::WATCHTOWER], &[], &[], &[]);
            g.action_phase();
            g.play(id::HAGGLER);
            g.until(P0, Phase::Treasure);
            g.step(card(id::COLLECTION));
            g.until(P0, Phase::Buy);
            g.step(card(id::WORKSHOP));
            let trashed = g.count(Loc::Trash, id::WORKSHOP);
            assert_eq!(offered(&g.legal()), vec![Some("Watchtower"), Some("Haggler"), Some("Collection")]);
            let mut order = [card(id::WATCHTOWER), card(id::COLLECTION), card(id::HAGGLER)];
            if !tower_first {
                order.reverse();
            }
            for c in order {
                // The last one left is required, and runs unasked.
                if g.legal().contains(&c) {
                    g.step(c);
                }
                if c == TOWER {
                    g.step(TRASH);
                }
                if c == card(id::HAGGLER) {
                    g.step(card(id::COPPER));
                    g.step(Choice::Stop);
                }
            }
            assert_eq!(g.vp_tokens(), [1, 0], "{tower_first}");
            assert_eq!(g.count(Loc::Trash, id::WORKSHOP), trashed + 1, "{tower_first}");
            assert_eq!(g.count(Loc::Discard(P0), id::COPPER), 1, "{tower_first}");
        }
    }

    /// `docs/rules/turn-structure.md` W9: the own trigger of a card it trashes still acts, and the
    /// trashed card's trigger for a trash too.
    #[test]
    fn the_own_triggers_of_a_card_it_trashes_act() {
        let mut g = gained(&[id::WATCHTOWER], id::PORT);
        assert_eq!(offered(&g.legal()), vec![Some("Port"), Some("Watchtower")]);
        g.step(TOWER);
        g.step(TRASH);
        assert_eq!((g.asks(), offered(&g.legal())), (Some((P0, WINDOW, 1)), vec![None, Some("Watchtower")]));
        assert_eq!([Loc::Trash, Loc::Discard(P0)].map(|at| g.count(at, id::PORT)), [1, 1], "the second Port");

        let mut g = gained(&[id::WATCHTOWER], id::SQUIRE);
        g.step(TOWER);
        g.step(TRASH);
        // The trashed Squire gains the one Attack there is.
        assert_eq!((g.asks(), g.count(Loc::Discard(P0), id::WITCH)), (Some((P0, WINDOW, 1)), 1));
        g.step(TOWER);
        g.step(DECK);
        assert_eq!((g.count(Loc::Deck(P0), id::WITCH), g.past_actions()), (1, true));
    }

    /// Prosperity-2022 p.7: a card gained to the hand or onto the deck too, itself among them.
    #[test]
    fn it_takes_a_card_from_the_hand_and_from_the_deck() {
        for c in [id::SILVER, id::DEN_OF_SIN, id::WATCHTOWER] {
            let mut g = Game::new(&PILES);
            let hand: &[CardId] = if c == id::WATCHTOWER { &[] } else { &[id::WATCHTOWER] };
            g.arrange(P0, &[&[id::ARTISAN, id::COPPER], hand].concat(), &[], &[], &[]);
            g.action_phase();
            g.play(id::ARTISAN);
            g.step(card(c));
            assert_eq!(offered(&g.legal()), vec![None, Some("Watchtower")]);
            let mine = g.count(Loc::Hand(P0), c);
            g.step(TOWER);
            g.step(TRASH);
            assert_eq!((g.count(Loc::Hand(P0), c), g.count(Loc::Trash, c)), (mine - 1, 1), "{c:?}");
        }
        let mut g = gained(&[id::WATCHTOWER], id::SILVER);
        let silver = g.slot(id::SILVER);
        g.step(Choice::Stop);
        g.run_steps(&[Step::Gain { player: P0, card: silver, to: GainTo::DeckTop, own: true, bought: false }]);
        let mut stays = g;
        for (g, a, on_deck) in [(&mut stays, DECK, 1), (&mut g, TRASH, 0)] {
            g.step(TOWER);
            g.step(a);
            assert_eq!(g.count(Loc::Deck(P0), id::SILVER), on_deck);
        }
    }

    /// `docs/rules/cards/hinterlands.md`: a card others cover in the discard pile is found there. On
    /// the deck a covered one is lost, and so is one the discard pile was shuffled with.
    #[test]
    fn what_covers_or_shuffles_the_card() {
        let ready = |to| {
            let mut g = gained(&[id::WATCHTOWER], id::SQUIRE);
            g.step(Choice::Stop);
            let silver = g.slot(id::SILVER);
            g.run_steps(&[Step::Gain { player: P0, card: silver, to, own: true, bought: false }]);
            g
        };
        let after = |mut g: Game, st: Step| {
            g.run_steps(&[st]);
            g.asks().is_some_and(|(_, _, i)| i == 1) && g.legal().contains(&TOWER)
        };
        let copper = ready(GainTo::Discard).slot(id::COPPER);
        let cover = |to| Step::Gain { player: P0, card: copper, to, own: true, bought: false };
        // The window of the card that covers it comes first.
        let under = |to| {
            let mut g = ready(to);
            g.run_steps(&[cover(to)]);
            g.step(Choice::Stop);
            g.legal().contains(&TOWER)
        };
        assert!(under(GainTo::Discard), "covered in the discard pile");
        assert!(!under(GainTo::DeckTop), "covered on the deck");
        assert!(after(ready(GainTo::DeckTop), cover(GainTo::Discard)));
        let mut g = ready(GainTo::DeckTop);
        // The cover is gone again before the window below asks.
        g.run_steps(&[cover(GainTo::DeckTop), Step::DiscardFromDeck { player: P0, i: 0 }]);
        g.step(Choice::Stop);
        assert!(!g.legal().contains(&TOWER), "covered on the deck and uncovered again");
        let g = ready(GainTo::Discard);
        let draw = Step::Draw { player: P0, left: 10, kind: crate::turn::Drawing::UpTo };
        assert!(!after(g, draw), "shuffled into the deck");
    }

    /// On the other player's turn, a Curse from their Witch.
    #[test]
    fn it_answers_a_gain_in_the_other_player_s_turn() {
        for (a, at) in [(TRASH, Loc::Trash), (DECK, Loc::Deck(P1))] {
            let mut g = Game::new(&PILES);
            g.arrange(P0, &[id::WITCH], &[id::COPPER; 4], &[], &[]);
            g.arrange(P1, &[id::WATCHTOWER], &[id::COPPER; 4], &[], &[]);
            g.action_phase();
            g.play(id::WITCH);
            assert_eq!((g.asks(), offered(&g.legal())), (Some((P1, WINDOW, 1)), vec![None, Some("Watchtower")]));
            g.step(TOWER);
            assert_eq!(g.asks(), Some((P1, Asker::Card(id::WATCHTOWER), 0)));
            g.step(a);
            assert_eq!((g.count(at, id::CURSE), g.size(Loc::Discard(P1))), (1, 0));
            assert_eq!(g.known(P0, Loc::Deck(P1)), u16::from(a == DECK), "P0 knows what lies on the deck");
        }
    }

    /// `docs/rules/cards/prosperity.md`: in a possessed turn the possessor gains, so the possessor's
    /// Watchtower answers and the possessed player's does not.
    #[test]
    fn in_a_possessed_turn_the_possessor_s_answers() {
        for mine in [true, false] {
            let piles = ["Watchtower", "Workshop", "Den of Sin"];
            let mut g = possessed(&piles, &[id::WORKSHOP, id::WATCHTOWER], &[]);
            let held = if mine { [id::WATCHTOWER] } else { [id::COPPER] };
            g.arrange(P0, &held, &[id::COPPER; 4], &[], &[]);
            g.play(id::WORKSHOP);
            g.step(card(id::SILVER));
            if !mine {
                assert_eq!((g.asks().map(|a| a.2), g.count(Loc::Discard(P0), id::SILVER)), (Some(0), 1));
                continue;
            }
            assert_eq!((g.asks(), g.actor()), (Some((P0, WINDOW, 1)), Some(P0)));
            g.step(TOWER);
            g.step(TRASH);
            assert_eq!((g.count(Loc::Trash, id::SILVER), g.size(Loc::Discard(P0))), (1, 0));
            assert_eq!(g.size(Loc::PossessedTrash(P1)), 0, "it was the possessor's card");
        }
    }

    /// The card shown and where the other goes are public; the rest of the hand and the deck stay
    /// hidden.
    #[test]
    fn its_answers_show_nothing_of_the_hand_or_the_deck() {
        for a in [TRASH, DECK] {
            let pair = worlds(&PILES, id::GOLD, id::SILVER, |g, x, y| {
                let top = [x, id::COPPER, id::COPPER, id::COPPER, id::COPPER, y];
                g.arrange(P0, &[id::WORKSHOP, id::WATCHTOWER], &top, &[id::COPPER; 4], &[]);
                g.action_phase();
            });
            let mut answers = vec![card(id::WORKSHOP), card(id::SILVER), TOWER, a].into_iter();
            alike(P1, pair, 0, move |g| answers.next().unwrap_or_else(|| rest(g)));
        }
    }

    fn rest(g: &Game) -> Choice {
        let legal = g.legal();
        if legal.contains(&Choice::Stop) {
            Choice::Stop
        } else {
            legal[0]
        }
    }
}
