//! Scenes of the borders of a turn's phases, written from `docs/rules/` before the engine's code was
//! read: the accepted cards that meet each border, every step under every record of the self-check.

use super::kit::*;
use crate::frame::Steps;
use crate::setup::Kingdom;
use crate::turn::{GainTo, Step};

/// A game judged by every record from its state on.
struct Table {
    g: Game,
    r: super::Game,
    steps: Steps,
}

impl Table {
    fn of(g: Game) -> Table {
        let r = super::tests::records_of(&g);
        Table { g, r, steps: Steps::measuring() }
    }

    fn step(&mut self, c: Choice) {
        assert!(self.g.legal().contains(&c), "{c:?} at {:?} of {:?}", self.g.asks(), self.g.legal());
        self.r.step(&mut self.g.s, c, &mut self.g.rng, &mut self.steps);
        assert_eq!(self.r.failure, None, "{c:?}");
    }

    fn all(&mut self, script: &[Choice]) {
        script.iter().for_each(|&c| self.step(c));
    }

    fn at(&self, phase: Phase) -> bool {
        self.g.asks().is_some_and(|a| (a.1, a.2) == (Asker::Turn(phase), 0))
    }

    /// Stop until the turn's own decision of `phase`.
    fn until(&mut self, phase: Phase) {
        for _ in 0..40 {
            if self.at(phase) {
                return;
            }
            self.step(Choice::Stop);
        }
        panic!("no {phase:?} decision: {:?}", self.g.asks());
    }

    /// Stop, or the first choice, until the turn after this one is at a decision.
    fn over(&mut self) {
        let turn = self.g.turn().2;
        while self.g.turn().2 == turn {
            let legal = self.g.legal();
            self.step(if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
        }
    }

    fn offers(&self, c: CardId) -> bool {
        self.g.legal().contains(&card(c))
    }

    /// A window of the turn's structure offers `c`.
    fn hears(&self, c: CardId) -> bool {
        self.g.asks().is_some_and(|a| matches!((a.1, a.2), (Asker::Turn(_), 1))) && self.offers(c)
    }

    fn offers_debt(&self) -> bool {
        self.g.legal().contains(&Choice::PAY_DEBT)
    }

    /// Coins, Buys and Actions.
    fn has(&self) -> (u16, u8, u8) {
        (self.g.coins(), self.g.buys(), self.g.actions())
    }
}

/// P0 at its Action decision with `hand` over `top` and then Coppers, `coins` and `buys`, no card in the
/// trash.
fn table(k: Kingdom, hand: &[CardId], top: &[CardId], coins: u16, buys: u8) -> Table {
    let mut g = Game::of(k, Rules::default(), 17);
    g.arrange(P0, hand, top, &[id::COPPER; 10], &[]);
    g.empty_the_trash();
    g.action_phase();
    g.add_coins(coins);
    g.set_buys(buys);
    Table::of(g)
}

fn kingdom(piles: &[&str], landscapes: &[&str]) -> Kingdom {
    Kingdom::from_names(piles, landscapes).expect("cards the loop runs")
}

fn plain(piles: &[&str], hand: &[CardId], coins: u16, buys: u8) -> Table {
    table(kingdom(piles, &[]), hand, &[], coins, buys)
}

/// Picks a Treasury to be discarded next and answers its question.
fn send(t: &mut Table, back: bool) {
    t.step(card(id::TREASURY));
    assert!(t.hears(id::TREASURY), "{:?}", t.g.asks());
    t.step(if back { card(id::TREASURY) } else { Choice::Stop });
}

#[test]
fn crown_asks_for_the_phase_the_turn_has_come_back_to() {
    let hand = [id::CROWN, id::CROWN, id::VILLAGE, id::SILVER];
    let mut t = plain(&["Villa", "Crown", "Village"], &hand, 4, 2);
    t.until(Phase::Buy);
    t.step(card(id::VILLA));
    assert!(t.at(Phase::Action));
    t.step(card(id::CROWN));
    assert!(t.offers(id::VILLAGE) && t.offers(id::CROWN) && !t.offers(id::SILVER), "{:?}", t.g.legal());
    t.step(card(id::VILLAGE));
    assert_eq!(t.g.actions(), 5);
    t.until(Phase::Treasure);
    t.step(card(id::CROWN));
    assert!(t.offers(id::SILVER) && !t.offers(id::VILLA), "{:?}", t.g.legal());
    t.step(card(id::SILVER));
    assert!(t.g.coins() >= 4);
}

/// "The first Silver of the turn" is counted over the whole turn, and waits over a return.
#[test]
fn a_merchant_waits_over_a_return_and_pays_once() {
    for early in [false, true] {
        let hand = [id::MERCHANT, id::SILVER, id::SILVER];
        let mut t = plain(&["Villa", "Merchant"], &hand, 4, 3);
        t.step(card(id::MERCHANT));
        t.until(Phase::Treasure);
        if early {
            t.step(card(id::SILVER));
            assert_eq!(t.g.coins(), 4 + 3);
        }
        t.until(Phase::Buy);
        t.step(card(id::VILLA));
        t.until(Phase::Treasure);
        let had = t.g.coins();
        t.step(card(id::SILVER));
        assert_eq!(t.g.coins(), had + if early { 2 } else { 3 }, "{early}");
    }
}

/// Haggler hears the purchase of a Villa in either order, and a Villa it gives brings the Action phase
/// back too, once for two Hagglers.
#[test]
fn hagglers_and_villa() {
    for villa_first in [false, true] {
        let mut t = plain(&["Villa", "Haggler", "Village"], &[id::HAGGLER], 4, 2);
        t.step(card(id::HAGGLER));
        t.until(Phase::Buy);
        t.step(card(id::VILLA));
        assert!(t.offers(id::HAGGLER) && t.offers(id::VILLA), "{:?}", t.g.legal());
        t.step(card(if villa_first { id::VILLA } else { id::HAGGLER }));
        t.step(card(id::VILLAGE));
        assert!(t.at(Phase::Action), "{:?}", t.g.asks());
        assert_eq!((t.g.count(Loc::Hand(P0), id::VILLA), t.g.count(Loc::Discard(P0), id::VILLAGE)), (1, 1));
        t.over();
    }
    let mut t = plain(&["Villa", "Haggler", "Village"], &[id::HAGGLER, id::HAGGLER], 6, 3);
    t.g.set_actions(2);
    t.step(card(id::HAGGLER));
    t.step(card(id::HAGGLER));
    t.until(Phase::Buy);
    t.step(card(id::DUCHY));
    while !t.at(Phase::Action) {
        let c = if t.offers(id::VILLA) { id::VILLA } else { id::HAGGLER };
        t.step(card(c));
    }
    assert_eq!((t.g.count(Loc::Hand(P0), id::VILLA), t.g.actions()), (2, 2));
    t.over();
    assert_eq!(t.r.borders.as_ref().map(|b| b.counts.returns), Some(1));
}

/// A Watchtower moves the Villa away first: it stays where it went, and the Action and the phase come
/// all the same.
#[test]
fn a_villa_a_watchtower_moved_brings_the_action_phase_back_all_the_same() {
    for (to, at) in [(0, Loc::Trash), (1, Loc::Deck(P0))] {
        for villa_first in [false, true] {
            let mut t = plain(&["Villa", "Watchtower"], &[id::WATCHTOWER], 4, 2);
            t.until(Phase::Buy);
            t.step(card(id::VILLA));
            if villa_first && t.hears(id::VILLA) {
                t.step(card(id::VILLA));
            } else {
                t.step(card(id::WATCHTOWER));
                t.step(Choice::Mode(to));
                assert_eq!((t.g.count(at, id::VILLA), t.g.count(Loc::Hand(P0), id::VILLA)), (1, 0));
            }
            if t.hears(id::WATCHTOWER) {
                t.step(Choice::Stop);
            }
            assert!(t.at(Phase::Action), "{:?}", t.g.asks());
            assert_eq!(t.g.actions(), 2);
        }
    }
}

/// The window of the start of the Buy phase is in the Buy phase: a Villa gained there goes back, and the
/// Treasures come after the second start.
#[test]
fn a_villa_gained_as_the_buy_phase_starts() {
    let mut g = Game::new(&["Villa"]);
    g.arrange(P0, &[id::COPPER], &[id::COPPER; 6], &[], &[]);
    g.action_phase();
    g.until(P0, Phase::Treasure);
    g.buy_phase_starting();
    let villa = g.slot(id::VILLA);
    let gain = Step::Gain { player: P0, card: villa, to: GainTo::Discard, own: true, bought: false };
    g.run_steps(&[gain]);
    assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Action), 0)));
    assert_eq!((g.count(Loc::Hand(P0), id::VILLA), g.actions()), (1, 2));
    g.step(Choice::Stop);
    assert_eq!(g.asks(), Some((P0, Asker::Turn(Phase::Treasure), 0)));
    assert!(g.legal().contains(&card(id::COPPER)));
}

/// Toil plays a Workshop in the Buy phase, whose Villa is gained there. An Event was bought: no Treasure
/// for the rest of the turn.
#[test]
fn a_villa_gained_by_an_action_an_event_played_in_the_buy_phase() {
    let k = kingdom(&["Villa", "Workshop"], &["Toil"]);
    let mut t = table(k, &[id::WORKSHOP, id::SILVER], &[], 2, 1);
    t.until(Phase::Buy);
    t.all(&[card(id::TOIL), card(id::WORKSHOP), card(id::VILLA)]);
    assert!(t.at(Phase::Action), "{:?}", t.g.asks());
    t.step(card(id::VILLA));
    for _ in 0..4 {
        assert!(!(t.at(Phase::Treasure) && t.offers(id::SILVER)), "{:?}", t.g.legal());
        if t.at(Phase::Buy) {
            break;
        }
        t.step(Choice::Stop);
    }
    assert!(t.at(Phase::Buy) && t.g.count(Loc::Hand(P0), id::SILVER) == 1);
}

/// Bought for the possessed player it is the possessor's, in whose Buy phase nobody is.
#[test]
fn in_a_possessed_turn_no_phase_comes_back() {
    let mut g = possessed(&["Villa"], &[id::COPPER], &[id::COPPER; 6]);
    g.add_coins(8);
    g.set_buys(2);
    let mut t = Table::of(g);
    t.until(Phase::Buy);
    t.step(card(id::VILLA));
    assert!(t.at(Phase::Buy), "{:?}", t.g.asks());
    assert_eq!((t.g.count(Loc::Hand(P0), id::VILLA), t.g.actions(), t.has().0), (1, 1, 4));
    t.over();
}

/// At each end of a Buy phase, with two coins left and not with one; declined at the first end, a
/// Wine Merchant is offered at the second.
#[test]
fn wine_merchants_are_asked_about_at_each_end() {
    for left in [1, 2] {
        let mut g = Game::new(&["Villa", "Wine Merchant"]);
        g.arrange(P0, &[id::COPPER], &[id::COPPER; 6], &[], &[]);
        g.to_mat(P0, id::WINE_MERCHANT);
        g.to_mat(P0, id::WINE_MERCHANT);
        g.action_phase();
        g.add_coins(4 + left);
        g.set_buys(2);
        let mut t = Table::of(g);
        t.until(Phase::Buy);
        t.step(card(id::VILLA));
        assert_eq!(t.hears(id::WINE_MERCHANT), left == 2);
        if left == 2 {
            t.step(card(id::WINE_MERCHANT));
            assert!(t.hears(id::WINE_MERCHANT));
            t.step(Choice::Stop);
        }
        assert!(t.at(Phase::Action), "{:?}", t.g.asks());
        t.step(Choice::Stop);
        t.step(card(id::COPPER));
        t.until(Phase::Buy);
        t.step(Choice::Stop);
        assert!(t.hears(id::WINE_MERCHANT), "{left}: {:?}", t.g.asks());
        t.over();
        assert_eq!(t.g.count(Loc::Tavern(P0), id::WINE_MERCHANT), if left == 2 { 1 } else { 2 });
    }
}

/// Which gains keep a Treasury from going back: a Victory card in any Buy phase of the turn, and none
/// gained in an Action phase, before or after a return.
#[test]
fn a_victory_card_of_any_buy_phase_keeps_treasuries_off_the_deck() {
    let (villa, estate, shop) = (card(id::VILLA), card(id::ESTATE), card(id::WORKSHOP));
    let (stop, none) = (Choice::Stop, &[][..]);
    let cases: [(&str, &[Choice], bool); 6] = [
        ("nothing", none, true),
        ("a Workshop's", &[shop, estate], true),
        ("bought before the return", &[stop, stop, estate, villa], false),
        ("bought after it", &[stop, stop, villa, stop, stop, estate], false),
        ("a Workshop's after it", &[stop, stop, villa, shop, estate], true),
        ("a Silver", &[stop, stop, card(id::SILVER)], true),
    ];
    for (what, script, back) in cases {
        let mut t = plain(&["Villa", "Treasury", "Workshop"], &[id::TREASURY, id::WORKSHOP], 9, 4);
        t.g.set_actions(2);
        t.r = super::tests::records_of(&t.g);
        t.step(card(id::TREASURY));
        for &c in script {
            // A Treasure or Buy decision that a hand of no Treasures skips is no step of the script.
            if c != stop || !t.at(Phase::Buy) {
                t.step(c);
            }
        }
        while !t.at(Phase::Cleanup) && t.g.turn().2 == 1 {
            t.step(stop);
        }
        assert_eq!(t.at(Phase::Cleanup), back, "{what}");
        if back {
            send(&mut t, true);
            t.over();
            assert_eq!(t.g.count(Loc::Hand(P0), id::TREASURY), 1, "{what}");
        }
    }
}

/// What the possessed player buys the possessor gains, so the Treasury may go back.
#[test]
fn a_possessed_player_gained_no_province() {
    let mut g = possessed(&["Treasury"], &[id::TREASURY], &[id::COPPER; 9]);
    g.add_coins(8);
    let mut t = Table::of(g);
    t.step(card(id::TREASURY));
    t.until(Phase::Buy);
    t.step(card(id::PROVINCE));
    t.until(Phase::Cleanup);
    assert_eq!(t.g.actor(), Some(P0));
    send(&mut t, true);
    t.over();
    assert_eq!(t.g.count(Loc::Hand(P1), id::TREASURY), 1);
}

/// The Throne Room and its Caravan stay, two Treasuries beside them are asked about one by one.
#[test]
fn treasuries_beside_cards_that_stay() {
    let hand = [id::THRONE_ROOM, id::CARAVAN, id::TREASURY, id::TREASURY];
    let mut t = plain(&["Throne Room", "Caravan", "Treasury"], &hand, 0, 1);
    t.g.set_actions(3);
    t.r = super::tests::records_of(&t.g);
    t.all(&[card(id::THRONE_ROOM), card(id::CARAVAN), card(id::TREASURY), card(id::TREASURY)]);
    t.until(Phase::Cleanup);
    assert!(!t.offers(id::THRONE_ROOM) && !t.offers(id::CARAVAN), "{:?}", t.g.legal());
    send(&mut t, true);
    assert!(t.at(Phase::Cleanup), "{:?}", t.g.asks());
    send(&mut t, false);
    t.over();
    let at = |at, c| t.g.count(at, c);
    assert_eq!((at(Loc::InPlay(P0), id::CARAVAN), at(Loc::InPlay(P0), id::THRONE_ROOM)), (1, 1));
    assert_eq!((at(Loc::Hand(P0), id::TREASURY), at(Loc::Discard(P0), id::TREASURY)), (1, 1));
}

/// Its ability is of the discard, not of its instructions: used as a Way or under an Enchantress it may
/// go back; played by a card that leaves it in the Supply it is not discarded.
#[test]
fn a_treasury_whose_instructions_did_not_run() {
    let k = kingdom(&["Treasury"], &["Way of the Ox"]);
    let mut t = table(k, &[id::TREASURY], &[], 0, 1);
    t.all(&[card(id::TREASURY), card(id::WAY_OF_THE_OX)]);
    assert_eq!(t.has(), (0, 1, 2));
    t.until(Phase::Cleanup);
    send(&mut t, true);

    let mut g = Game::with(&["Treasury", "Enchantress"], Rules { auto_single: false }, 17);
    g.next_turn();
    g.arrange(P1, &[id::ENCHANTRESS], &[id::COPPER; 6], &[], &[]);
    g.action_phase();
    g.arrange(P0, &[id::TREASURY], &[id::COPPER; 9], &[], &[]);
    let mut t = Table::of(g);
    t.step(card(id::ENCHANTRESS));
    t.over();
    t.until(Phase::Action);
    t.step(card(id::TREASURY));
    while !t.at(Phase::Action) {
        let c = t.g.legal()[0];
        t.step(c);
    }
    assert_eq!(t.has(), (0, 1, 1));
    t.until(Phase::Cleanup);
    send(&mut t, true);

    let mut t = plain(&["Treasury", "Overlord", "Village"], &[id::OVERLORD], 0, 1);
    t.all(&[card(id::OVERLORD), card(id::TREASURY)]);
    assert_eq!(t.g.coins(), 1);
    while t.g.turn().2 == 1 {
        assert!(!t.hears(id::TREASURY) && !t.at(Phase::Cleanup), "{:?}", t.g.asks());
        t.step(Choice::Stop);
    }
}

/// Of a Reckless pile it goes back there, unless its owner puts it on the deck.
#[test]
fn a_reckless_treasury() {
    for back in [true, false] {
        let k = kingdom(&["Treasury"], &[]).with_trait("Reckless", "Treasury").expect("a pile that takes it");
        let mut t = table(k, &[id::TREASURY], &[], 0, 1);
        let pile = t.g.count(Loc::Supply, id::TREASURY);
        t.step(card(id::TREASURY));
        assert_eq!(t.g.coins(), 2);
        t.until(Phase::Cleanup);
        send(&mut t, back);
        t.over();
        let found = (t.g.count(Loc::Supply, id::TREASURY) - pile, t.g.count(Loc::Hand(P0), id::TREASURY));
        assert_eq!(found, if back { (0, 1) } else { (1, 0) });
    }
}

/// A Royal Carriage plays it again; it leaves play once.
#[test]
fn a_royal_carriage_on_a_treasury_and_on_a_snowy_village() {
    let mut t = Table::of(Game::with_carriage("Treasury", &[id::TREASURY], &[id::COPPER; 9]));
    t.all(&[card(id::TREASURY), card(id::ROYAL_CARRIAGE)]);
    assert_eq!(t.has(), (2, 1, 2));
    t.until(Phase::Cleanup);
    send(&mut t, false);
    assert!(!t.at(Phase::Cleanup), "{:?}", t.g.asks());

    let mut t = Table::of(Game::with_carriage("Snowy Village", &[id::SNOWY_VILLAGE], &[id::COPPER; 9]));
    t.step(card(id::SNOWY_VILLAGE));
    assert_eq!(t.has(), (0, 2, 4));
    t.step(card(id::ROYAL_CARRIAGE));
    assert_eq!((t.has(), t.g.size(Loc::Hand(P0))), ((0, 3, 4), 2));
}

/// No Action comes after it: from Villagers, a Way, another copy, a Villa bought, or a play again.
#[test]
fn no_road_to_more_actions_after_a_snowy_village() {
    let mut t =
        plain(&["Snowy Village", "Villa", "Village"], &[id::SNOWY_VILLAGE, id::SNOWY_VILLAGE, id::VILLAGE], 4, 1);
    t.step(card(id::SNOWY_VILLAGE));
    assert_eq!(t.has(), (4, 2, 4));
    // No record of the tokens knows of these, so the step is not judged.
    let mut villagers = t.g;
    villagers.set_tokens(P0, 0, 2, 0);
    villagers.step(Choice::SPEND_VILLAGER);
    assert_eq!((villagers.actions(), villagers.tokens(P0).1), (4, 1));
    t.step(card(id::SNOWY_VILLAGE));
    assert_eq!(t.has(), (4, 3, 3));
    t.step(card(id::VILLAGE));
    assert_eq!(t.g.actions(), 2);
    t.until(Phase::Buy);
    t.step(card(id::VILLA));
    assert!(t.at(Phase::Action));
    assert_eq!(t.has(), (0, 2, 2));
    t.step(card(id::VILLA));
    assert_eq!(t.has(), (1, 3, 1));

    // Used as a Way it is no Snowy Village, and after one that was the Way gives nothing.
    let k = kingdom(&["Snowy Village"], &["Way of the Ox"]);
    let mut t = table(k, &[id::SNOWY_VILLAGE; 3], &[], 0, 1);
    let (snowy, ox) = (card(id::SNOWY_VILLAGE), card(id::WAY_OF_THE_OX));
    t.all(&[snowy, ox]);
    assert_eq!(t.g.actions(), 2);
    t.all(&[snowy, Choice::Stop]);
    assert_eq!(t.g.actions(), 5);
    t.all(&[snowy, ox]);
    assert_eq!(t.g.actions(), 4);
}

/// Played by Way of the Mouse it is followed at once, with no question about a Way of its own.
#[test]
fn a_snowy_village_set_aside_for_the_mouse() {
    let mut g = Game::mouse(&["Village", "Villa"], "Snowy Village", Rules::default(), 17);
    g.arrange(P0, &[id::VILLAGE, id::VILLAGE], &[id::COPPER; 9], &[], &[]);
    g.action_phase();
    g.add_coins(4);
    let mut t = Table::of(g);
    t.all(&[card(id::VILLAGE), card(id::WAY_OF_THE_MOUSE)]);
    assert_eq!(t.has(), (4, 2, 4));
    t.all(&[card(id::VILLAGE), Choice::Stop]);
    assert_eq!(t.g.actions(), 3);
    t.until(Phase::Buy);
    t.step(card(id::VILLA));
    assert!(t.at(Phase::Action));
    assert_eq!(t.has(), (0, 1, 3));
}

/// A Donate whose player holds every card takes nothing to the hand, and is made all the same.
#[test]
fn a_donate_with_every_card_in_hand() {
    let mut t = table(kingdom(&["Village"], &["Donate"]), &[id::ESTATE; 3], &[], 0, 1);
    t.g.arrange(P0, &[id::ESTATE; 3], &[], &[], &[]);
    t.r = super::tests::records_of(&t.g);
    t.until(Phase::Buy);
    t.step(card(id::DONATE));
    t.over();
    while t.g.turn().0 != P0 {
        t.over();
    }
    assert_eq!(t.g.asks().map(|a| a.1), Some(Asker::Card(id::DONATE)));
    t.step(card(id::ESTATE));
    t.until(Phase::Action);
    assert_eq!((t.g.size(Loc::Hand(P0)), t.g.count(Loc::Trash, id::ESTATE) > 0), (2, true));
}

/// Estates under Inheritance with each of the four cards that may lie there.
#[test]
fn estates_that_play_the_cards_of_the_borders() {
    let g = Game::inheriting(id::SNOWY_VILLAGE, &[id::ESTATE, id::ESTATE], &[id::COPPER; 9]);
    let mut t = Table::of(g);
    t.step(card(id::ESTATE));
    assert_eq!(t.has(), (0, 2, 4));
    t.step(card(id::ESTATE));
    assert_eq!(t.has(), (0, 3, 3));

    // An Estate gained is no Villa gained.
    let mut g = Game::inheriting(id::VILLA, &[id::ESTATE], &[id::COPPER; 9]);
    g.add_coins(2);
    let mut t = Table::of(g);
    t.step(card(id::ESTATE));
    assert_eq!(t.has(), (3, 2, 2));
    t.until(Phase::Buy);
    t.step(card(id::ESTATE));
    assert!(t.at(Phase::Buy), "{:?}", t.g.asks());

    // An Estate trashed is no Fortress trashed.
    let mut g = Game::new(&["Fortress", "Chapel"]);
    g.set_heir(P0, id::FORTRESS);
    g.arrange(P0, &[id::CHAPEL, id::ESTATE], &[id::COPPER; 9], &[], &[]);
    g.empty_the_trash();
    g.action_phase();
    let mut t = Table::of(g);
    t.all(&[card(id::CHAPEL), card(id::ESTATE)]);
    if t.g.asks().is_some_and(|a| a.1 == Asker::Card(id::CHAPEL)) {
        t.step(Choice::Stop);
    }
    assert_eq!((t.g.count(Loc::Trash, id::ESTATE), t.g.count(Loc::Hand(P0), id::ESTATE)), (1, 0));

    // The Shaman under the token has its pile in the game: its rule acts, and the Estate trashes.
    let g = Game::inheriting(id::SHAMAN, &[id::ESTATE, id::CURSE], &[id::COPPER; 9]);
    let mut t = Table::of(g);
    t.step(card(id::ESTATE));
    assert_eq!(t.has(), (1, 1, 1));
    t.step(card(id::CURSE));
    assert_eq!(t.g.count(Loc::Trash, id::CURSE), 1);
    t.over();
}

/// It is trashed twice at most by what reads a trash, and is in the hand after each: a Procession still
/// gives the card a trashed Fortress is worth, Tomb a point, Sewers another trash.
#[test]
fn a_fortress_under_procession_tomb_and_sewers() {
    let k = kingdom(&["Fortress", "Procession", "Treasury"], &["Tomb"]);
    let mut t = table(k, &[id::PROCESSION, id::FORTRESS], &[], 0, 1);
    t.all(&[card(id::PROCESSION), card(id::FORTRESS)]);
    while !t.at(Phase::Action) {
        // Tomb and the Fortress, in either order, then what the Fortress is worth.
        let c = t.g.legal()[0];
        t.step(c);
    }
    let at = |t: &Table, at, c| t.g.count(at, c);
    assert_eq!((at(&t, Loc::Hand(P0), id::FORTRESS), at(&t, Loc::Discard(P0), id::TREASURY)), (1, 1));
    assert_eq!((t.g.actions(), t.g.vp_tokens()[0], t.g.size(Loc::Trash)), (4, 1, 0));
    t.over();

    let k = kingdom(&["Fortress", "Chapel"], &["Sewers", "Tomb"]);
    let mut t = table(k, &[id::CHAPEL, id::FORTRESS, id::CURSE], &[], 0, 1);
    t.g.own(P0, id::SEWERS);
    t.r = super::tests::records_of(&t.g);
    t.all(&[card(id::CHAPEL), card(id::FORTRESS)]);
    let mut trashed = 0;
    while !t.at(Phase::Action) {
        let legal = t.g.legal();
        let asks = t.g.asks().expect("a decision").1 == Asker::Card(id::SEWERS);
        // The Fortress is in the hand again when Sewers asks for a card, unless Sewers came first.
        let c = [id::FORTRESS, id::SEWERS, id::CURSE].map(card).into_iter().find(|c| legal.contains(c));
        trashed += u8::from(asks && c.is_some());
        t.step(c.unwrap_or(legal[0]));
    }
    assert_eq!((trashed, t.g.vp_tokens()[0]), (1, 2));
    assert_eq!(at(&t, Loc::Hand(P0), id::FORTRESS), 1);
}

/// A possessed player's Fortress goes aside or to the hand as the possessor says; the possessor's own,
/// trashed in that turn, just comes back.
#[test]
fn a_fortress_in_a_possessed_turn() {
    for aside in [false, true] {
        let g = possessed(&["Fortress", "Chapel"], &[id::CHAPEL, id::FORTRESS], &[id::COPPER; 9]);
        let mut t = Table::of(g);
        t.all(&[card(id::CHAPEL), card(id::FORTRESS)]);
        assert_eq!((t.g.actor(), t.g.asks().map(|a| a.1)), (Some(P0), Some(Asker::Card(id::FORTRESS))));
        t.step(Choice::Mode(u8::from(aside)));
        assert_eq!(t.g.count(Loc::Hand(P1), id::FORTRESS), u8::from(!aside));
        assert_eq!(t.g.count(Loc::PossessedTrash(P1), id::FORTRESS), u8::from(aside));
        t.over();
        assert_eq!((t.g.count(Loc::Discard(P1), id::FORTRESS), t.g.count(Loc::Trash, id::FORTRESS)), (1, 0));
    }
    let mut g = possessed(&["Fortress", "Swindler"], &[id::SWINDLER], &[id::COPPER; 9]);
    g.onto_deck(P0, id::FORTRESS);
    let mut t = Table::of(g);
    t.step(card(id::SWINDLER));
    while !t.at(Phase::Action) {
        assert_ne!(t.g.asks().map(|a| a.1), Some(Asker::Card(id::FORTRESS)), "nothing sets it aside");
        let c = t.g.legal()[0];
        t.step(c);
    }
    assert_eq!((t.g.count(Loc::Hand(P0), id::FORTRESS), t.g.count(Loc::Trash, id::FORTRESS)), (1, 0));
}

/// Debt forbids a purchase however it is paid: with an Action in hand as well.
#[test]
fn an_animal_fair_and_one_debt() {
    for coins in [0, 1] {
        let mut t = plain(&["Animal Fair", "Village"], &[id::VILLAGE], coins, 1);
        t.g.set_debt(P0, 1);
        t.r = super::tests::records_of(&t.g);
        while !t.at(Phase::Buy) && t.g.turn().2 == 1 {
            t.step(Choice::Stop);
        }
        assert!(!t.offers(id::ANIMAL_FAIR), "{:?}", t.g.legal());
        if coins == 1 {
            t.all(&[Choice::PAY_DEBT, card(id::ANIMAL_FAIR)]);
            let at = |at, c| t.g.count(at, c);
            assert_eq!((at(Loc::Trash, id::VILLAGE), at(Loc::Discard(P0), id::ANIMAL_FAIR)), (1, 1));
            assert_eq!(t.has().0, 0);
        }
    }
}

/// Two Donates, then Shaman's gain from what they trashed, beside a Caravan, in the next turn and in an
/// Outpost turn, which is the buyer's next too.
#[test]
fn two_donates_come_before_everything_of_the_start() {
    for outpost in [false, true] {
        let k = kingdom(&["Shaman", "Caravan", "Outpost"], &["Donate"]);
        let hand = [id::CARAVAN, id::OUTPOST, id::ESTATE];
        let mut t = table(k, &hand, &[], 0, 2);
        t.g.set_actions(3);
        t.g.add_coins(8);
        t.r = super::tests::records_of(&t.g);
        t.step(card(id::CARAVAN));
        if outpost {
            t.step(card(id::OUTPOST));
        }
        t.until(Phase::Buy);
        t.step(card(id::DONATE));
        while t.offers_debt() {
            t.step(Choice::PAY_DEBT);
        }
        t.step(card(id::DONATE));
        while t.g.turn().2 == 1 || t.g.turn().0 != P0 {
            t.step(Choice::Stop);
        }
        assert_eq!(t.g.turn().2, if outpost { 2 } else { 3 });
        while t.g.asks().is_some_and(|a| a.1 == Asker::Card(id::DONATE)) {
            t.step(if t.offers(id::ESTATE) { card(id::ESTATE) } else { Choice::Stop });
        }
        assert!(t.offers(id::CARAVAN) && t.offers(id::SHAMAN), "{:?} {:?}", t.g.asks(), t.g.legal());
        while !t.at(Phase::Action) {
            let c = t.g.legal()[0];
            t.step(c);
        }
        assert_eq!(t.g.count(Loc::Trash, id::ESTATE), 0);
        assert_eq!(t.r.borders.as_ref().map(|b| (b.counts.donates, b.counts.shamans)), Some((2, 1)));
    }
}

/// Every turn, one card: of an ordinary turn, an Outpost turn, a possessed one, whose gain is the
/// possessor's; and none where the Shaman is only the Mouse's.
#[test]
fn shaman_s_gain_in_every_kind_of_turn() {
    let trash = [id::VILLAGE, id::GOLD, id::PROVINCE];
    let mut g = Game::new(&["Shaman", "Outpost", "Possession", "Village"]);
    g.arrange(P0, &[id::OUTPOST, id::POSSESSION], &[id::COPPER; 12], &[], &[]);
    g.empty_the_trash();
    trash.into_iter().for_each(|c| g.drain(c, 4));
    g.action_phase();
    g.set_actions(2);
    let mut t = Table::of(g);
    t.all(&[card(id::OUTPOST), card(id::POSSESSION)]);
    let mut kinds = Vec::new();
    for _ in 0..4 {
        t.over();
        let (_, kind, _) = t.g.turn();
        assert_eq!(t.g.asks().map(|a| a.1), Some(Asker::Card(id::SHAMAN)), "{kind:?}");
        assert!(t.offers(id::VILLAGE) && t.offers(id::GOLD) && !t.offers(id::PROVINCE) && !t.offers(id::POSSESSION));
        let had = t.g.count(Loc::Discard(P0), id::GOLD);
        t.step(card(id::GOLD));
        assert_ne!(t.g.asks().map(|a| a.1), Some(Asker::Card(id::SHAMAN)), "a second gain");
        if kind == TurnKind::Possessed {
            assert_eq!(t.g.count(Loc::Discard(P0), id::GOLD), had + 1);
        }
        kinds.push(kind);
    }
    assert_eq!(t.g.count(Loc::Trash, id::GOLD), 0);
    assert!(kinds.contains(&TurnKind::Possessed) && kinds.contains(&TurnKind::Outpost), "{kinds:?}");

    let mut g = Game::mouse(&["Village"], "Shaman", Rules::default(), 17);
    g.drain(id::VILLAGE, 2);
    let mut t = Table::of(g);
    t.over();
    t.over();
    assert_eq!(t.g.count(Loc::Trash, id::VILLAGE), 2);
}

/// Annex's Duchy is a Victory card gained in the Buy phase.
#[test]
fn an_annex_keeps_the_treasury_from_going_back() {
    let k = kingdom(&["Treasury"], &["Annex"]);
    let mut t = table(k, &[id::TREASURY], &[], 0, 1);
    t.step(card(id::TREASURY));
    t.until(Phase::Buy);
    t.step(card(id::ANNEX));
    while t.g.turn().2 == 1 {
        assert!(!t.at(Phase::Cleanup));
        t.step(Choice::Stop);
    }
    assert_eq!((t.g.debt(P0), t.g.top_of_discard(P0).is_some()), (8, true));
}

/// Priest pays for each later trash of a Fortress, which is in the hand again each time, and not for the
/// trash of its own.
#[test]
fn a_priest_and_a_fortress_that_comes_back() {
    let mut t = plain(&["Priest", "Fortress", "Chapel"], &[id::PRIEST, id::CHAPEL, id::FORTRESS], 0, 1);
    t.g.set_actions(3);
    t.r = super::tests::records_of(&t.g);
    t.step(card(id::PRIEST));
    t.step(card(id::FORTRESS));
    assert_eq!((t.g.coins(), t.g.count(Loc::Hand(P0), id::FORTRESS)), (2, 1));
    t.all(&[card(id::CHAPEL), card(id::FORTRESS)]);
    while !t.at(Phase::Action) {
        let c = t.g.legal()[0];
        t.step(c);
    }
    assert_eq!((t.g.coins(), t.g.count(Loc::Hand(P0), id::FORTRESS)), (4, 1));
}

/// A Knight and a Ruins lie in the trash as any card does: Shaman's rule offers both by their own cost. A
/// Lackeys gained there gives its Villagers.
#[test]
fn shaman_takes_a_knight_a_ruins_or_a_lackeys() {
    let mut g = Game::new(&["Shaman", "Dame Anna", "Cultist", "Lackeys"]);
    let knight = [id::DAME_ANNA, id::DAME_JOSEPHINE, id::DAME_MOLLY].into_iter().find(|&k| g.s.slot_of(k).is_some());
    let ruins = [id::ABANDONED_MINE, id::RUINED_LIBRARY, id::RUINED_MARKET, id::RUINED_VILLAGE, id::SURVIVORS];
    let ruins = ruins.into_iter().find(|&k| g.s.slot_of(k).is_some()).expect("a Ruins");
    let knight = knight.expect("a Knight");
    g.empty_the_trash();
    let all = [knight, ruins, id::LACKEYS];
    for lies in [&all[..], &all[..1], &all[1..2], &all[2..]] {
        let mut g = g;
        lies.iter().for_each(|&c| g.drain(c, 1));
        let mut t = Table::of(g);
        t.over();
        assert_eq!(t.g.turn().0, P1);
        if let &[one] = lies {
            // The one card is gained without a question.
            let villagers = if one == id::LACKEYS { 2 } else { 0 };
            assert_eq!((t.g.count(Loc::Trash, one), t.g.tokens(P1).1), (0, villagers), "{one:?}");
        } else {
            assert!(lies.iter().all(|&c| t.offers(c)), "{:?} {:?}", t.g.asks(), t.g.legal());
        }
    }
}

/// Coffers and Villagers over a return: a coin of a Coffers buys the Villa, and a Villagers may be spent
/// again in the Action phase that comes back.
#[test]
fn coffers_and_villagers_over_a_return() {
    let mut g = Game::new(&["Villa", "Wine Merchant", "Village", "Lackeys", "Spices"]);
    g.arrange(P0, &[id::VILLAGE], &[id::COPPER; 9], &[], &[]);
    g.to_mat(P0, id::WINE_MERCHANT);
    g.action_phase();
    g.add_coins(9);
    g.set_buys(4);
    let mut t = Table::of(g);
    t.until(Phase::Buy);
    t.all(&[card(id::LACKEYS), card(id::VILLA)]);
    // Two Villagers of the Lackeys; three coins are left.
    assert!(t.hears(id::WINE_MERCHANT), "{:?}", t.g.asks());
    t.step(card(id::WINE_MERCHANT));
    assert!(t.at(Phase::Action));
    let had = t.g.actions();
    t.step(Choice::SPEND_VILLAGER);
    assert_eq!((t.g.actions(), t.g.tokens(P0).1), (had + 1, 1));
    t.over();
}

/// Practice in the Buy phase plays a Treasury twice and a Snowy Village twice: each Treasury is asked
/// about once, and the Snowy Village gives its Actions once.
#[test]
fn practice_on_a_treasury_and_on_a_snowy_village() {
    let k = kingdom(&["Treasury", "Snowy Village"], &["Practice"]);
    let mut t = table(k, &[id::TREASURY, id::SNOWY_VILLAGE], &[], 6, 2);
    t.until(Phase::Buy);
    t.step(card(id::PRACTICE));
    t.step(card(id::TREASURY));
    assert_eq!(t.g.count(Loc::InPlay(P0), id::TREASURY), 1);
    let had = t.g.actions();
    t.step(card(id::PRACTICE));
    if t.offers(id::SNOWY_VILLAGE) {
        t.step(card(id::SNOWY_VILLAGE));
    }
    assert_eq!(t.g.actions(), had + 4);
    t.until(Phase::Cleanup);
    send(&mut t, true);
    assert!(!t.at(Phase::Cleanup), "{:?}", t.g.asks());
}

/// The cards in play are asked about first, then Coastal Haven which cards stay in the hand: the Treasury
/// put back is in the next hand beside the card kept, and one left to go with the rest is asked no more.
#[test]
fn coastal_haven_and_a_treasury_in_one_clean_up() {
    for back in [true, false] {
        let k = kingdom(&["Treasury", "Underling"], &["Coastal Haven"]);
        let mut t = table(k, &[id::TREASURY, id::GOLD], &[], 0, 1);
        t.step(card(id::TREASURY));
        t.until(Phase::Cleanup);
        if back {
            send(&mut t, true);
        } else {
            t.step(Choice::Stop);
        }
        assert!(t.hears(id::COASTAL_HAVEN), "{:?} {:?}", t.g.asks(), t.g.legal());
        t.step(card(id::COASTAL_HAVEN));
        t.step(card(id::GOLD));
        assert_eq!(t.g.turn().2, 2, "{:?}", t.g.asks());
        let hand = [id::GOLD, id::TREASURY].map(|c| t.g.count(Loc::Hand(P0), c));
        assert_eq!((hand, t.g.size(Loc::Hand(P0))), ([1, u8::from(back)], 6));
    }
}

/// Trappers' Lodge hears a card gained from the trash as the turn starts.
#[test]
fn trappers_lodge_takes_the_card_shaman_s_rule_gains() {
    let mut g = Game::of(kingdom(&["Shaman", "Underling"], &["Trappers' Lodge"]), Rules::default(), 17);
    g.empty_the_trash();
    g.drain(id::GOLD, 1);
    let mut t = Table::of(g);
    t.over();
    assert!(t.hears(id::TRAPPERS_LODGE), "{:?} {:?}", t.g.asks(), t.g.legal());
    t.step(card(id::TRAPPERS_LODGE));
    assert_eq!((t.g.count(Loc::Deck(P1), id::GOLD), t.g.size(Loc::Trash)), (1, 0));
}

/// A Treasury that went back to its pile by its Way is not discarded, and nobody is asked; nor about a Wine
/// Merchant once an Asceticism has taken the coins.
#[test]
fn a_turn_that_ends_with_the_treasury_or_the_coins_gone() {
    let mut t = table(kingdom(&["Treasury"], &["Way of the Butterfly"]), &[id::TREASURY], &[], 0, 0);
    t.all(&[card(id::TREASURY), card(id::WAY_OF_THE_BUTTERFLY), Choice::Mode(0)]);
    if t.g.asks().is_some_and(|a| a.1 == Asker::Card(id::WAY_OF_THE_BUTTERFLY)) {
        let c = t.g.legal()[0];
        t.step(c);
    }
    while t.g.turn().2 == 1 {
        assert!(!t.at(Phase::Cleanup), "{:?}", t.g.asks());
        t.step(Choice::Stop);
    }

    let mut g = Game::of(kingdom(&["Wine Merchant"], &["Asceticism"]), Rules::default(), 17);
    g.arrange(P0, &[id::ESTATE, id::CURSE], &[id::COPPER; 6], &[], &[]);
    g.to_mat(P0, id::WINE_MERCHANT);
    g.action_phase();
    g.add_coins(4);
    let mut t = Table::of(g);
    t.until(Phase::Buy);
    t.step(card(id::ASCETICISM));
    let pays = t.g.legal();
    assert_eq!(t.g.asks().map(|a| a.1), Some(Asker::Card(id::ASCETICISM)), "{pays:?}");
    t.step(pays[pays.len() - 1]);
    t.over();
}

/// A Rice Broker that trashes a Fortress draws for it and has it in the hand again.
#[test]
fn a_rice_broker_trashes_a_fortress() {
    let hand = [id::RICE_BROKER, id::FORTRESS, id::COPPER];
    let mut t = plain(&["Rice Broker", "Fortress"], &hand, 0, 1);
    t.step(card(id::RICE_BROKER));
    t.step(card(id::FORTRESS));
    assert_eq!((t.g.count(Loc::Hand(P0), id::FORTRESS), t.g.size(Loc::Hand(P0))), (1, 7));
}

/// Gained onto the deck, a Villa lies where Trappers' Lodge would put it, and its own ability then takes
/// it to the hand: that move is the only one, and not the Lodge's.
#[test]
fn trappers_lodge_on_a_villa_an_armory_put_on_the_deck() {
    let k = kingdom(&["Villa", "Armory", "Underling"], &["Trappers' Lodge"]);
    let mut t = table(k, &[id::ARMORY], &[], 0, 1);
    t.step(card(id::ARMORY));
    t.step(card(id::VILLA));
    assert!(t.hears(id::TRAPPERS_LODGE), "{:?} {:?}", t.g.asks(), t.g.legal());
    t.step(card(id::TRAPPERS_LODGE));
    assert_eq!((t.g.count(Loc::Hand(P0), id::VILLA), t.g.favors()[0], t.g.actions()), (1, 0, 1));
    t.over();
}

/// The Engineer of an inner Procession trashes itself and gains the very card the outer one gains for the
/// inner one in the same step: the first gain is the Engineer's, for which the inner one finds nothing.
#[test]
fn an_engineer_s_gain_is_no_procession_s() {
    let k = kingdom(&["Procession", "Engineer", "Throne Room"], &["Cheap"]);
    let k = k.with_trait("Cheap", "Procession").expect("a pile of the kingdom");
    let mut t = table(k, &[id::PROCESSION, id::PROCESSION, id::ENGINEER], &[], 0, 1);
    let room = card(id::THRONE_ROOM);
    t.all(&[card(id::PROCESSION), card(id::PROCESSION), card(id::ENGINEER), room, Choice::Mode(0), room]);
    t.all(&[Choice::Mode(1), room]);
    assert_eq!((t.g.count(Loc::Discard(P0), id::THRONE_ROOM), t.g.size(Loc::Trash)), (4, 2));
    t.over();
}

/// Shepherd's cards are drawn before the card Procession gains for it asks its question.
#[test]
fn a_souk_gained_for_a_shepherd_asks_after_its_draws() {
    let mut t = plain(&["Procession", "Shepherd", "Souk"], &[id::PROCESSION, id::SHEPHERD, id::ESTATE], 0, 1);
    t.all(&[card(id::PROCESSION), card(id::SHEPHERD), card(id::ESTATE)]);
    assert_eq!((t.g.asks().map(|a| a.1), t.g.size(Loc::Hand(P0))), (Some(Asker::Card(id::SOUK)), 2));
    t.step(Choice::Stop);
    t.over();
}

/// A Fortress goes back to the hand from every trash and can be trashed again in the windows still open:
/// cards that trash as they are gained, that gain when trashed, Sewers and a Watchtower over one another,
/// and a Donate with every card in hand. Games of few cards bring them together often, within the bounds.
#[test]
fn a_fortress_among_trashes_stays_within_the_bounds() {
    use super::{run, Agent, Config};
    const LOOP: [&str; 12] = [
        "Fortress",
        "Forge",
        "Catacombs",
        "Ducat",
        "Souk",
        "Watchtower",
        "Market Square",
        "Villa",
        "Shaman",
        "Procession",
        "Sewers",
        "Donate",
    ];
    for agent in [Agent::Uniform, Agent::Greedy] {
        let r = run(&Config { games: 600, seed: 9610, agent, turn_cap: 400, pool: &LOOP });
        println!("{r}");
        assert_eq!(r.failures(), 0, "{r}");
        assert!(r.maxima.stack <= r.maxima.stack_bound, "{r}");
    }
}

/// The Cultist Procession trashes draws three once both plays are over: no card of the Way's.
#[test]
fn a_cultist_played_twice_by_way_of_the_mule_and_trashed() {
    let k = kingdom(&["Procession", "Cultist"], &["Way of the Mule"]);
    let mut t = table(k, &[id::PROCESSION, id::CULTIST], &[], 0, 1);
    let mule = card(id::WAY_OF_THE_MULE);
    t.all(&[card(id::PROCESSION), Choice::Stop, card(id::CULTIST), mule, mule]);
    assert_eq!((t.g.count(Loc::Trash, id::CULTIST), t.g.size(Loc::Hand(P0))), (1, 3));
    t.over();
}
