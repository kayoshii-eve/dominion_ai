use super::*;
use crate::frame::{Auto, Steps};
use crate::selfcheck::kit::{self, *};
use crate::selfcheck::{replaced, Game, CHECKS};
use crate::setup::Kingdom;
use crate::view::{Journal, Watched};
use crate::Rules;

/// A kingdom of `piles`, with Shelters, Colony, and `bane` for Young Witch.
fn kingdom(piles: &[&str], shelters: bool, colony: bool, bane: Option<&str>) -> Kingdom {
    let mut k = Kingdom::from_names(piles, &[]).expect("cards the loop runs");
    k = if shelters { k.with_shelters().expect("Shelters") } else { k };
    k = if colony { k.with_colony().expect("Colony") } else { k };
    bane.map_or(k.clone(), |b| k.with_added("Young Witch", b).expect("a Bane"))
}

/// Plays the turn in progress under every check and under the setup record alone: the first choice
/// still in `wanted` that is offered, else Stop, else the first one. Every choice of `wanted` is used.
fn drive(g: kit::Game, wanted: &[Choice]) -> kit::Game {
    drive_over(1, g, wanted)
}

/// `drive` over `turns` turns.
fn drive_over(turns: u16, mut g: kit::Game, wanted: &[Choice]) -> kit::Game {
    let most = usize::MAX;
    let mut game = Game { failure: None, ..Game::of(&g.s, (most, most, most), CHECKS) };
    let mut alone = record(&g);
    let (mut steps, mut wanted, turn) = (Steps::measuring(), wanted.to_vec(), g.s.turn.number);
    while g.s.turn.number < turn + turns && g.s.decision().is_some() {
        let legal = g.legal();
        let other = if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] };
        let c = wanted.iter().position(|c| legal.contains(c)).map(|i| wanted.remove(i)).unwrap_or(other);
        assert_eq!(take(&mut g.clone(), c).said(&mut alone), None, "at {c:?}");
        game.step(&mut g.s, c, &mut g.rng, &mut steps);
        assert_eq!(game.failure, None, "at {c:?}");
    }
    assert!(wanted.is_empty(), "never offered: {wanted:?}");
    g
}

/// One real step: what the record reads of it.
#[derive(Clone)]
struct Taken {
    before: State,
    after: State,
    d: Decision,
    c: Choice,
    log: Vec<Entry>,
    autos: Vec<Auto>,
    hits: Vec<(CardId, Player, bool)>,
}

/// Takes `c` in `g`.
fn take(g: &mut kit::Game, c: Choice) -> Taken {
    let before = g.s;
    let d = g.s.decision().expect("a decision");
    let mut steps = Steps::measuring();
    let mut watched = Watched { inner: g.rng, journal: Journal::default() };
    g.s.step_with(c, &mut watched, &mut steps).expect("a legal choice");
    g.rng = watched.inner;
    let log = watched.journal.in_order_seen_by(P0);
    Taken { before, after: g.s, d, c, log, autos: steps.take_auto(), hits: steps.take_hits() }
}

impl Taken {
    fn said(&self, record: &mut SetupRecord) -> Option<String> {
        let acts = (&self.log[..], self.log.len());
        let other = replaced(&self.before, &self.after, (self.d, self.c), acts);
        record.differs(&self.before, &self.after, self.d, self.c, (&self.log, other, &self.autos), &self.hits)
    }

    /// The step with `log` in place of its acts.
    fn with(&self, log: Vec<Entry>) -> Taken {
        Taken { log, ..self.clone() }
    }

    /// The step's acts without those `of` picks, and with each of them twice.
    fn missing_and_doubled(&self, of: impl Fn(&Entry) -> bool) -> [Taken; 2] {
        assert!(self.log.iter().any(&of), "the step has the act: {:?}", self.log);
        let without = self.log.iter().filter(|e| !of(e)).cloned().collect();
        let twice = self.log.iter().flat_map(|e| std::iter::repeat_n(e.clone(), 1 + usize::from(of(e)))).collect();
        [self.with(without), self.with(twice)]
    }
}

fn act(player: Player, verb: Verb, cards: &[CardId]) -> Entry {
    Entry::Moved { player, verb, count: cards.len() as u16, cards: cards.to_vec(), top: None }
}

fn of_card(verbs: &'static [Verb], card: CardId) -> impl Fn(&Entry) -> bool {
    move |e| matches!(e, Entry::Moved { verb, cards, .. } if verbs.contains(verb) && cards.contains(&card))
}

fn record(g: &kit::Game) -> SetupRecord {
    SetupRecord::of(&g.s).expect("a game with what setup adds")
}

/// P0 at its Action decision with `hand` over ten Coppers, P1 with `theirs`.
fn at(k: Kingdom, hand: &[CardId], theirs: &[CardId]) -> kit::Game {
    let mut g = kit::Game::of(k, Rules::default(), 17);
    g.arrange(P0, hand, &[id::COPPER; 10], &[], &[]);
    g.arrange(P1, theirs, &[id::COPPER; 6], &[], &[]);
    g.action_phase();
    g
}

fn shelters(piles: &[&str]) -> Kingdom {
    kingdom(piles, true, false, None)
}

const PILES: [&str; 4] = ["Bandit Camp", "Chapel", "Village", "Smithy"];
const HOVEL: Choice = Choice::Card(id::HOVEL);

/// One Bandit Camp play gains one Spoils, and none from an empty pile; a Spoils played goes back.
#[test]
fn spoils_are_counted_against_the_pile() {
    let k = || kingdom(&PILES, false, false, None);
    let mut g = at(k(), &[id::BANDIT_CAMP], &[]);
    let mut r = record(&g);
    let played = take(&mut g, card(id::BANDIT_CAMP));
    assert_eq!(played.said(&mut r.clone()), None);
    for wrong in played.missing_and_doubled(of_card(&[Verb::Gain], id::SPOILS)) {
        assert!(wrong.said(&mut r.clone()).is_some(), "{:?}", wrong.log);
    }
    assert_eq!(played.said(&mut r), None);

    let mut g = at(k(), &[id::SPOILS], &[]);
    g.until(P0, Phase::Treasure);
    let r = record(&g);
    let played = take(&mut g, card(id::SPOILS));
    assert_eq!(played.said(&mut r.clone()), None);
    let play = |e: &Entry| matches!(e, Entry::Played { card, .. } if *card == id::SPOILS);
    for wrong in played.missing_and_doubled(play) {
        assert!(wrong.said(&mut r.clone()).is_some(), "{:?}", wrong.log);
    }

    let mut g = at(k(), &[id::BANDIT_CAMP], &[]);
    g.drain(id::SPOILS, 15);
    let g = drive(g, &[card(id::BANDIT_CAMP)]);
    assert_eq!(g.count(Loc::Supply, id::SPOILS), 0);
}

/// Hovel is offered for a Victory card gained and for nothing else, and taken it is trashed once.
#[test]
fn hovel_s_offers_are_counted() {
    let k = shelters(&["Workshop", "Gardens", "Village", "Smithy"]);
    let mut g = at(k, &[id::WORKSHOP, id::HOVEL], &[]);
    g.play(id::WORKSHOP);
    let mut r = record(&g);
    let gain = take(&mut g, card(id::GARDENS));
    assert!(g.legal().contains(&HOVEL));
    let no_gain = gain.with(Vec::new());
    assert!(no_gain.said(&mut r.clone()).is_some(), "offered for nothing");
    // Two Victory cards and one offer declined: the second offer is due.
    let [_, doubled] = gain.missing_and_doubled(of_card(&[Verb::Gain], id::GARDENS));
    let mut two = r;
    assert_eq!(doubled.said(&mut two), None, "the offer stands open");
    let declined = take(&mut g.clone(), Choice::Stop);
    assert!(declined.said(&mut two).is_some(), "the second Victory card is offered nothing");
    assert_eq!(gain.said(&mut r), None);
    let taken = take(&mut g, HOVEL);
    assert_eq!(taken.said(&mut r.clone()), None);
    for wrong in taken.missing_and_doubled(of_card(&[Verb::Trash], id::HOVEL)) {
        assert!(wrong.said(&mut r.clone()).is_some(), "{:?}", wrong.log);
    }
}

/// A trashed Overgrown Estate draws one card: not none, and not two.
#[test]
fn an_overgrown_estate_draws_once() {
    let mut g = at(shelters(&PILES), &[id::CHAPEL, id::OVERGROWN_ESTATE], &[]);
    g.play(id::CHAPEL);
    let r = record(&g);
    let mut trash = take(&mut g, card(id::OVERGROWN_ESTATE));
    if !trash.log.iter().any(|e| matches!(e, Entry::Moved { verb: Verb::Draw, .. })) {
        trash = take(&mut g, Choice::Stop);
    }
    assert_eq!(trash.said(&mut r.clone()), None);
    for wrong in trash.missing_and_doubled(|e| matches!(e, Entry::Moved { verb: Verb::Draw, .. })) {
        assert!(wrong.said(&mut r.clone()).is_some(), "{:?}", wrong.log);
    }
}

/// A Young Witch brings a player with no Bane one Curse, and none to a player who shows one.
#[test]
fn young_witch_s_curses_are_counted() {
    let k = || kingdom(&["Young Witch", "Village", "Smithy"], false, false, Some("Hamlet"));
    let hand = [id::YOUNG_WITCH, id::ESTATE, id::SILVER];
    for theirs in [id::VILLAGE, id::HAMLET] {
        let mut g = at(k(), &hand, &[theirs]);
        let mut r = record(&g);
        assert_eq!(take(&mut g, card(id::YOUNG_WITCH)).said(&mut r), None);
        // The two discards: whatever the pick offers.
        let first = g.legal()[0];
        assert_eq!(take(&mut g, first).said(&mut r), None);
        let second = g.legal()[0];
        let mut hit = take(&mut g, second);
        if theirs == id::HAMLET {
            assert_eq!(hit.said(&mut r), None);
            let declined = take(&mut g.clone(), Choice::Stop);
            for wrong in declined.missing_and_doubled(of_card(&[Verb::Gain], id::CURSE)) {
                assert!(wrong.said(&mut r.clone()).is_some(), "{:?}", wrong.log);
            }
            assert_eq!(declined.said(&mut r.clone()), None);
            hit = take(&mut g, card(id::HAMLET));
            assert_eq!(hit.said(&mut r.clone()), None);
            let mut cursed = hit.log.clone();
            cursed.push(act(P1, Verb::Gain, &[id::CURSE]));
            assert!(hit.with(cursed).said(&mut r).is_some(), "shown and cursed");
        } else {
            for wrong in hit.missing_and_doubled(of_card(&[Verb::Gain], id::CURSE)) {
                assert!(wrong.said(&mut r.clone()).is_some(), "{:?}", wrong.log);
            }
            assert_eq!(hit.said(&mut r), None);
        }
    }
}

/// How a game starts: a pile short of a card is reported.
#[test]
fn the_start_is_counted() {
    let k = kingdom(&["Bandit Camp", "Young Witch", "Village"], true, true, Some("Hamlet"));
    let g = kit::Game::of(k, Rules::default(), 17);
    assert_eq!(start_differs(&g.s), None);
    for c in [id::ESTATE, id::COLONY, id::PLATINUM, id::SPOILS, id::HAMLET] {
        let mut short = g;
        short.drain(c, 1);
        assert!(start_differs(&short.s).is_some(), "{c:?}");
    }
    let mut lost = g;
    lost.arrange(P0, &[id::COPPER], &[], &[], &[]);
    assert!(start_differs(&lost.s).is_some(), "the Shelters are not one each");
}

/// The cards of `c` in the trash, more after `g` than before it.
fn trashed(before: &kit::Game, g: &kit::Game, c: CardId) -> u8 {
    g.count(Loc::Trash, c) - before.count(Loc::Trash, c)
}

fn cards<const N: usize>(c: [CardId; N]) -> [Choice; N] {
    c.map(card)
}

/// The cards that trash or replace what stands where the Estates did, and the ways back to a pile,
/// which find none for a Shelter.
#[test]
fn a_shelter_met_by_the_cards_that_trash_or_move_it() {
    let trash = shelters(&["Chapel", "Remodel", "Market Square", "Bandit Camp"]);
    let hand = [id::CHAPEL, id::HOVEL, id::OVERGROWN_ESTATE, id::NECROPOLIS, id::MARKET_SQUARE];
    let was = at(trash, &hand, &[]);
    let g = drive(was, &cards([id::CHAPEL, id::HOVEL, id::NECROPOLIS, id::OVERGROWN_ESTATE]));
    assert_eq!(trashed(&was, &g, id::OVERGROWN_ESTATE), 1);

    let remodel = shelters(&["Remodel", "Village", "Smithy", "Develop"]);
    let g = at(remodel, &[id::REMODEL, id::OVERGROWN_ESTATE], &[]);
    let after = drive(g, &cards([id::REMODEL, id::VILLAGE]));
    assert_eq!(trashed(&g, &after, id::OVERGROWN_ESTATE), 1);

    for way in ["Way of the Butterfly", "Way of the Horse"] {
        let k = Kingdom::from_names(&["Village", "Smithy"], &[way]).and_then(Kingdom::with_shelters).expect("runs");
        let way = CardId::by_name(way).expect("a card");
        let was = at(k, &[id::NECROPOLIS], &[]);
        let g = drive(was, &cards([id::NECROPOLIS, way]));
        assert_eq!((trashed(&was, &g, id::NECROPOLIS), g.count(Loc::Supply, id::NECROPOLIS)), (0, 0));
    }
}

/// Victory cards gained by the cards that gain them, the other player's and a purchase included.
#[test]
fn a_hovel_met_by_the_cards_that_gain_victory_cards() {
    let k = || shelters(&["Workshop", "Ironworks", "Swindler", "Gardens"]);
    for (play, gained) in [(id::WORKSHOP, id::GARDENS), (id::IRONWORKS, id::GARDENS)] {
        let was = at(k(), &[play, id::HOVEL], &[]);
        let g = drive(was, &cards([play, gained, id::HOVEL]));
        assert_eq!(trashed(&was, &g, id::HOVEL), 1, "{play:?}");
    }
    let was = at(k(), &[id::WORKSHOP, id::HOVEL], &[]);
    let g = drive(was, &cards([id::WORKSHOP, id::SILVER]));
    assert_eq!(trashed(&was, &g, id::HOVEL), 0, "no Victory card, no offer");
    let mut g = at(k(), &[id::SWINDLER], &[id::HOVEL]);
    g.arrange(P1, &[id::HOVEL], &[id::ESTATE, id::COPPER], &[], &[]);
    let g = drive(g, &cards([id::SWINDLER, id::HOVEL]));
    assert_eq!(g.count(Loc::Hand(P1), id::HOVEL), 0);
}

/// An Heir of a game with no starting Estate: Inheritance is bought and the Estate it names is
/// gained with a Hovel in hand.
#[test]
fn inheritance_in_a_game_with_shelters() {
    let k = Kingdom::from_names(&["Village", "Smithy"], &["Inheritance"]).and_then(Kingdom::with_shelters);
    let mut g = at(k.expect("runs"), &[id::GOLD, id::GOLD, id::GOLD, id::HOVEL], &[]);
    g.until(P0, Phase::Treasure);
    g.step(Choice::Mode(0));
    g.until(P0, Phase::Buy);
    drive(g, &cards([id::INHERITANCE, id::VILLAGE]));
}

/// The cards that name a Supply pile meet the Bane: a Trait on it, Obelisk (its own test), and
/// Swindler, which gives a card of the pile.
#[test]
fn the_bane_met_by_what_names_a_pile() {
    let k = Kingdom::from_names(&["Young Witch", "Village", "Smithy"], &[])
        .and_then(|k| k.with_added("Young Witch", "Hamlet"))
        .and_then(|k| k.with_trait("Cheap", "Hamlet"))
        .expect("runs");
    let g = at(k, &[id::YOUNG_WITCH, id::ESTATE, id::SILVER], &[id::HAMLET]);
    drive(g, &cards([id::YOUNG_WITCH, id::HAMLET]));
}

/// The end of a game and the count of empty piles with Colony and Platinum.
#[test]
fn colony_and_platinum_empty_like_other_piles() {
    let k = || kingdom(&["City", "Workshop", "Village"], false, true, None);
    let mut g = at(k(), &[id::PLATINUM, id::PLATINUM, id::PLATINUM], &[]);
    g.drain(id::COLONY, 7);
    g.until(P0, Phase::Treasure);
    g.step(Choice::Mode(0));
    g.until(P0, Phase::Buy);
    let most = usize::MAX;
    let mut game = Game { failure: None, ..Game::of(&g.s, (most, most, most), CHECKS) };
    game.step(&mut g.s, card(id::COLONY), &mut g.rng, &mut Steps::measuring());
    while g.s.decision().is_some() {
        game.step(&mut g.s, Choice::Stop, &mut g.rng, &mut Steps::measuring());
    }
    assert_eq!((game.failure, g.s.decision()), (None, None), "the Colony pile ends the game");

    let mut g = at(k(), &[id::CITY], &[]);
    g.drain(id::PLATINUM, 12);
    g.drain(id::WORKSHOP, 10);
    g.drain(id::VILLAGE, 10);
    let most = usize::MAX;
    let mut game = Game { failure: None, ..Game::of(&g.s, (most, most, most), CHECKS) };
    let mut steps = Steps::measuring();
    game.step(&mut g.s, card(id::CITY), &mut g.rng, &mut steps);
    assert_eq!(game.failure, None);
    while g.s.decision().is_some() {
        game.step(&mut g.s, Choice::Stop, &mut g.rng, &mut steps);
    }
    assert_eq!((game.failure, g.s.decision()), (None, None), "three piles, one of them Platinum");
}

/// Trashed from among the cards Lookout looks at, it draws the card beneath them, and with none
/// there draws nothing.
#[test]
fn an_overgrown_estate_trashed_from_the_deck_draws_from_beneath() {
    for (deck, drawn) in [(&[id::COPPER, id::COPPER, id::SILVER][..], 1), (&[id::COPPER, id::COPPER][..], 0)] {
        let mut g = kit::Game::of(shelters(&["Lookout", "Village"]), Rules::default(), 17);
        g.arrange(P0, &[id::LOOKOUT], &[&[id::OVERGROWN_ESTATE][..], deck].concat(), &[], &[]);
        g.action_phase();
        let g = drive(g, &cards([id::LOOKOUT, id::OVERGROWN_ESTATE]));
        assert_eq!(g.count(Loc::Discard(P0), id::SILVER) + g.count(Loc::Hand(P0), id::SILVER), drawn);
    }
}

/// A Reckless Bandit Camp gains two Spoils a play.
#[test]
fn a_reckless_bandit_camp_gains_two() {
    let k = Kingdom::from_names(&["Bandit Camp", "Village"], &["Reckless"])
        .and_then(|k| k.with_trait("Reckless", "Bandit Camp"))
        .expect("runs");
    let g = drive(at(k, &[id::BANDIT_CAMP], &[]), &cards([id::BANDIT_CAMP]));
    assert_eq!(g.count(Loc::Supply, id::SPOILS), 13);
}

/// Sentinel looks at five: with nothing beneath them, an Overgrown Estate trashed from among them
/// draws nothing.
#[test]
fn an_overgrown_estate_among_five_looked_at_draws_from_beneath() {
    for (rest, drawn) in [(&[][..], 0), (&[id::SILVER][..], 1)] {
        let mut g = kit::Game::of(shelters(&["Sentinel", "Village"]), Rules::default(), 17);
        // Sentinel draws the first card, then looks.
        let five = [id::COPPER, id::OVERGROWN_ESTATE, id::COPPER, id::COPPER, id::COPPER, id::COPPER];
        let deck = [&five[..], rest].concat();
        g.arrange(P0, &[id::SENTINEL], &deck, &[], &[]);
        g.action_phase();
        let g = drive(g, &cards([id::SENTINEL, id::OVERGROWN_ESTATE]));
        assert_eq!(g.count(Loc::Discard(P0), id::SILVER) + g.count(Loc::Hand(P0), id::SILVER), drawn);
    }
}

/// A Bandit Camp's second play after a Way at its first, and a Way chosen for one in the Buy phase:
/// the Way gains no Spoils and the card's own instructions gain one.
#[test]
fn a_way_instead_of_a_bandit_camp_gains_no_spoils() {
    let ways = ["Way of the Ox"];
    let k = Kingdom::from_names(&["Bandit Camp", "Throne Room", "Village", "Smithy"], &ways).expect("runs");
    let mut g = kit::Game::of(k, Rules::default(), 17);
    g.arrange(P0, &[id::THRONE_ROOM, id::BANDIT_CAMP], &[id::COPPER, id::COPPER], &[], &[]);
    g.action_phase();
    let g = drive(g, &cards([id::THRONE_ROOM, id::BANDIT_CAMP, id::WAY_OF_THE_OX]));
    assert_eq!(g.count(Loc::Supply, id::SPOILS), 14);
}

/// A Hovel an Overgrown Estate draws before Upgrade's gain is offered for that gain.
#[test]
fn a_hovel_drawn_before_a_gain_is_offered_for_it() {
    let mut g = kit::Game::of(shelters(&["Upgrade", "Village"]), Rules::default(), 17);
    g.arrange(P0, &[id::UPGRADE, id::OVERGROWN_ESTATE], &[id::COPPER, id::HOVEL, id::COPPER], &[], &[]);
    g.action_phase();
    let trashed = g.count(Loc::Trash, id::HOVEL);
    let g = drive(g, &cards([id::UPGRADE, id::OVERGROWN_ESTATE, id::HOVEL]));
    assert_eq!(g.count(Loc::Trash, id::HOVEL), trashed + 1);
}

/// Way of the Rat gains a Victory card, and Hovel leaves the hand for it.
#[test]
fn a_hovel_trashed_for_a_gain_of_way_of_the_rat() {
    let k = Kingdom::from_names(&["Mill", "Village"], &["Way of the Rat"]).expect("runs");
    let mut g = kit::Game::of(k.with_shelters().expect("Shelters"), Rules::default(), 17);
    g.arrange(P0, &[id::MILL, id::COPPER, id::HOVEL], &[], &[], &[]);
    g.action_phase();
    let trashed = g.count(Loc::Trash, id::HOVEL);
    let g = drive(g, &cards([id::MILL, id::WAY_OF_THE_RAT, id::COPPER, id::HOVEL]));
    assert_eq!(g.count(Loc::Trash, id::HOVEL), trashed + 1);
}

/// An Enchantress takes the instructions of a Bandit Camp, beside a Way or without one: no Spoils.
/// Every question is asked, as in the games of the self-check with an Enchantress.
#[test]
fn a_bandit_camp_an_enchantress_replaced_gains_no_spoils() {
    for ways in [&[][..], &["Way of the Ox"]] {
        let k = Kingdom::from_names(&["Bandit Camp", "Enchantress", "Village", "Smithy"], ways).expect("runs");
        let mut g = kit::Game::of(k, Rules { auto_single: false }, 17);
        g.arrange(P0, &[id::ENCHANTRESS], &[id::COPPER; 10], &[], &[]);
        g.arrange(P1, &[id::BANDIT_CAMP], &[id::COPPER; 6], &[], &[]);
        g.action_phase();
        let g = drive_over(2, g, &cards([id::ENCHANTRESS, id::BANDIT_CAMP, id::ENCHANTRESS]));
        assert_eq!(g.count(Loc::Supply, id::SPOILS), 15, "{ways:?}");
    }
}

/// In the Buy phase Practice plays a Bandit Camp twice: a Way at the first play gains no Spoils, and
/// the second play gains one.
#[test]
fn a_way_at_a_bandit_camp_of_a_practice() {
    let k = Kingdom::from_names(&["Bandit Camp", "Village"], &["Way of the Ox", "Practice"]).expect("runs");
    let mut g = at(k, &[id::BANDIT_CAMP, id::GOLD], &[]);
    g.until(P0, Phase::Treasure);
    g.step(Choice::Mode(0));
    g.until(P0, Phase::Buy);
    let g = drive(g, &cards([id::PRACTICE, id::BANDIT_CAMP, id::WAY_OF_THE_OX]));
    assert_eq!(g.count(Loc::Supply, id::SPOILS), 14);
}

/// A Hovel declined is the last card of the hand, which Remake's second instruction trashes at once.
#[test]
fn a_hovel_declined_is_trashed_by_remake() {
    let was = at(shelters(&["Remake", "Village"]), &[id::REMAKE, id::NECROPOLIS, id::HOVEL], &[]);
    let mut g = was;
    for c in [id::REMAKE, id::NECROPOLIS] {
        g.step(card(c));
    }
    if g.legal().contains(&card(id::ESTATE)) {
        g.step(card(id::ESTATE));
    }
    let mut r = record(&g);
    r.victories = [1, 0];
    r.hovel_due = [1, 0];
    let declined = take(&mut g, Choice::Stop);
    assert_eq!(trashed(&was, &g, id::HOVEL), 1);
    assert_eq!(declined.said(&mut r.clone()), None);
    let unasked = Taken { autos: Vec::new(), ..declined };
    assert!(unasked.said(&mut r).is_some(), "a Hovel declined that no card trashed");
}

/// At the start of a turn: Cobbler gains an Estate and its Hovel goes, and Amulet trashes an Overgrown
/// Estate, which draws.
#[test]
fn a_shelter_trashed_as_a_turn_starts() {
    let start = |hand: &[CardId], next: CardId| {
        let mut g = kit::Game::of(shelters(&["Cobbler", "Amulet"]), Rules::default(), 17);
        g.arrange(P0, hand, &[&[next][..], &[id::COPPER; 9]].concat(), &[], &[]);
        g.action_phase();
        g
    };
    let mut was = start(&[id::COBBLER], id::HOVEL);
    was.until(P0, Phase::Night);
    let g = drive_over(3, was, &cards([id::COBBLER, id::ESTATE, id::HOVEL]));
    assert_eq!(trashed(&was, &g, id::HOVEL), 1);

    let was = start(&[id::AMULET, id::COPPER], id::OVERGROWN_ESTATE);
    let trash = Choice::Mode(1);
    let g = drive_over(3, was, &[card(id::AMULET), trash, trash, card(id::OVERGROWN_ESTATE)]);
    assert_eq!(trashed(&was, &g, id::OVERGROWN_ESTATE), 1);
}

/// Every line of `c` played from `g` until it is done, under the setup record alone.
fn every_line(g: &kit::Game, c: CardId) -> u32 {
    let mut ended = 0;
    let mut open = vec![(*g, record(g), card(c), Vec::new())];
    while let Some((mut g, mut r, c, mut line)) = open.pop() {
        line.push(c);
        let taken = take(&mut g, c);
        assert_eq!(taken.said(&mut r), None, "after {line:?}: {:?}", taken.log);
        if resolved(&g.s) {
            ended += 1;
            continue;
        }
        open.extend(g.legal().into_iter().map(|c| (g, r, c, line.clone())));
    }
    ended
}

/// An Overgrown Estate at each place of each small deck, met by the cards that trash from the deck,
/// also when their instructions are followed twice, and one in hand that Sewers trashes for them: it
/// draws only what does not lie apart.
#[test]
fn an_overgrown_estate_in_every_small_deck_a_trasher_looks_at() {
    let mut lines = 0;
    for by in ["Lookout", "Sentry", "Sentinel"] {
        let c = CardId::by_name(by).expect("a card");
        for on in [&[][..], &["Reckless"], &["Sewers"], &["Reckless", "Sewers"]] {
            let k = Kingdom::from_names(&[by, "Village"], on).and_then(Kingdom::with_shelters);
            let k = if on.contains(&"Reckless") { k.and_then(|k| k.with_trait("Reckless", by)) } else { k };
            let k = k.expect("runs");
            for size in 0..=6 {
                for place in 0..=size {
                    let mut deck = vec![id::COPPER; size];
                    let held = place == size;
                    if !held {
                        deck[place] = id::OVERGROWN_ESTATE;
                    }
                    let mut g = kit::Game::of(k.clone(), Rules::default(), 17);
                    let hand = [&[c][..], if held { &[id::OVERGROWN_ESTATE] } else { &[] }].concat();
                    g.arrange(P0, &hand, &deck, &[], &[]);
                    if on.contains(&"Sewers") {
                        g.own(P0, id::SEWERS);
                    }
                    g.action_phase();
                    lines += every_line(&g, c);
                }
            }
        }
    }
    println!("{lines} lines");
}

/// The -1 Card token takes the draw of a trashed Overgrown Estate.
#[test]
fn a_card_token_takes_an_overgrown_estate_s_draw() {
    let mut g = at(shelters(&["Chapel", "Relic"]), &[id::CHAPEL, id::OVERGROWN_ESTATE], &[]);
    g.set_tokens(P0, 0, 0, crate::state::Tokens::MINUS_CARD);
    let mut stepped = g;
    stepped.play(id::CHAPEL);
    stepped.step(card(id::OVERGROWN_ESTATE));
    stepped.close(id::CHAPEL);
    assert_eq!((stepped.size(Loc::Hand(P0)), stepped.tokens(P0)), (0, (0, 0, 0)));
    drive(g, &cards([id::CHAPEL, id::OVERGROWN_ESTATE]));
}

/// The cards that play a card again, wherever it is by then, or from the deck.
mod played_again {
    use super::*;

    /// The Spoils in their pile.
    fn spoils(g: &kit::Game) -> u8 {
        g.count(Loc::Supply, id::SPOILS)
    }

    /// `at`, in the Treasure phase.
    fn at_treasures(k: Kingdom, hand: &[CardId], top: &[CardId]) -> kit::Game {
        let mut g = kit::Game::of(k, Rules::default(), 17);
        g.arrange(P0, hand, &[top, &[id::COPPER; 6]].concat(), &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        g
    }

    /// A Necropolis costs 1, so a Procession that trashes it gains an Action costing 2, the Bane too.
    #[test]
    fn a_procession_on_a_necropolis_gains_a_card_of_the_bane() {
        let k = kingdom(&["Procession", "Young Witch", "Cellar", "Village"], true, false, Some("Hamlet"));
        let was = at(k, &[id::PROCESSION, id::NECROPOLIS], &[]);
        let mut g = was;
        g.play(id::PROCESSION);
        g.step(card(id::NECROPOLIS));
        assert_eq!((g.actions(), offered(&g.legal())), (4, vec![Some("Cellar"), Some("Hamlet")]));
        let g = drive(was, &cards([id::PROCESSION, id::NECROPOLIS, id::HAMLET]));
        assert_eq!((trashed(&was, &g, id::NECROPOLIS), g.count(Loc::Supply, id::HAMLET)), (1, 9));
    }

    /// A Procession trashes a card of the Bane; and one on a Young Witch asks for the Bane at each
    /// play: shown to the first, it does not answer the second.
    #[test]
    fn a_procession_on_the_bane_and_on_its_young_witch() {
        let piles = ["Procession", "Young Witch", "Village", "Workshop", "Laboratory"];
        let k = || kingdom(&piles, false, false, Some("Hamlet"));
        let was = at(k(), &[id::PROCESSION, id::HAMLET], &[]);
        let g = drive(was, &cards([id::PROCESSION, id::HAMLET, id::VILLAGE]));
        assert_eq!((trashed(&was, &g, id::HAMLET), g.count(Loc::Supply, id::VILLAGE)), (1, 9));

        let was = at(k(), &[id::PROCESSION, id::YOUNG_WITCH], &[id::HAMLET]);
        let g = drive(was, &cards([id::PROCESSION, id::YOUNG_WITCH, id::HAMLET]));
        assert_eq!((trashed(&was, &g, id::YOUNG_WITCH), g.count(Loc::Supply, id::CURSE)), (1, 9));
        assert_eq!(g.count(Loc::Supply, id::LABORATORY), 9);
    }

    /// Played twice by a Crown, a Spoils gives its coins twice and goes back once; the second play
    /// takes no other Spoils with it. In the Action phase a Crown offers none.
    #[test]
    fn a_crown_on_spoils() {
        let k = || Kingdom::from_names(&["Crown", "Bandit Camp", "Village"], &[]).expect("runs");
        let mut early = at(k(), &[id::CROWN, id::SPOILS], &[]);
        early.play(id::CROWN);
        assert_ne!(early.asks().map(|a| a.1), Some(Asker::Card(id::CROWN)));

        let was = at_treasures(k(), &[id::CROWN, id::SPOILS, id::SPOILS], &[]);
        let mut g = was;
        g.play(id::CROWN);
        g.step(card(id::SPOILS));
        let hand = g.count(Loc::Hand(P0), id::SPOILS);
        assert_eq!((g.coins(), hand, spoils(&g)), (6, 1, spoils(&was) + 1));
        assert_eq!(spoils(&drive(was, &cards([id::CROWN, id::SPOILS]))), spoils(&was) + 1);

        let was = at_treasures(k(), &[id::CROWN, id::CROWN, id::SPOILS, id::SPOILS], &[]);
        let mut g = was;
        for c in [id::CROWN, id::CROWN, id::SPOILS, id::SPOILS] {
            g.step(card(c));
        }
        assert_eq!((g.coins(), spoils(&g)), (12, spoils(&was) + 2));
        let g = drive(was, &cards([id::CROWN, id::CROWN, id::SPOILS, id::SPOILS]));
        assert_eq!(spoils(&g), spoils(&was) + 2);
    }

    /// A Specialist plays a Spoils in the Action phase, and again though it went back; a copy is not in
    /// the Supply and is not gained.
    #[test]
    fn a_specialist_on_spoils() {
        let k = || Kingdom::from_names(&["Specialist", "Crown", "Bandit Camp", "Village"], &[]).expect("runs");
        const AGAIN: Choice = Choice::Mode(0);
        const COPY: Choice = Choice::Mode(1);
        for (mode, coins) in [(AGAIN, 6), (COPY, 3)] {
            let was = at(k(), &[id::SPECIALIST, id::SPOILS, id::SPOILS], &[]);
            let mut g = was;
            g.play(id::SPECIALIST);
            g.step(card(id::SPOILS));
            g.step(mode);
            let mine = g.count(Loc::Hand(P0), id::SPOILS) + g.count(Loc::Discard(P0), id::SPOILS);
            assert_eq!((g.coins(), mine, spoils(&g)), (coins, 1, spoils(&was) + 1), "{mode:?}");
            let g = drive(was, &[card(id::SPECIALIST), card(id::SPOILS), mode]);
            assert_eq!(spoils(&g), spoils(&was) + 1, "{mode:?}");
        }
        // Each play of a Specialist that a Crown repeats plays a Spoils of its own, and that one again.
        let was = at(k(), &[id::CROWN, id::SPECIALIST, id::SPOILS, id::SPOILS], &[]);
        let picks = [card(id::CROWN), card(id::SPECIALIST), card(id::SPOILS), AGAIN, card(id::SPOILS), AGAIN];
        let mut g = was;
        picks.into_iter().for_each(|c| g.step(c));
        assert_eq!((g.coins(), spoils(&g)), (12, spoils(&was) + 2));
        assert_eq!(spoils(&drive(was, &picks)), spoils(&was) + 2);
    }

    /// Crystal Ball plays a Necropolis from the deck and no other Shelter; an Overgrown Estate it
    /// trashes draws the card beneath. A Spoils played from the deck goes back.
    #[test]
    fn a_crystal_ball_on_a_shelter_and_on_spoils() {
        const TRASH: Choice = Choice::Mode(0);
        const DISCARD: Choice = Choice::Mode(1);
        const PLAY: Choice = Choice::Mode(2);
        let looking = |top: CardId| {
            at_treasures(shelters(&["Crystal Ball", "Bandit Camp", "Village"]), &[id::CRYSTAL_BALL], &[top, id::SILVER])
        };
        for (top, plays) in
            [(id::NECROPOLIS, true), (id::SPOILS, true), (id::HOVEL, false), (id::OVERGROWN_ESTATE, false)]
        {
            let was = looking(top);
            let mut asked = was;
            asked.play(id::CRYSTAL_BALL);
            assert_eq!(asked.legal().contains(&PLAY), plays, "{}", top.name());
            for mode in [TRASH, DISCARD, PLAY].into_iter().filter(|&m| plays || m != PLAY) {
                let g = drive(was, &[card(id::CRYSTAL_BALL), mode]);
                assert_eq!(trashed(&was, &g, top), u8::from(mode == TRASH), "{} {mode:?}", top.name());
                let back = u8::from(top == id::SPOILS && mode == PLAY);
                assert_eq!(spoils(&g), spoils(&was) + back, "{} {mode:?}", top.name());
            }
        }
        let mut g = looking(id::OVERGROWN_ESTATE);
        g.play(id::CRYSTAL_BALL);
        g.step(TRASH);
        assert_eq!(g.count(Loc::Hand(P0), id::SILVER), 1);
    }

    /// A Way chosen for a Bandit Camp that Crystal Ball plays in the Buy phase gains no Spoils.
    #[test]
    fn a_way_at_a_bandit_camp_of_the_buy_phase() {
        let k = Kingdom::from_names(&["Crystal Ball", "Bandit Camp", "Village"], &["Way of the Ox"]).expect("runs");
        let was = at_treasures(k, &[id::CRYSTAL_BALL], &[id::BANDIT_CAMP]);
        let play = [card(id::CRYSTAL_BALL), Choice::Mode(2)];
        assert_eq!(spoils(&drive(was, &play)), 14);
        assert_eq!(spoils(&drive(was, &[&play[..], &[card(id::WAY_OF_THE_OX)]].concat())), 15);
    }
}
