//! The turn sequence with extra turns, checked on complete games that nobody arranged: the
//! self-check's games over every accepted kingdom card, played by its agents, compared at every
//! turn boundary with the same statement of the documents' rule the exploration uses (`Spec`).
//!
//! The exploration (the parent module) follows every order of plays in its scope, but it
//! arranges each state: hands, decks, discard piles, Actions and the Supply. These games arrange
//! nothing, so they reach what the exploration fixes (decks that run out, long discard piles,
//! late turn numbers, the possessed player's set-aside cards), but only along the games their
//! seeds play. Silent turns and queues of three, which the exploration reaches, are rare or
//! absent here. Each check covers a gap of the other; neither is complete.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Instant;

use super::{code, sorted, words, Carriage, Played, Spec, Throne, N, O, P, READINGS, T};
use crate::chance::Rng;
use crate::decision::{Asker, Choice, Decision};
use crate::frame::Steps;
use crate::ids::{id, CardId, Player};
use crate::selfcheck::{choose, plays_in_place, pool, Agent, Call, Capped, Open, Resolving, KINGDOM_CARDS};
use crate::setup::Kingdom;
use crate::state::{Rules, State};
use crate::turn::Phase;
use crate::zones::Loc;

/// Turns after which a game is stopped and counted as capped.
const TURN_CAP: u16 = 1_000;

/// Cards one game may draw before `Capped` stops it: a step that never returns panics instead
/// of hanging the test.
const DRAW_CAP: u64 = 4_000_000;

/// The cards that make a hand at a turn's start differ from five, or three after Outpost, plus
/// the Caravan draws: set aside and returned, drawn short, discarded or put back before the turn.
const SHORT_HANDS: [&str; 6] = ["Possession", "Chapel", "Caravan", "Outpost", "Militia", "Throne Room"];

/// Ten of `cards`. Game `g` forces Outpost and Possession in turn, both, one or neither, so that
/// both extra-turn cards are in play often enough to count; the rest are drawn evenly. With
/// `bias`, every game forces `SHORT_HANDS` instead.
fn kingdom(g: u64, rng: &mut Rng, bias: bool, cards: &[&str]) -> Kingdom {
    let forced: &[&str] = match g % 4 {
        _ if bias => &SHORT_HANDS,
        0 => &["Outpost", "Possession"],
        1 => &["Outpost"],
        2 => &["Possession"],
        _ => &[],
    };
    let mut names: Vec<&str> = cards.iter().copied().filter(|n| !forced.contains(n)).collect();
    let n = 10 - forced.len();
    for i in 0..n {
        let j = i + rng.below((names.len() - i) as u32) as usize;
        names.swap(i, j);
    }
    names.truncate(n);
    names.extend(forced);
    Kingdom::from_names(&names, &[]).expect("the self-check's cards")
}

/// What the decisions of one turn show it played, for `Played`, with the times each Throne Room
/// in `played.thrones` has still to ask for a card.
#[derive(Default)]
struct Tracker {
    played: Played,
    asks: Vec<u8>,
    /// For each entry of `asks`, its Throne Room in `played.thrones`, or `None` for a Supply
    /// Throne Room Band of Misfits played where it lies, which is not in play.
    entry: Vec<Option<usize>>,
    /// Throne Rooms that still ask, the latest last.
    asking: Vec<usize>,
    /// A Throne Room played a Throne Room. With `auto_single`, a forced answer of the inner one
    /// is not returned, and the Throne Rooms' targets can no longer be told apart.
    nested: bool,
    /// The plays not yet over, for the card a Royal Carriage call replays.
    resolving: Resolving,
}

impl Tracker {
    fn card(&mut self, c: crate::ids::CardId, times: u16, by: Option<usize>) {
        let p = &mut self.played;
        if c == id::OUTPOST {
            if let Some(i) = by.filter(|_| p.outposts == 0) {
                p.thrones[i].first_outpost = true;
            }
            p.outposts += times;
        } else if c == id::POSSESSION {
            p.possessions += times;
        } else if c == id::CARAVAN {
            p.caravans += 1;
            p.caravan_plays += times;
            if let Some(i) = by {
                p.thrones[i].caravan = true;
            }
        } else if c == id::THRONE_ROOM {
            self.nested |= times > 1;
            p.thrones.push(Throne::default());
            self.asks.push(times as u8);
            self.entry.push(Some(p.thrones.len() - 1));
            self.asking.push(self.asks.len() - 1);
        }
    }

    /// Band of Misfits plays `c` where it lies, once. A Supply Throne Room then asks once; it is
    /// not in play, so nothing it plays stays for it.
    fn in_place(&mut self, c: crate::ids::CardId) {
        if c == id::THRONE_ROOM {
            self.asks.push(1);
            self.entry.push(None);
            self.asking.push(self.asks.len() - 1);
        }
    }

    /// The card a Throne Room's ask plays twice. A Supply Throne Room is not in play at the end
    /// of the turn, so the second play's draw at the next turn is lost (Q-0020, answered B by the
    /// user, with the supplied page on the February 2025 errata; a reading).
    fn by_throne_room(&mut self, card: crate::ids::CardId) {
        match self.asker().map(|i| self.entry[i]) {
            Some(Some(t)) => self.card(card, 2, Some(t)),
            Some(None) => {
                self.card(card, 2, None);
                if card == id::CARAVAN {
                    self.played.caravan_plays -= 1;
                }
            }
            None => self.card(card, 2, None),
        }
    }

    /// The Throne Room whose ask this is: the latest one with asks left.
    fn asker(&mut self) -> Option<usize> {
        while let Some(&i) = self.asking.last() {
            if self.asks[i] == 0 {
                self.asking.pop();
            } else {
                self.asks[i] -= 1;
                return Some(i);
            }
        }
        None
    }

    /// A Royal Carriage call plays `t`'s card once more (adventures.md, Royal Carriage): a
    /// Caravan draws once more at the next turn, an Outpost counts for the extra turn, a Throne
    /// Room asks once more for a card it plays twice. The Carriage stays while that card stays.
    fn replay(&mut self, t: Open) {
        let p = &mut self.played;
        let stays = if t.card == id::CARAVAN {
            p.caravan_plays += 1;
            Carriage::Caravan
        } else if t.card == id::OUTPOST {
            p.outposts += 1;
            if t.nth == 0 {
                Carriage::FirstOutpost
            } else {
                Carriage::Leaves
            }
        } else {
            if t.card == id::POSSESSION {
                p.possessions += 1;
            } else if t.card == id::THRONE_ROOM {
                self.asks.push(1);
                self.entry.push(Some(usize::from(t.nth)));
                self.asking.push(self.asks.len() - 1);
            }
            Carriage::Leaves
        };
        self.played.carriages.push(stays);
    }

    /// The cards a choice plays: an Action from hand, a card Throne Room plays twice
    /// (Dominion2nd p.14), the card Vassal turned up, the Supply card Band of Misfits or Overlord
    /// plays, the card a Royal Carriage call replays. Paying off Debt plays nothing and asks again.
    /// `before`: the state an agent's choice was made in. Returns what `Resolving` says of a call.
    fn record(&mut self, before: Option<&State>, d: Decision, c: Choice) -> Option<Call> {
        if c == Choice::PAY_DEBT {
            return None;
        }
        let call = self.resolving.see(before, d, c);
        if let Some(Call::Replays(t)) = call {
            self.replay(t);
        }
        let (asker, step) = (d.kind.asker, d.kind.step);
        let throne = asker == Asker::Card(id::THRONE_ROOM) && step == 0;
        match c {
            Choice::Card(card) if asker == Asker::Turn(Phase::Action) && step == 0 => self.card(card, 1, None),
            Choice::Card(card) if throne => self.by_throne_room(card),
            Choice::Card(card) if matches!(asker, Asker::Card(by) if plays_in_place(by)) && step == 0 => {
                self.in_place(card)
            }
            Choice::Card(card) if asker == Asker::Card(id::VASSAL) && step == 1 => self.card(card, 1, None),
            _ if throne => {
                self.asker();
            }
            _ => {}
        }
        call
    }

    fn finish(self) -> Played {
        self.played
    }
}

impl fmt::Display for Played {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        for (n, name) in [(self.outposts, "Outpost"), (self.possessions, "Possession"), (self.caravan_plays, "Caravan")]
        {
            match n {
                0 => {}
                1 => parts.push(name.to_string()),
                n => parts.push(format!("{name} {n} times")),
            }
        }
        if parts.is_empty() {
            write!(f, "plays no Outpost, Possession or Caravan")
        } else {
            write!(f, "plays {}", parts.join(", "))
        }
    }
}

#[derive(Default)]
struct Tally {
    games: u64,
    capped: u64,
    boundaries: u64,
    /// Boundaries where one step started two turns: the turn between returned no decision.
    jumps: u64,
    outpost_turns: u64,
    possessed_turns: u64,
    /// Extra turns that left the documents' waiting list untaken (the 2023 limits).
    lapsed: u64,
    ends: u64,
    ends_with_turns_waiting: u64,
    ties: u64,
    /// Hands after a Clean-up, compared at the next decision when the next turn is another
    /// player's.
    hands: u64,
    /// Clean-up hands shorter than the turn's number because deck and discard pile ran out.
    short_hands: u64,
    /// Hands compared at a turn's first decision past its start-of-turn window: what the player
    /// held when the turn began, plus the Caravan draws its own record says it is owed.
    start_hands: u64,
    /// Of those, the ones owed at least one draw, and of these the ones where another player's
    /// turn came between the Caravan's turn and this one.
    owed_draws: u64,
    owed_after_another_turn: u64,
    /// Turn starts whose hand was not compared: a turn that returned no decision, or a step from
    /// another player's Action phase that may have changed the hand before the turn began.
    start_hands_unseen: u64,
    /// Hands not compared because the step that ended a possessed turn left its Start or Action
    /// phase: it may have set cards aside after the last count of them.
    set_aside_unseen: u64,
    /// The cases of the design document's table, where each was seen: short Clean-up hands after
    /// Outpost; turn starts whose Caravan draws found deck and discard pile empty, and of those
    /// the ones owed two or more; boundaries after a possessed turn that set cards aside, and of
    /// their Clean-up hands the short ones; turn starts whose Caravan draws took a card that
    /// came back after being set aside; turn starts owed a draw by a Caravan played in a
    /// possessed turn; turn starts after another player's turn whose hand changed after its
    /// Clean-up (an attack, a card put back on the deck, a card drawn).
    short_outpost_hands: u64,
    short_caravan_draws: u64,
    short_several_draws: u64,
    set_aside_returns: u64,
    short_with_set_aside: u64,
    draws_from_returned: u64,
    owed_from_possessed: u64,
    changed_before_start: u64,
    /// Cards trashed by Ratcatchers called at the start of a turn whose hand was compared.
    start_trashes: u64,
    /// Turn ends after which the documents keep a called Royal Carriage in play.
    carriages_staying: u64,
    /// Royal Carriage calls, and those whose replayed play `Resolving` cannot tell: the game is
    /// not compared after one.
    carriage_calls: u64,
    calls_unseen: u64,
    in_play: u64,
    /// Boundaries whose Throne Rooms were not compared: nested Throne Rooms under `auto_single`.
    thrones_unseen: u64,
    decisions: u64,
    possessed_decisions: u64,
    /// The latest turn, the largest discard pile and the shortest deck at any boundary, so that
    /// a run shows whether its games reach a case.
    max_turn: u16,
    max_discard: u16,
    min_deck: Option<u16>,
    /// Failures by what failed, each with its count and first example.
    wrong: BTreeMap<&'static str, (u64, String)>,
    seconds: f64,
}

/// Each kind of difference, with the property it breaks: the open questions that property's
/// statement rests on are printed with it (`READINGS`).
const KINDS: [(&str, usize); 9] = [
    ("the turns left waiting", 1),
    ("the next turn", 3),
    ("the hand", 4),
    ("the hand at a turn's start", 4),
    ("who answers", 4),
    ("what stays in play", 5),
    ("turns per step", 6),
    ("the end", 7),
    ("the tie rule", 8),
];

impl Tally {
    fn wrong(&self) -> u64 {
        self.wrong.values().map(|w| w.0).sum()
    }

    fn absorb(&mut self, o: Tally) {
        self.games += o.games;
        self.capped += o.capped;
        self.boundaries += o.boundaries;
        self.jumps += o.jumps;
        self.outpost_turns += o.outpost_turns;
        self.possessed_turns += o.possessed_turns;
        self.lapsed += o.lapsed;
        self.ends += o.ends;
        self.ends_with_turns_waiting += o.ends_with_turns_waiting;
        self.ties += o.ties;
        self.hands += o.hands;
        self.short_hands += o.short_hands;
        self.start_hands += o.start_hands;
        self.owed_draws += o.owed_draws;
        self.owed_after_another_turn += o.owed_after_another_turn;
        self.start_hands_unseen += o.start_hands_unseen;
        self.set_aside_unseen += o.set_aside_unseen;
        self.short_outpost_hands += o.short_outpost_hands;
        self.short_caravan_draws += o.short_caravan_draws;
        self.short_several_draws += o.short_several_draws;
        self.set_aside_returns += o.set_aside_returns;
        self.short_with_set_aside += o.short_with_set_aside;
        self.draws_from_returned += o.draws_from_returned;
        self.owed_from_possessed += o.owed_from_possessed;
        self.changed_before_start += o.changed_before_start;
        self.start_trashes += o.start_trashes;
        self.carriages_staying += o.carriages_staying;
        self.carriage_calls += o.carriage_calls;
        self.calls_unseen += o.calls_unseen;
        self.in_play += o.in_play;
        self.thrones_unseen += o.thrones_unseen;
        self.decisions += o.decisions;
        self.possessed_decisions += o.possessed_decisions;
        self.max_turn = self.max_turn.max(o.max_turn);
        self.max_discard = self.max_discard.max(o.max_discard);
        self.min_deck = self.min_deck.into_iter().chain(o.min_deck).min();
        for (what, (n, e)) in o.wrong {
            self.wrong.entry(what).or_insert((0, e)).0 += n;
        }
        self.seconds += o.seconds;
    }

    fn print(&self, name: &str) {
        println!(
            "{name}: games={} capped={} boundaries={} jumps={} outpost_turns={} possessed_turns={} lapsed={} ends={} \
             ends_with_turns_waiting={} ties={} wrong={} seconds={:.1}",
            self.games,
            self.capped,
            self.boundaries,
            self.jumps,
            self.outpost_turns,
            self.possessed_turns,
            self.lapsed,
            self.ends,
            self.ends_with_turns_waiting,
            self.ties,
            self.wrong(),
            self.seconds
        );
        println!(
            "{name}: hands={} short_hands={} start_hands={} owed_draws={} owed_after_another_turn={} start_hands_unseen={} \
             in_play={} thrones_unseen={} decisions={} possessed_decisions={}",
            self.hands,
            self.short_hands,
            self.start_hands,
            self.owed_draws,
            self.owed_after_another_turn,
            self.start_hands_unseen,
            self.in_play,
            self.thrones_unseen,
            self.decisions,
            self.possessed_decisions
        );
        println!(
            "{name}: max_turn={} max_discard={} min_deck={}",
            self.max_turn,
            self.max_discard,
            self.min_deck.map_or("none".to_string(), |d| d.to_string())
        );
        println!(
            "{name}: short_outpost_hands={} short_caravan_draws={} short_several_draws={} set_aside_returns={} \
             short_with_set_aside={} draws_from_returned={} owed_from_possessed={} changed_before_start={} set_aside_unseen={} \
             start_trashes={} carriages_staying={} carriage_calls={} calls_unseen={}",
            self.short_outpost_hands,
            self.short_caravan_draws,
            self.short_several_draws,
            self.set_aside_returns,
            self.short_with_set_aside,
            self.draws_from_returned,
            self.owed_from_possessed,
            self.changed_before_start,
            self.set_aside_unseen,
            self.start_trashes,
            self.carriages_staying,
            self.carriage_calls,
            self.calls_unseen
        );
        for (what, (n, e)) in &self.wrong {
            let p = KINDS.iter().find(|k| k.0 == *what).map_or(0, |k| k.1);
            println!("  {what} ({n}; P{p}, {}): {e}", READINGS[p - 1]);
        }
    }
}

fn end_condition(s: &State) -> bool {
    s.slot_of(id::PROVINCE).is_some_and(|k| s.count(Loc::Supply, k) == 0) || s.empty_supply_piles() >= 3
}

/// What a player held when its turn began.
#[derive(Clone)]
enum Held {
    /// Its hand at the last decision before the turn began.
    Seen(u16),
    /// What its own Clean-up just before drew (`Spec::drawn`): that turn's plays, and the cards
    /// it set aside, which came back after that Clean-up.
    Drawn(Played, u16),
}

/// The hand to compare at the first decision of `player`'s turn past its start-of-turn window,
/// where the `owed` Caravan draws are made and the Ratcatchers called trash `trashed` cards
/// (`Spec::start_hand`). `possessed`: a Caravan played in a possessed turn owes them.
struct Start {
    player: Player,
    held: Held,
    owed: u16,
    possessed: bool,
    trashed: u16,
}

/// One game: its seeds, the documents' state, the Caravan draws each player is owed by its own
/// record of plays (and whether a possessed turn played them), each player's Clean-up hand as the
/// documents give it, and the turns so far in words for a counterexample.
struct Game {
    g: u64,
    agent: Agent,
    auto_single: bool,
    s: State,
    spec: Spec,
    owed: [u16; 2],
    owed_possessed: [bool; 2],
    drawn: [Option<u16>; 2],
    start: Option<Start>,
    path: Vec<String>,
}

impl Game {
    fn new(g: u64, agent: Agent, auto_single: bool, s: State) -> Game {
        Game {
            g,
            agent,
            auto_single,
            s,
            spec: Spec::start(),
            owed: [0, 0],
            owed_possessed: [false, false],
            drawn: [None, None],
            start: None,
            path: Vec::new(),
        }
    }

    fn fail(&self, t: &mut Tally, what: &'static str, detail: String) {
        debug_assert!(KINDS.iter().any(|k| k.0 == what), "{what} is in KINDS");
        let tail = &self.path[self.path.len().saturating_sub(4)..];
        let story = format!(
            "game {} ({:?}, auto_single {}){}: {}; then {detail}",
            self.g,
            self.agent,
            self.auto_single,
            if self.path.len() > tail.len() { ", the last turns" } else { "" },
            tail.join("; ")
        );
        t.wrong.entry(what).or_insert((0, story)).0 += 1;
    }

    /// `p`'s cards in hand, deck, discard pile and set aside, and the four counts in words.
    fn cards(&self, p: Player) -> (u16, String) {
        let [h, d, x, a] =
            [Loc::Hand(p), Loc::Deck(p), Loc::Discard(p), Loc::PossessedTrash(p)].map(|l| self.s.size(l));
        (h + d + x + a, format!("{h} cards with {d} in its deck, {x} in its discard pile and {a} set aside"))
    }

    /// `Spec::drawn` for a Clean-up of a turn that played `played` and set `set_aside` cards
    /// aside, counted by case.
    fn drawn(t: &mut Tally, played: &Played, cards: u16, set_aside: u16) -> u16 {
        let want = Spec::drawn(played, cards, set_aside);
        let short = want < u16::from(Spec::hand(played));
        t.short_hands += u64::from(short);
        t.short_outpost_hands += u64::from(short && played.outposts > 0);
        t.short_with_set_aside += u64::from(short && set_aside > 0);
        want
    }

    /// The Clean-up of the game's first turn has not happened: both players hold the first hand
    /// setup drew.
    fn first_hands(&self, t: &mut Tally) {
        for p in [Player::P0, Player::P1] {
            let hand = self.s.size(Loc::Hand(p));
            if hand != Spec::FIRST_HAND {
                let detail = format!(
                    "at the first decision of the game P{}'s hand is {hand} cards, where setup draws {}",
                    p.0,
                    Spec::FIRST_HAND
                );
                self.fail(t, "the hand at a turn's start", detail);
            }
        }
    }

    /// `x`'s hand and in play after the Clean-up of its turn that played `played`, seen at the
    /// next decision. `next` is the turn that follows, if any; when it is `x`'s own, the hand is
    /// compared at its start instead (`Start`), after the Caravan draws. `set_aside` counts the
    /// cards a possessed turn set aside, `None` when the turn may have set aside more unseen.
    fn after_cleanup(
        &mut self,
        t: &mut Tally,
        x: Player,
        played: &Played,
        next: Option<T>,
        set_aside: Option<u16>,
        exact: bool,
    ) {
        if next.is_none_or(|n| n.0 != x.0) {
            self.drawn[x.index()] = None;
            match set_aside {
                None => t.set_aside_unseen += 1,
                Some(set_aside) => {
                    let (cards, zones) = self.cards(x);
                    let want = Game::drawn(t, played, cards, set_aside);
                    let hand = self.s.size(Loc::Hand(x));
                    t.hands += 1;
                    self.drawn[x.index()] = Some(want);
                    if hand != want {
                        let detail = format!(
                            "P{}'s hand is {zones}, where the documents draw {want} ({} or what deck and discard pile hold, {set_aside} cards set aside not yet back)",
                            x.0,
                            Spec::hand(played)
                        );
                        self.fail(t, "the hand", detail);
                    }
                }
            }
        }
        let Some(next) = next else { return };
        let s = &self.s;
        t.in_play += 1;
        let want = Spec::in_play_after(x.0, next, played);
        t.carriages_staying += u64::from(want[3] > 0);
        let n = |c| s.slot_of(c).map_or(0, |k| u16::from(s.count(Loc::InPlay(x), k)));
        let got = [n(id::OUTPOST), n(id::CARAVAN), n(id::THRONE_ROOM), n(id::ROYAL_CARRIAGE)];
        let total = s.size(Loc::InPlay(x));
        let others = total != got.iter().sum::<u16>();
        t.thrones_unseen += u64::from(!exact);
        if got[..2] != want[..2] || got[3] != want[3] || others || exact && got[2] != want[2] {
            self.fail(
                t,
                "what stays in play",
                format!(
                    "before {} P{} has in play Outpost, Caravan, Throne Room, Royal Carriage {got:?} of {total} cards, the documents {want:?}{}",
                    words(next),
                    x.0,
                    if exact { "" } else { " (Throne Rooms not compared)" }
                ),
            );
        }
    }

    /// The comparison `Start` waits for, at the first decision of its turn past the start-of-turn
    /// window: the hand is `Spec::start_hand` of what it held and the draws owed, with deck and
    /// discard pile as they are then (the draws only move cards between them and the hand).
    fn start_hand(&mut self, t: &mut Tally, st: &Start) {
        let p = st.player;
        let (now, zones) = self.cards(p);
        // The cards before the window: those trashed since are gone, or set aside in a possessed
        // turn, where nothing else sets cards aside before the window closes.
        let cards = now - self.s.size(Loc::PossessedTrash(p)) + st.trashed;
        let (held, from, set_aside) = match &st.held {
            Held::Seen(h) => (*h, "when the turn began", 0),
            Held::Drawn(played, a) => (Game::drawn(t, played, cards, *a), "drawn in its Clean-up", *a),
        };
        let want = Spec::start_hand(held, st.owed, st.trashed, cards);
        let own = matches!(st.held, Held::Drawn(..));
        t.start_hands += 1;
        t.start_trashes += u64::from(st.trashed);
        t.owed_draws += u64::from(st.owed > 0);
        t.owed_after_another_turn += u64::from(st.owed > 0 && !own);
        t.owed_from_possessed += u64::from(st.owed > 0 && st.possessed);
        let short = want + st.trashed < held + st.owed;
        t.short_caravan_draws += u64::from(short);
        t.short_several_draws += u64::from(short && st.owed > 1);
        let without_returned = st.owed.min(cards.saturating_sub(set_aside + held));
        t.draws_from_returned += u64::from(set_aside > 0 && want.saturating_sub(held) > without_returned);
        if let (Held::Seen(h), Some(d)) = (&st.held, self.drawn[p.index()]) {
            t.changed_before_start += u64::from(*h != d);
        }
        self.drawn[p.index()] = None;
        let hand = self.s.size(Loc::Hand(p));
        if hand != want {
            let detail = format!(
                "at the first decision of {} (turn {}) P{}'s hand is {zones}, where it held {held} ({from}), was owed {} Caravan draws and trashed {} cards for Ratcatchers, so the documents give {want}",
                words((self.s.turn.player.0, code(self.s.turn.kind))),
                self.s.turn.number,
                p.0,
                st.owed,
                st.trashed
            );
            self.fail(t, "the hand at a turn's start", detail);
        }
    }

    /// The oracle's loop: answers each decision with `pick` and checks every turn boundary, until
    /// the game is over, a check fails, or the first decision of a turn after `cap`.
    fn run(&mut self, t: &mut Tally, chance: &mut Capped, cap: u16, mut pick: impl FnMut(&State, Decision) -> Choice) {
        let mut tracker = Tracker::default();
        let mut set_aside = 0;
        while let Some(d) = self.s.decision() {
            if self.s.turn.phase != Phase::Start {
                if let Some(st) = self.start.take() {
                    self.start_hand(t, &st);
                }
            }
            if self.s.turn.number > cap {
                t.capped += 1;
                return;
            }
            t.decisions += 1;
            t.possessed_decisions += u64::from(self.spec.now.1 == P);
            let want = Spec::actor(self.spec.now, d.subject.0);
            if d.actor.0 != want {
                let detail = format!(
                    "{:?} for P{} was answered by P{} in {}",
                    d.kind.asker,
                    d.subject.0,
                    d.actor.0,
                    words(self.spec.now)
                );
                self.fail(t, "who answers", detail);
                return;
            }
            let c = pick(&self.s, d);
            let call = tracker.record(Some(&self.s), d, c);
            t.carriage_calls += u64::from(call.is_some());
            if call == Some(Call::Unknown) {
                t.calls_unseen += 1;
                return;
            }
            if let Some(st) = self.start.as_mut().filter(|_| Spec::trashes(d.kind.asker, d.kind.step, c)) {
                st.trashed += u16::from(self.s.size(Loc::Hand(st.player)) > 0);
            }
            let x = Player(self.spec.now.0);
            set_aside = set_aside.max(self.s.size(Loc::PossessedTrash(x)));
            let number = self.s.turn.number;
            let held = [Player::P0, Player::P1].map(|p| self.s.size(Loc::Hand(p)));
            let phase = self.s.turn.phase;
            let mut steps = Steps::measuring();
            self.s.step_with(c, chance, &mut steps).expect("a legal choice");
            for a in steps.take_auto() {
                tracker.record(None, a.decision, a.choice);
            }
            let started = self.s.turn.number - number;
            if started == 0 && self.s.result.is_none() {
                continue;
            }
            t.boundaries += 1;
            let exact = !(self.auto_single && tracker.nested);
            let played = std::mem::take(&mut tracker).finish();
            self.spec.reserve(&played);
            self.path.push(format!("{} (turn {number}) {played}", words(self.spec.now)));
            let unseen = self.spec.now.1 == P && matches!(phase, Phase::Start | Phase::Action);
            let before = Before { held, phase, set_aside: (!unseen).then_some(set_aside) };
            if !boundary(self, t, x, &played, started, before, exact) {
                return;
            }
            set_aside = 0;
        }
    }
}

/// The seed the oracle's games start from; `NATURAL_SEED` (decimal or 0x hexadecimal) replaces
/// it, to search other games for differences.
const SEED: u64 = 0x7475_726e;

fn seeds(base: u64, g: u64, agent: Agent) -> (u64, u64) {
    let mut r = Rng::new(base ^ g.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (agent as u64) << 60);
    (r.next_u64(), r.next_u64())
}

/// One game of ten of `cards`. With `bias`, the kingdom holds `SHORT_HANDS` and Chapel trashes a
/// card whenever it may, so decks run short.
fn play(base: u64, g: u64, agent: Agent, bias: bool, cards: &[&str], t: &mut Tally) {
    let (cs, ag) = seeds(base, g, agent);
    let mut chance = Capped::new(cs, DRAW_CAP);
    let mut pick = Rng::new(ag);
    let auto_single = g % 2 == 0;
    let s = kingdom(g, &mut pick, bias, cards).start(Rules { auto_single }, &mut chance).expect("setup");
    let mut game = Game::new(g, agent, auto_single, s);
    t.games += 1;
    game.first_hands(t);
    game.run(t, &mut chance, TURN_CAP, |s, d| {
        let legal = s.legal();
        if bias && d.kind.asker == Asker::Card(id::CHAPEL) {
            let trash: Vec<Choice> =
                legal.as_slice().iter().copied().filter(|c| matches!(c, Choice::Card(_))).collect();
            if !trash.is_empty() {
                return trash[pick.below(trash.len() as u32) as usize];
            }
        }
        choose(agent, d, &legal, &mut pick)
    });
}

/// What the step that ended a turn started from: the hands at its decision and that decision's
/// phase; and the cards a possessed turn set aside, `None` when that step may have set aside more.
struct Before {
    held: [u16; 2],
    phase: Phase,
    set_aside: Option<u16>,
}

/// The checks at the end of `x`'s turn that played `played`, after which `started` turns began.
/// False when the game is over or a check failed, so the game stops.
fn boundary(
    game: &mut Game,
    t: &mut Tally,
    x: Player,
    played: &Played,
    started: u16,
    before: Before,
    exact: bool,
) -> bool {
    let s = &game.s;
    t.max_turn = t.max_turn.max(s.turn.number);
    for p in [Player::P0, Player::P1] {
        t.max_discard = t.max_discard.max(s.size(Loc::Discard(p)));
        t.min_deck = Some(t.min_deck.map_or(s.size(Loc::Deck(p)), |d| d.min(s.size(Loc::Deck(p)))));
    }
    if game.start.take().is_some() {
        t.start_hands_unseen += 1;
    }
    t.set_aside_returns += u64::from(before.set_aside.is_some_and(|a| a > 0));
    game.owed[x.index()] = Spec::owed(played);
    game.owed_possessed[x.index()] = game.spec.now.1 == P;
    let waiting = game.spec.waiting.len();
    if let Some(res) = game.s.result {
        t.ends += 1;
        t.ends_with_turns_waiting += u64::from(waiting > 0);
        if started != 0 || !end_condition(&game.s) {
            let detail = format!(
                "the game ended with {started} more turns started; the end condition holds: {}",
                end_condition(&game.s)
            );
            game.fail(t, "the end", detail);
        }
        game.after_cleanup(t, x, played, None, before.set_aside, exact);
        let want = game.spec.winner(res.vp);
        t.ties += u64::from(res.vp[0] == res.vp[1]);
        if res.winner.map(|p| p.0) != want {
            let detail = format!(
                "the game ended {} to {} points with the winner {:?}; P{} had the last normal turn, so the documents name {want:?}",
                res.vp[0], res.vp[1], res.winner, game.spec.last_normal
            );
            game.fail(t, "the tie rule", detail);
        }
        return false;
    }
    if end_condition(&game.s) {
        game.fail(t, "the end", "the end condition holds and another turn started".to_string());
        return false;
    }
    let engine = (game.s.turn.player.0, code(game.s.turn.kind));
    let queue: Vec<T> =
        sorted(&game.s.extra.queue.as_slice().iter().map(|e| (e.player.0, code(e.kind))).collect::<Vec<_>>());
    let mut ways: Vec<Vec<(T, Vec<T>)>> = game.spec.next().into_iter().map(|f| vec![f]).collect();
    if started == 2 {
        t.jumps += 1;
        ways = ways
            .into_iter()
            .flat_map(|w| {
                let (a, rest) = w[0].clone();
                game.spec.then(a, rest).next().into_iter().map(move |b| vec![w[0].clone(), b])
            })
            .collect();
    } else if started != 1 {
        game.fail(t, "turns per step", format!("one step started {started} turns"));
        return false;
    }
    let to_engine: Vec<&Vec<(T, Vec<T>)>> = ways.iter().filter(|w| w.last().is_some_and(|l| l.0 == engine)).collect();
    let Some(way) = to_engine.iter().find(|w| w.last().is_some_and(|l| sorted(&l.1) == queue)) else {
        let named: Vec<String> =
            ways.iter().map(|w| w.iter().map(|(n, _)| words(*n)).collect::<Vec<_>>().join(" then ")).collect();
        if to_engine.is_empty() {
            game.fail(
                t,
                "the next turn",
                format!("the engine took {} where the documents name {}", words(engine), named.join(" or ")),
            );
        } else {
            let want: Vec<Vec<T>> = to_engine.iter().filter_map(|w| w.last().map(|l| sorted(&l.1))).collect();
            game.fail(
                t,
                "the turns left waiting",
                format!("before {} the engine has {queue:?} waiting, the documents {want:?}", words(engine)),
            );
        }
        return false;
    };
    let way = (*way).clone();
    let extra = way.iter().filter(|(n, _)| n.1 != N).count();
    t.lapsed += (waiting - queue.len() - extra) as u64;
    if started == 1 {
        game.after_cleanup(t, x, played, Some(engine), before.set_aside, exact);
        let p = Player(engine.0);
        let held = if p == x {
            before.set_aside.map(|a| Held::Drawn(played.clone(), a))
        } else if matches!(before.phase, Phase::Start | Phase::Action) {
            None
        } else {
            Some(Held::Seen(before.held[p.index()]))
        };
        match held {
            Some(held) => {
                let (owed, possessed) = (game.owed[p.index()], game.owed_possessed[p.index()]);
                game.start = Some(Start { player: p, held, owed, possessed, trashed: 0 });
            }
            None if p == x => t.set_aside_unseen += 1,
            None => t.start_hands_unseen += 1,
        }
    } else {
        t.start_hands_unseen += 1;
    }
    for (n, rest) in way {
        t.outpost_turns += u64::from(n.1 == O);
        t.possessed_turns += u64::from(n.1 == P);
        game.owed[n.0 as usize] = 0;
        game.spec = game.spec.then(n, rest);
    }
    true
}

fn run(base: u64, agent: Agent, games: u64, bias: bool, cards: &[&str]) -> Tally {
    let start = Instant::now();
    let mut t = Tally::default();
    for g in 0..games {
        play(base, g, agent, bias, cards, &mut t);
    }
    t.seconds = start.elapsed().as_secs_f64();
    t
}

fn env(name: &str) -> Option<u64> {
    let v = std::env::var(name).ok()?;
    let v = v.trim();
    let n = match v.strip_prefix("0x") {
        Some(h) => u64::from_str_radix(h, 16),
        None => v.parse(),
    };
    Some(n.unwrap_or_else(|_| panic!("{name}={v} is not a number")))
}

/// Plays `games` games per agent (`NATURAL_GAMES` replaces it in the full run) from `SEED` or
/// `NATURAL_SEED`, prints every count, and fails on any difference from the documents or on a
/// kind of boundary the games never reached. The small run requires only the kinds whose count
/// was never below 12 over sixteen seeds (`SEED`, 1 to 15) at its size over the 30 cards (9 over
/// the 29 before Ratcatcher), so that a change in the games alone does not fail it; the others
/// fell to 0 or 2 there, and only the full run requires them. `NATURAL_BIAS` (nonzero) makes the
/// full run's games the biased ones of `play`.
/// `NATURAL_POOL` draws the kingdoms from a shorter pool (`selfcheck::pool`): 29 plays the games of
/// the units before Ratcatcher ran.
fn verify(name: &str, games: u64, full: bool) {
    let base = env("NATURAL_SEED").unwrap_or(SEED);
    let games = if full { env("NATURAL_GAMES").unwrap_or(games) } else { games };
    let bias = full && env("NATURAL_BIAS").is_some_and(|b| b != 0);
    let n = env("NATURAL_POOL").map_or(KINGDOM_CARDS.len(), |n| n as usize);
    let cards = pool(n).unwrap_or_else(|| panic!("NATURAL_POOL={n} names no pool"));
    println!("{name}: seed={base:#x} games per agent={games}{}", if bias { " bias=short hands" } else { "" });
    let mut all = Tally::default();
    for agent in [Agent::Uniform, Agent::Greedy] {
        let t = run(base, agent, games, bias, cards);
        t.print(&format!("{name} agent={agent:?}"));
        all.absorb(t);
    }
    all.print(&format!("{name} both agents"));
    let reached = [
        ("games", all.games, true),
        ("boundaries", all.boundaries, true),
        ("outpost_turns", all.outpost_turns, true),
        ("possessed_turns", all.possessed_turns, true),
        ("lapsed", all.lapsed, false),
        ("ends_with_turns_waiting", all.ends_with_turns_waiting, false),
        ("ties", all.ties, false),
        ("possessed_decisions", all.possessed_decisions, true),
        ("owed_draws", all.owed_draws, true),
        ("owed_after_another_turn", all.owed_after_another_turn, true),
        ("short_hands", all.short_hands, false),
        ("changed_before_start", all.changed_before_start, true),
        ("set_aside_returns", all.set_aside_returns, false),
    ];
    for (what, n, small) in reached {
        assert!(n > 0 || !(full || small), "{name}: no {what} in these games, so the check says nothing about them");
    }
    let ratcatcher = cards.contains(&"Ratcatcher");
    assert!(all.start_trashes > 0 || !ratcatcher, "{name}: no start_trashes in these games");
    let carriage = cards.contains(&"Royal Carriage");
    assert!(all.carriages_staying > 0 || !carriage || !full, "{name}: no carriages_staying in these games");
    assert_eq!(all.wrong(), 0, "{name}: differences from the documents, printed above");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfcheck::kit;

    /// A play of `scripted`: at turn `.0`, at a decision of `.1`, the card `.2`.
    type Script<'a> = &'a [(u16, Asker, CardId)];

    const ACT: Asker = Asker::Turn(Phase::Action);
    const START: Asker = Asker::Turn(Phase::Start);
    const TRASH: Asker = Asker::Card(id::RATCATCHER);
    const C: CardId = id::COPPER;
    const E: CardId = id::ESTATE;

    /// The oracle's own loop (`Game::run`) over a game the test builds with `kit::Game` from
    /// `piles` and `arrange`, from P0's Action decision of turn 1 to the first decision of turn
    /// `until + 1`. `script` holds the plays to make, in order; every other decision is answered
    /// Stop where it may be, else with its first legal choice. Prints the counts and the
    /// differences, and fails on a difference.
    fn scripted(
        piles: &[&str],
        auto_single: bool,
        arrange: impl FnOnce(&mut kit::Game),
        until: u16,
        script: Script<'_>,
    ) -> Tally {
        let mut g = kit::Game::with(piles, Rules { auto_single }, 17);
        arrange(&mut g);
        g.action_phase();
        let mut t = Tally::default();
        let mut game = Game::new(0, Agent::Uniform, auto_single, g.s);
        let mut next = 0;
        game.run(&mut t, &mut g.rng, until, |s, d| {
            let legal = s.legal();
            let l = legal.as_slice();
            if let Some(&(turn, asker, c)) = script.get(next) {
                if s.turn.number == turn && d.kind.asker == asker && l.contains(&Choice::Card(c)) {
                    next += 1;
                    return Choice::Card(c);
                }
            }
            if l.contains(&Choice::Stop) {
                Choice::Stop
            } else {
                l[0]
            }
        });
        t.print("scripted");
        assert_eq!(t.wrong(), 0, "differences from the documents, printed above");
        assert_eq!(next, script.len(), "every scripted play was made");
        t
    }

    /// Turn-structure 10.4 with D1: P0 has three Coppers in all, so its Clean-up draws three.
    #[test]
    fn a_short_clean_up_draws_what_deck_and_discard_pile_hold() {
        let t = scripted(&["Village"], false, |g| g.arrange(Player::P0, &[C, C, C], &[], &[], &[]), 2, &[]);
        assert_eq!(t.short_hands, 1);
    }

    /// Seaside.md, Outpost: after Outpost the Clean-up draws three, here two, all P0 has left
    /// outside play; P0's Outpost turn starts with them.
    #[test]
    fn outpost_s_three_with_a_short_deck() {
        let t = scripted(
            &["Outpost"],
            false,
            |g| g.arrange(Player::P0, &[id::OUTPOST, C], &[], &[], &[C]),
            2,
            &[(1, ACT, id::OUTPOST)],
        );
        assert_eq!((t.short_hands, t.short_outpost_hands, t.start_hands), (2, 1, 2));
    }

    /// Seaside.md, Caravan, with D1: P0's Clean-up empties its deck and leaves its discard pile
    /// full; at its next turn Caravan's draw shuffles the discard pile and draws one.
    #[test]
    fn a_caravan_draw_shuffles_the_discard_pile_when_the_deck_is_empty() {
        let t = scripted(
            &["Caravan"],
            false,
            |g| g.arrange(Player::P0, &[id::CARAVAN, C, C, C, C], &[C, E, E, E, E, E], &[], &[]),
            3,
            &[(1, ACT, id::CARAVAN)],
        );
        assert_eq!((t.owed_draws, t.short_caravan_draws), (1, 0));
    }

    /// Two Caravans, one played by a Throne Room, owe P0 three draws; its Clean-up takes every
    /// card it has left, then P1's Witch gives it a Curse. At its next turn the first draw takes
    /// the Curse, the other two find nothing.
    #[test]
    fn three_caravan_draws_with_one_card_left_draw_one() {
        let t = scripted(
            &["Caravan", "Throne Room", "Witch"],
            false,
            |g| {
                g.arrange(Player::P0, &[id::THRONE_ROOM, id::CARAVAN, id::CARAVAN, C, C], &[C, C, E], &[], &[]);
                g.arrange(Player::P1, &[id::WITCH, C, C, C, C], &[C; 10], &[], &[]);
            },
            3,
            &[
                (1, ACT, id::THRONE_ROOM),
                (1, Asker::Card(id::THRONE_ROOM), id::CARAVAN),
                (1, ACT, id::CARAVAN),
                (2, ACT, id::WITCH),
            ],
        );
        assert_eq!((t.owed_draws, t.short_caravan_draws, t.short_several_draws, t.changed_before_start), (1, 1, 1, 0));
    }

    /// The third review of pull request 22: P0 possesses P1. In P1's possessed turn P0 plays P1's
    /// Caravan (nothing to draw) and Chapel on three Estates, which are set aside; P1's Clean-up
    /// draws the one card it has (Chapel); the Estates come back after it; at P1's next turn
    /// Caravan draws one of them (alchemy.md, Possession 6 and 11; seaside.md, Caravan).
    #[test]
    fn a_caravan_draw_takes_a_card_set_aside_and_returned_after_a_short_clean_up() {
        let t = scripted(
            &["Possession", "Chapel", "Caravan", "Village"],
            false,
            |g| {
                g.arrange(Player::P0, &[id::POSSESSION, C, C, C, C], &[id::SILVER; 12], &[], &[]);
                g.arrange(Player::P1, &[id::CARAVAN, id::CHAPEL, E, E, E], &[], &[], &[]);
            },
            3,
            &[
                (1, ACT, id::POSSESSION),
                (2, ACT, id::CARAVAN),
                (2, ACT, id::CHAPEL),
                (2, Asker::Card(id::CHAPEL), E),
                (2, Asker::Card(id::CHAPEL), E),
                (2, Asker::Card(id::CHAPEL), E),
            ],
        );
        assert_eq!((t.set_aside_returns, t.short_with_set_aside, t.draws_from_returned), (1, 1, 1));
        assert_eq!((t.owed_from_possessed, t.short_caravan_draws), (1, 0));
    }

    /// The same without Caravan: the Estates set aside are not drawn in the Clean-up of their
    /// turn, which draws two, and P1's next turn starts with those two.
    #[test]
    fn cards_set_aside_are_not_drawn_in_the_clean_up_of_their_turn() {
        let t = scripted(
            &["Possession", "Chapel", "Village"],
            false,
            |g| {
                g.arrange(Player::P0, &[id::POSSESSION, C, C, C, C], &[id::SILVER; 12], &[], &[]);
                g.arrange(Player::P1, &[id::CHAPEL, C, E, E, E], &[], &[], &[]);
            },
            3,
            &[
                (1, ACT, id::POSSESSION),
                (2, ACT, id::CHAPEL),
                (2, Asker::Card(id::CHAPEL), E),
                (2, Asker::Card(id::CHAPEL), E),
                (2, Asker::Card(id::CHAPEL), E),
            ],
        );
        assert_eq!((t.set_aside_returns, t.short_with_set_aside, t.start_hands), (1, 1, 3));
    }

    /// Alchemy.md, Possession 6: P0 plays P1's Caravan in P1's possessed turn; P1 draws one more
    /// at its own next turn.
    #[test]
    fn a_caravan_played_in_a_possessed_turn_draws_for_the_possessed_player() {
        let t = scripted(
            &["Possession", "Caravan"],
            false,
            |g| {
                g.arrange(Player::P0, &[id::POSSESSION, C, C, C, C], &[C; 12], &[], &[]);
                g.arrange(Player::P1, &[id::CARAVAN, C, C, C, C], &[C; 12], &[], &[]);
            },
            3,
            &[(1, ACT, id::POSSESSION), (2, ACT, id::CARAVAN)],
        );
        assert_eq!((t.owed_draws, t.owed_from_possessed, t.short_caravan_draws), (1, 1, 0));
    }

    /// P1's Militia leaves P0 three cards before P0's turn; P0's Clean-up had emptied deck and
    /// discard pile, so Caravan's draw shuffles the two cards discarded and draws one.
    #[test]
    fn militia_before_the_turn_and_a_caravan_draw_from_the_cards_it_discarded() {
        let t = scripted(
            &["Caravan", "Militia"],
            false,
            |g| {
                g.arrange(Player::P0, &[id::CARAVAN, C, C, C, C], &[C], &[], &[]);
                g.arrange(Player::P1, &[id::MILITIA, C, C, C, C], &[C; 10], &[], &[]);
            },
            3,
            &[(1, ACT, id::CARAVAN), (2, ACT, id::MILITIA)],
        );
        assert_eq!((t.owed_draws, t.changed_before_start, t.short_caravan_draws), (1, 1, 0));
    }

    /// P1's Bureaucrat makes P0 put an Estate from its hand onto its deck before P0's turn.
    #[test]
    fn bureaucrat_s_victim_starts_with_the_card_it_put_back_on_its_deck() {
        let t = scripted(
            &["Bureaucrat"],
            false,
            |g| {
                g.arrange(Player::P0, &[C, C, C, C, C], &[E, C, C, C, C, C], &[], &[]);
                g.arrange(Player::P1, &[id::BUREAUCRAT, C, C, C, C], &[C; 10], &[], &[]);
            },
            3,
            &[(2, ACT, id::BUREAUCRAT)],
        );
        assert_eq!((t.start_hands, t.changed_before_start), (3, 1));
    }

    /// Harbinger puts an Estate from P0's discard pile on its empty deck; the Clean-up then
    /// draws three, all P0 has outside play.
    #[test]
    fn harbinger_puts_a_card_back_before_a_short_clean_up() {
        let t = scripted(
            &["Harbinger"],
            false,
            |g| g.arrange(Player::P0, &[id::HARBINGER], &[C], &[], &[E]),
            2,
            &[(1, ACT, id::HARBINGER), (1, Asker::Card(id::HARBINGER), E)],
        );
        assert_eq!(t.short_hands, 1);
    }

    /// Artisan gains a Silver to P0's hand and puts it on the empty deck; the Clean-up draws two.
    #[test]
    fn artisan_puts_a_card_back_before_a_short_clean_up() {
        let t = scripted(
            &["Artisan"],
            false,
            |g| g.arrange(Player::P0, &[id::ARTISAN], &[], &[], &[]),
            2,
            &[
                (1, ACT, id::ARTISAN),
                (1, Asker::Card(id::ARTISAN), id::SILVER),
                (1, Asker::Card(id::ARTISAN), id::SILVER),
            ],
        );
        assert_eq!(t.short_hands, 1);
    }

    /// With `auto_single`, P1's turn of Estates and nothing to buy returns no decision (A1); the
    /// step that ends P0's turn starts two turns, and the hands of the turn after are not
    /// compared, but counted.
    #[test]
    fn the_hands_after_a_silent_turn_are_counted_unseen() {
        let t = scripted(
            &["Village"],
            true,
            |g| {
                g.arrange(Player::P0, &[C, C, C, C, C], &[C; 10], &[], &[]);
                g.arrange(Player::P1, &[E, E, E], &[E, E], &[], &[]);
                g.drain(id::COPPER, 60);
                g.drain(id::CURSE, 10);
            },
            2,
            &[],
        );
        assert_eq!((t.jumps, t.start_hands_unseen), (1, 1));
    }

    /// With `auto_single`, P0's Council Room is its turn's last decision: P1 draws a card in the
    /// step that also starts P1's turn, so P1's hand at its start is not compared, but counted.
    /// P0's next turn, of Estates and Duchies with nothing to buy, returns nothing: one more.
    #[test]
    fn a_turn_begun_from_the_other_player_s_action_phase_is_counted_unseen() {
        let t = scripted(
            &["Council Room"],
            true,
            |g| {
                g.arrange(Player::P0, &[id::COUNCIL_ROOM, E, E, E, E], &[id::DUCHY; 6], &[], &[]);
                g.drain(id::COPPER, 60);
                g.drain(id::CURSE, 10);
            },
            2,
            &[(1, ACT, id::COUNCIL_ROOM)],
        );
        assert_eq!((t.start_hands, t.start_hands_unseen, t.jumps), (0, 2, 1));
    }

    /// With `auto_single`, P0's Chapel trashes P1's fourth Estate in the possessed turn's last
    /// step: the oracle has not counted that card set aside, so P1's hand at its next turn is not
    /// compared, but counted.
    #[test]
    fn a_possessed_turn_that_sets_cards_aside_in_its_last_step_is_counted_unseen() {
        let t = scripted(
            &["Possession", "Chapel"],
            true,
            |g| {
                g.arrange(Player::P0, &[id::POSSESSION, C, C, C, C], &[C; 12], &[], &[]);
                g.arrange(Player::P1, &[id::CHAPEL, E, E, E, E], &[E; 3], &[], &[]);
                g.drain(id::COPPER, 60);
                g.drain(id::CURSE, 10);
            },
            3,
            &[
                (1, ACT, id::POSSESSION),
                (2, ACT, id::CHAPEL),
                (2, Asker::Card(id::CHAPEL), E),
                (2, Asker::Card(id::CHAPEL), E),
                (2, Asker::Card(id::CHAPEL), E),
                (2, Asker::Card(id::CHAPEL), E),
            ],
        );
        assert_eq!((t.set_aside_unseen, t.start_hands), (1, 1));
    }

    /// Adventures.md, Ratcatcher: P0 plays Ratcatcher in turn 1; at the start of turn 3 it calls
    /// it and trashes the Estate of the five cards its Clean-up drew, so the turn goes on with
    /// four.
    #[test]
    fn a_ratcatcher_called_at_a_turn_s_start_trashes_a_card_of_the_hand_it_held() {
        let t = scripted(
            &["Ratcatcher"],
            false,
            |g| g.arrange(Player::P0, &[id::RATCATCHER, C, C, C, C], &[C, E, C, C, C, C], &[C; 6], &[]),
            3,
            &[(1, ACT, id::RATCATCHER), (3, START, id::RATCATCHER), (3, TRASH, E)],
        );
        assert_eq!((t.start_hands, t.start_trashes), (3, 1));
    }

    /// Q-0023 (adventures.md, Ratcatcher): a call with an empty hand trashes nothing. P0 plays
    /// Ratcatcher and Caravan with nothing left to draw, so its Clean-up draws nothing; P1's
    /// Witch gives it a Curse. At the start of turn 3 P0 calls first, from an empty hand, and
    /// Caravan's draw then shuffles the Curse and draws it: one card.
    #[test]
    fn a_ratcatcher_called_with_an_empty_hand_before_a_caravan_draw_trashes_nothing() {
        let t = scripted(
            &["Ratcatcher", "Caravan", "Witch"],
            false,
            |g| {
                g.arrange(Player::P0, &[id::RATCATCHER, id::CARAVAN], &[], &[], &[]);
                g.arrange(Player::P1, &[id::WITCH, C, C, C, C], &[C; 10], &[], &[]);
            },
            3,
            &[(1, ACT, id::RATCATCHER), (1, ACT, id::CARAVAN), (2, ACT, id::WITCH), (3, START, id::RATCATCHER)],
        );
        assert_eq!((t.start_trashes, t.owed_draws, t.short_caravan_draws), (0, 1, 0));
    }

    /// Alchemy.md, Possession, with adventures.md, Ratcatcher, and seaside.md, Caravan: P1 plays
    /// Ratcatcher and Caravan in turn 2 with nothing left to draw, and its Clean-up draws the
    /// three cards it has. In P1's possessed turn P0 calls P1's Ratcatcher and trashes an Estate
    /// of P1's hand, which is set aside, and Caravan's draw finds no card: the set-aside Estate
    /// is not drawn. Two cards.
    #[test]
    fn a_ratcatcher_called_in_a_possessed_turn_while_a_caravan_draw_comes_up_short() {
        let t = scripted(
            &["Ratcatcher", "Caravan", "Possession"],
            false,
            |g| {
                g.arrange(Player::P0, &[C; 5], &[id::POSSESSION, C, C, C, C], &[C; 12], &[]);
                g.arrange(Player::P1, &[id::RATCATCHER, id::CARAVAN, C, E, E], &[], &[], &[]);
            },
            4,
            &[
                (2, ACT, id::RATCATCHER),
                (2, ACT, id::CARAVAN),
                (3, ACT, id::POSSESSION),
                (4, START, id::RATCATCHER),
                (4, TRASH, E),
            ],
        );
        assert_eq!((t.start_trashes, t.owed_draws, t.short_caravan_draws, t.possessed_turns), (1, 1, 1, 1));
    }

    /// Q-0020 B (dark_ages.md, Band of Misfits): P0's Band of Misfits plays the Supply Throne
    /// Room, which plays Caravan twice. The Throne Room is not in play at the end of the turn, so
    /// the second play's draw at the next turn is lost: P0 owes one draw, not two (the oracle
    /// reads the choices; the engine's next hand is five cards and that draw). Only this case and
    /// the full run reach it; the small run's games seldom do.
    #[test]
    fn a_supply_throne_room_s_second_caravan_play_owes_no_draw() {
        let t = scripted(
            &["Band of Misfits", "Throne Room", "Caravan"],
            false,
            |g| g.arrange(Player::P0, &[id::BAND_OF_MISFITS, id::CARAVAN, C, C, C], &[C; 12], &[], &[]),
            3,
            &[
                (1, ACT, id::BAND_OF_MISFITS),
                (1, Asker::Card(id::BAND_OF_MISFITS), id::THRONE_ROOM),
                (1, Asker::Card(id::THRONE_ROOM), id::CARAVAN),
            ],
        );
        assert_eq!((t.owed_draws, t.short_caravan_draws), (1, 0));
    }

    /// The size that plain `cargo test` (and so CI) runs.
    #[test]
    fn the_turn_sequence_holds_in_natural_games() {
        verify("natural", 40, false);
    }

    /// The full size. Run in release with the skill verify-turn-sequence's command.
    #[test]
    #[ignore = "the full run; see the skill verify-turn-sequence"]
    fn the_turn_sequence_holds_in_many_natural_games() {
        verify("natural full", 20_000, true);
    }

    /// P0 plays `choices` from its Action decision of turn 1 holding `hand`, each decision
    /// recorded as the oracle records it, and ends the turn. Returns the turn that follows, what
    /// stays in play for the documents (`Spec::in_play_after` on what `Tracker` read), and what
    /// the engine keeps, as Outpost, Caravan and Throne Room.
    fn stays(hand: &[CardId], choices: &[CardId]) -> (T, [u16; 3], [u16; 3]) {
        let choices: Vec<Choice> = choices.iter().map(|&c| Choice::Card(c)).collect();
        let (next, want, got) = stays_with(hand, &[], &[], &choices);
        let want = want.expect("no Carriage call");
        assert_eq!((want[3], got[3]), (0, 0));
        (next, [want[0], want[1], want[2]], [got[0], got[1], got[2]])
    }

    /// As `stays`, with `mat` on P0's Tavern mat, `top` on the deck over Silvers, and Royal
    /// Carriage kept apart. What stays for the documents is `None` when `Resolving` could not
    /// tell what a call replayed.
    fn stays_with(
        hand: &[CardId],
        top: &[CardId],
        mat: &[CardId],
        choices: &[Choice],
    ) -> (T, Option<[u16; 4]>, [u16; 4]) {
        let mut g = kit::Game::with(
            &["Outpost", "Caravan", "Throne Room", "Village", "Vassal", "Royal Carriage"],
            Rules { auto_single: false },
            17,
        );
        for &c in mat {
            g.to_mat(Player::P0, c);
        }
        g.arrange(Player::P0, hand, top, &[id::SILVER; 16], &[]);
        g.action_phase();
        let (mut tracker, mut unseen) = (Tracker::default(), false);
        let mut answer = |g: &mut kit::Game, c: Choice| {
            let d = g.s.decision().expect("a decision");
            unseen |= tracker.record(Some(&g.s), d, c) == Some(Call::Unknown);
            g.step(c);
        };
        for &c in choices {
            answer(&mut g, c);
        }
        while g.s.turn.number == 1 {
            let legal = g.legal();
            answer(&mut g, if legal.contains(&Choice::Stop) { Choice::Stop } else { legal[0] });
        }
        let next = (g.s.turn.player.0, code(g.s.turn.kind));
        let want = (!unseen).then(|| Spec::in_play_after(0, next, &tracker.finish()));
        let got = [id::OUTPOST, id::CARAVAN, id::THRONE_ROOM, id::ROYAL_CARRIAGE]
            .map(|c| u16::from(g.count(Loc::InPlay(Player::P0), c)));
        (next, want, got)
    }

    const TR: CardId = id::THRONE_ROOM;
    const RC: Choice = Choice::Card(id::ROYAL_CARRIAGE);

    /// A Carriage called after a Caravan replays it and stays with it; one called after a
    /// Throne Room that played a Caravan replays the Throne Room, which plays a Village twice,
    /// and is discarded while the Throne Room stays for the Caravan (Q-0026).
    #[test]
    fn a_called_carriage_stays_exactly_while_the_card_it_replayed_stays() {
        let caravan = Choice::Card(id::CARAVAN);
        let (next, want, got) = stays_with(&[id::CARAVAN, id::COPPER], &[], &[id::ROYAL_CARRIAGE], &[caravan, RC]);
        assert_eq!(next, (1, N));
        assert_eq!((want, got), (Some([0, 1, 0, 1]), [0, 1, 0, 1]));
        let hand = [TR, id::CARAVAN, id::VILLAGE, id::COPPER];
        let choices = [Choice::Card(TR), caravan, Choice::Stop, Choice::Stop, RC, Choice::Card(id::VILLAGE)];
        let (_, want, got) = stays_with(&hand, &[], &[id::ROYAL_CARRIAGE], &choices);
        assert_eq!((want, got), (Some([0, 1, 1, 0]), [0, 1, 1, 0]));
    }

    /// A Carriage called after the turn's first Outpost replays it and stays with it, for the
    /// one extra turn (seaside.md, Q-0026).
    #[test]
    fn a_carriage_called_after_the_first_outpost_stays_with_it() {
        let outpost = Choice::Card(id::OUTPOST);
        let (next, want, got) = stays_with(&[id::OUTPOST, id::COPPER], &[], &[id::ROYAL_CARRIAGE], &[outpost, RC]);
        assert_eq!(next, (0, O));
        assert_eq!((want, got), (Some([1, 0, 0, 1]), [1, 0, 0, 1]));
    }

    /// The reduced game of the review of pull request 32, with the replayed Throne Room playing
    /// a Caravan: the engine keeps the Throne Room in play for it. The old record named the
    /// Vassal, so the oracle had the Throne Room leave. Now the call is unknown and the oracle
    /// predicts nothing (the run counts it in `calls_unseen` and stops comparing the game).
    /// When Vassal's first play offers a card too, the record names the Throne Room, and the
    /// documents keep it with the Caravan and let the Carriage go.
    #[test]
    fn a_throne_room_replayed_after_its_vassal_s_window_stays_for_its_caravan() {
        let hand = [TR, id::VASSAL, id::CARAVAN, id::COPPER, id::COPPER];
        let (tr, vassal, caravan) = (Choice::Card(TR), Choice::Card(id::VASSAL), Choice::Card(id::CARAVAN));
        let choices = [tr, vassal, RC, Choice::Stop, RC, caravan];
        let (_, want, got) = stays_with(&hand, &[id::COPPER, id::ROYAL_CARRIAGE], &[], &choices);
        assert_eq!((want, got), (None, [0, 1, 1, 0]));
        let choices = [tr, vassal, Choice::Stop, RC, Choice::Stop, RC, caravan];
        let (_, want, got) = stays_with(&hand, &[id::VILLAGE, id::ROYAL_CARRIAGE], &[], &choices);
        assert_eq!((want, got), (Some([0, 1, 1, 0]), [0, 1, 1, 0]));
    }

    /// The case of the second review of pull request 22 (natural game 17585): a Throne Room
    /// plays a Throne Room, which plays the turn's first Outpost and then a Caravan. The inner
    /// one stays once, for both; the outer one played no Duration card (seaside.md).
    #[test]
    fn an_inner_throne_room_on_the_first_outpost_and_a_caravan_stays_once() {
        let (next, want, got) =
            stays(&[TR, TR, id::OUTPOST, id::CARAVAN, id::COPPER], &[TR, TR, id::OUTPOST, id::CARAVAN]);
        assert_eq!(next, (0, O));
        assert_eq!((want, got), ([1, 1, 1], [1, 1, 1]));
    }

    /// The inner Throne Room plays a second Outpost, which does not stay, and a Caravan, which
    /// does: it stays once, for the Caravan.
    #[test]
    fn an_inner_throne_room_on_a_second_outpost_and_a_caravan_stays_for_the_caravan() {
        let hand = [id::VILLAGE, id::OUTPOST, TR, TR, id::OUTPOST, id::CARAVAN];
        let (next, want, got) = stays(&hand, &[id::VILLAGE, id::OUTPOST, TR, TR, id::OUTPOST, id::CARAVAN]);
        assert_eq!(next, (0, O));
        assert_eq!((want, got), ([1, 1, 1], [1, 1, 1]));
    }

    /// The inner Throne Room plays the first Outpost, then a second Outpost (it cannot choose the
    /// first again: it is in play). It stays once, for the first.
    #[test]
    fn an_inner_throne_room_on_two_outposts_stays_once() {
        let (next, want, got) =
            stays(&[TR, TR, id::OUTPOST, id::OUTPOST, id::COPPER], &[TR, TR, id::OUTPOST, id::OUTPOST]);
        assert_eq!(next, (0, O));
        assert_eq!((want, got), ([1, 0, 1], [1, 0, 1]));
    }

    /// Two inner Throne Rooms, each playing one Duration card: the outer one plays the first
    /// inner one, which plays Outpost and then the second inner one, which plays a Caravan and
    /// then a Village. Both inner ones stay; the outer one does not.
    #[test]
    fn two_inner_throne_rooms_each_on_one_duration_card_both_stay() {
        let hand = [TR, TR, TR, id::OUTPOST, id::CARAVAN, id::VILLAGE];
        let (next, want, got) = stays(&hand, &[TR, TR, id::OUTPOST, TR, id::CARAVAN, id::VILLAGE]);
        assert_eq!(next, (0, O));
        assert_eq!((want, got), ([1, 1, 2], [1, 1, 2]));
    }
}
