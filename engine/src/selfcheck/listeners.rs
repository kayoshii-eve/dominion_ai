//! The self-check's record of the effects that act each time their player gains a card
//! (`Plan::each_time`), kept apart from the engine's table and marks: the plays that made one are
//! read from the public log, the gains they answer too, and each answer from the choices. When the
//! windows of a gain have closed, each effect made before it has acted on it once, and the log
//! shows the gains a purchase brings with those effects.

use crate::decision::{Asker, Choice, Decision};
use crate::ids::{id, info, CardId, Cost, Player, Types};
use crate::state::State;
use crate::turn::Phase;
use crate::view::{Entry, Verb};
use crate::zones::Loc;

use super::{is_landscape, reckless_pile};

/// The cards that listen, and the gains each hears, written out here apart from the cards: by the
/// types of the card gained and whether its player bought it (`docs/rules/cards/prosperity.md`,
/// `docs/rules/cards/hinterlands.md`).
const HEARD: [(CardId, fn(Types, bool) -> bool); 3] = [
    (id::HAGGLER, |_, bought| bought),
    (id::HOARD, |types, bought| bought && types.has(Types::VICTORY)),
    (id::COLLECTION, |types, _| types.has(Types::ACTION)),
];
const HAGGLER: usize = 0;
const HOARD: usize = 1;

/// Games with a card that listens, and how often each acted, in the order of `HEARD`. Printed only
/// when a game had one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Listeners {
    pub games: u64,
    pub acts: [u64; 3],
    /// Gains on which more than one of them acted.
    pub together: u64,
    /// The most of them that acted on one gain.
    pub most: u64,
}

impl Listeners {
    pub(super) fn absorb(&mut self, later: &Listeners) {
        let Listeners { games, acts, together, most } = *later;
        self.games += games;
        self.acts.iter_mut().zip(acts).for_each(|(n, x)| *n += x);
        self.together += together;
        self.most = self.most.max(most);
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct ListenerRecord {
    pub(super) counts: Listeners,
    /// The victory tokens Collection owes each player.
    pub(super) tokens: [i64; Player::COUNT],
    /// The effects the turn's player has made this turn, and the ones the latest play made, which a
    /// Way used instead of its instructions takes back.
    made: [u64; 3],
    latest: Option<(usize, u64)>,
    /// What the gains since the last settling ask for, and how often each acted.
    owed: [u64; 3],
    acted: [u64; 3],
    /// The Golds that Market Squares of the turn's player brought since then: a gained Ducat may trash
    /// a Copper, which a Market Square answers. And whether the choice of the step was one.
    squares: u64,
    square: bool,
    /// The card bought, until its gain shows; and the one Haggler's effects answer.
    paid: Option<CardId>,
    bought: Option<CardId>,
    /// Cards Haggler's effects let their player pick.
    picked: Vec<CardId>,
    /// Cards the Castle bought brings when gained (Dominion-Empires-Rules p.5, p.7).
    castle: Vec<CardId>,
    /// Cards picked by the gain triggers of Border Village and Farmland.
    brought: Vec<CardId>,
    /// The turn's player's gains since the last settling, each with whether the card went onto
    /// their discard pile.
    gains: Vec<(CardId, bool)>,
    /// The cards that went back to their pile after the purchase's gain (a Reckless card at
    /// Clean-up): not there to be gained when it was made.
    returned: Vec<CardId>,
    /// A card was trashed since the last settling: its trigger may gain more.
    trashed: bool,
    /// The first pick that was no cheaper card, or a Victory card.
    wrong: Option<String>,
}

/// The game has one of the cards, so an effect can act in a gain window before the gained card's own.
pub(super) fn listens(s: &State) -> bool {
    HEARD.iter().any(|h| s.slot_of(h.0).is_some())
}

impl ListenerRecord {
    /// The record at the start of a game with one of the cards; `None` in a game without.
    pub(super) fn of(s: &State) -> Option<ListenerRecord> {
        listens(s)
            .then(|| ListenerRecord { counts: Listeners { games: 1, ..Default::default() }, ..Default::default() })
    }

    /// A choice, the run loop's own too, with the types and the cost of the card it names as they
    /// were when it was asked, and those of the card bought. `s`: the state before the step.
    pub(super) fn see(&mut self, s: &State, d: Decision, c: Choice, named: Option<(Types, Cost)>) {
        match (d.kind.asker, c) {
            (Asker::Card(id::SPRAWLING_CASTLE), Choice::Mode(0)) => self.castle.push(id::DUCHY),
            (Asker::Card(id::SPRAWLING_CASTLE), Choice::Mode(_)) => self.castle.extend([id::ESTATE; 3]),
            _ => {}
        }
        let Choice::Card(card) = c else { return };
        match (d.kind.asker, d.kind.step) {
            (Asker::Turn(Phase::Buy), 0) if !is_landscape(card) => self.paid = Some(card),
            (Asker::Turn(_), 1) => {
                let square = card == id::MARKET_SQUARE && d.subject == s.turn.player;
                self.square |= square;
                self.squares += u64::from(square);
                if let Some(i) = HEARD.iter().position(|h| h.0 == card) {
                    self.acted[i] += 1;
                }
            }
            (Asker::Turn(_), 2) => {
                if let Some((i, n)) = self.latest.take() {
                    self.made[i] -= n;
                }
            }
            (Asker::Card(id::BORDER_VILLAGE), 0) | (Asker::Card(id::FARMLAND), 1) => self.brought.push(card),
            (Asker::Card(id::HAGGLER), _) => {
                self.picked.push(card);
                let limit = self.bought.or(self.paid).and_then(|b| s.slot_of(b)).map(|k| s.cost_of(k));
                let fits = |(types, cost): (Types, Cost)| {
                    !types.has(Types::VICTORY) && limit.is_some_and(|limit| cost.lt(limit))
                };
                if !named.is_some_and(fits) && self.wrong.is_none() {
                    self.wrong = Some(format!("Haggler gave {} for {:?}", card.name(), self.bought.or(self.paid)));
                }
            }
            _ => {}
        }
    }

    /// An effect has been made in the turn of `before`, by the steps so far or by a play in `log`.
    pub(super) fn made_in(&self, before: &State, log: &[Entry]) -> bool {
        let plays = |e: &Entry| {
            matches!(e, Entry::Played { player, card, .. }
                if *player == before.turn.player && HEARD.iter().any(|h| h.0 == *card))
        };
        self.made != [0; 3] || log.iter().any(plays)
    }

    /// The first difference after the step from `before` to `s`, whose acts are `log`, and `plain`
    /// without what a Boon, a Hex or a gained Skulk did: the effects hear those gains too, but the
    /// purchase does not owe them.
    pub(super) fn differs(&mut self, before: &State, s: &State, log: &[Entry], plain: &[Entry]) -> Option<String> {
        let player = before.turn.player;
        for e in log {
            match e {
                Entry::Played { player: p, card, .. } => {
                    self.latest = None;
                    if let Some(i) = HEARD.iter().position(|h| h.0 == *card).filter(|_| *p == player) {
                        let n = 1 + u64::from(reckless_pile(before) == Some(*card));
                        self.made[i] += n;
                        self.latest = Some((i, n));
                    }
                }
                Entry::Moved { player: p, verb: Verb::Gain, cards, .. } => {
                    for card in cards {
                        let bought = self.paid == Some(*card);
                        if bought {
                            self.paid = None;
                        }
                        // What the possessor gains in the turn is not its player's gain.
                        if *p == player {
                            self.gained(before, *card, bought);
                        }
                    }
                }
                Entry::Moved { verb: Verb::ReturnFromPlay, cards, .. } if self.bought.is_some() => {
                    self.returned.extend(cards);
                }
                _ => {}
            }
        }
        // One that answers a Boon's or a Hex's trash is not in `plain`, nor is its Gold.
        let shown = |e: &Entry| {
            matches!(e, Entry::Moved { player: p, verb: Verb::Discard, cards, .. }
                if *p == player && cards.contains(&id::MARKET_SQUARE))
        };
        if std::mem::take(&mut self.square) && log.iter().any(shown) && !plain.iter().any(shown) {
            self.squares -= 1;
        }
        for e in plain {
            match e {
                Entry::Moved { player: p, verb: Verb::Gain, cards, top, .. } if *p == player => {
                    // Gains of one step are one entry, whose top is one of its cards; Inn
                    // shuffles its own away from the pile.
                    let onto = top.is_some_and(|t| cards.contains(&t))
                        || cards.contains(&id::INN)
                        || plain.iter().any(|e| matches!(e, Entry::Moved { verb: Verb::DiscardToDeckShown, .. }));
                    self.gains.extend(cards.iter().map(|&card| (card, onto)));
                }
                Entry::Moved { player: p, verb, cards, .. }
                    if matches!(verb, Verb::Trash | Verb::TrashTogether | Verb::TrashFromDeck) =>
                {
                    let gains = [id::SQUIRE, id::HUNTING_GROUNDS, id::CATACOMBS];
                    self.trashed |= *verb != Verb::TrashFromDeck && cards.iter().any(|c| gains.contains(c));
                    // A Crumbling Castle trashed in the turn brings its Silver too.
                    if *p == player {
                        let castles = cards.iter().filter(|&&c| c == id::CRUMBLING_CASTLE);
                        self.castle.extend(castles.map(|_| id::SILVER));
                    }
                }
                _ => {}
            }
        }
        if let Some(wrong) = self.wrong.take() {
            return Some(wrong);
        }
        let over = s.turn.number != before.turn.number || s.status().over().is_some();
        let settled = s.decision().is_some_and(|d| matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 0);
        if !settled && !over {
            return None;
        }
        let (owed, acted) = (std::mem::take(&mut self.owed), std::mem::take(&mut self.acted));
        let (picked, bought) = (std::mem::take(&mut self.picked), self.bought.take());
        let (gains, returned) = (std::mem::take(&mut self.gains), std::mem::take(&mut self.returned));
        let (of_gains, trashed) = (std::mem::take(&mut self.brought), std::mem::take(&mut self.trashed));
        // A Castle picked by one of those brings its own card too.
        let castles = of_gains.iter().filter_map(|&c| match c {
            id::CRUMBLING_CASTLE => Some(id::SILVER),
            id::HAUNTED_CASTLE => Some(id::GOLD),
            _ => None,
        });
        let castles: Vec<CardId> = std::mem::take(&mut self.castle).into_iter().chain(castles).collect();
        let brought = [&picked[..], &castles, &of_gains].concat();
        let golds = acted[HOARD] + std::mem::take(&mut self.squares);
        self.counts.acts.iter_mut().zip(acted).for_each(|(n, x)| *n += x);
        if over {
            (self.made, self.latest) = ([0; 3], None);
        }
        if owed != acted {
            let names = HEARD.map(|h| h.0.name());
            return Some(format!("{names:?} acted {acted:?} times on the turn's gains, {owed:?} owed"));
        }
        // An effect of Haggler's that let nothing be picked found no cheaper card.
        let cheaper = |b: CardId| {
            let limit = s.slot_of(b).map(|k| s.cost_of(k)).unwrap_or_default();
            let mut kinds = s.kinds.slots().filter(|&k| s.in_supply(k) && s.count(Loc::Supply, k) > 0);
            kinds.any(|k| s.cost_of(k).lt(limit) && !s.types_of(k).has(Types::VICTORY))
        };
        let (n, picks) = (acted[HAGGLER], picked.len() as u64);
        if !over && picks != n && bought.is_some_and(cheaper) {
            return Some(format!("{n} effects of Haggler for {bought:?} gave {picks} cards"));
        }
        bought.and_then(|b| gains_differ(s, b, &brought, golds, &gains, &returned, trashed))
    }

    /// The turn's player gained `card`: each effect made so far that hears it owes one act.
    fn gained(&mut self, s: &State, card: CardId, bought: bool) {
        let types = s.slot_of(card).map_or(info(card).types, |k| s.types_of(k));
        if bought {
            self.bought = Some(card);
            match card {
                id::CRUMBLING_CASTLE => self.castle.push(id::SILVER),
                id::HAUNTED_CASTLE => self.castle.push(id::GOLD),
                _ => {}
            }
        }
        let mut acts = 0;
        for (i, (listener, hears)) in HEARD.into_iter().enumerate() {
            if hears(types, bought) {
                self.owed[i] += self.made[i];
                acts += self.made[i];
                if listener == id::COLLECTION {
                    self.tokens[s.turn.player.index()] += self.made[i] as i64;
                }
            }
        }
        self.counts.together += u64::from(acts > 1);
        self.counts.most = self.counts.most.max(acts);
    }
}

/// What is wrong with the gains of the purchase of `bought`: that card, the card of each pick of
/// Haggler's, of Border Village and Farmland and those a Castle brings (`picks`), a Gold for each
/// effect of Hoard's and each Market Square discarded (`golds`), and a second Port or Experiment with each,
/// each as far as its pile has them, all onto the discard pile. Where a card that gains when trashed
/// was trashed (by Farmland, Souk), what its trigger gained may come on top (`TriggerRecord`). No
/// other card run here moves a gain elsewhere or makes another on a purchase (Tomb acts on a trash,
/// Lost City draws): a unit that adds one adds it here.
fn gains_differ(
    s: &State,
    bought: CardId,
    brought: &[CardId],
    golds: u64,
    gains: &[(CardId, bool)],
    returned: &[CardId],
    trashed: bool,
) -> Option<String> {
    let mut due: Vec<CardId> = brought.to_vec();
    due.push(bought);
    due.extend((0..golds).map(|_| id::GOLD));
    for second in [id::PORT, id::EXPERIMENT] {
        let brought = due.iter().filter(|&&c| c == second).count();
        due.extend(std::iter::repeat_n(second, brought));
    }
    if let Some((c, _)) = gains.iter().find(|g| !g.1) {
        return Some(format!("{} gained and not onto the discard pile", c.name()));
    }
    due.iter().chain(gains.iter().map(|g| &g.0)).find_map(|&c| {
        let want = due.iter().filter(|&&d| d == c).count();
        let got = gains.iter().filter(|g| g.0 == c).count();
        let back = returned.iter().filter(|&&r| r == c).count();
        let left = s.slot_of(c).is_some_and(|k| usize::from(s.count(Loc::Supply, k)) > back);
        (got > want && !trashed || got < want && left)
            .then(|| format!("{} gained {got} times after buying {}, {want} due", c.name(), bought.name()))
    })
}
