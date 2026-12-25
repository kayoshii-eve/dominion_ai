//! The self-check's record of the cards that play a card again, or from the deck: Crown, Procession,
//! Crystal Ball and Specialist, and the plays of Throne Room, King's Court and King's Cache they
//! stand among. Kept apart from the engine's stack: the plays under way are nested again from the
//! choices and the plays of the public log, and what each owes (its plays, its question, the trash
//! and the gain of Procession, the copy of Specialist) is judged when it is over. Written from
//! `docs/rules/cards/`: `empires.md`, `dark_ages.md`, `prosperity.md`, `allies.md`.

use crate::decision::{Asker, Choice, Decision, Legal};
use crate::ids::{id, info, CardId, Cost, Player, Slot, Types};
use crate::state::State;
use crate::turn::Phase;
use crate::view::{Entry, Play, Verb};
use crate::zones::Loc;

use super::reckless_pile;

/// The cards this record is for.
const CARDS: [CardId; 4] = [id::CROWN, id::PROCESSION, id::CRYSTAL_BALL, id::SPECIALIST];

/// The cards, and the Event, that ask for a card of the hand and play it again, and how often it is played.
const REPEATS: [(CardId, u8); 8] = [
    (id::THRONE_ROOM, 2),
    (id::CROWN, 2),
    (id::PROCESSION, 2),
    (id::KINGS_COURT, 3),
    (id::KINGS_CACHE, 3),
    (id::TIARA, 2),
    (id::SPECIALIST, 1),
    (id::PRACTICE, 2),
];

/// The cards whose own instructions trash them from play, some without a question (Small Castle with no
/// Castle in hand). An Estate that plays the card set aside for it is not that card, and stays.
const TRASH_THEMSELVES: [CardId; 5] =
    [id::TREASURE_MAP, id::TRAGIC_HERO, id::PIXIE, id::ACTING_TROUPE, id::HORN_OF_PLENTY];

/// The cards that offer to trash themselves from play, with the answer that does.
const OFFERS_TRASH: [(CardId, Choice); 4] = [
    (id::MINING_VILLAGE, Choice::Mode(1)),
    (id::ENGINEER, Choice::Mode(1)),
    (id::RAZE, Choice::Mode(0)),
    (id::SMALL_CASTLE, Choice::Mode(0)),
];

/// The cards whose gain brings another one.
const TWO: [CardId; 2] = [id::PORT, id::EXPERIMENT];

/// Games with one of the cards, and what they did. Printed only when a game had one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Again {
    pub games: u64,
    /// Cards picked for Crown, Procession and Specialist, and those Crystal Ball played.
    pub picks: [u64; 4],
    /// Cards Procession trashed, those that had left play before, and the cards it gained.
    pub trashed: u64,
    pub gone: u64,
    pub gained: u64,
    /// Second plays Specialist gave, and copies it gained.
    pub second: u64,
    pub copies: u64,
    /// Steps in which nothing but the play moved a card, whose zones were compared.
    pub compared: u64,
}

impl Again {
    pub(super) fn absorb(&mut self, later: &Again) {
        let Again { games, picks, trashed, gone, gained, second, copies, compared } = *later;
        self.games += games;
        self.picks.iter_mut().zip(picks).for_each(|(a, b)| *a += b);
        self.trashed += trashed;
        self.gone += gone;
        self.gained += gained;
        self.second += second;
        self.copies += copies;
        self.compared += compared;
    }
}

/// A play or a pick under way; what a play picks lies above it.
#[derive(Clone, Copy, Debug)]
enum Under {
    /// A play of `card`, which may still ask `asks` times. `owes`: its player had a card for it.
    Play {
        card: CardId,
        asks: u8,
        owes: bool,
    },
    Pick(Pick),
}

#[derive(Clone, Copy, Debug)]
struct Pick {
    by: CardId,
    card: CardId,
    /// Plays of the card still to come.
    left: u8,
    /// The card left play by an effect of its own plays.
    gone: bool,
    /// Procession has trashed it; Procession has gained, or Specialist has asked.
    trashed: bool,
    done: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct AgainRecord {
    /// The piles with no card left after the step being read.
    sold_out: Vec<Slot>,
    pub(super) counts: Again,
    under: Vec<Under>,
    /// The choices the run loop made itself in the step in progress.
    autos: Vec<(Decision, Choice)>,
    /// The card the question of Specialist answered in the step was about.
    about: Option<CardId>,
    /// The cards that entered play in the step in progress, from the hand as far as the record knows.
    entered: Vec<CardId>,
    /// The step in progress ended its turn: the hand after it is the next one.
    ended: bool,
    /// The latest play, of a Knight, has trashed a Knight of the other player and takes its own card with
    /// it (`KnightRecord` judges that).
    fell: Option<(Player, bool)>,
    /// The cards Procession trashed in the latest step, with their players.
    pub(super) trashed: Vec<(Player, CardId)>,
}

/// Whether `card`, played by `p` in `phase`, finds a card it can ask about in `s`; the cards of `less`
/// have left the hand.
fn finds(s: &State, phase: Phase, p: Player, card: CardId, less: &[CardId]) -> bool {
    if card == id::CRYSTAL_BALL {
        return s.size(Loc::Deck(p)) + s.size(Loc::Discard(p)) > 0;
    }
    let held = |k: Slot| {
        let gone = less.iter().filter(|&&c| s.slot_of(c) == Some(k)).count();
        usize::from(s.count(Loc::Hand(p), k)) > gone
    };
    s.kinds.slots().any(|k| held(k) && takes(s, phase, card, k))
}

/// Whether `by`, played in `phase`, plays a card of kind `k` from the hand.
fn takes(s: &State, phase: Phase, by: CardId, k: Slot) -> bool {
    let types = s.types_of(k);
    match by {
        id::CROWN => match phase {
            Phase::Action => types.has(Types::ACTION),
            Phase::Treasure | Phase::Buy => types.has(Types::TREASURE),
            Phase::Start | Phase::Night | Phase::Cleanup => false,
        },
        id::PROCESSION => types.has(Types::ACTION) && !types.has(Types::DURATION),
        id::SPECIALIST => types.has(Types::ACTION) || types.has(Types::TREASURE),
        _ => false,
    }
}

/// Whether Procession may gain a card of kind `k` for `card`: an Action of the Supply that costs one
/// coin more, Potion and Debt alike. Every Estate is an Action in the turn of a player with Inheritance.
fn one_more(s: &State, card: CardId, k: Slot) -> bool {
    s.in_supply(k) && s.count(Loc::Supply, k) > 0 && one_dearer(s, card, k)
}

/// The same without the question whether the Supply has it.
fn one_dearer(s: &State, card: CardId, k: Slot) -> bool {
    let of = s.slot_of(card).map_or(Cost::default(), |c| s.cost_of(c));
    s.types_of(k).has(Types::ACTION) && s.cost_of(k) == of.plus(1)
}

impl AgainRecord {
    /// The record at the start of a game with one of the cards; `None` in a game without.
    pub(super) fn of(s: &State) -> Option<AgainRecord> {
        let some = CARDS.iter().any(|&c| s.slot_of(c).is_some());
        some.then(|| AgainRecord { counts: Again { games: 1, ..Default::default() }, ..Default::default() })
    }

    /// A choice the run loop made itself.
    pub(super) fn auto(&mut self, d: Decision, c: Choice) {
        self.autos.push((d, c));
    }

    /// The first card one of the four offers against its rule, or does not offer.
    pub(super) fn offers(&self, s: &State, d: Decision, legal: &Legal) -> Option<String> {
        let Asker::Card(by) = d.kind.asker else { return None };
        let p = d.subject;
        let offered = |c: Choice| legal.contains(c);
        let wrong = |k: Slot, due: bool| offered(Choice::Card(s.id(k))) != due;
        let of = match (by, d.kind.step) {
            (id::CROWN | id::PROCESSION | id::SPECIALIST, 0) => {
                s.kinds.slots().find(|&k| wrong(k, s.count(Loc::Hand(p), k) > 0 && takes(s, s.turn.phase, by, k)))
            }
            // The pick it is about: an inner one that found nothing to gain may still lie above it.
            (id::PROCESSION, 2) => {
                let first = |card: CardId| s.kinds.slots().find(|&k| wrong(k, one_more(s, card, k)));
                let picks = self.under.iter().rev().filter_map(|u| match u {
                    Under::Pick(x) if x.waits_to_gain() => Some(first(x.card)),
                    _ => None,
                });
                let picks: Vec<_> = picks.collect();
                picks.first().copied().filter(|_| !picks.contains(&None)).flatten()
            }
            (id::CRYSTAL_BALL, 0) => {
                let types = |k| s.types_of(k).has(Types::ACTION) || s.types_of(k).has(Types::TREASURE);
                s.known_top(p, 0).filter(|&k| offered(Choice::Mode(2)) != types(k))
            }
            _ => None,
        };
        of.map(|k| format!("{} offers {:?}, against its rule for {}", by.name(), legal, s.id(k).name()))
    }

    /// Everything above place `n` is over.
    fn close(&mut self, n: usize, before: &State, s: &State) -> Option<String> {
        let mut wrong = None;
        for u in self.under.split_off(n).iter().rev() {
            let found = match u {
                Under::Play { card, asks, owes } => {
                    (*asks > 0 && *owes).then(|| format!("{} had a card to ask about and did not ask", card.name()))
                }
                Under::Pick(x) => x.differs(before, s, &self.sold_out),
            };
            wrong = wrong.or(found);
        }
        wrong
    }

    /// Whether a pick of Procession waits for a gain that `gained` can be, by the costs before the step or
    /// after it. The card played last can gain the same card in the step (Engineer).
    fn gains_next(&self, states: [&State; 2], gained: CardId) -> bool {
        let fits = |card: CardId| states.iter().any(|s| s.slot_of(gained).is_some_and(|k| one_dearer(s, card, k)));
        self.under.iter().any(|u| matches!(u, Under::Pick(x) if x.waits_to_gain() && fits(x.card)))
    }

    /// The place of the latest play or pick under way that passes `f`.
    fn latest(&self, f: impl Fn(&Under) -> bool) -> Option<usize> {
        self.under.iter().rposition(f)
    }

    /// The choice of the step from `before`, before what the step did.
    fn chosen(&mut self, before: &State, s: &State, d: Decision, c: Choice) -> Option<String> {
        if let (Asker::Turn(_), 2, Choice::Card(_)) = (d.kind.asker, d.kind.step, c) {
            // A Way, or Enchantress: the play does nothing of its own.
            if let Some(Under::Play { asks, .. }) = self.under.last_mut() {
                *asks = 0;
            }
            return None;
        }
        let Asker::Card(by) = d.kind.asker else { return None };
        let name = by.name();
        let asks = REPEATS.iter().any(|r| r.0 == by) || by == id::CRYSTAL_BALL;
        let mut wrong = None;
        if by == id::PRACTICE {
            // Bought, not played: it asks once, with every play before it over.
            wrong = self.close(0, before, s);
            self.under.push(Under::Play { card: by, asks: 1, owes: false });
        }
        // A Tiara asks first about the cards gained.
        if asks && d.kind.step == if by == id::TIARA { 2 } else { 0 } {
            let at = self.latest(|u| matches!(u, Under::Play { card, asks, .. } if *card == by && *asks > 0));
            let Some(i) = at else { return Some(format!("{name} asked, and no play of it was due to")) };
            wrong = wrong.or_else(|| self.close(i + 1, before, s));
            if let Under::Play { asks, owes, .. } = &mut self.under[i] {
                (*asks, *owes) = (*asks - 1, false);
            }
            if let Choice::Card(card) = c {
                let left = REPEATS.iter().find(|r| r.0 == by).map_or(1, |r| r.1);
                self.under.push(Under::Pick(Pick { by, card, left, gone: false, trashed: false, done: false }));
            }
            let of = CARDS.iter().position(|&x| x == by);
            let plays = matches!(c, Choice::Card(_)) || by == id::CRYSTAL_BALL && c == Choice::Mode(2);
            if let (Some(i), true) = (of, plays) {
                self.counts.picks[i] += 1;
            }
            return wrong;
        }
        if (by, d.kind.step) == (id::SPECIALIST, 2) || (by, d.kind.step) == (id::PROCESSION, 2) {
            // Of two picks that wait for a gain, the inner one found none.
            let right = |x: &Pick| match c {
                Choice::Card(card) if by == id::PROCESSION => {
                    before.slot_of(card).is_some_and(|k| one_more(before, x.card, k))
                }
                _ => true,
            };
            let asks = |x: &Pick| x.by == by && x.left == 0 && !x.done;
            let of = |f: &dyn Fn(&Pick) -> bool| self.latest(|u| matches!(u, Under::Pick(x) if asks(x) && f(x)));
            let at = of(&|x| right(x) && x.waits_to_gain()).or_else(|| of(&|_| true));
            let Some(i) = at else { return Some(format!("{name} asked once more than its plays are due")) };
            let wrong = self.close(i + 1, before, s);
            let Under::Pick(x) = &mut self.under[i] else { unreachable!("a pick") };
            x.done = true;
            if by == id::SPECIALIST {
                self.about = Some(x.card);
                x.left = u8::from(c == Choice::Mode(0));
                self.counts.second += u64::from(c == Choice::Mode(0));
                self.counts.copies += u64::from(c == Choice::Mode(1));
            } else if !(x.trashed || x.gone) {
                return Some(format!("Procession gained for {}, which is still in play", x.card.name()));
            } else {
                self.counts.gained += 1;
            }
            return wrong;
        }
        None
    }

    /// A play in the log. `call`: a Royal Carriage was called for it.
    fn played(
        &mut self,
        (before, s): (&State, &State),
        (p, card, how): (Player, CardId, Play),
        call: bool,
        replaced: bool,
    ) -> Option<String> {
        let mut wrong = None;
        self.fell = super::knights::KNIGHTS.contains(&card).then_some((p, false));
        if how == Play::Again && call {
            let last = self.latest(|u| matches!(u, Under::Play { card: x, .. } if *x == card));
            wrong = last.and_then(|i| {
                let wrong = self.close(i + 1, before, s);
                self.under.pop();
                wrong
            });
        } else if how == Play::Again {
            let due = self.latest(|u| matches!(u, Under::Pick(x) if x.left > 0));
            let Some(i) = due else { return Some(format!("{} played again, which nothing owed", card.name())) };
            wrong = self.close(i + 1, before, s);
            let Under::Pick(x) = &mut self.under[i] else { unreachable!("a pick") };
            if x.card != card {
                return Some(format!("{} played again for {}, not {}", card.name(), x.by.name(), x.card.name()));
            }
            x.left -= 1;
        } else if let (Play::Entered, Some(Under::Pick(x))) = (how, self.under.last_mut()) {
            // The first play of a card just picked, and nothing else, follows the pick at once.
            let first = REPEATS.iter().any(|r| *r == (x.by, x.left)) && !x.done;
            if first && x.card != card {
                return Some(format!("{} played for {}, which picked {}", card.name(), x.by.name(), x.card.name()));
            }
            x.left -= u8::from(first);
        }
        let asks = REPEATS.iter().any(|r| r.0 == card) || card == id::CRYSTAL_BALL;
        let times = if replaced || !asks { 0 } else { 1 + u8::from(reckless_pile(before) == Some(card)) };
        // The card itself, or the same card just picked, may have been in the hand before the step, and so
        // may the Estate or the Overlord that plays it where it lies. A turn that ended with the play leaves
        // the next hand to read, which says nothing of this one.
        let phase = before.turn.phase;
        self.entered.push(card);
        let owes = CARDS.contains(&card)
            && !self.ended
            && finds(before, phase, p, card, &self.entered)
            && finds(s, phase, p, card, &[]);
        if how != Play::Entered {
            self.entered.pop();
        }
        self.under.push(Under::Play { card, asks: times, owes });
        wrong
    }

    /// A card left play for the trash. `offer`: it answered its own offer, or went with a Knight.
    fn trash(&mut self, (before, s): (&State, &State), p: Player, card: CardId, offer: bool) -> Option<String> {
        let own = self.latest(|u| matches!(u, Under::Play { card: x, .. } if *x == card));
        let ready = |u: &Under| matches!(u, Under::Pick(x) if x.by == id::PROCESSION && x.card == card && x.left == 0 && !x.trashed && !x.gone);
        if let (false, Some(i)) = (offer, self.latest(ready)) {
            let wrong = self.close(i + 1, before, s);
            let Under::Pick(x) = &mut self.under[i] else { unreachable!("a pick") };
            x.trashed = true;
            self.trashed.push((p, card));
            self.counts.trashed += 1;
            return wrong;
        }
        self.left(own);
        let itself = offer || TRASH_THEMSELVES.contains(&card);
        (!itself).then(|| format!("{} was trashed from play, and no Procession was due to", card.name()))
    }

    /// The card of the play at `i` left play: it is gone for the pick that plays it.
    fn left(&mut self, i: Option<usize>) {
        let of = i.and_then(|i| i.checked_sub(1));
        if let Some(Under::Pick(x)) = of.and_then(|i| self.under.get_mut(i)) {
            self.counts.gone += u64::from(x.by == id::PROCESSION && !x.gone);
            x.gone = true;
        }
    }

    /// The first difference after the step from `before` to `s`, whose acts are `log`, `own` of them
    /// before the turn that began in it. `replaced`: the place in `log` of the play that Enchantress
    /// replaced without a question.
    pub(super) fn differs(
        &mut self,
        before: &State,
        s: &State,
        (d, c): (Decision, Choice),
        (log, own): (&[Entry], usize),
        replaced: Option<usize>,
    ) -> Option<String> {
        self.trashed.clear();
        self.entered.clear();
        let autos = std::mem::take(&mut self.autos);
        let same_turn = s.turn.number == before.turn.number;
        self.ended = !same_turn || s.result.is_some() || s.turn.phase == Phase::Cleanup;
        // A token spent answers no question, but the step can go on after it.
        let answers = !c.is_token_move(d.kind);
        let mut wrong = if answers { self.chosen(before, s, d, c) } else { None };
        // Gains the run loop chose itself are read where the log shows them.
        let forced = |&(d, c): &(Decision, Choice)| match (d.kind.asker, d.kind.step, c) {
            (Asker::Card(id::PROCESSION), 2, Choice::Card(card)) => Some((d, c, card)),
            _ => None,
        };
        self.sold_out = s.kinds.slots().filter(|&k| s.count(Loc::Supply, k) == 0).collect();
        let mut gains: std::collections::VecDeque<_> = autos.iter().filter_map(forced).collect();
        let mut called = match (d.kind.asker, d.kind.step, c) {
            (Asker::Turn(_), 1, Choice::Card(k)) if s.slot_of(k).is_some_and(|k| s.types_of(k).has(Types::RESERVE)) => {
                Some(k)
            }
            (Asker::Turn(_), 1, Choice::Card(id::ESTATE)) => Some(id::ESTATE),
            _ => None,
        };
        let mut call = called == Some(id::ROYAL_CARRIAGE);
        // The run loop answers a Raze with no card in hand.
        let mut answers_given = std::iter::once((d, c)).chain(autos.iter().copied());
        let offered = answers_given.find_map(|(d, c)| match d.kind.asker {
            Asker::Card(by) if OFFERS_TRASH.contains(&(by, c)) => Some(by),
            _ => None,
        });
        let mut offer = offered.is_some();
        for (i, e) in log.iter().enumerate() {
            if i == own && own < log.len() {
                wrong = wrong.or_else(|| self.close(0, before, before));
            }
            let state = if i < own { before } else { s };
            let after = if same_turn { s } else { state };
            let found = match e {
                // A card called from the Tavern mat shows as played and is not.
                Entry::Played { card, .. } if called == Some(*card) => {
                    called = None;
                    None
                }
                Entry::Played { player, card, how } => {
                    let of = (*player, *card, *how);
                    self.played((state, after), of, std::mem::take(&mut call), replaced == Some(i))
                }
                Entry::Moved { player, verb: Verb::TrashThis, cards, .. } => cards
                    .iter()
                    .filter_map(|card| {
                        let fell = self.fell.take_if(|f| *f == (*player, true)).is_some();
                        let own = offered == Some(*card) && std::mem::take(&mut offer) || fell;
                        self.trash((state, after), *player, *card, own)
                    })
                    .next(),
                Entry::Moved { player, verb: Verb::Trash, cards, .. } => {
                    let knight = cards.iter().any(|&c| info(c).types.has(Types::KNIGHT));
                    if let Some((_, fell)) = self.fell.as_mut().filter(|f| f.0 != *player) {
                        *fell |= knight;
                    }
                    None
                }
                Entry::Moved { verb: Verb::Gain, cards, .. }
                    if gains.front().is_some_and(|g| cards.contains(&g.2) && self.gains_next([state, after], g.2)) =>
                {
                    let (d, c, _) = gains.pop_front().expect("just seen");
                    self.chosen(state, after, d, c)
                }
                Entry::Moved {
                    // A card put on a mat from the hand (`ToMat`, `ToTavern`) is not the one played.
                    verb: Verb::LeavePlay | Verb::ReturnFromPlay | Verb::SetAsidePlayed,
                    cards,
                    ..
                } => {
                    for card in cards {
                        let own = self.latest(|u| matches!(u, Under::Play { card: x, .. } if x == card));
                        self.left(own);
                    }
                    None
                }
                _ => None,
            };
            wrong = wrong.or(found);
        }
        let settled = s.decision().is_none_or(|d| matches!(d.kind.asker, Asker::Turn(_)) && d.kind.step == 0);
        if settled || !same_turn {
            let after = if same_turn { s } else { before };
            wrong = wrong.or_else(|| self.close(0, before, after));
        }
        if let Some((_, _, card)) = gains.front() {
            wrong = wrong.or(Some(format!("Procession gained {} without an entry", card.name())));
        }
        wrong.or_else(|| if answers { self.moved_differs(before, s, (d, c), &log[..own]) } else { None })
    }

    /// What the choice itself moved: the card it names, from where the rule says, and no other.
    fn moved_differs(
        &mut self,
        before: &State,
        s: &State,
        (d, c): (Decision, Choice),
        log: &[Entry],
    ) -> Option<String> {
        let Asker::Card(by) = d.kind.asker else { return None };
        if !CARDS.contains(&by) || s.turn.number != before.turn.number {
            return None;
        }
        let p = d.subject;
        let name = by.name();
        let gained = |card: CardId| {
            let gains = log.iter().filter_map(|e| match e {
                Entry::Moved { verb: Verb::Gain, cards, .. } => Some(cards),
                _ => None,
            });
            gains.flatten().filter(|&&x| x == card).count()
        };
        let first = log.iter().find(|e| matches!(e, Entry::Moved { .. } | Entry::Played { .. }));
        let (card, from) = match (by, d.kind.step, c) {
            (id::PROCESSION, 2, Choice::Card(card)) => {
                let n = gained(card);
                return (n == 0 || n > 1 && !TWO.contains(&card)).then(|| format!("{name} gained {n} {}", card.name()));
            }
            (id::SPECIALIST, 2, _) => {
                let Some(k) = self.about.and_then(|c| s.slot_of(c)) else { return None };
                if c == Choice::Mode(1) {
                    let (n, card) = (gained(s.id(k)), s.id(k));
                    let due = usize::from(before.in_supply(k) && before.count(Loc::Supply, k) > 0);
                    return (n < due || n > due && !TWO.contains(&card))
                        .then(|| format!("{name} gained {n} {}, {due} due", card.name()));
                }
                (s.id(k), None)
            }
            (id::CROWN | id::PROCESSION | id::SPECIALIST, 0, Choice::Card(card)) => (card, Some(Loc::Hand(p))),
            (id::CRYSTAL_BALL, 0, _) => {
                let top = before.known_top(p, 0).map(|k| before.id(k))?;
                let does = match (c, first) {
                    (Choice::Mode(2), Some(Entry::Played { player, card, how })) => {
                        (*player, *card, *how) == (p, top, Play::Entered)
                    }
                    (Choice::Mode(m), Some(Entry::Moved { player, verb, cards, .. })) => {
                        let due = if m == 0 { Verb::TrashFromDeck } else { Verb::DiscardFromDeck };
                        m < 2 && *player == p && *verb == due && *cards == [top]
                    }
                    (Choice::Stop, first) => {
                        !matches!(first, Some(Entry::Moved { verb: Verb::TrashFromDeck | Verb::DiscardFromDeck, .. }))
                    }
                    _ => false,
                };
                if !does {
                    return Some(format!("{name} answered {c:?} for {}, and {first:?} followed", top.name()));
                }
                (top, (c != Choice::Stop).then_some(Loc::Deck(p)))
            }
            _ => return None,
        };
        let plays = log.iter().filter(|e| matches!(e, Entry::Played { .. })).count();
        let moves = log.iter().filter(|e| matches!(e, Entry::Moved { .. })).count();
        let from_deck = by == id::CRYSTAL_BALL && matches!(c, Choice::Mode(0 | 1));
        if plays > 1 && from.is_none() || moves > usize::from(from_deck) {
            return None;
        }
        self.counts.compared += 1;
        let k = before.slot_of(card)?;
        for at in [Loc::Hand(p), Loc::Deck(p), Loc::Supply] {
            let due = before.count(at, k) - u8::from(from == Some(at));
            if s.count(at, k) != due || s.size(at) != before.size(at) - u16::from(from == Some(at)) {
                let (n, all) = (s.count(at, k), s.size(at));
                return Some(format!("{name} took {}: {at:?} has {n} of {all} cards, {due} due", card.name()));
            }
        }
        None
    }
}

impl Pick {
    /// Procession's plays are over and its card trashed or gone, and it has not gained.
    fn waits_to_gain(&self) -> bool {
        self.by == id::PROCESSION && self.left == 0 && !self.done && (self.trashed || self.gone)
    }

    /// What the pick still owes, now that all it started is over.
    /// `sold_out`: the piles the step left empty, which `s` does not show when the turn ended in it.
    fn differs(&self, before: &State, s: &State, sold_out: &[Slot]) -> Option<String> {
        let (by, card) = (self.by.name(), self.card.name());
        if self.left > 0 {
            return Some(format!("{by} owes {} more plays of {card}", self.left));
        }
        if self.by == id::SPECIALIST && !self.done {
            return Some(format!("Specialist played {card} and did not ask"));
        }
        if self.by != id::PROCESSION {
            return None;
        }
        if !self.trashed && !self.gone {
            return Some(format!("Procession played {card} twice and did not trash it"));
        }
        let some = |s: &State| s.kinds.slots().any(|k| !sold_out.contains(&k) && one_more(s, self.card, k));
        (!self.done && some(before) && some(s)).then(|| format!("Procession gained nothing for {card}"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::kit::*;
    use super::super::{replaced, run, Agent, Config, Watched};
    use super::*;
    use crate::frame::Steps;
    use crate::ids::info;
    use crate::view::Journal;

    type Plant = fn(&mut Game, &mut Vec<Entry>);
    const RIGHT: Plant = |_, _| ();
    const TRASH: Choice = Choice::Mode(0);
    const PLAY: Choice = Choice::Mode(2);
    const AGAIN: Choice = Choice::Mode(0);
    const COPY: Choice = Choice::Mode(1);

    /// One step of `g`, judged; `plant` changes the state it ended in and its log, as an engine that is
    /// wrong would.
    fn judged(g: &mut Game, r: &mut AgainRecord, c: Choice, plant: Plant) -> Option<String> {
        let (before, d) = (g.s, g.s.decision().expect("a decision"));
        let offers = r.offers(&before, d, &before.legal());
        let mut steps = Steps::measuring();
        let mut watched = Watched { inner: g.rng, journal: Journal::default() };
        g.s.step_with(c, &mut watched, &mut steps).expect("a legal choice");
        g.rng = watched.inner;
        for a in steps.take_auto() {
            r.auto(a.decision, a.choice);
        }
        let mut log = watched.journal.in_order_seen_by(P0);
        let turned = g.s.turn.number != before.turn.number;
        let next = if turned { watched.journal.latest_turn_seen_by(P0).len() } else { 0 };
        plant(g, &mut log);
        let own = log.len() - next;
        let other = replaced(&before, &g.s, (d, c), (&log, own));
        offers.or_else(|| r.differs(&before, &g.s, (d, c), (&log, own), other))
    }

    const PILES: [&str; 10] = [
        "Crown",
        "Procession",
        "Crystal Ball",
        "Specialist",
        "Throne Room",
        "Village",
        "Smithy",
        "Laboratory",
        "Mining Village",
        "Witch",
    ];

    /// P0 in the Action phase, or at its Treasures when the first card is only a Treasure.
    fn start(hand: &[CardId], top: &[CardId]) -> (Game, AgainRecord) {
        let mut g = Game::new(&PILES);
        g.arrange(P0, hand, top, &[], &[]);
        g.action_phase();
        g.set_actions(3);
        if !info(hand[0]).types.has(Types::ACTION) {
            g.until(P0, Phase::Treasure);
        }
        let r = AgainRecord::of(&g.s).expect("a game with the cards");
        (g, r)
    }

    fn again(e: &Entry) -> bool {
        matches!(e, Entry::Played { how: Play::Again, .. })
    }

    fn verb(e: &Entry, v: Verb) -> bool {
        matches!(e, Entry::Moved { verb, .. } if *verb == v)
    }

    fn twice(log: &mut Vec<Entry>, f: fn(&Entry) -> bool) {
        let i = log.iter().position(f).expect("an entry to repeat");
        log.insert(i, log[i].clone());
    }

    /// The card named by the first entry that passes `f` is another one.
    fn other(log: &mut [Entry], f: fn(&Entry) -> bool, to: CardId) {
        match log.iter_mut().find(|e| f(e)).expect("an entry to change") {
            Entry::Played { card, .. } => *card = to,
            Entry::Moved { cards, .. } => cards[0] = to,
            e => panic!("{e:?}"),
        }
    }

    /// Each effect of the four cards that does not happen, happens twice, or takes another card is
    /// told, at the step it was due in; the same games without a plant are right.
    #[test]
    fn the_record_reports_an_effect_that_does_not_happen_and_one_that_happens_twice() {
        use id::*;
        let from_hand: Plant = |g, _| g.arrange(P0, &[COPPER], &[GOLD, SILVER], &[], &[]);
        type Case<'a> = (&'a [CardId], &'a [CardId], &'a [Choice], Plant, &'a str);
        let (crown, crystal) = (&[CROWN, VILLAGE, SMITHY][..], &[CRYSTAL_BALL, GOLD, COPPER][..]);
        let (procession, specialist) = (&[PROCESSION, VILLAGE, SMITHY][..], &[SPECIALIST, SMITHY, VILLAGE][..]);
        let mine = &[PROCESSION, MINING_VILLAGE][..];
        let mines = &[PROCESSION, MINING_VILLAGE, MINING_VILLAGE][..];
        let top = &[COPPER; 9][..];
        let (village, smithy) = (card(VILLAGE), card(SMITHY));
        let cases: &[Case] = &[
            (crown, top, &[card(CROWN), village], |_, log| log.retain(|e| !again(e)), "Crown owes 1 more plays"),
            (
                crown,
                top,
                &[card(CROWN), village],
                |_, log| twice(log, again),
                "Village played again, which nothing owed",
            ),
            (crown, top, &[card(CROWN), village], |_, log| other(log, again, SMITHY), "Smithy played again for Crown"),
            (crown, top, &[card(CROWN), village], |_, log| other(log, |_| true, SMITHY), "Smithy played for Crown"),
            (crown, top, &[card(CROWN)], |g, _| g.step(Choice::Stop), "Crown had a card to ask about"),
            (
                procession,
                top,
                &[card(PROCESSION), village],
                |_, log| log.retain(|e| !verb(e, Verb::TrashThis)),
                "still in play",
            ),
            (
                &[PROCESSION, CROWN],
                top,
                &[card(PROCESSION), card(CROWN)],
                |_, log| log.retain(|e| !verb(e, Verb::TrashThis)),
                "did not trash it",
            ),
            (
                procession,
                top,
                &[card(PROCESSION), village],
                |_, log| twice(log, |e| verb(e, Verb::TrashThis)),
                "no Procession was due",
            ),
            (
                procession,
                top,
                &[card(PROCESSION), village],
                |_, log| other(log, |e| verb(e, Verb::TrashThis), SMITHY),
                "Smithy was trashed from play",
            ),
            (procession, top, &[card(PROCESSION), village, smithy], |_, log| log.clear(), "Procession gained 0 Smithy"),
            (
                procession,
                top,
                &[card(PROCESSION), village, smithy],
                |_, log| twice(log, |e| verb(e, Verb::Gain)),
                "Procession gained 2 Smithy",
            ),
            (
                mine,
                top,
                &[card(PROCESSION), card(MINING_VILLAGE), Choice::Mode(1)],
                |_, log| {
                    log.push(Entry::Moved {
                        player: P0,
                        verb: Verb::TrashThis,
                        count: 1,
                        cards: vec![MINING_VILLAGE],
                        top: None,
                    })
                },
                "Procession",
            ),
            (mines, top, &[card(PROCESSION), card(MINING_VILLAGE), Choice::Mode(0), Choice::Mode(0)], RIGHT, ""),
            (specialist, top, &[card(SPECIALIST), smithy, AGAIN], |_, log| log.clear(), "Specialist owes 1 more plays"),
            (specialist, top, &[card(SPECIALIST), smithy, AGAIN], |_, log| twice(log, again), "nothing owed"),
            (
                specialist,
                top,
                &[card(SPECIALIST), smithy, COPY],
                |_, log| log.clear(),
                "Specialist gained 0 Smithy, 1 due",
            ),
            (
                specialist,
                top,
                &[card(SPECIALIST), smithy, COPY],
                |_, log| twice(log, |_| true),
                "gained 2 Smithy, 1 due",
            ),
            (specialist, top, &[card(SPECIALIST), smithy], |g, _| g.step(COPY), "did not ask"),
            (crystal, &[GOLD, SILVER], &[card(CRYSTAL_BALL), PLAY], from_hand, "Crystal Ball took Gold"),
            (crystal, &[SILVER], &[card(CRYSTAL_BALL), PLAY], |_, log| other(log, |_| true, GOLD), "followed"),
            (crystal, &[SILVER], &[card(CRYSTAL_BALL), PLAY], |_, log| log.clear(), "followed"),
            (crystal, &[SILVER], &[card(CRYSTAL_BALL), TRASH], |_, log| other(log, |_| true, GOLD), "followed"),
            (crystal, &[SILVER], &[card(CRYSTAL_BALL)], |g, _| g.step(Choice::Stop), "Crystal Ball had a card"),
        ];
        for (hand, top, choices, plant, what) in cases {
            for plant in [RIGHT, *plant] {
                let (mut g, mut r) = start(hand, top);
                let mut found = None;
                for (i, &c) in choices.iter().enumerate() {
                    let last = i + 1 == choices.len();
                    found = found.or(judged(&mut g, &mut r, c, if last { plant } else { RIGHT }));
                    assert!(last || found.is_none(), "{hand:?} {c:?}: {found:?}");
                }
                // What a step leaves out can show only in the next one.
                if found.is_none() && !std::ptr::fn_addr_eq(plant, RIGHT) {
                    let next = g.legal()[0];
                    found = judged(&mut g, &mut r, next, RIGHT);
                }
                let name = |f: &Option<String>| f.clone().unwrap_or_default();
                if std::ptr::fn_addr_eq(plant, RIGHT) {
                    assert_eq!(found, None, "{hand:?} {choices:?}");
                } else {
                    assert!(name(&found).contains(what), "{choices:?}: {found:?}, not {what}");
                }
            }
        }
    }

    /// A card played last in a turn that ends with the play leaves the next hand to read: what that hand
    /// holds is not what the card could have asked about.
    #[test]
    fn the_next_hand_says_nothing_of_a_play_that_ended_the_turn() {
        let played = vec![Entry::Played { player: P0, card: id::PROCESSION, how: Play::Entered }];
        for ended in [false, true] {
            let (g, mut r) = start(&[id::PROCESSION, id::VILLAGE], &[id::COPPER; 9]);
            let mut later = g;
            if ended {
                later.next_turn();
            }
            let d = g.s.decision().expect("the Action to play");
            let said = r.differs(&g.s, &later.s, (d, card(id::PROCESSION)), (&played, 1), None);
            let want = "Procession had a card to ask about and did not ask".to_string();
            assert_eq!(said, (!ended).then_some(want));
        }
    }

    /// Procession trashes from play a card that another record would take for the trash its own text
    /// asks for (Raze, Pixie, Mining Village), or that draws when trashed (Rats) after a Way's play, or
    /// that a Way kept from its mat (Island); Royal Carriages replay what Specialist played twice. Games of
    /// few cards bring each about often.
    #[test]
    fn the_other_records_know_whose_trash_it_is() {
        const TRASHED: [&str; 11] = [
            "Procession",
            "Rats",
            "Raze",
            "Pixie",
            "Farmland",
            "Market Square",
            "Village",
            "Festival",
            "Way of the Mouse",
            "Way of the Pig",
            "Inheritance",
        ];
        const STAYED: [&str; 12] = [
            "Procession",
            "Specialist",
            "Royal Carriage",
            "Mining Village",
            "Island",
            "Cursed Village",
            "Experiment",
            "Druid",
            "Moat",
            "Way of the Otter",
            "Way of the Pig",
            "Inheritance",
        ];
        for (pool, agent) in
            [&TRASHED[..], &STAYED[..]].into_iter().flat_map(|p| [Agent::Uniform, Agent::Greedy].map(|a| (p, a)))
        {
            let r = run(&Config { games: 600, seed: 580, agent, turn_cap: 400, pool });
            assert_eq!(r.failures(), 0, "{r}");
            assert!(r.again.picks[1] > 100, "{r}");
        }
    }
}
