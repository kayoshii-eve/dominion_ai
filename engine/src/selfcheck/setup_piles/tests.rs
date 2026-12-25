use super::*;
use crate::frame::Steps;
use crate::selfcheck::kit::{self, *};
use crate::selfcheck::{Game, CHECKS};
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
fn drive(mut g: kit::Game, wanted: &[Choice]) -> kit::Game {
    let most = usize::MAX;
    let mut game = Game { failure: None, ..Game::of(&g.s, (most, most, most), CHECKS) };
    let mut alone = record(&g);
    let (mut steps, mut wanted, turn) = (Steps::measuring(), wanted.to_vec(), g.s.turn.number);
    while g.s.turn.number == turn && g.s.decision().is_some() {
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
    Taken { before, after: g.s, d, c, log, hits: steps.take_hits() }
}

impl Taken {
    fn said(&self, record: &mut SetupRecord) -> Option<String> {
        record.differs(&self.before, &self.after, self.d, self.c, (&self.log, None), &self.hits)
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

/// The first Spoils of a Reckless Bandit Camp asks a Watchtower before the card is followed again. Beside
/// a Souk and a Way, with which `villages` counts what the no to the Way gave.
#[test]
fn a_watchtower_between_the_two_passes_of_a_reckless_bandit_camp() {
    let k = kingdom(&["Bandit Camp", "Watchtower", "Souk"], false, false, None);
    let k = k.with_trait("Reckless", "Bandit Camp").and_then(|k| k.with_landscape("Way of the Sheep")).expect("runs");
    let g = drive(at(k, &[id::BANDIT_CAMP, id::WATCHTOWER], &[]), &cards([id::BANDIT_CAMP, id::WATCHTOWER]));
    assert_eq!(g.count(Loc::Supply, id::SPOILS), 13);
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
