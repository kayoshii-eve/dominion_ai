//! The self-check's record of the Clashes and Skirmisher, from the rules
//! (`docs/rules/cards/allies.md`) and apart from the card files: the pile Battle Plan's player picks
//! is turned, once and no other; Archer's victim hides one card, shows every other one and discards
//! the one picked of those; the player a Warlord reached is offered no Action of the hand with two
//! copies in play, and every other one; an Attack gained leaves the player a Skirmisher reached three
//! cards at most; a Territory gained brings a Gold for each empty pile. Whom an Attack reaches is
//! read from the engine here and judged in `lasting`; the order of a turned pile is judged in
//! `columns`.

use super::columns::{heading, left_in_pile, COLUMNS};
use crate::decision::{Asker, Choice, Decision, Legal};
use crate::frame::Started;
use crate::ids::{id, info, CardId, Class, Player, Types};
use crate::state::State;
use crate::turn::Phase;
use crate::view::{Entry, Verb};
use crate::zones::Loc;

/// The steps of the cards' decisions, by the order of their `frames!`.
const TURN: (Asker, u8) = (Asker::Card(id::BATTLE_PLAN), 1);
const HIDE: (Asker, u8) = (Asker::Card(id::ARCHER), 1);
const PICK: (Asker, u8) = (Asker::Card(id::ARCHER), 2);

/// The decisions that pick a card of the hand to be played: the phases and the cards that play one.
/// Conclave and Shop play only what has no copy in play.
const FROM_HAND: [(Asker, u8); 12] = [
    (Asker::Turn(Phase::Action), 0),
    (Asker::Turn(Phase::Treasure), 0),
    (Asker::Turn(Phase::Night), 0),
    (Asker::Card(id::THRONE_ROOM), 0),
    (Asker::Card(id::KINGS_COURT), 0),
    (Asker::Card(id::KINGS_CACHE), 0),
    (Asker::Card(id::TIARA), 2),
    (Asker::Card(id::CULTIST), 1),
    (Asker::Card(id::FIRST_MATE), 0),
    (Asker::Card(id::FIRST_MATE), 1),
    (Asker::Card(id::PRACTICE), 0),
    (Asker::Card(id::TOIL), 0),
];

/// Cards beside which a purchase of Territory can bring Golds of others.
const OTHER_GOLDS: [CardId; 2] = [id::HOARD, id::MARKET_SQUARE];

/// Games with one of the five cards, and what they did. Printed only when a game had one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clashes {
    pub games: u64,
    /// Piles turned.
    pub turned: u64,
    /// Hands shown to an Archer.
    pub shown: u64,
    /// Decisions at which a card of the hand was barred by a Warlord.
    pub barred: u64,
    /// Attacks gained under a Skirmisher.
    pub cuts: u64,
    /// Golds owed to Territories.
    pub golds: u64,
}

impl Clashes {
    pub(super) fn absorb(&mut self, later: &Clashes) {
        let Clashes { games, turned, shown, barred, cuts, golds } = *later;
        self.games += games;
        self.turned += turned;
        self.shown += shown;
        self.barred += barred;
        self.cuts += cuts;
        self.golds += golds;
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct ClashRecord {
    pub(super) counts: Clashes,
    /// The players whose Warlord bars the other, until their next turn starts.
    bars: [bool; Player::COUNT],
    /// The players whose Skirmisher hears their gains, for the turn.
    hears: [bool; Player::COUNT],
    /// The cards the victim of the latest Archer showed.
    shown: Vec<CardId>,
    /// The player who must be down to three cards when the play or purchase in progress is done.
    cut: Option<Player>,
    /// The Golds the Territories gained since the last settled decision owe their gainer, and those
    /// gained after them.
    golds: Option<(Player, u64, u64)>,
}

fn at(d: Decision) -> (Asker, u8) {
    (d.kind.asker, d.kind.step)
}

fn settled(s: &State) -> bool {
    s.decision().is_none_or(|d| matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 0)
}

/// The hand of `p` as a sorted list.
fn hand(s: &State, p: Player) -> Vec<CardId> {
    let kinds = s.kinds.slots().flat_map(|k| vec![s.id(k); s.count(Loc::Hand(p), k).into()]);
    let mut cards: Vec<CardId> = kinds.collect();
    cards.sort();
    cards
}

fn names(cards: &[CardId]) -> String {
    cards.iter().map(|c| c.name()).collect::<Vec<_>>().join(", ")
}

/// The Supply piles empty once `moves` of the step from `before` are done.
fn empty_after(before: &State, moves: &[Entry]) -> u64 {
    let supply = |c: CardId| matches!(info(c).class, Class::Kingdom | Class::BasicSupply | Class::SpecialSupply);
    let kinds = before.kinds.slots().filter(|&k| before.landscapes.mouse != Some(k)).map(|k| before.id(k));
    let left = |pile: CardId| {
        let of = |cards: &[CardId]| cards.iter().filter(|&&c| heading(c) == pile).count() as i64;
        moves.iter().fold(i64::from(left_in_pile(before, pile)), |n, e| match e {
            Entry::Moved { verb: Verb::Gain, cards, .. } => n - of(cards),
            Entry::Moved { verb: Verb::LeavePlay, cards, .. } => n + of(cards),
            _ => n,
        })
    };
    kinds.filter(|&c| supply(c) && heading(c) == c && left(c) <= 0).count() as u64
}

impl ClashRecord {
    /// The record at the start of a game with one of the cards; `None` in a game without.
    pub(super) fn of(s: &State) -> Option<ClashRecord> {
        let there = [id::BATTLE_PLAN, id::SKIRMISHER].iter().any(|&c| s.slot_of(c).is_some());
        there.then(|| ClashRecord { counts: Clashes { games: 1, ..Clashes::default() }, ..ClashRecord::default() })
    }

    /// What is wrong with the cards offered.
    pub(super) fn offered(&mut self, s: &State, d: Decision, legal: &Legal) -> Option<String> {
        let mut has: Vec<CardId> =
            legal.as_slice().iter().filter_map(|c| if let Choice::Card(c) = c { Some(*c) } else { None }).collect();
        has.sort();
        if at(d) == TURN {
            let piles = COLUMNS.iter().filter_map(|p| s.zones.column(s.slot_of(p[0].0)?));
            let mixed = piles.filter(|cards| cards.iter().any(|c| c != &cards[0]));
            let mut want: Vec<CardId> = mixed.filter_map(|cards| cards.last()).map(|&k| s.id(k)).collect();
            want.sort();
            return (has != want).then(|| format!("Battle Plan offers {}, not {}", names(&has), names(&want)));
        }
        if at(d) == PICK {
            let mut want = self.shown.clone();
            want.dedup();
            return (has != want).then(|| format!("Archer offers {}; shown were {}", names(&has), names(&want)));
        }
        if d.kind.asker == Asker::Card(id::SKIRMISHER) && self.cut != Some(d.subject) {
            return Some(format!("{:?} discards for a Skirmisher that no gain made act", d.subject));
        }
        if !FROM_HAND.contains(&at(d)) {
            return None;
        }
        let p = d.subject;
        let barred = |c: CardId| {
            let k = s.slot_of(c).expect("a card of the game");
            self.bars[p.other().index()] && s.types_of(k).has(Types::ACTION) && s.count(Loc::InPlay(p), k) > 1
        };
        let mut held = hand(s, p);
        held.dedup();
        self.counts.barred += u64::from(held.iter().any(|&c| barred(c)));
        if let Some(c) = has.iter().find(|&&c| barred(c)) {
            return Some(format!("{} is offered from the hand under a Warlord", c.name()));
        }
        if at(d) != (Asker::Turn(Phase::Action), 0) || s.turn.actions == 0 {
            return None;
        }
        let action = |c: CardId| s.slot_of(c).is_some_and(|k| s.types_of(k).has(Types::ACTION));
        let missing = held.into_iter().find(|&c| action(c) && !barred(c) && !has.contains(&c))?;
        Some(format!("{} is not offered, and no Warlord bars it", missing.name()))
    }

    /// The first difference after the step from `before` to `s`, whose acts are `log`. `hits`: the
    /// players Attacks reached; `started`: the turns begun in it.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        (d, c): (Decision, Choice),
        log: &[Entry],
        hits: &[(CardId, Player, bool)],
        started: &[Started],
    ) -> Option<String> {
        let mut wrong = self.turned((d, c), log).or_else(|| self.shot(before, s, (d, c), log, hits));
        for &(card, victim, _) in hits {
            let by = victim.other().index();
            self.bars[by] |= card == id::WARLORD;
            self.hears[by] |= card == id::SKIRMISHER;
        }
        for (i, e) in log.iter().enumerate() {
            let Entry::Moved { player: p, verb, cards, .. } = e else { continue };
            let to_hand = [Verb::Draw, Verb::TopToHand, Verb::DiscardToHand, Verb::AsideToHand, Verb::Return];
            if self.cut == Some(*p)
                && (to_hand.contains(verb) || [Verb::VillageToHand, Verb::GroupReturn, Verb::Gain].contains(verb))
            {
                self.cut = None;
            }
            if *verb != Verb::Gain {
                continue;
            }
            for &card in cards {
                let attack = info(card).types.has(Types::ATTACK);
                if attack && self.hears[p.index()] {
                    self.cut = Some(p.other());
                    self.counts.cuts += 1;
                }
                if let Some((_, _, got)) = self.golds.as_mut().filter(|g| g.0 == *p && card == id::GOLD) {
                    *got += 1;
                }
                if card == id::TERRITORY {
                    let owed = empty_after(before, &log[..=i]);
                    self.counts.golds += owed;
                    let (_, want, got) = self.golds.unwrap_or((*p, 0, 0));
                    self.golds = Some((*p, want + owed, got));
                }
            }
        }
        if settled(s) || !started.is_empty() {
            wrong = wrong.or(self.settle(s, started.is_empty()));
        }
        for t in started {
            self.bars[t.player.index()] = false;
            self.hears = [false; Player::COUNT];
        }
        wrong
    }

    /// The pile picked is turned, and only at that pick.
    fn turned(&mut self, (d, c): (Decision, Choice), log: &[Entry]) -> Option<String> {
        let turns: Vec<CardId> =
            log.iter().filter_map(|e| if let Entry::Rotated { card, .. } = e { Some(*card) } else { None }).collect();
        self.counts.turned += turns.len() as u64;
        let picked = match c {
            Choice::Card(top) if at(d) == TURN => vec![top],
            _ => vec![],
        };
        (turns != picked).then(|| format!("piles turned: {}; picked: {}", names(&turns), names(&picked)))
    }

    fn shot(
        &mut self,
        before: &State,
        s: &State,
        (d, c): (Decision, Choice),
        log: &[Entry],
        hits: &[(CardId, Player, bool)],
    ) -> Option<String> {
        let rest = log.iter().find_map(|e| match e {
            Entry::Moved { player, verb: Verb::RevealRest, cards, .. } => Some((*player, cards)),
            _ => None,
        });
        if let Some((_, cards)) = rest {
            self.shown = cards.clone();
            self.shown.sort();
            self.counts.shown += 1;
        }
        if let (HIDE, Choice::Card(hidden)) = (at(d), c) {
            let mut want = hand(before, d.subject);
            if want.len() < 5 {
                return Some(format!("an Archer reached a hand of {}", want.len()));
            }
            want.remove(want.iter().position(|&k| k == hidden)?);
            if self.shown != want || rest.is_none() {
                return Some(format!("{} hidden from an Archer, {} shown", hidden.name(), names(&self.shown)));
            }
        }
        if let (PICK, Choice::Card(picked)) = (at(d), c) {
            let victim = d.subject.other();
            let discards = log.iter().any(|e| {
                matches!(e, Entry::Moved { player, verb: Verb::Discard, cards, .. }
                    if *player == victim && cards.contains(&picked))
            });
            return (!discards).then(|| format!("{} picked for an Archer is not discarded", picked.name()));
        }
        let hit = hits.iter().find(|h| h.0 == id::ARCHER)?;
        let asked = s.decision().is_some_and(|d| at(d) == HIDE) || rest.is_some();
        (s.size(Loc::Hand(hit.1)) > 4 && !asked).then(|| "an Archer passed a hand of five or more".to_string())
    }

    /// What a play or a purchase started is done.
    fn settle(&mut self, s: &State, same_turn: bool) -> Option<String> {
        let (cut, golds) = (self.cut.take(), self.golds.take());
        if let Some(victim) = cut.filter(|&p| same_turn && s.size(Loc::Hand(p)) > 3) {
            return Some(format!("{victim:?} keeps {} cards under a Skirmisher", s.size(Loc::Hand(victim))));
        }
        let (_, want, got) = golds?;
        let left = s.slot_of(id::GOLD).is_some_and(|k| s.count(Loc::Supply, k) > 0);
        let others = OTHER_GOLDS.iter().any(|&c| s.slot_of(c).is_some());
        let bad = got < want && left || got > want && !others;
        bad.then(|| format!("Territory brought {got} Golds, {want} piles were empty"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::kit::*;
    use super::super::tests::{scene, scene_until};
    use super::super::Watched;
    use super::*;
    use crate::frame::Steps;
    use crate::view::Journal;

    /// One step of `g`, judged; `after` changes the state it ended in and `log` its acts, as an engine
    /// that is wrong would.
    fn judged(
        g: &mut Game,
        r: &mut ClashRecord,
        c: Choice,
        after: impl FnOnce(&mut State),
        change: impl FnOnce(&mut Vec<Entry>),
    ) -> Option<String> {
        let (before, d) = (g.s, g.s.decision().expect("a decision"));
        let offered = r.offered(&before, d, &before.legal());
        let mut steps = Steps::measuring();
        let mut watched = Watched { inner: g.rng, journal: Journal::default() };
        g.s.step_with(c, &mut watched, &mut steps).expect("a legal choice");
        g.rng = watched.inner;
        after(&mut g.s);
        let mut log = watched.journal.in_order_seen_by(P0);
        change(&mut log);
        offered.or_else(|| r.differs(&before, &g.s, (d, c), &log, &steps.take_hits(), &steps.take_started()))
    }

    fn plain(g: &mut Game, r: &mut ClashRecord, c: Choice) {
        assert_eq!(judged(g, r, c, |_| (), |_| ()), None, "{c:?}");
    }

    fn ready(piles: &[&str], mine: &[CardId], theirs: &[CardId]) -> (Game, ClashRecord) {
        let mut g = Game::new(piles);
        g.arrange(P0, mine, &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, theirs, &[id::COPPER; 12], &[], &[]);
        g.action_phase();
        g.set_actions(5);
        let r = ClashRecord::of(&g.s).expect("a Clash");
        (g, r)
    }

    fn says(got: Option<String>, part: &str) {
        assert!(got.as_deref().is_some_and(|e| e.contains(part)), "{got:?}");
    }

    #[test]
    fn a_turn_that_does_not_happen_and_one_nobody_made_differ() {
        let (mut g, mut r) = ready(&["Battle Plan", "Settlers"], &[id::BATTLE_PLAN; 2], &[]);
        plain(&mut g, &mut r, card(id::BATTLE_PLAN));
        plain(&mut g.clone(), &mut r.clone(), card(id::SETTLERS));
        says(judged(&mut g.clone(), &mut r.clone(), card(id::SETTLERS), |_| (), Vec::clear), "piles turned: ;");
        let again = |log: &mut Vec<Entry>| log.push(log[0].clone());
        says(judged(&mut g.clone(), &mut r.clone(), card(id::SETTLERS), |_| (), again), "Settlers, Settlers;");
        let made = |log: &mut Vec<Entry>| log.push(Entry::Rotated { card: id::SETTLERS, cards: 5 });
        says(judged(&mut g, &mut r, Choice::Stop, |_| (), made), "piles turned: Settlers; picked: ");
    }

    #[test]
    fn an_archer_that_shows_the_hidden_card_or_takes_none_differs() {
        let theirs = [id::GOLD, id::SILVER, id::ESTATE, id::COPPER, id::COPPER];
        let (mut g, mut r) = ready(&["Battle Plan"], &[id::ARCHER], &theirs);
        plain(&mut g, &mut r, card(id::ARCHER));
        let show_all = |log: &mut Vec<Entry>| {
            let Entry::Moved { cards, .. } = &mut log[0] else { panic!("{log:?}") };
            cards.push(id::GOLD);
        };
        says(judged(&mut g.clone(), &mut r.clone(), card(id::GOLD), |_| (), show_all), "Gold hidden");
        plain(&mut g, &mut r, card(id::GOLD));
        says(judged(&mut g.clone(), &mut r.clone(), card(id::SILVER), |_| (), Vec::clear), "not discarded");
        plain(&mut g, &mut r, card(id::SILVER));
    }

    /// Two copies bar the third, one copy does not: a list made for the other count differs.
    #[test]
    fn a_warlord_that_counts_wrong_differs() {
        let (mut g, mut r) = ready(&["Battle Plan", "Village"], &[id::WARLORD], &[]);
        plain(&mut g, &mut r, card(id::WARLORD));
        g.next_turn();
        r.differs(&g.s, &g.s, (g.s.decision().unwrap(), Choice::Stop), &[], &[], &[]);
        g.arrange(P1, &[id::VILLAGE; 3], &[id::COPPER; 9], &[], &[]);
        g.action_phase();
        let d = |g: &Game| g.s.decision().expect("a decision");
        g.play(id::VILLAGE);
        says(r.clone().offered(&g.s, d(&g), &Legal::EMPTY), "Village is not offered");
        g.play(id::VILLAGE);
        assert_eq!(r.clone().offered(&g.s, d(&g), &g.s.legal()), None);
        let mut legal = Legal::EMPTY;
        legal.push(card(id::VILLAGE));
        says(r.offered(&g.s, d(&g), &legal), "under a Warlord");
    }

    #[test]
    fn a_skirmisher_that_cuts_nobody_differs() {
        let piles = ["Battle Plan", "Skirmisher", "Workshop", "Militia"];
        let (mut g, mut r) = ready(&piles, &[id::SKIRMISHER, id::WORKSHOP], &[id::COPPER; 5]);
        plain(&mut g, &mut r, card(id::SKIRMISHER));
        plain(&mut g, &mut r, card(id::WORKSHOP));
        plain(&mut g.clone(), &mut r.clone(), card(id::MILITIA));
        let mut idle = g.clone();
        idle.s.pending = Default::default();
        says(judged(&mut idle, &mut r, card(id::MILITIA), |_| (), |_| ()), "keeps 5 cards");
    }

    #[test]
    fn a_territory_with_a_gold_too_few_or_too_many_differs() {
        let (mut g, mut r) = ready(&["Battle Plan", "Village"], &[], &[]);
        [(id::BATTLE_PLAN, 4), (id::ARCHER, 4), (id::WARLORD, 4), (id::TERRITORY, 3), (id::VILLAGE, 10)]
            .into_iter()
            .for_each(|(c, n)| g.drain(c, n));
        g.buy_phase(P0, &[]);
        g.add_coins(9);
        let buy = card(id::TERRITORY);
        plain(&mut g.clone(), &mut r.clone(), buy);
        let gold = |log: &[Entry]| {
            let gold = |e: &Entry| matches!(e, Entry::Moved { verb: Verb::Gain, cards, .. } if cards == &[id::GOLD]);
            log.iter().rposition(gold).expect("a Gold gained")
        };
        let less = |log: &mut Vec<Entry>| drop(log.remove(gold(log)));
        says(judged(&mut g.clone(), &mut r.clone(), buy, |_| (), less), "brought 1 Golds, 2 piles");
        let more = |log: &mut Vec<Entry>| log.insert(gold(log), log[gold(log)].clone());
        says(judged(&mut g, &mut r, buy, |_| (), more), "brought 3 Golds, 2 piles");
    }

    fn game(piles: &[&str], lands: &[&str], on: &[(&str, &str)], mine: &[CardId], theirs: &[CardId]) -> Game {
        let mut g = Game::traits(piles, lands, on);
        g.arrange(P0, mine, &[id::COPPER; 12], &[], &[]);
        g.arrange(P1, theirs, &[id::COPPER; 12], &[], &[]);
        g.set_actions(4);
        g
    }

    /// Reckless on the Clashes follows each of them twice, whichever is played, and they go back in the
    /// order they were played, the Warlord a turn later than the rest: on top of a pile that was turned
    /// meanwhile.
    #[test]
    fn a_reckless_clash_is_followed_twice_and_goes_back_on_top() {
        let on = [("Reckless", "Battle Plan")];
        let g = game(&["Battle Plan", "Village"], &["Reckless"], &on, &[id::WARLORD, id::BATTLE_PLAN], &[]);
        let picks = [id::WARLORD, id::BATTLE_PLAN, id::BATTLE_PLAN, id::ARCHER].map(card);
        let g = scene_until(g, &picks, 4);
        assert_eq!(g.zones.play_order().count(), 0);
        let g = game(&["Battle Plan", "Village"], &["Reckless"], &on, &[id::ARCHER], &[id::COPPER; 5]);
        scene_until(g, &[card(id::ARCHER)], 3);
    }

    /// A Territory that Farmland brings has its Golds, beside those a purchase of its own brings.
    #[test]
    fn farmland_brings_a_territory_and_its_golds() {
        let mut g =
            game(&["Battle Plan", "Farmland", "Village", "Militia"], &[], &[], &[id::MILITIA, id::GOLD, id::GOLD], &[]);
        g.drain(id::VILLAGE, 10);
        [(id::BATTLE_PLAN, 4), (id::ARCHER, 4), (id::WARLORD, 4), (id::TERRITORY, 3)]
            .into_iter()
            .for_each(|(c, n)| g.drain(c, n));
        let golds = g.count(Loc::Supply, id::GOLD);
        let s = scene(g, &[id::GOLD, id::GOLD, id::FARMLAND, id::MILITIA, id::TERRITORY].map(card));
        assert_eq!(s.count(Loc::Supply, s.slot_of(id::GOLD).expect("Gold")), golds - 2);
    }

    /// Warlord and Skirmisher under Throne Room, King's Court and a Royal Carriage, and an Archer beside
    /// a Militia: every record follows.
    #[test]
    fn the_attacks_played_again_keep_every_record() {
        let theirs = [id::ESTATE, id::ESTATE, id::COPPER, id::SILVER, id::GOLD];
        let piles =
            ["Battle Plan", "Skirmisher", "Throne Room", "King's Court", "Royal Carriage", "Militia", "Workshop"];
        for by in [id::THRONE_ROOM, id::KINGS_COURT] {
            for played in [id::WARLORD, id::SKIRMISHER, id::ARCHER] {
                let g = game(&piles, &[], &[], &[by, played, id::WORKSHOP], &theirs);
                scene_until(g, &[by, played, id::WORKSHOP, id::MILITIA].map(card), 3);
            }
        }
        for played in [id::WARLORD, id::SKIRMISHER, id::ARCHER] {
            let mut g = game(&piles, &[], &[], &[played, id::WORKSHOP], &theirs);
            g.to_mat(P0, id::ROYAL_CARRIAGE);
            scene_until(g, &[played, id::ROYAL_CARRIAGE, id::WORKSHOP, id::MILITIA].map(card), 3);
        }
        let g = game(&piles, &[], &[], &[id::ARCHER, id::MILITIA], &theirs);
        scene(g, &[id::ARCHER, id::GOLD, id::SILVER, id::MILITIA].map(card));
    }

    /// Lighthouse keeps each of the three Attacks off.
    #[test]
    fn a_lighthouse_keeps_them_off() {
        for played in [id::WARLORD, id::SKIRMISHER, id::ARCHER] {
            let piles = ["Battle Plan", "Skirmisher", "Lighthouse", "Militia"];
            let mut g = game(&piles, &[], &[], &[], &[id::LIGHTHOUSE]);
            g.action_phase();
            g.next_turn();
            g.arrange(P1, &[id::LIGHTHOUSE], &[id::COPPER; 9], &[], &[]);
            g.arrange(P0, &[played, id::COPPER, id::COPPER], &[], &[id::COPPER; 9], &[]);
            let s = scene_until(g, &[card(id::LIGHTHOUSE), card(played)], 4);
            assert_eq!(s.size(Loc::Hand(P1)), 5, "{}", played.name());
        }
    }
}
