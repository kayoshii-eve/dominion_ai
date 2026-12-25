use super::*;
use crate::frame::Steps;
use crate::selfcheck::kit::{self, *};
use crate::selfcheck::{Game, CHECKS};
use crate::setup::Kingdom;
use crate::view::{Journal, Watched};
use crate::Rules;

const C: CardId = id::COPPER;

/// One real step: what the record reads of it.
#[derive(Clone)]
struct Taken {
    before: State,
    after: State,
    d: Decision,
    c: Choice,
    log: Vec<Entry>,
    own: usize,
    started: Vec<Started>,
    hits: Vec<(CardId, Player, bool)>,
    /// What the run loop chose itself.
    autos: Vec<(Decision, Choice)>,
}

fn take(g: &mut kit::Game, c: Choice) -> Taken {
    let before = g.s;
    let d = g.s.decision().expect("a decision");
    let mut steps = Steps::measuring();
    let mut watched = Watched { inner: g.rng, journal: Journal::default() };
    g.s.step_with(c, &mut watched, &mut steps).expect("a legal choice");
    g.rng = watched.inner;
    let log = watched.journal.in_order_seen_by(P0);
    let began = g.s.turn.number != before.turn.number;
    let own = log.len() - if began { watched.journal.latest_turn_seen_by(P0).len() } else { 0 };
    let autos = steps.take_auto().iter().map(|a| (a.decision, a.choice)).collect();
    Taken { before, after: g.s, d, c, log, own, started: steps.take_started(), hits: steps.take_hits(), autos }
}

impl Taken {
    fn step(&self) -> Step<'_> {
        Step {
            before: &self.before,
            s: &self.after,
            d: self.d,
            c: self.c,
            log: &self.log,
            own: self.own,
            started: &self.started,
            hits: &self.hits,
        }
    }

    fn seen(&self, r: &mut LootRecord) {
        r.see(self.d, self.c);
        self.autos.iter().for_each(|&(d, c)| r.see(d, c));
    }

    fn said(&self, r: &mut LootRecord) -> Option<String> {
        self.seen(r);
        r.differs(&self.step())
    }

    /// What the record of the questions says alone.
    fn asked(&self, r: &mut LootRecord) -> Option<String> {
        self.seen(r);
        let answered = std::mem::take(&mut r.answered);
        r.asked(&self.step(), answered)
    }

    fn with(&self, log: Vec<Entry>) -> Taken {
        Taken { own: log.len(), log, ..self.clone() }
    }

    /// The step's acts without those `of` picks, and with each of them twice.
    fn missing_and_doubled(&self, of: impl Fn(&Entry) -> bool) -> [Taken; 2] {
        assert!(self.log.iter().any(&of), "the step has the act: {:?}", self.log);
        let without = self.log.iter().filter(|e| !of(e)).cloned().collect();
        let twice = self.log.iter().flat_map(|e| std::iter::repeat_n(e.clone(), 1 + usize::from(of(e)))).collect();
        [self.with(without), self.with(twice)]
    }

    /// The step leads back to where it began, as if nothing asked.
    fn silent(&self) -> Taken {
        Taken { after: self.before, ..self.clone() }
    }
}

fn moved(verb: Verb, card: CardId) -> impl Fn(&Entry) -> bool {
    move |e| matches!(e, Entry::Moved { verb: v, cards, .. } if *v == verb && cards.contains(&card))
}

fn record(g: &kit::Game) -> LootRecord {
    LootRecord::of(&g.s).expect("a game with Loots")
}

/// Takes `choices` in `g`, every one of them right by `r`.
fn right(g: &mut kit::Game, r: &mut LootRecord, choices: &[Choice]) {
    for &c in choices {
        assert_eq!(take(g, c).said(r), None, "at {c:?}");
    }
}

/// P0 at its Treasure decision with `hand` over Coppers, P1 with six cards.
fn treasures(hand: &[CardId]) -> (kit::Game, LootRecord) {
    let mut g = kit::Game::at_treasures(&["Village"], hand, &[C; 10]);
    g.arrange(P1, &[C, C, C, C, id::ESTATE, id::ESTATE], &[C; 6], &[], &[]);
    let r = record(&g);
    (g, r)
}

/// A trashed Jewelled Egg and a Looting bring one Loot: not none, and not two.
#[test]
fn a_loot_is_gained_once() {
    let mut g = kit::Game::loots(&["Salvager"], &["Looting"]);
    g.arrange(P0, &[id::SALVAGER, id::JEWELLED_EGG, C, id::GOLD, id::GOLD], &[C; 10], &[], &[]);
    g.show_on_pile(id::SWORD);
    g.action_phase();
    let mut r = record(&g);
    right(&mut g, &mut r, &[card(id::SALVAGER)]);
    let egg = take(&mut g, card(id::JEWELLED_EGG));
    for wrong in egg.missing_and_doubled(moved(Verb::Gain, id::SWORD)) {
        assert!(wrong.said(&mut r.clone()).is_some(), "{:?}", wrong.log);
    }
    assert_eq!(egg.said(&mut r), None);
    g.until(P0, Phase::Treasure);
    [id::GOLD, id::GOLD].into_iter().for_each(|c| g.play(c));
    g.until(P0, Phase::Buy);
    let looting = take(&mut g, card(id::LOOTING));
    let bought = |e: &Entry| matches!(e, Entry::Bought { .. });
    for wrong in looting.missing_and_doubled(bought) {
        assert!(wrong.said(&mut r.clone()).is_some(), "{:?}", wrong.log);
    }
    assert_eq!(looting.said(&mut r), None);
}

/// The pile the players see is what came out and went back: a card gained from under the one put back,
/// a third copy and a card nobody put back are each reported.
#[test]
fn the_pile_is_known_by_what_left_it() {
    let mut g = kit::Game::loots(&[], &["Looting"]);
    let untouched = record(&g);
    g.show_on_pile(id::ORB);
    let r = record(&g);
    g.buy_phase(P0, &[id::GOLD, id::GOLD]);
    let gain = take(&mut g, card(id::LOOTING));
    assert_eq!(gain.said(&mut r.clone()), None);
    let still = gain.with(Vec::new());
    assert!(Taken { before: g.s, ..still }.said(&mut untouched.clone()).is_some(), "the players see one out");
    let mut other = r;
    other.returned[0] = place(id::STAFF).expect("a Loot") as u8;
    assert!(gain.said(&mut other).is_some(), "another card lay on top");
    let mut third = r;
    (third.known, third.unseen[place(id::ORB).expect("a Loot")]) = (0, 0);
    assert!(gain.said(&mut third).is_some(), "both copies are out");
}

/// A Doubloons gained brings one Gold.
#[test]
fn doubloons_bring_one_gold() {
    let mut g = kit::Game::loots(&[], &["Looting"]);
    g.show_on_pile(id::DOUBLOONS);
    g.buy_phase(P0, &[id::GOLD, id::GOLD]);
    let r = record(&g);
    let gain = take(&mut g, card(id::LOOTING));
    assert_eq!(gain.said(&mut r.clone()), None);
    for wrong in gain.missing_and_doubled(moved(Verb::Gain, id::GOLD)) {
        assert!(wrong.said(&mut r.clone()).is_some(), "{:?}", wrong.log);
    }
}

/// Every Loot gives its coins and Buys once: one more or one less is reported.
#[test]
fn each_loot_pays_once() {
    for (c, coins, buys) in GIVES.into_iter().filter(|g| place(g.0).is_some() && (g.1, g.2) != (0, 0)) {
        let (mut g, r) = treasures(&[c, id::VILLAGE, C, id::ESTATE]);
        let play = take(&mut g, card(c));
        assert_eq!(play.said(&mut r.clone()), None, "{}", c.name());
        assert_eq!((g.coins(), g.buys()), (coins, 1 + buys), "{}", c.name());
        let [none, twice] = [0, 2].map(|n| {
            let mut off = play.clone();
            (off.after.turn.coins, off.after.turn.buys) = (n * coins, 1 + n as u8 * buys);
            off
        });
        for wrong in [none, twice] {
            assert!(wrong.said(&mut r.clone()).is_some(), "{}", c.name());
        }
    }
    for (c, now) in [(id::AMPHORA, 0), (id::ORB, 1)] {
        let (mut g, mut r) = treasures(&[c, C]);
        right(&mut g, &mut r, &[card(c)]);
        let answer = take(&mut g, Choice::Mode(now));
        assert_eq!(answer.said(&mut r.clone()), None, "{}", c.name());
        for (coins, buys) in [(0, 1), (6, 3)] {
            let mut off = answer.clone();
            (off.after.turn.coins, off.after.turn.buys) = (coins, buys);
            assert!(off.said(&mut r.clone()).is_some(), "{} gave {coins}", c.name());
        }
    }
}

/// Each play asks its question once, and what is picked happens.
#[test]
fn each_loot_asks_once() {
    for (c, pick) in [
        (id::AMPHORA, Choice::Mode(0)),
        (id::HAMMER, card(C)),
        (id::ORB, Choice::Mode(1)),
        (id::PRIZE_GOAT, card(C)),
        (id::STAFF, card(id::VILLAGE)),
        (id::SPELL_SCROLL, card(C)),
    ] {
        let (mut g, mut r) = treasures(&[c, id::VILLAGE, C, id::ESTATE]);
        let play = take(&mut g, card(c));
        assert!(play.silent().asked(&mut r.clone()).is_some(), "{} did not ask", c.name());
        assert_eq!(play.said(&mut r), None, "{}", c.name());
        let answer = take(&mut g, pick);
        let mut twice = r;
        twice.see(answer.d, answer.c);
        assert!(answer.asked(&mut twice).is_some(), "{} asked twice", c.name());
        assert_eq!(answer.said(&mut r.clone()), None, "{}", c.name());
        let nothing = answer.with(Vec::new());
        if ![id::AMPHORA, id::ORB].contains(&c) {
            assert!(nothing.asked(&mut r).is_some(), "what {} picked did not happen", c.name());
        }
    }
}

/// A Spell Scroll leaves play once a play from the hand.
#[test]
fn a_spell_scroll_trashes_itself_once() {
    let (mut g, r) = treasures(&[id::SPELL_SCROLL, C]);
    let play = take(&mut g, card(id::SPELL_SCROLL));
    for wrong in play.missing_and_doubled(moved(Verb::TrashThis, id::SPELL_SCROLL)) {
        assert!(wrong.said(&mut r.clone()).is_some(), "{:?}", wrong.log);
    }
    assert_eq!(play.said(&mut r.clone()), None);
}

/// Sextant looks at five cards once.
#[test]
fn a_sextant_looks_once() {
    let (mut g, r) = treasures(&[id::SEXTANT, C]);
    let play = take(&mut g, card(id::SEXTANT));
    for wrong in play.missing_and_doubled(|e| matches!(e, Entry::Moved { verb: Verb::Look, .. })) {
        assert!(wrong.said(&mut r.clone()).is_some(), "{:?}", wrong.log);
    }
    assert_eq!(play.said(&mut r.clone()), None);
}

/// A Sword reaches the other player once and leaves four cards of six; a Shield in hand is offered and
/// keeps it off.
#[test]
fn a_sword_cuts_once_and_a_shield_keeps_it_off() {
    let (mut g, mut r) = treasures(&[id::SWORD, C]);
    let play = take(&mut g, card(id::SWORD));
    let mut twice = play.clone();
    twice.hits.extend(play.hits.clone());
    assert!(twice.said(&mut r.clone()).is_some(), "two attacks for one play");
    let none = Taken { hits: Vec::new(), ..play.silent() };
    assert!(none.said(&mut r.clone()).is_some(), "no attack");
    assert_eq!(play.said(&mut r), None);
    right(&mut g, &mut r, &[card(C)]);
    let last = take(&mut g, card(id::ESTATE));
    for wrong in last.missing_and_doubled(|e| matches!(e, Entry::Moved { verb: Verb::DiscardTogether, .. })) {
        assert!(wrong.said(&mut r.clone()).is_some(), "{:?}", wrong.log);
    }
    assert_eq!(last.said(&mut r), None);

    let (mut g, _) = treasures(&[id::SWORD, C]);
    g.arrange(P1, &[C, C, C, C, id::SHIELD], &[C; 6], &[], &[]);
    let mut r = record(&g);
    let play = take(&mut g, card(id::SWORD));
    let silent = Taken { before: play.before, ..play.silent() };
    assert!(silent.attacks_alone(&mut r.clone()).is_some(), "a Shield not offered");
    assert_eq!(play.said(&mut r), None);
    let shown = take(&mut g, card(id::SHIELD));
    assert_eq!(shown.said(&mut r.clone()), None);
    let mut through = shown.clone();
    through.hits.push((id::SWORD, P1, true));
    assert!(through.said(&mut r).is_some(), "through a Shield");
}

impl Taken {
    fn attacks_alone(&self, r: &mut LootRecord) -> Option<String> {
        self.seen(r);
        r.attacks(&self.step())
    }
}

/// Plays from `g` on under every check until `turns` more turns have ended and the next one is open:
/// the next choice of `wanted` where it is offered, else Stop, else the first one. All of `wanted`
/// is used.
fn drive(mut g: kit::Game, turns: u16, wanted: &[Choice]) -> kit::Game {
    let most = usize::MAX;
    let mut game = Game { failure: None, ..Game::of(&g.s, (most, most, most), CHECKS) };
    let (mut steps, mut wanted, last) = (Steps::measuring(), wanted.iter().peekable(), g.s.turn.number + turns);
    while let Some(d) = g.s.decision() {
        if g.s.turn.number > last && d.kind.asker != Asker::Turn(Phase::Start) {
            break;
        }
        let legal = g.legal();
        let other = if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] };
        let c = wanted.next_if(|c| legal.contains(c)).copied().unwrap_or(other);
        game.step(&mut g.s, c, &mut g.rng, &mut steps);
        assert_eq!(game.failure, None, "at {c:?}");
    }
    assert_eq!((wanted.next(), game.trash_differs(&g.s)), (None, None), "never offered, or the trash");
    g
}

/// P0 at its Action decision with `hand`, P1 with `theirs` over `top`.
fn at(piles: &[&str], landscapes: &[&str], hand: &[CardId], theirs: &[CardId], top: &[CardId]) -> kit::Game {
    let k = Kingdom::on_trial(&[&["Jewelled Egg"], piles].concat(), landscapes).expect("runs");
    let mut g = kit::Game::of(k, Rules::default(), 17);
    g.arrange(P0, hand, &[C; 10], &[], &[]);
    g.arrange(P1, theirs, &[top, &[C; 6]].concat(), &[], &[]);
    g.action_phase();
    g
}

/// Every Loot a player has.
fn loots_of(g: &kit::Game, p: Player) -> u8 {
    let at = [Loc::Hand(p), Loc::Deck(p), Loc::Discard(p), Loc::InPlay(p)];
    at.iter().map(|&at| LOOTS.iter().map(|&c| g.count(at, c)).sum::<u8>()).sum()
}

/// An Egg trashed from a deck by a Bandit, from a hand in a possessed turn, or just gained with a
/// Watchtower: whoever was told to trash it gains the Loot, the possessor in a possessed turn.
#[test]
fn an_egg_trashed_by_another_card() {
    let egg = id::JEWELLED_EGG;
    let g = drive(at(&["Bandit"], &[], &[id::BANDIT], &[], &[egg, id::ESTATE]), 0, &[card(id::BANDIT)]);
    assert_eq!((loots_of(&g, P0), loots_of(&g, P1)), (0, 1));

    let tower = [id::GOLD, id::WATCHTOWER];
    let wanted = [card(id::GOLD), card(egg), card(id::WATCHTOWER), Choice::Mode(0)];
    let g = drive(at(&["Watchtower"], &[], &tower, &[], &[]), 0, &wanted);
    assert_eq!((loots_of(&g, P0), g.count(Loc::Trash, egg)), (1, 1));

    let mut g = at(&["Possession", "Salvager"], &[], &[id::POSSESSION], &[id::SALVAGER, egg, C], &[]);
    g.set_actions(1);
    let g = drive(g, 1, &[card(id::POSSESSION), card(id::SALVAGER), card(egg)]);
    assert_eq!((loots_of(&g, P0), loots_of(&g, P1)), (1, 0));
}

/// King's Cache plays each Loot three times: each time it pays, asks and attacks again; the Loots with
/// a later effect owe it three times.
#[test]
fn each_loot_three_times() {
    for c in LOOTS {
        for later in [false, true] {
            let hand = [id::KINGS_CACHE, c, id::VILLAGE, id::VILLAGE, id::VILLAGE, C, C, id::ESTATE];
            let mut g =
                at(&["King's Cache", "Village"], &[], &hand, &[C, C, C, id::ESTATE, id::ESTATE, id::ESTATE], &[]);
            g.until(P0, Phase::Treasure);
            let put_off = [Choice::Mode(1); 3];
            let more = if c == id::AMPHORA && later { &put_off[..] } else { &[] };
            drive(g, 3, &[&[card(id::KINGS_CACHE), card(c)], more].concat());
        }
    }
}

/// Endless Chalice, Figurehead and Amphora over the turns to come, with a Highway and a Village in play
/// as well.
#[test]
fn what_a_loot_owes_the_next_turns() {
    let hand = [id::ENDLESS_CHALICE, id::FIGUREHEAD, id::AMPHORA, id::ENDLESS_CHALICE, id::VILLAGE];
    let g = at(&["Village"], &[], &hand, &[], &[]);
    let plays = [id::VILLAGE, id::ENDLESS_CHALICE, id::FIGUREHEAD, id::ENDLESS_CHALICE, id::AMPHORA].map(card);
    let wanted = [&plays[..], &[Choice::Mode(1)]].concat();
    for (turns, due) in [(1, (P0, 5, 4, 7)), (3, (P0, 2, 3, 5))] {
        let g = drive(g, turns, &wanted);
        assert_eq!((g.turn().0, g.coins(), g.buys(), g.size(Loc::Hand(P0))), due);
    }
}

/// Spell Scroll: under a Throne Room it goes once; a Way sends it back, and Looting brings that one in
/// the same turn; an Enchantress leaves it in play.
#[test]
fn a_spell_scroll_meets_what_plays_and_replaces_an_action() {
    let scroll = id::SPELL_SCROLL;
    let g = at(&["Throne Room", "Smithy"], &[], &[id::THRONE_ROOM, scroll], &[], &[]);
    let g = drive(g, 0, &[card(id::THRONE_ROOM), card(scroll), card(id::SMITHY), card(id::SMITHY)]);
    assert_eq!((g.count(Loc::Trash, scroll), g.count(Loc::Supply, id::SMITHY)), (1, 9));

    for (way, more) in [("Way of the Horse", None), ("Way of the Butterfly", Some(Choice::Mode(0)))] {
        let mut g = at(&["Village"], &[way, "Looting"], &[scroll, id::GOLD, id::GOLD], &[], &[]);
        g.set_buys(2);
        let way = card(CardId::by_name(way).expect("a Way"));
        let wanted = [card(scroll), way].into_iter().chain(more).chain([id::GOLD, id::GOLD, id::LOOTING].map(card));
        let g = drive(g, 0, &wanted.collect::<Vec<_>>());
        assert_eq!((loots_of(&g, P0), g.count(Loc::Discard(P0), scroll) + g.count(Loc::Hand(P0), scroll)), (1, 1));
    }

    let mut g = at(&["Enchantress"], &[], &[C], &[id::ENCHANTRESS], &[]);
    g.arrange(P0, &[C], &[scroll, C, C, C, C, C], &[], &[]);
    let g = drive(g, 2, &[id::ENCHANTRESS, scroll].map(card));
    assert_eq!(g.count(Loc::Trash, scroll), 0);
}

/// Shield answers each play of an Attack that has done nothing yet: twice under a Throne Room, and
/// beside a Moat; a Sword stops at both and at a Lighthouse.
#[test]
fn shield_and_sword_meet_the_attacks_and_wards_of_other_cards() {
    let theirs = [id::SHIELD, C, C, C, C, id::ESTATE];
    let g = at(&["Throne Room", "Witch"], &[], &[id::THRONE_ROOM, id::WITCH], &theirs, &[]);
    let g = drive(g, 0, &[id::THRONE_ROOM, id::WITCH, id::SHIELD, id::SHIELD].map(card));
    assert_eq!(g.count(Loc::Supply, id::CURSE), 10);
    for ward in [id::MOAT, id::SHIELD] {
        let theirs = [ward, C, C, C, C, id::ESTATE];
        let g = drive(at(&["Moat"], &[], &[id::SWORD], &theirs, &[]), 0, &[card(id::SWORD), card(ward)]);
        assert_eq!(g.size(Loc::Hand(P1)), 6, "{}", ward.name());
    }
    let mut g = at(&["Lighthouse"], &[], &[C], &[id::LIGHTHOUSE], &[]);
    g.arrange(P0, &[C], &[id::SWORD, C, C, C, C, C], &[], &[]);
    let g = drive(g, 2, &[id::LIGHTHOUSE, id::SWORD].map(card));
    assert_eq!((g.turn().0, g.size(Loc::Hand(P1))), (P1, 5));
}

/// The cost and the types of a Loot are read like any card's: a Highway lets Hammer take a five and a
/// Remodel turns a Loot into a card of up to nine; Courtier counts the types of an Amphora.
#[test]
fn a_loot_s_cost_and_types_are_read() {
    let g = at(&["Highway", "Laboratory"], &[], &[id::HIGHWAY, id::HAMMER], &[], &[]);
    let g = drive(g, 0, &[id::HIGHWAY, id::HAMMER, id::LABORATORY].map(card));
    assert_eq!(g.count(Loc::Supply, id::LABORATORY), 9);
    let g = at(&["Remodel"], &[], &[id::REMODEL, id::SWORD, C], &[], &[]);
    let g = drive(g, 0, &[id::REMODEL, id::SWORD, id::PROVINCE].map(card));
    assert_eq!((g.count(Loc::Trash, id::SWORD), g.count(Loc::Supply, id::PROVINCE)), (1, 7));
    let g = at(&["Courtier"], &[], &[id::COURTIER, id::AMPHORA, C], &[], &[]);
    let modes = [Choice::Mode(0), Choice::Mode(1), Choice::Mode(2)];
    drive(g, 0, &[&[card(id::COURTIER), card(id::AMPHORA)], &modes[..]].concat());
}

/// An Insignia hears a gain beside a Watchtower, which takes the card first, and one Insignia after
/// another.
#[test]
fn insignias_beside_a_watchtower() {
    let hand = [id::INSIGNIA, id::INSIGNIA, id::WATCHTOWER];
    let g = at(&["Watchtower"], &[], &hand, &[], &[]);
    let wanted = [card(id::INSIGNIA), card(id::INSIGNIA), card(id::SILVER), card(id::WATCHTOWER), Choice::Mode(0)];
    let g = drive(g, 0, &wanted);
    assert_eq!(g.count(Loc::Trash, id::SILVER), 1);
    let g = at(&["Village"], &[], &hand[..2], &[], &[]);
    drive(g, 0, &[card(id::INSIGNIA), card(id::INSIGNIA), card(id::SILVER), Choice::Mode(1)]);
}

/// Of what a Sextant looks at and puts back, of the pile an Orb looks through and of the hand a Sword
/// leaves, the other player learns nothing but the numbers and the top of the discard pile.
#[test]
fn what_a_loot_looks_at_or_leaves_is_its_owner_s_to_know() {
    let piles = ["Jewelled Egg", "Smithy", "Village"];
    let (smithy, village) = (id::SMITHY, id::VILLAGE);
    let treasures = |g: &mut kit::Game| {
        g.action_phase();
        g.until(P0, Phase::Treasure);
    };
    let w = worlds(&piles, smithy, village, |g, x, y| {
        g.arrange(P0, &[id::SEXTANT, C], &[C, id::SILVER, x, id::GOLD, id::ESTATE, y], &[], &[]);
        treasures(g);
    });
    let order = [id::SILVER, id::GOLD, id::ESTATE].map(card);
    unseen(P1, w, &[&[card(id::SEXTANT), card(C), Choice::Stop], &order[..]].concat());

    let w = worlds(&piles, smithy, village, |g, x, y| {
        g.arrange(P0, &[id::ORB, C], &[y, C, C, C, C, C], &[], &[x, C]);
        g.hide_discard(P0);
        treasures(g);
    });
    unseen(P1, w, &[card(id::ORB), Choice::Mode(1)]);

    let w = worlds(&piles, smithy, village, |g, x, y| {
        g.arrange(P0, &[id::SWORD, C], &[C; 6], &[], &[]);
        g.arrange(P1, &[x, C, C, C, C, id::ESTATE], &[y, C, C, C, C, C], &[], &[]);
        treasures(g);
    });
    unseen(P0, w, &[id::SWORD, C, id::ESTATE].map(card));
}
