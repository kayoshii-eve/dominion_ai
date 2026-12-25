//! The self-check's own count of what setup adds: the Spoils and their pile, Hovel's offers, the
//! draw of a trashed Overgrown Estate, Young Witch's question and Curse, and how a game with these
//! starts. Written from `docs/rules/cards/dark_ages.md`, `prosperity.md` and
//! `cornucopia_guilds.md`; it reads the moves of the log and the counts of zones.

use super::{cards_of, reckless_pile};
use crate::decision::{Asker, Choice, Decision};
use crate::frame::Auto;
use crate::ids::{id, info, CardId, Class, Player, Slot, Types};
use crate::state::State;
use crate::view::{Entry, Play, Verb};
use crate::zones::Loc;

const PLAYERS: [Player; Player::COUNT] = [Player::P0, Player::P1];

/// The trashers that draw nothing themselves: a draw in a step of theirs comes from what was
/// trashed.
const DRAWS_NOTHING: [CardId; 9] = [
    id::CHAPEL,
    id::REMODEL,
    id::SALVAGER,
    id::FORAGER,
    id::DEVELOP,
    id::TRADING_POST,
    id::EXPAND,
    id::REMAKE,
    id::MONEYLENDER,
];

/// Trashed with an Overgrown Estate, these leave its draw the only one.
const DRAWLESS: [CardId; 7] =
    [id::OVERGROWN_ESTATE, id::COPPER, id::ESTATE, id::CURSE, id::HOVEL, id::NECROPOLIS, id::SILVER];

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SetupRecord {
    /// Gains of a Spoils that Bandit Camps played have still to make.
    spoils_due: usize,
    /// Victory cards each player gained with a Hovel in hand whose offer is not answered.
    hovel_due: [usize; Player::COUNT],
    /// Victory cards each player gained in the effect under way: a Hovel drawn after the gain may
    /// be offered for it.
    victories: [usize; Player::COUNT],
    /// Draws each player's trashed Overgrown Estates have still to make.
    draws_due: [usize; Player::COUNT],
    /// The cards each player last looked at or revealed on the deck, in the effect under way.
    looked: [u16; Player::COUNT],
    /// Young Witches that reached each player and are not settled by a reveal or a Curse.
    hits_due: [usize; Player::COUNT],
}

fn count_of(cards: &[CardId], c: CardId) -> usize {
    cards.iter().filter(|&&x| x == c).count()
}

/// The entries of `log` that moved cards of `player` by one of `verbs`.
fn moved<'a>(log: &'a [Entry], player: Player, verbs: &'a [Verb]) -> impl Iterator<Item = &'a [CardId]> + 'a {
    log.iter().filter_map(move |e| match e {
        Entry::Moved { player: p, verb, cards, .. } if *p == player && verbs.contains(verb) => Some(&cards[..]),
        _ => None,
    })
}

fn plays<'a>(log: &'a [Entry], card: CardId) -> impl Iterator<Item = Play> + 'a {
    log.iter().filter_map(move |e| match e {
        Entry::Played { card: c, how, .. } if *c == card => Some(*how),
        _ => None,
    })
}

const TRASHES: [Verb; 4] = [Verb::Trash, Verb::TrashFromDeck, Verb::TrashTogether, Verb::TrashThis];
const GAINS: [Verb; 2] = [Verb::Gain, Verb::GainFromTrash];

fn held(s: &State, p: Player, c: CardId) -> usize {
    s.slot_of(c).map_or(0, |k| usize::from(s.count(Loc::Hand(p), k)))
}

fn pile(s: &State, c: CardId) -> usize {
    s.slot_of(c).map_or(0, |k| usize::from(s.count(Loc::Supply, k)))
}

/// The kinds of the Bane's pile.
fn banes(s: &State) -> impl Iterator<Item = Slot> + '_ {
    s.kinds.slots().filter(|&k| s.added_for(id::YOUNG_WITCH, k))
}

/// The turn's player, or nobody, is at a decision of the turn itself: every effect has resolved.
fn resolved(s: &State) -> bool {
    s.decision().is_none_or(|d| d.kind.step == 0 && matches!(d.kind.asker, Asker::Turn(_)))
}

impl SetupRecord {
    pub(super) fn of(s: &State) -> Option<SetupRecord> {
        let cards = [id::SPOILS, id::HOVEL, id::OVERGROWN_ESTATE, id::YOUNG_WITCH];
        cards.iter().any(|&c| s.slot_of(c).is_some()).then(SetupRecord::default)
    }

    /// The step from `before`, at decision `d` answered `c`, to `s`. `hits` are the players the
    /// step's Attacks reached; `replaced` is the play of `log` an Enchantress replaced unasked, and
    /// `autos` are the decisions of the step that the engine answered itself.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        (log, replaced, autos): (&[Entry], Option<usize>, &[Auto]),
        hits: &[(CardId, Player, bool)],
    ) -> Option<String> {
        let wrong = self.spoils(before, s, d, c, (log, replaced));
        let wrong = wrong.or(self.hovel(before, s, c, (log, autos)));
        let wrong = wrong.or(self.overgrown(before, s, d, log));
        wrong.or(self.young_witch(before, s, d, log, hits))
    }

    /// A Spoils leaves its pile by a gain and goes back at the play that put it into play; one
    /// Bandit Camp played gains one.
    fn spoils(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        c: Choice,
        (log, replaced): (&[Entry], Option<usize>),
    ) -> Option<String> {
        before.slot_of(id::SPOILS)?;
        let gains: usize = PLAYERS.map(|p| moved(log, p, &GAINS).map(|x| count_of(x, id::SPOILS)).sum()).iter().sum();
        let back = plays(log, id::SPOILS).filter(|&h| h == Play::Entered).count();
        let (had, has) = (pile(before, id::SPOILS), pile(s, id::SPOILS));
        if has + gains != had + back {
            return Some(format!("Spoils pile {had} to {has}, {gains} gained and {back} played from hand"));
        }
        // A Way chosen instead of the card's own instructions gains nothing; Chameleon keeps them.
        // It answers for a play counted before: what this step plays comes after.
        let window = matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step > 0;
        let instead = window
            && matches!(c, Choice::Card(w) if w == id::ENCHANTRESS || info(w).types.has(Types::WAY) && w != id::WAY_OF_THE_CHAMELEON);
        // A Reckless pile's card follows its instructions, or a Way's, twice a play.
        let times = if reckless_pile(before) == Some(id::BANDIT_CAMP) { 2 } else { 1 };
        if instead {
            self.spoils_due = self.spoils_due.saturating_sub(times);
        }
        self.spoils_due += times * plays(log, id::BANDIT_CAMP).count();
        if matches!(replaced.map(|i| &log[i]), Some(Entry::Played { card: id::BANDIT_CAMP, .. })) {
            self.spoils_due = self.spoils_due.saturating_sub(times);
        }
        if gains > self.spoils_due {
            return Some(format!("{gains} Spoils gained, {} due from Bandit Camps", self.spoils_due));
        }
        self.spoils_due -= gains;
        if has == 0 {
            self.spoils_due = 0;
        }
        (resolved(s) && self.spoils_due > 0)
            .then(|| format!("{} Spoils of a Bandit Camp never gained", self.spoils_due))
    }

    /// Each Victory card gained by a player with a Hovel in hand offers it once, and nothing else
    /// does; taken, one Hovel is trashed. A Hovel declined may be the one card left for the next
    /// instruction of the same step to trash (Remake).
    fn hovel(&mut self, before: &State, s: &State, c: Choice, (log, autos): (&[Entry], &[Auto])) -> Option<String> {
        before.slot_of(id::HOVEL)?;
        let offers = |s: &State| {
            let d = s.decision()?;
            // A window asks under the phase it opened in, past the phase's own decision.
            let window = matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step > 0;
            let asks = window && s.legal().contains(Choice::Card(id::HOVEL));
            asks.then_some(d.subject)
        };
        if let Some(p) = offers(before) {
            if matches!(c, Choice::Stop) || c == Choice::Card(id::HOVEL) {
                self.victories[p.index()] = self.victories[p.index()].saturating_sub(1);
            }
            let gone: usize = moved(log, p, &TRASHES).map(|x| count_of(x, id::HOVEL)).sum();
            match c {
                Choice::Card(x) if x == id::HOVEL => {
                    if gone != 1 {
                        return Some(format!("{p:?} took Hovel's offer and {gone} Hovels were trashed"));
                    }
                    self.hovel_due[p.index()] = self.hovel_due[p.index()].saturating_sub(1);
                }
                Choice::Stop => {
                    let picked = |a: &&Auto| {
                        let by_card = matches!(a.decision.kind.asker, Asker::Card(_));
                        by_card && a.decision.subject == p && a.choice == Choice::Card(id::HOVEL)
                    };
                    if gone > autos.iter().filter(picked).count() {
                        return Some(format!("{p:?} declined Hovel and {gone} Hovels were trashed"));
                    }
                    self.hovel_due[p.index()] = self.hovel_due[p.index()].saturating_sub(1);
                }
                _ => {}
            }
        }
        for p in PLAYERS {
            let victory: usize =
                moved(log, p, &GAINS).map(|x| x.iter().filter(|&&g| info(g).types.has(Types::VICTORY)).count()).sum();
            self.victories[p.index()] += victory;
            if held(s, p, id::HOVEL) == 0 {
                self.hovel_due[p.index()] = 0;
            } else if held(before, p, id::HOVEL) > 0 {
                self.hovel_due[p.index()] += victory;
            }
        }
        if let Some(p) = offers(s) {
            if self.victories[p.index()] == 0 {
                return Some(format!("Hovel offered to {p:?}, who gained no Victory card with one in hand"));
            }
        }
        if resolved(s) {
            self.victories = [0; Player::COUNT];
        }
        let owed = self.hovel_due.iter().any(|&n| n > 0);
        (resolved(s) && owed).then(|| format!("Hovel not offered for a Victory card: {:?}", self.hovel_due))
    }

    /// A trashed Overgrown Estate draws one card for the player told to trash it.
    fn overgrown(&mut self, before: &State, s: &State, d: Decision, log: &[Entry]) -> Option<String> {
        s.slot_of(id::OVERGROWN_ESTATE)?;
        let played: Vec<CardId> = log
            .iter()
            .filter_map(|e| match e {
                Entry::Played { card, .. } => Some(*card),
                _ => None,
            })
            .collect();
        let cleanup = log.iter().any(|e| matches!(e, Entry::Moved { verb: Verb::Cleanup, .. }));
        for p in PLAYERS {
            let trashed: usize = moved(log, p, &TRASHES).map(|x| count_of(x, id::OVERGROWN_ESTATE)).sum();
            let first = log.iter().position(|e| {
                matches!(e, Entry::Moved { player, verb, cards, .. }
                    if *player == p && TRASHES.contains(verb) && cards.contains(&id::OVERGROWN_ESTATE))
            });
            // Draws after the trash, in the turn it happened in.
            let from = first.map_or(0, |i| i + 1);
            let end = log[from..]
                .iter()
                .position(|e| matches!(e, Entry::Moved { verb: Verb::Cleanup, .. }))
                .map_or(log.len(), |i| from + i);
            let drawn: usize = log[from..end]
                .iter()
                .filter_map(|e| match e {
                    Entry::Moved { player, verb: Verb::Draw, count, .. } if *player == p => Some(usize::from(*count)),
                    _ => None,
                })
                .sum();
            let alone = trashed > 0
                && !cleanup
                && moved(log, p, &TRASHES).all(|x| x.iter().all(|c| DRAWLESS.contains(c)))
                && match d.kind.asker {
                    Asker::Card(x) => DRAWS_NOTHING.contains(&x) && played.is_empty(),
                    _ => played.len() == 1 && DRAWS_NOTHING.contains(&played[0]),
                };
            if alone && drawn > trashed + self.draws_due[p.index()] {
                return Some(format!("{p:?} drew {drawn} for {trashed} trashed Overgrown Estates"));
            }
            // Cards looked at or revealed on a deck lie apart until the effect is done and are not
            // drawn: a trash owes a draw only with more cards than those, as the acts before it left them.
            let mut there = before.size(Loc::Deck(p)) + before.size(Loc::Discard(p));
            let mut owed = 0;
            for e in log {
                let Entry::Moved { player, verb, count, cards, .. } = e else { continue };
                if *player != p {
                    continue;
                }
                let apart = &mut self.looked[p.index()];
                match verb {
                    Verb::Look | Verb::RevealTop => *apart = *count,
                    Verb::Draw => there = there.saturating_sub(*count),
                    // Several trashed at once come from the hand or from those that lie apart.
                    Verb::TrashTogether if *apart == 0 => {}
                    Verb::TrashFromDeck | Verb::TrashTogether | Verb::TopToHand => {
                        there = there.saturating_sub(*count);
                        *apart = apart.saturating_sub(*count);
                    }
                    Verb::DiscardFromDeck => *apart = apart.saturating_sub(*count),
                    _ => {}
                }
                if TRASHES.contains(verb) && there > *apart {
                    owed += count_of(cards, id::OVERGROWN_ESTATE);
                }
            }
            // The -1 Card token takes the draw.
            owed = owed.saturating_sub(usize::from(before.has_minus_card(p)));
            self.draws_due[p.index()] = (self.draws_due[p.index()] + owed).saturating_sub(drawn);
            if s.size(Loc::Deck(p)) + s.size(Loc::Discard(p)) == 0 {
                self.draws_due[p.index()] = 0;
            }
        }
        if resolved(s) {
            self.looked = [0; Player::COUNT];
        }
        let owed = self.draws_due.iter().any(|&n| n > 0);
        (resolved(s) && owed).then(|| format!("a trashed Overgrown Estate drew nothing: {:?}", self.draws_due))
    }

    /// Each Young Witch that reaches a player asks them at most once: they show a card of the Bane,
    /// or gain a Curse.
    fn young_witch(
        &mut self,
        before: &State,
        s: &State,
        d: Decision,
        log: &[Entry],
        hits: &[(CardId, Player, bool)],
    ) -> Option<String> {
        before.slot_of(id::YOUNG_WITCH)?;
        let asks = |s: &State| {
            let d = s.decision()?;
            let asker = d.kind.asker == Asker::Card(id::YOUNG_WITCH);
            (asker && d.subject != s.turn.player).then_some(d.subject)
        };
        for p in PLAYERS {
            let i = p.index();
            let hit = hits.iter().filter(|h| h.0 == id::YOUNG_WITCH && h.1 == p).count();
            self.hits_due[i] += hit;
            let curses: usize = moved(log, p, &GAINS).map(|x| count_of(x, id::CURSE)).sum();
            let answered = d.kind.asker == Asker::Card(id::YOUNG_WITCH) && d.subject == p && p != before.turn.player;
            let shown: Vec<CardId> = moved(log, p, &[Verb::Reveal]).flatten().copied().collect();
            if answered {
                if self.hits_due[i] == 0 {
                    return Some(format!("{p:?} was asked for a Bane with no Young Witch to settle"));
                }
                if !shown.is_empty() {
                    let bane = |c: &CardId| banes(before).any(|k| before.id(k) == *c);
                    if !shown.iter().all(bane) || curses > 0 {
                        return Some(format!("{p:?} showed {shown:?} and gained {curses} Curses"));
                    }
                    self.hits_due[i] -= 1;
                    continue;
                }
                let due = 1.min(pile(before, id::CURSE));
                if curses != due {
                    return Some(format!("{p:?} showed no Bane and gained {curses} Curses, {due} due"));
                }
                self.hits_due[i] -= 1;
                continue;
            }
            // Without a question a hit is settled at once, by a Curse.
            let holds = banes(before).any(|k| before.count(Loc::Hand(p), k) > 0);
            let cursing = hit > 0 || d.kind.asker == Asker::Card(id::YOUNG_WITCH);
            if cursing && curses > self.hits_due[i] {
                return Some(format!("{p:?} gained {curses} Curses for {} Young Witches", self.hits_due[i]));
            }
            if hit > 0 && !holds && asks(s) != Some(p) {
                let due = hit.min(pile(before, id::CURSE));
                if curses != due {
                    return Some(format!("{p:?} holds no Bane and gained {curses} Curses, {due} due"));
                }
            }
            self.hits_due[i] = self.hits_due[i].saturating_sub(curses);
            if pile(s, id::CURSE) == 0 && asks(s) != Some(p) {
                self.hits_due[i] = 0;
            }
        }
        let owed = self.hits_due.iter().any(|&n| n > 0);
        (resolved(s) && owed).then(|| format!("a Young Witch left without a reveal or a Curse: {:?}", self.hits_due))
    }
}

/// How a game with what setup adds starts: the Shelters and the Estate pile, the piles of Colony,
/// Platinum and the Spoils, and the Bane.
pub(super) fn start_differs(s: &State) -> Option<String> {
    let has = |c: CardId| s.slot_of(c).is_some();
    let size = |c: CardId| (pile(s, c), c.name());
    let wrong =
        |(n, name): (usize, &str), due: usize| (n != due).then(|| format!("{name}: {n} at the start, {due} due"));
    let mut found = None;
    if has(id::HOVEL) {
        for p in PLAYERS {
            let owned = cards_of(s, p);
            let of = |c: CardId| s.slot_of(c).map_or(0, |k| owned.get(k));
            let got = [id::HOVEL, id::NECROPOLIS, id::OVERGROWN_ESTATE, id::ESTATE].map(of);
            if got != [1, 1, 1, 0] {
                found = found.or(Some(format!("{p:?} starts with Shelters and Estates {got:?}")));
            }
        }
        found = found.or_else(|| wrong(size(id::ESTATE), 8));
    }
    if has(id::COLONY) {
        found = found.or_else(|| wrong(size(id::COLONY), 8)).or_else(|| wrong(size(id::PLATINUM), 12));
    }
    if has(id::SPOILS) {
        found = found.or_else(|| wrong(size(id::SPOILS), 15));
        let k = s.slot_of(id::SPOILS)?;
        found = found.or_else(|| s.in_supply(k).then(|| "the Spoils are in the Supply".to_string()));
    }
    if has(id::YOUNG_WITCH) {
        let kinds: Vec<Slot> = banes(s).collect();
        let Some(&k) = kinds.first() else { return found.or(Some("Young Witch with no Bane".to_string())) };
        let c = s.id(k);
        let i = info(c);
        let fits = c != id::YOUNG_WITCH
            && i.class == Class::Kingdom
            && i.cost.is_some_and(|x| !x.potion && x.debt == 0 && (2..=3).contains(&x.coins))
            && s.in_supply(k);
        if !fits {
            found = found.or(Some(format!("the Bane is {}", c.name())));
        }
        // A split pile holds its ten in two names.
        let total: usize = kinds.iter().map(|&k| usize::from(s.count(Loc::Supply, k))).sum();
        let due = match () {
            () if c == id::RATS => 20,
            () if c == id::PORT => 12,
            () if i.types.has(Types::VICTORY) => 8,
            () => 10,
        };
        found = found.or_else(|| wrong((total, c.name()), due));
    }
    found
}

#[cfg(test)]
#[path = "setup_piles/tests.rs"]
mod tests;
