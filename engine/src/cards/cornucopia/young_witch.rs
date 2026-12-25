//! Two cards, then two discarded together; the opponent gains a Curse unless it shows a Bane from hand
//! (CornucopiaGuilds-2024 p.8). The Bane is every card of the pile setup added for Young Witch.

use crate::card::prelude::*;

pub(crate) struct YoungWitch;

impl Behavior for YoungWitch {
    const ID: CardId = id::YOUNG_WITCH;
    const PLAY: Option<PlayFn<Self>> = Some(play);
}

fn play(h: Hook<'_, YoungWitch>, me: Me) {
    let mut p = h.plan();
    p.draw(me.owner(), 2);
    p.pick(DiscardTwo { owner: me.owner() });
    p.attack_others(me, Hit);
}

/// Two cards, or the whole of a smaller hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DiscardTwo {
    owner: Player,
}

impl Selects<YoungWitch> for DiscardTwo {
    fn subject(&self) -> Player {
        self.owner
    }

    fn set(&self, _s: &State) -> SetSpec {
        SetSpec { from: Loc::Hand(self.owner), min: 2, max: 2 }
    }

    fn take(self, h: Hook<'_, YoungWitch>, sel: Selection) -> Spent {
        h.plan().discard_selected(sel)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Hit;

impl Victim<YoungWitch> for Hit {
    fn hit(self, h: Hook<'_, YoungWitch>, _attacker: Me, victim: Player) {
        h.plan().ask(ShowBane { victim });
    }
}

/// The victim may show a Bane, which stays in hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ShowBane {
    victim: Player,
}

impl Decide<YoungWitch> for ShowBane {
    type Answer = Option<Slot>;

    fn subject(&self) -> Player {
        self.victim
    }

    fn among(&self, _s: &State) -> Among {
        Among::hand(self.victim)
    }

    fn allows(&self, s: &State, a: Option<Slot>) -> bool {
        a.is_none_or(|card| s.added_for(id::YOUNG_WITCH, card))
    }

    fn resume(self, h: Hook<'_, YoungWitch>, a: Option<Slot>) {
        let curse = h.state().slot_of(id::CURSE);
        let mut p = h.plan();
        match (a, curse) {
            (Some(bane), _) => {
                p.reveal(self.victim, bane);
            }
            (None, Some(curse)) => {
                p.gain(self.victim, curse, GainTo::Discard);
            }
            (None, None) => {}
        }
    }
}

frames!(YoungWitch => enum Frame {
    then Each(EachOther<Hit>),
    pick DiscardTwo(DiscardTwo),
    ask ShowBane(ShowBane),
});
holds!(Hit {});
holds!(DiscardTwo { owner });
holds!(ShowBane { victim });

#[cfg(test)]
mod tests {
    use crate::selfcheck::kit::*;
    use crate::setup::{Kingdom, SetupError};

    const PILES: [&str; 5] = ["Young Witch", "Throne Room", "Village", "Smithy", "Possession"];
    const ASKS: Option<(Player, Asker, u8)> = Some((P1, Asker::Card(id::YOUNG_WITCH), 2));

    fn game(bane: &str) -> Game {
        let k = Kingdom::from_names(&PILES, &[]).and_then(|k| k.with_added("Young Witch", bane));
        Game::of(k.expect("a Bane that fits"), Rules::default(), 17)
    }

    /// P0 plays a Young Witch from `hand` and discards two Coppers; P1 holds `theirs`.
    fn played(bane: &str, theirs: &[CardId]) -> Game {
        let mut g = game(bane);
        g.arrange(P0, &[id::YOUNG_WITCH, id::COPPER, id::COPPER], &[id::GOLD, id::SILVER], &[], &[]);
        g.arrange(P1, theirs, &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::YOUNG_WITCH);
        g
    }

    fn discard_two(g: &mut Game) {
        g.step(card(id::COPPER));
        g.step(card(id::COPPER));
    }

    fn curses(g: &Game, p: Player) -> u8 {
        g.count(Loc::Discard(p), id::CURSE)
    }

    /// CornucopiaGuilds-2024 p.8: two cards, two discarded, then a Curse for a player without a Bane.
    #[test]
    fn without_a_bane_the_other_player_gains_a_curse() {
        let mut g = played("Hamlet", &[id::VILLAGE]);
        assert_eq!((g.size(Loc::Hand(P0)), curses(&g, P1)), (4, 0));
        discard_two(&mut g);
        assert_eq!((g.size(Loc::Hand(P0)), curses(&g, P1), curses(&g, P0)), (2, 1, 0));
        assert_eq!(g.count(Loc::Discard(P0), id::COPPER), 2);
    }

    /// The same page: a Bane shown stays in hand and stops the Curse; it may be kept back. Each play
    /// asks again.
    #[test]
    fn a_bane_shown_stops_the_curse_and_stays() {
        let mut g = played("Hamlet", &[id::HAMLET, id::VILLAGE]);
        discard_two(&mut g);
        assert_eq!((g.asks(), offered(&g.legal())), (ASKS, vec![None, Some("Hamlet")]));
        assert_eq!(g.seen(P0, Loc::Hand(P1), id::HAMLET), 0);
        let mut silent = g;
        silent.step(Choice::Stop);
        assert_eq!((curses(&silent, P1), silent.seen(P0, Loc::Hand(P1), id::HAMLET)), (1, 0));
        g.step(card(id::HAMLET));
        assert_eq!((curses(&g, P1), g.count(Loc::Hand(P1), id::HAMLET)), (0, 1));
        assert_eq!(g.seen(P0, Loc::Hand(P1), id::HAMLET), 1, "both know the card shown");

        let mut g = game("Hamlet");
        g.arrange(P0, &[id::THRONE_ROOM, id::YOUNG_WITCH], &[id::COPPER; 6], &[], &[]);
        g.arrange(P1, &[id::HAMLET], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::THRONE_ROOM);
        g.step(card(id::YOUNG_WITCH));
        for (answer, due) in [(card(id::HAMLET), 0), (Choice::Stop, 1)] {
            while g.asks() != ASKS {
                g.step(card(id::COPPER));
            }
            g.step(answer);
            assert_eq!(curses(&g, P1), due);
        }
    }

    /// The same page: a Moat is shown before anything else happens, and then no Bane is asked for. A
    /// Moat that is the Bane does both.
    #[test]
    fn a_moat_answers_first() {
        let mut g = played("Moat", &[id::MOAT]);
        assert_eq!((g.size(Loc::Hand(P0)), offered(&g.legal())), (2, vec![None, Some("Moat")]));
        let mut let_in = g;
        g.step(card(id::MOAT));
        g.close(id::MOAT);
        discard_two(&mut g);
        assert_eq!((curses(&g, P1), g.actor()), (0, Some(P0)));
        let_in.step(Choice::Stop);
        discard_two(&mut let_in);
        assert_eq!(let_in.asks(), ASKS);
    }

    /// The same page: with fewer than two cards in hand all of them are discarded, and with no Curse
    /// left none is gained.
    #[test]
    fn a_small_hand_and_an_empty_pile() {
        let mut g = game("Hamlet");
        g.drain(id::CURSE, 10);
        g.arrange(P0, &[id::YOUNG_WITCH], &[id::GOLD], &[], &[]);
        g.arrange(P1, &[id::VILLAGE], &[], &[], &[]);
        g.action_phase();
        g.play(id::YOUNG_WITCH);
        while g.asks().is_some_and(|a| a.1 == Asker::Card(id::YOUNG_WITCH)) {
            g.step(card(id::GOLD));
        }
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Discard(P0), id::GOLD), curses(&g, P1)), (0, 1, 0));
    }

    /// Every card of a pile of several kinds is the Bane.
    #[test]
    fn each_card_of_a_split_pile_is_the_bane() {
        for bane in [id::SETTLERS, id::BUSTLING_VILLAGE] {
            let mut g = played("Settlers", &[bane]);
            discard_two(&mut g);
            assert_eq!((g.asks(), g.legal()), (ASKS, vec![Choice::Stop, card(bane)]));
        }
    }

    /// The same document p.2: the Bane is an eleventh pile, with its own setup, that a Trait can be on;
    /// it costs two or three coins and nothing else, and a game without one does not start.
    #[test]
    fn the_bane_is_a_pile_of_the_kingdom() {
        let ten =
            ["Young Witch", "Village", "Smithy", "Moat", "Market", "Mine", "Militia", "Chapel", "Cellar", "Bandit"];
        let k = Kingdom::from_names(&ten, &[]).expect("runs");
        let refused = |k: Result<Kingdom, SetupError>| matches!(k, Err(SetupError::Added { .. }));
        assert!(refused(k.start(Rules::default(), &mut crate::chance::Rng::new(1)).map(|_| k)));
        for wrong in ["Festival", "Shepherd", "University"] {
            assert!(refused(k.with_added("Young Witch", wrong)), "{wrong}");
        }
        assert_eq!(k.with_added("Young Witch", "Moat"), Err(SetupError::Duplicate(id::MOAT)));
        assert!(refused(k.with_added("Village", "Hamlet")));
        let with = k.with_added("Young Witch", "Fool").expect("three coins");
        assert!(refused(with.with_added("Young Witch", "Hamlet")), "one Bane");
        let g = Game::of(with, Rules::default(), 17);
        assert_eq!((g.count(Loc::Supply, id::FOOL), g.s.in_supply(g.slot(id::FOOL))), (10, true));
        assert_eq!(g.s.owned_named(P0, id::LUCKY_COIN), 1, "the Bane's Heirloom");
        let cheap = k.with_added("Young Witch", "Hamlet").and_then(|k| k.with_trait("Cheap", "Hamlet"));
        let g = Game::of(cheap.expect("the Bane takes a Trait"), Rules::default(), 17);
        assert_eq!(g.s.cost_of(g.slot(id::HAMLET)).coins, 1);
    }

    /// In a possessed turn the possessor is the other player, who may show a Bane.
    #[test]
    fn in_a_possessed_turn_the_possessor_is_attacked() {
        let mut g = game("Hamlet");
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::YOUNG_WITCH, id::COPPER, id::COPPER], &[id::COPPER; 6], &[], &[]);
        g.next_turn();
        g.arrange(P0, &[id::VILLAGE], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        g.play(id::YOUNG_WITCH);
        while g.asks().is_some_and(|a| a.1 == Asker::Card(id::YOUNG_WITCH)) {
            g.step(card(id::COPPER));
        }
        assert_eq!((curses(&g, P0), curses(&g, P1)), (1, 0));
    }

    /// The draw is the player's alone, and so are the cards discarded under the top one.
    #[test]
    fn the_draw_is_hidden() {
        let [mut a, mut b] = [(id::GOLD, id::SILVER), (id::SILVER, id::GOLD)].map(|(x, y)| {
            let mut g = game("Hamlet");
            g.arrange(P0, &[id::YOUNG_WITCH, x], &[y, id::COPPER, id::COPPER], &[], &[]);
            g.arrange(P1, &[id::VILLAGE], &[id::COPPER; 6], &[], &[]);
            g.action_phase();
            g
        });
        for g in [&mut a, &mut b] {
            g.play(id::YOUNG_WITCH);
        }
        assert!(a.s.observe(P1) == b.s.observe(P1));
    }
    /// Each way of playing it attacks as often as it is played: once from the Supply by Overlord and
    /// Band of Misfits and by an Estate under Inheritance, twice with a Royal Carriage, and twice
    /// within one play when it is Reckless.
    #[test]
    fn each_way_of_playing_it_asks_for_the_bane_each_time() {
        let hosts = [
            (id::OVERLORD, 1),
            (id::BAND_OF_MISFITS, 1),
            (id::ESTATE, 1),
            (id::ROYAL_CARRIAGE, 2),
            (id::YOUNG_WITCH, 2),
        ];
        for (host, due) in hosts {
            let piles = ["Young Witch", "Overlord", "Band of Misfits", "Royal Carriage", "Village"];
            let mut k =
                Kingdom::from_names(&piles, &["Inheritance"]).and_then(|k| k.with_added("Young Witch", "Hamlet"));
            if host == id::YOUNG_WITCH {
                k = k.and_then(|k| k.with_trait("Reckless", "Young Witch"));
            }
            let mut g = Game::of(k.expect("runs"), Rules::default(), 17);
            let heir = g.slot(id::YOUNG_WITCH);
            if host == id::ESTATE {
                g.run_steps(&[crate::turn::Step::Inherit { player: P0, card: Some(heir) }]);
            }
            let first = if host == id::ROYAL_CARRIAGE { id::YOUNG_WITCH } else { host };
            g.arrange(P0, &[first], &[id::COPPER; 10], &[], &[]);
            g.arrange(P1, &[id::HAMLET], &[id::COPPER; 6], &[], &[]);
            if host == id::ROYAL_CARRIAGE {
                g.to_mat(P0, id::ROYAL_CARRIAGE);
            }
            g.action_phase();
            g.play(first);
            let mut asked = 0;
            while !g.past_actions() {
                let legal = g.legal();
                let call = card(id::ROYAL_CARRIAGE);
                let c = match g.asks() {
                    a if a == ASKS => {
                        asked += 1;
                        Choice::Stop
                    }
                    // Overlord and Band of Misfits offer the pile of Royal Carriages too.
                    _ if legal.contains(&card(id::YOUNG_WITCH)) => card(id::YOUNG_WITCH),
                    _ if legal.contains(&call) => call,
                    _ => card(id::COPPER),
                };
                g.step(c);
            }
            assert_eq!((asked, curses(&g, P1)), (due, due), "through {}", host.name());
        }
    }
    /// Obelisk draws among the Action piles of the Supply, the Bane one of them.
    #[test]
    fn obelisk_can_choose_the_bane() {
        let k = Kingdom::from_names(&PILES, &["Obelisk"]).and_then(|k| k.with_added("Young Witch", "Hamlet"));
        let k = k.expect("runs");
        let chose = |seed: u64| {
            let g = Game::of(k, Rules::default(), seed);
            g.s.obelisk_pile() == Some(g.slot(id::HAMLET))
        };
        let times = (0..200).filter(|&seed| chose(seed)).count();
        assert!((15..=60).contains(&times), "{times} of 200, one pile of six");
    }
}
