//! The self-check's record of what Change, Credit, Groundskeeper and Galleria count or give, from
//! the rules and apart from the card files (`docs/rules/cards/rising_sun.md`, `allies.md`,
//! `empires.md`): the Debt of Change and Credit, which `DebtRecord` then holds the engine to, the
//! victory tokens of Groundskeeper, compared with the trash record's at the end, and the Buys
//! Galleria adds to a purchase. The other cards of the unit are made of verbs other records judge.

use super::{chooses_way, has_landscape, is_landscape, reckless_pile};
use crate::decision::{Asker, Choice, Decision};
use crate::frame::Frame;
use crate::ids::{id, CardId, Cost, Player, Slot, Types};
use crate::state::State;
use crate::turn::{About, EngineFrame, Phase, When, Window};
use crate::view::{Entry, Verb};

/// The cards with a +Buy of their own at a gain, beside which Galleria's Buys are not judged.
const OTHER_BUYS: [CardId; 2] = [id::FORUM, id::CAVALRY];

fn three_or_four(s: &State, k: Slot) -> bool {
    [Cost::coins(3), Cost::coins(4)].contains(&s.cost_of(k))
}

/// The Buys Galleria has still to give `p` for gains whose windows are open on the stack of `s`: in
/// each, the copies of its listener that the marks below it have not seen act.
fn owed_buys(s: &State, p: Player) -> i64 {
    let listeners = s.pending.entries().iter().filter(|e| e.has_place(p)).enumerate();
    let places: Vec<usize> = listeners
        .filter(|(_, e)| e.frame.is_some_and(|f| f.card() == Some(id::GALLERIA)))
        .map(|(place, _)| place)
        .collect();
    let stack = s.stack.as_slice();
    let windows = stack.windows(2).filter_map(|pair| {
        let Frame::Engine(EngineFrame::Marks(marks)) = pair[0] else { return None };
        let (card, n) =
            match pair[1] {
                Frame::Engine(EngineFrame::Window(Window {
                    when: When::Gain, player, about: About::Moved(m), ..
                })) if player == p && m.by.player() == p => (m.card, 1),
                Frame::Engine(EngineFrame::WindowEach { when: When::Gain, player, card, n, .. }) if player == p => {
                    (card, n)
                }
                _ => return None,
            };
        let each: i64 = places.iter().map(|&i| i64::from(marks.left(i))).sum();
        three_or_four(s, card).then(|| i64::from(n) * each)
    });
    windows.sum()
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct RestRecord {
    /// Victory tokens Groundskeeper owes each player over the game.
    pub(super) tokens: [i64; Player::COUNT],
    /// The Debt the choices of this step give the turn's controller.
    debt: i64,
    turn: u16,
    /// Registrations of Groundskeeper and Galleria in this turn: one a play.
    keepers: i64,
    gallerias: i64,
    /// The latest play, if it was one of those two, which a Way may replace.
    latest: Option<CardId>,
    /// The card Change trashed, until it gains.
    trashed: Option<Slot>,
    /// A purchase while a Galleria counts: the Buys before it and the cards of 3 or 4 gained.
    bought: Option<(i64, i64)>,
    /// The Buys of the Abundances that paid in the step in progress.
    pub(super) paid: i64,
}

impl RestRecord {
    pub(super) fn of(s: &State) -> Option<RestRecord> {
        let cards = [id::CHANGE, id::GALLERIA, id::GROUNDSKEEPER].iter().any(|&c| s.slot_of(c).is_some());
        (cards || has_landscape(s, id::CREDIT)).then(RestRecord::default)
    }

    pub(super) fn take_debt(&mut self) -> i64 {
        std::mem::take(&mut self.debt)
    }

    /// A choice, the agent's or the run loop's own, made in `before`.
    pub(super) fn see(&mut self, before: &State, d: Decision, c: Choice) {
        // The run loop's own answers come with the state before the step, which may still show the
        // Way question the step has answered.
        if c != Choice::Stop && chooses_way(before).is_some() && before.decision() == Some(d) {
            if let Some(card) = self.latest.take() {
                let n = 1 + i64::from(reckless_pile(before) == Some(card));
                *self.count_of(card) -= n;
            }
        }
        let (Asker::Card(by), Choice::Card(card)) = (d.kind.asker, c) else { return };
        let Some(k) = before.slot_of(card) else { return };
        let coins = |k: Slot| i64::from(before.cost_of(k).coins);
        match (by, d.kind.step) {
            (id::CHANGE, 1) => self.trashed = Some(k),
            (id::CHANGE, 2) => self.debt += self.trashed.take().map_or(0, |t| coins(k) - coins(t)),
            (id::CREDIT, 0) => self.debt += coins(k),
            _ => {}
        }
    }

    fn count_of(&mut self, card: CardId) -> &mut i64 {
        if card == id::GALLERIA {
            &mut self.gallerias
        } else {
            &mut self.keepers
        }
    }

    /// Galleria's Buys that came in the step from `before` to `s`, for the records that compare
    /// Buys: those the windows of `before` still owed and those of the gains in the step, less
    /// those the windows of `s` still owe.
    pub(super) fn landed_buys(&self, before: &State, s: &State, log: &[Entry]) -> u8 {
        if s.turn.number != before.turn.number || self.turn != before.turn.number {
            return 0;
        }
        let player = before.turn.player;
        let gains = log.iter().filter_map(|e| match e {
            Entry::Moved { player: p, verb: Verb::Gain | Verb::GainFromTrash, cards, .. } if *p == player => {
                Some(cards)
            }
            _ => None,
        });
        let heard = gains.flatten().filter_map(|&c| before.slot_of(c)).filter(|&k| three_or_four(before, k)).count();
        (owed_buys(before, player) + self.gallerias * heard as i64 - owed_buys(s, player)).max(0) as u8
    }

    /// The first difference after the choice `c` of `d`, made in `before`, led to `s`.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        log: &[Entry],
    ) -> Option<String> {
        if before.turn.number != self.turn {
            let RestRecord { tokens, debt, latest, trashed, .. } = *self;
            *self = RestRecord { tokens, debt, latest, trashed, turn: before.turn.number, ..RestRecord::default() };
        }
        let player = before.turn.player;
        let same_turn = s.turn.number == before.turn.number;
        let buys_card = (d.kind.asker, d.kind.step) == (Asker::Turn(Phase::Buy), 0)
            && matches!(c, Choice::Card(card) if !is_landscape(card));
        if buys_card && self.gallerias > 0 && !OTHER_BUYS.iter().any(|&o| s.slot_of(o).is_some()) {
            self.bought = Some((i64::from(before.turn.buys), 0));
        }
        let mut played = false;
        for e in log {
            match e {
                Entry::Played { player: p, card, .. } => {
                    played = true;
                    self.latest = None;
                    if *p == player && (*card == id::GALLERIA || *card == id::GROUNDSKEEPER) {
                        self.latest = Some(*card);
                        *self.count_of(*card) += 1 + i64::from(reckless_pile(s) == Some(*card));
                    }
                }
                Entry::Moved { player: p, verb: Verb::Gain | Verb::GainFromTrash, cards, .. } if *p == player => {
                    for k in cards.iter().filter_map(|&card| before.slot_of(card)) {
                        if before.types_of(k).has(Types::VICTORY) {
                            self.tokens[player.index()] += self.keepers;
                        }
                        if three_or_four(before, k) {
                            if let Some((_, n)) = &mut self.bought {
                                *n += 1;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let paid = std::mem::take(&mut self.paid);
        if let Some((had, _)) = &mut self.bought {
            *had += paid;
        }
        // A card played on the way may bring Buys of its own.
        if !same_turn || played {
            self.bought = None;
        }
        let back = s.decision().is_some_and(|d| (d.kind.asker, d.kind.step) == (Asker::Turn(Phase::Buy), 0));
        let (had, n) = self.bought.filter(|_| back)?;
        self.bought = None;
        let want = had - 1 + self.gallerias * n;
        (i64::from(s.turn.buys) != want)
            .then(|| format!("{} Buys after a purchase, {want} with Galleria's", s.turn.buys))
    }
}

#[cfg(test)]
mod tests {
    use crate::decision::Asker;
    use crate::frame::Steps;
    use crate::selfcheck::kit::*;
    use crate::setup::Kingdom;
    use crate::turn::Phase;
    use crate::zones::Loc;

    /// The self-check over `g` with `script`, then Stop or the first choice until the turn ends,
    /// and the trash record's count of tokens: what it says is wrong.
    fn judged(mut g: Game, script: &[Choice]) -> Option<String> {
        let most = usize::MAX;
        let mut game = super::super::Game::of(&g.s, (most, most, most), super::super::CHECKS);
        game.failure = None; // the arranged cards are not those a game starts with
        let (mut steps, mut left, turn) = (Steps::measuring(), script.iter(), g.s.turn.number);
        while game.failure.is_none() && g.s.turn.number == turn && g.s.result.is_none() {
            let legal = g.legal();
            let c = match left.next() {
                Some(&c) => {
                    assert!(legal.contains(&c), "{c:?} of {script:?} is not offered: {legal:?}");
                    c
                }
                None => [Choice::Stop].into_iter().find(|c| legal.contains(c)).unwrap_or(legal[0]),
            };
            game.step(&mut g.s, c, &mut g.rng, &mut steps);
        }
        assert_eq!(left.next(), None, "{script:?}");
        game.failure.clone().map(|f| f.1).or_else(|| game.trash_differs(&g.s))
    }

    fn kingdom(piles: &[&str], events: &[&str]) -> Game {
        Game::of(Kingdom::from_names(piles, events).expect("cards the loop runs"), Default::default(), 17)
    }

    const PILES: [&str; 8] =
        ["Village", "Moat", "Highway", "Throne Room", "Royal Carriage", "Overlord", "Familiar", "Smithy"];

    /// P0 at the Action decision with `hand`, over `top` and ten Coppers, in a game with `card`.
    fn ready(card: &str, events: &[&str], hand: &[CardId], top: &[CardId]) -> Game {
        let piles = [&PILES[..], &[card]].concat();
        let mut g = kingdom(&piles[piles.len() - 9 + usize::from(card == "Village")..], events);
        let deck = [top, &[id::COPPER; 10]].concat();
        g.arrange(P0, hand, &deck, &[], &[]);
        g.action_phase();
        g
    }

    /// P0 at the Buy decision with `treasures` played, in a game with `event`.
    fn buying(event: &str, hand: &[CardId], treasures: &[CardId]) -> Game {
        let mut g = kingdom(&PILES, &[event]);
        g.arrange(P0, &[hand, treasures].concat(), &[id::COPPER; 8], &[], &[]);
        g.action_phase();
        g.until(P0, Phase::Treasure);
        for &t in treasures {
            g.step(card(t));
        }
        g.until(P0, Phase::Buy);
        assert_eq!(g.asks().map(|a| a.1), Some(Asker::Turn(Phase::Buy)));
        g
    }

    #[test]
    fn litter_draws_two_and_adds_one_debt_each_play() {
        for &host in Host::of(id::LITTER) {
            let mut g = hosted(host, id::LITTER, &[], &[]);
            host.again(&mut g);
            assert_eq!(g.debt(P0), u32::from(host.plays()), "{host:?}");
        }
        let mut g = ready("Litter", &[], &[id::LITTER], &[]);
        g.set_debt(P0, 2);
        g.play(id::LITTER);
        assert_eq!((g.debt(P0), g.actions(), g.size(Loc::Hand(P0))), (3, 2, 2));
        let g = ready("Litter", &[], &[id::LITTER], &[]);
        assert_eq!(judged(g, &[card(id::LITTER)]), None);
        let mut g = possessed(&["Litter"], &[id::LITTER], &[id::COPPER; 8]);
        g.play(id::LITTER);
        assert_eq!((g.debt(P0), g.debt(P1)), (1, 0));
    }

    #[test]
    fn a_purchase_beside_galleria_with_a_wrong_count_of_buys_is_a_difference() {
        let mut g = ready("Galleria", &[], &[id::GALLERIA], &[]);
        let mut record = super::RestRecord::of(&g.s).expect("a kingdom with Galleria");
        g.play(id::GALLERIA);
        g.until(P0, Phase::Buy);
        g.set_buys(2);
        (record.turn, record.gallerias) = (g.s.turn.number, 1);
        let before = g.s.clone();
        let (d, c) = (before.decision().expect("the Buy decision"), card(id::COPPER));
        g.step(c);
        assert_eq!(record.differs(&before, &g.s, d, c, &[]), None);
        g.set_buys(2);
        let wrong = record.differs(&before, &g.s, d, c, &[]);
        assert_eq!(wrong.as_deref(), Some("2 Buys after a purchase, 1 with Galleria's"));
    }

    /// The run loop's own answers come with the state before the step, here still the Way question.
    #[test]
    fn an_automatic_answer_after_the_way_question_takes_no_play_back() {
        let mut g = ready("Groundskeeper", &["Way of the Sheep"], &[id::GROUNDSKEEPER], &[]);
        let buys = buying("Credit", &[], &[]).s.decision().expect("the Buy decision");
        g.step(card(id::GROUNDSKEEPER));
        let before = g.s.clone();
        assert!(super::chooses_way(&before).is_some());
        let mut record = super::RestRecord { latest: Some(id::GROUNDSKEEPER), keepers: 1, ..Default::default() };
        record.see(&before, buys, card(id::SILVER));
        assert_eq!(record.keepers, 1);
        record.see(&before, before.decision().expect("the Way question"), card(id::WAY_OF_THE_SHEEP));
        assert_eq!(record.keepers, 0);
    }

    /// The first gain's Buy comes while the same window still asks about another effect.
    #[test]
    fn galleria_s_buy_is_counted_while_its_window_still_asks() {
        let mut g = kingdom(&["Galleria", "Watchtower"], &[]);
        g.arrange(P0, &[id::GALLERIA, id::WATCHTOWER], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::GALLERIA);
        g.until(P0, Phase::Buy);
        let mut record = super::RestRecord { turn: g.s.turn.number, gallerias: 1, ..Default::default() };
        g.step(card(id::SILVER));
        let before = g.s.clone();
        assert!(g.legal().contains(&card(id::GALLERIA)), "{:?}", g.legal());
        g.step(card(id::GALLERIA));
        assert_eq!((g.asks().map(|a| a.1), g.s.turn.buys), (Some(Asker::Turn(Phase::Buy)), before.turn.buys + 1));
        assert_ne!(g.s.decision().map(|d| d.kind.step), Some(0));
        assert_eq!(record.landed_buys(&before, &g.s, &[]), 1);
        record.turn = 0;
        assert_eq!(record.landed_buys(&before, &g.s, &[]), 0);
    }

    #[test]
    fn credit_gains_an_action_or_treasure_and_takes_its_cost_as_debt() {
        let mut g = buying("Credit", &[], &[id::SILVER]);
        g.step(card(id::CREDIT));
        let legal = g.legal();
        for (c, may) in [(id::GOLD, true), (id::SMITHY, true), (id::DUCHY, false), (id::FAMILIAR, false)] {
            assert_eq!(legal.contains(&card(c)), may, "{c:?}");
        }
        assert!(!legal.contains(&Choice::Stop));
        g.step(card(id::GOLD));
        assert_eq!((g.debt(P0), g.count(Loc::Discard(P0), id::GOLD), g.coins()), (6, 1, 0));
        let g = buying("Credit", &[], &[id::SILVER]);
        assert_eq!(judged(g, &[card(id::CREDIT), card(id::GOLD)]), None);

        // The cost under a Highway.
        let mut g = ready("Village", &["Credit"], &[id::HIGHWAY, id::GOLD], &[]);
        g.play(id::HIGHWAY);
        g.until(P0, Phase::Treasure);
        g.step(card(id::GOLD));
        g.until(P0, Phase::Buy);
        g.step(card(id::CREDIT));
        g.step(card(id::SMITHY));
        assert_eq!(g.debt(P0), 3);

        // Twice needs the Debt paid: no card can be bought with it.
        let mut g = buying("Credit", &[], &[id::GOLD, id::GOLD, id::GOLD]);
        g.set_buys(2);
        g.step(card(id::CREDIT));
        g.step(card(id::SILVER));
        assert!(!g.legal().contains(&card(id::CREDIT)));
        for _ in 0..3 {
            g.step(Choice::PAY_DEBT);
        }
        g.step(card(id::CREDIT));
        g.step(card(id::SILVER));
        assert_eq!((g.debt(P0), g.count(Loc::Discard(P0), id::SILVER)), (3, 2));
    }

    /// The Debt a possessor's Credit takes is the possessor's.
    #[test]
    fn credit_in_a_possessed_turn() {
        let mut g = kingdom(&["Village", "Possession"], &["Credit"]);
        g.arrange(P0, &[id::POSSESSION], &[id::COPPER; 10], &[], &[]);
        g.action_phase();
        g.play(id::POSSESSION);
        g.arrange(P1, &[id::VILLAGE, id::GOLD], &[id::COPPER; 8], &[], &[]);
        g.next_turn();
        g.action_phase();
        g.until(P1, Phase::Treasure);
        g.step(card(id::GOLD));
        g.until(P1, Phase::Buy);
        g.step(card(id::CREDIT));
        g.step(card(id::VILLAGE));
        assert_eq!((g.debt(P0), g.debt(P1), g.count(Loc::Discard(P0), id::VILLAGE)), (3, 0, 1));
    }

    #[test]
    fn change_takes_the_difference_in_coins_or_gives_three_coins() {
        let mut g = ready("Change", &[], &[id::CHANGE, id::COPPER, id::ESTATE], &[]);
        g.play(id::CHANGE);
        g.step(card(id::COPPER));
        let legal = g.legal();
        for (c, may) in [(id::PROVINCE, true), (id::ESTATE, true), (id::COPPER, false), (id::OVERLORD, false)] {
            assert_eq!(legal.contains(&card(c)), may, "{c:?}");
        }
        g.step(card(id::PROVINCE));
        assert_eq!((g.debt(P0), g.coins()), (8, 0));

        let mut g = ready("Change", &[], &[id::CHANGE, id::CHANGE, id::COPPER], &[]);
        g.set_debt(P0, 1);
        g.play(id::CHANGE);
        assert_eq!((g.coins(), g.debt(P0), g.size(Loc::Hand(P0))), (3, 1, 2));
        // Paid with the three coins before the second, which takes the other line.
        g.set_actions(1);
        g.step(Choice::PAY_DEBT);
        g.play(id::CHANGE);
        assert_eq!((g.coins(), g.debt(P0), g.asks().map(|a| a.1)), (2, 0, Some(Asker::Card(id::CHANGE))));
    }

    /// The trash is made with no dearer card left, and no card means no Debt.
    #[test]
    fn change_with_no_dearer_card_trashes_only() {
        let mut g = ready("Change", &[], &[id::CHANGE, id::PROVINCE, id::PROVINCE], &[]);
        g.play(id::CHANGE);
        assert_eq!((g.debt(P0), g.count(Loc::Trash, id::PROVINCE), g.size(Loc::Discard(P0))), (0, 1, 0));
    }

    /// The printed cost is wrong under a Highway, and the record reads the state before.
    #[test]
    fn the_record_agrees_with_change() {
        for (hand, script) in [
            (&[id::CHANGE, id::ESTATE][..], &[card(id::CHANGE), card(id::GOLD)][..]),
            (
                &[id::HIGHWAY, id::CHANGE, id::ESTATE],
                &[card(id::HIGHWAY), card(id::CHANGE), card(id::ESTATE), card(id::GOLD)],
            ),
            (&[id::CHANGE, id::ESTATE, id::COPPER], &[card(id::CHANGE), card(id::COPPER), card(id::PROVINCE)]),
        ] {
            let g = ready("Change", &[], hand, &[]);
            assert_eq!(judged(g, script), None, "{script:?}");
        }
        // Only a Province costs more than a Gold: the engine gains it itself.
        let g = ready("Change", &[], &[id::CHANGE, id::GOLD, id::ESTATE], &[]);
        assert_eq!(judged(g, &[card(id::CHANGE), card(id::GOLD)]), None);
    }

    #[test]
    fn asceticism_pays_one_amount_and_trashes_that_many() {
        let hand = [id::ESTATE, id::ESTATE, id::VILLAGE, id::COPPER];
        let mut g = buying("Asceticism", &hand, &[id::GOLD, id::SILVER]);
        g.set_buys(2);
        g.step(card(id::ASCETICISM));
        assert_eq!(g.coins(), 3);
        for n in 1..=3 {
            assert!(g.legal().contains(&Choice::Mode(0)), "{n}");
            g.step(Choice::Mode(0));
        }
        // No more than the coins: the number is settled and the cards are asked.
        assert_eq!((g.coins(), g.asks().map(|a| a.1)), (0, Some(Asker::Card(id::ASCETICISM))));
        // A set is picked in the engine's order, and its last cards may be settled by the others.
        g.step(card(id::ESTATE));
        assert_eq!((g.size(Loc::Hand(P0)), g.count(Loc::Hand(P0), id::COPPER)), (1, 1));

        let g = buying("Asceticism", &[id::ESTATE, id::ESTATE, id::COPPER], &[id::GOLD, id::SILVER]);
        let script = [card(id::ASCETICISM), Choice::Mode(0), Choice::Mode(0), Choice::Stop];
        assert_eq!(judged(g, &script), None);

        // No coins left, or none chosen.
        let mut g = buying("Asceticism", &[id::ESTATE], &[id::SILVER]);
        g.set_buys(2);
        g.step(card(id::ASCETICISM));
        assert_eq!((g.asks().map(|a| a.1), g.coins()), (Some(Asker::Turn(Phase::Buy)), 0));
        let mut g = buying("Asceticism", &[id::ESTATE], &[id::GOLD]);
        g.set_buys(2);
        g.step(card(id::ASCETICISM));
        g.step(Choice::Stop);
        assert_eq!((g.coins(), g.size(Loc::Hand(P0))), (1, 1));
    }

    /// The other player sees the trashed cards and not what stayed.
    #[test]
    fn asceticism_hides_what_stays() {
        let worlds = [[id::ESTATE, id::CURSE], [id::CURSE, id::ESTATE]].map(|[held, under]| {
            let mut g = kingdom(&PILES, &["Asceticism"]);
            g.arrange(P0, &[id::GOLD, id::SILVER, id::COPPER, held], &[under; 1], &[], &[]);
            g.action_phase();
            g.until(P0, Phase::Treasure);
            g.step(card(id::GOLD));
            g.step(card(id::SILVER));
            g.until(P0, Phase::Buy);
            g.set_buys(2);
            g.step(card(id::ASCETICISM));
            g.step(Choice::Mode(0));
            g.step(Choice::Stop);
            g
        });
        unseen(P1, worlds, &[card(id::COPPER)]);
    }

    #[test]
    fn snake_witch_returns_itself_and_curses_with_no_two_alike() {
        let mut g = ready("Snake Witch", &[], &[id::SNAKE_WITCH, id::ESTATE], &[id::GOLD]);
        g.play(id::SNAKE_WITCH);
        assert_eq!((g.asks().map(|a| a.1), g.actions()), (Some(Asker::Card(id::SNAKE_WITCH)), 1));
        let pile = g.count(Loc::Supply, id::SNAKE_WITCH);
        g.step(Choice::Mode(0));
        assert_eq!((g.count(Loc::Supply, id::SNAKE_WITCH), g.count(Loc::Discard(P1), id::CURSE)), (pile + 1, 1));
        assert_eq!(g.count(Loc::InPlay(P0), id::SNAKE_WITCH), 0);

        let mut g = ready("Snake Witch", &[], &[id::SNAKE_WITCH, id::ESTATE], &[id::GOLD]);
        g.play(id::SNAKE_WITCH);
        g.step(Choice::Stop);
        assert_eq!(g.count(Loc::Discard(P1), id::CURSE), 0);

        for (hand, top, asks) in
            [(&[id::SNAKE_WITCH, id::GOLD][..], id::GOLD, false), (&[id::SNAKE_WITCH], id::GOLD, true)]
        {
            let mut g = ready("Snake Witch", &[], hand, &[top]);
            g.play(id::SNAKE_WITCH);
            assert_eq!(g.asks().map(|a| a.1) == Some(Asker::Card(id::SNAKE_WITCH)), asks, "{hand:?}");
        }
        for script in [Choice::Mode(0), Choice::Stop] {
            let g = ready("Snake Witch", &[], &[id::SNAKE_WITCH, id::ESTATE], &[id::GOLD]);
            assert_eq!(judged(g, &[card(id::SNAKE_WITCH), script]), None, "{script:?}");
        }
    }

    /// No card to draw; a shuffle in the draw; the pile empty before; the Curse pile empty.
    #[test]
    fn snake_witch_with_empty_places() {
        let mut g = kingdom(&["Snake Witch"], &[]);
        g.arrange(P0, &[id::SNAKE_WITCH], &[], &[], &[]);
        g.action_phase();
        g.drain(id::SNAKE_WITCH, g.count(Loc::Supply, id::SNAKE_WITCH));
        g.drain(id::CURSE, g.count(Loc::Supply, id::CURSE));
        assert_eq!(g.s.empty_supply_piles(), 2);
        g.play(id::SNAKE_WITCH);
        g.step(Choice::Mode(0));
        assert_eq!((g.s.empty_supply_piles(), g.size(Loc::Discard(P1))), (1, 0));
        let mut g = kingdom(&["Snake Witch"], &[]);
        g.arrange(P0, &[id::SNAKE_WITCH], &[], &[id::GOLD], &[]);
        g.action_phase();
        g.play(id::SNAKE_WITCH);
        assert_eq!((g.size(Loc::Hand(P0)), g.asks().map(|a| a.1)), (1, Some(Asker::Card(id::SNAKE_WITCH))));
    }

    /// A Throne Room's second play finds it gone after a return; a Moat stops the Curse alone.
    #[test]
    fn snake_witch_under_throne_room_and_against_moat() {
        let mut g = ready("Snake Witch", &[], &[id::THRONE_ROOM, id::SNAKE_WITCH], &[id::GOLD, id::ESTATE]);
        g.play(id::THRONE_ROOM);
        g.step(card(id::SNAKE_WITCH));
        g.step(Choice::Mode(0));
        assert_eq!(
            (g.asks().map(|a| a.1), g.count(Loc::Discard(P1), id::CURSE)),
            (Some(Asker::Turn(Phase::Treasure)), 1)
        );

        let mut g = kingdom(&["Snake Witch", "Moat"], &[]);
        g.arrange(P0, &[id::SNAKE_WITCH], &[id::ESTATE; 3], &[], &[]);
        g.arrange(P1, &[id::MOAT], &[id::COPPER; 5], &[], &[]);
        g.action_phase();
        g.play(id::SNAKE_WITCH);
        g.step(card(id::MOAT));
        if g.asks().is_some_and(|a| a.0 == P1) {
            g.step(Choice::Stop);
        }
        g.step(Choice::Mode(0));
        assert_eq!((g.count(Loc::InPlay(P0), id::SNAKE_WITCH), g.size(Loc::Discard(P1))), (0, 0));
    }

    /// Why the hand was not revealed is not told.
    #[test]
    fn a_snake_witch_not_revealed_tells_nothing() {
        let worlds = worlds(&["Snake Witch"], id::ESTATE, id::DUCHY, |g, x, y| {
            g.arrange(P0, &[id::SNAKE_WITCH, x], &[id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        unseen(P1, worlds, &[card(id::SNAKE_WITCH), Choice::Stop]);
    }

    #[test]
    fn practice_plays_an_action_twice_in_the_buy_phase() {
        let mut g = buying("Practice", &[id::VILLAGE, id::ESTATE], &[id::GOLD]);
        g.set_buys(2);
        g.step(card(id::PRACTICE));
        assert_eq!(g.legal(), [Choice::Stop, card(id::VILLAGE)]);
        g.step(card(id::VILLAGE));
        assert_eq!((g.actions(), g.size(Loc::Hand(P0)), g.asks().map(|a| a.1)), (5, 3, Some(Asker::Turn(Phase::Buy))));
        let g = buying("Practice", &[id::VILLAGE], &[id::GOLD]);
        assert_eq!(judged(g, &[card(id::PRACTICE), card(id::VILLAGE)]), None);
        // A Royal Carriage called between the two plays.
        let mut g = ready("Village", &["Practice"], &[id::ROYAL_CARRIAGE, id::VILLAGE, id::GOLD], &[id::SMITHY]);
        g.set_actions(2);
        let script = [
            card(id::ROYAL_CARRIAGE),
            Choice::Stop,
            card(id::GOLD),
            card(id::PRACTICE),
            card(id::VILLAGE),
            card(id::ROYAL_CARRIAGE),
        ];
        assert_eq!(judged(g, &script), None);
        // Twice, with exactly the money and Buys.
        let mut g = buying("Practice", &[id::VILLAGE, id::VILLAGE], &[id::GOLD, id::GOLD]);
        g.set_buys(3);
        for _ in 0..2 {
            g.step(card(id::PRACTICE));
            g.step(card(id::VILLAGE));
        }
        assert_eq!((g.actions(), g.coins(), g.buys()), (9, 0, 1));
    }

    #[test]
    fn capital_city_discards_two_for_coins_and_pays_two_for_cards() {
        let mut g = ready("Capital City", &[], &[id::CAPITAL_CITY, id::ESTATE, id::ESTATE], &[id::GOLD]);
        g.play(id::CAPITAL_CITY);
        assert_eq!(g.actions(), 2);
        g.step(Choice::Mode(0));
        g.step(card(id::ESTATE));
        assert_eq!((g.coins(), g.size(Loc::Discard(P0))), (2, 2));
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.size(Loc::Hand(P0))), (0, 3));

        // One card: a choice, and no coin for it; with no coin, nothing to pay.
        let mut g = ready("Capital City", &[], &[id::CAPITAL_CITY], &[id::GOLD]);
        g.play(id::CAPITAL_CITY);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.size(Loc::Hand(P0)), g.asks().map(|a| a.1)), (0, 0, Some(Asker::Turn(Phase::Buy))));
    }

    /// Debt paid at the question takes the coins the payment needs; coins of before pay too.
    #[test]
    fn capital_city_pays_with_the_coins_there_are() {
        let mut g = ready("Capital City", &[], &[id::CAPITAL_CITY], &[id::GOLD]);
        g.set_debt(P0, 1);
        g.add_coins(2);
        g.play(id::CAPITAL_CITY);
        g.step(Choice::Stop);
        assert!(g.legal().contains(&Choice::Mode(0)));
        g.step(Choice::PAY_DEBT);
        assert_eq!(
            (g.asks().map(|a| a.1), g.coins(), g.size(Loc::Hand(P0))),
            (Some(Asker::Turn(Phase::Treasure)), 1, 1)
        );
    }

    /// A Coffers is spent at the question and pays.
    #[test]
    fn capital_city_pays_with_a_coffers_too() {
        let mut g = ready("Capital City", &[], &[id::CAPITAL_CITY], &[id::GOLD]);
        g.add_coins(1);
        g.set_tokens(P0, 1, 0, 0);
        g.play(id::CAPITAL_CITY);
        g.step(Choice::Stop);
        assert!(!g.legal().contains(&Choice::Mode(0)));
        g.step(Choice::SPEND_COFFERS);
        g.step(Choice::Mode(0));
        assert_eq!((g.coins(), g.size(Loc::Hand(P0))), (0, 3));
    }

    #[test]
    fn capital_city_s_discards_are_seen_at_the_top_only() {
        let worlds = worlds(&["Capital City"], id::ESTATE, id::DUCHY, |g, x, y| {
            g.arrange(P0, &[id::CAPITAL_CITY, x, id::CURSE], &[id::COPPER, y], &[], &[]);
            g.action_phase();
        });
        unseen(P1, worlds, &[card(id::CAPITAL_CITY), Choice::Mode(0), card(id::COPPER)]);
    }

    #[test]
    fn galleria_gives_a_buy_for_each_card_of_three_or_four_gained_after_it() {
        for (hosted_by, bought, buys) in [(1, id::SILVER, 2), (1, id::SMITHY, 2), (1, id::DUCHY, 1), (2, id::SILVER, 3)]
        {
            let hand = [id::THRONE_ROOM, id::GALLERIA, id::GOLD];
            let mut g = ready("Galleria", &[], &hand[2 - hosted_by..], &[]);
            if hosted_by == 2 {
                g.play(id::THRONE_ROOM);
                g.step(card(id::GALLERIA));
            } else {
                g.play(id::GALLERIA);
            }
            assert_eq!((g.coins(), g.buys()), (3 * hosted_by as u16, 1), "no Buy before a gain");
            g.until(P0, Phase::Treasure);
            g.step(card(id::GOLD));
            g.until(P0, Phase::Buy);
            g.set_buys(2);
            g.step(card(bought));
            assert_eq!(g.buys(), buys, "{hosted_by} {bought:?}");
        }
    }

    /// A gain before the play brings nothing, and a Highway makes a five a four.
    #[test]
    fn galleria_hears_only_later_gains_and_reads_the_cost_at_the_gain() {
        let mut g = ready("Galleria", &[], &[id::GALLERIA], &[]);
        let st = crate::turn::Step::Gain {
            player: P0,
            card: g.slot(id::SILVER),
            to: crate::turn::GainTo::Discard,
            own: true,
            bought: false,
        };
        g.run_steps(&[st]);
        g.play(id::GALLERIA);
        assert_eq!(g.buys(), 1);
        g.run_steps(&[st]);
        assert_eq!(g.buys(), 2);

        let hand = [id::HIGHWAY, id::GALLERIA, id::GOLD];
        let g = ready("Galleria", &[], &hand, &[]);
        let script = [card(id::HIGHWAY), card(id::GALLERIA), Choice::Mode(0), card(id::GALLERIA)];
        assert_eq!(judged(g, &script), None);
        let mut g = ready("Galleria", &[], &hand, &[]);
        g.play(id::HIGHWAY);
        g.play(id::GALLERIA);
        g.until(P0, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.step(card(id::GALLERIA));
        assert_eq!((g.buys(), g.count(Loc::Discard(P0), id::GALLERIA)), (1, 1));
    }

    /// Demand's Horse is heard before Demand asks for its second gain.
    #[test]
    fn a_galleria_buy_lands_between_demand_s_gains() {
        let g = ready("Galleria", &["Demand"], &[id::GALLERIA, id::GOLD], &[]);
        let script = [card(id::GALLERIA), card(id::GOLD), card(id::DEMAND), card(id::SILVER)];
        assert_eq!(judged(g, &script), None);
    }

    #[test]
    fn groundskeeper_counts_each_victory_card_gained_after_it() {
        for (hosted_by, bought, tokens) in [(1, id::DUCHY, 1), (1, id::SILVER, 0), (2, id::ESTATE, 2)] {
            let hand = [id::THRONE_ROOM, id::GROUNDSKEEPER, id::GOLD, id::GOLD];
            let mut g = ready("Groundskeeper", &[], &hand[2 - hosted_by..], &[]);
            if hosted_by == 2 {
                g.play(id::THRONE_ROOM);
                g.step(card(id::GROUNDSKEEPER));
            } else {
                g.play(id::GROUNDSKEEPER);
            }
            g.until(P0, Phase::Treasure);
            g.step(card(id::GOLD));
            g.step(card(id::GOLD));
            g.until(P0, Phase::Buy);
            g.step(card(bought));
            assert_eq!(g.vp_tokens(), [tokens, 0], "{hosted_by} {bought:?}");
        }
        let g = ready("Groundskeeper", &[], &[id::GROUNDSKEEPER, id::GOLD, id::GOLD], &[]);
        let script = [card(id::GROUNDSKEEPER), Choice::Mode(0), card(id::DUCHY)];
        assert_eq!(judged(g, &script), None);

        let mut g = possessed(&["Groundskeeper"], &[id::GROUNDSKEEPER, id::GOLD, id::GOLD], &[id::COPPER; 8]);
        g.play(id::GROUNDSKEEPER);
        g.until(P1, Phase::Treasure);
        g.step(Choice::Mode(0));
        g.step(card(id::DUCHY));
        assert_eq!((g.vp_tokens(), g.count(Loc::Discard(P0), id::DUCHY)), ([0, 0], 1));
    }

    /// A gain that asks, a -1 coin token and a -1 card token cut into the plays.
    #[test]
    fn the_records_agree_beside_what_cuts_in() {
        use crate::state::Tokens;
        let tower = |card: &str, hand: &[CardId]| {
            let mut g = kingdom(&[card, "Watchtower"], &[]);
            g.arrange(P0, hand, &[id::COPPER; 10], &[], &[]);
            g.action_phase();
            g
        };
        let g = tower("Change", &[id::CHANGE, id::ESTATE, id::WATCHTOWER]);
        assert_eq!(judged(g, &[card(id::CHANGE), card(id::ESTATE), card(id::GOLD)]), None, "Change");
        let g = tower("Galleria", &[id::GALLERIA, id::WATCHTOWER, id::GOLD]);
        assert_eq!(judged(g, &[card(id::GALLERIA)]), None, "Galleria");
        for (name, c) in [("Change", id::CHANGE), ("Capital City", id::CAPITAL_CITY), ("Galleria", id::GALLERIA)] {
            let mut g = ready(name, &[], &[c, id::ESTATE, id::ESTATE], &[id::GOLD]);
            g.set_tokens(P0, 0, 0, Tokens::MINUS_COIN | Tokens::MINUS_CARD);
            g.set_debt(P0, 1);
            assert_eq!(judged(g, &[card(c)]), None, "{name}");
        }
    }
}
