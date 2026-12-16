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

use super::{code, words, Played, Spec, N, O, P, T};
use crate::chance::Rng;
use crate::decision::{Asker, Choice};
use crate::ids::{id, Player};
use crate::selfcheck::{choose, Agent, Capped, KINGDOM_CARDS};
use crate::setup::Kingdom;
use crate::state::{PendingEffect, Rules, State};
use crate::turn::{Phase, When};
use crate::zones::Loc;

/// Turns after which a game is stopped and counted as capped.
const TURN_CAP: u16 = 1_000;

/// Cards one game may draw before `Capped` stops it: a step that never returns panics instead
/// of hanging the test.
const DRAW_CAP: u64 = 4_000_000;

/// Ten of `KINGDOM_CARDS`. Game `g` forces Outpost and Possession in turn, both, one or neither,
/// so that both extra-turn cards are in play often enough to count; the rest are drawn evenly.
fn kingdom(g: u64, rng: &mut Rng) -> Kingdom {
    let forced: &[&str] = match g % 4 {
        0 => &["Outpost", "Possession"],
        1 => &["Outpost"],
        2 => &["Possession"],
        _ => &[],
    };
    let mut names: Vec<&str> = KINGDOM_CARDS.iter().copied().filter(|n| !forced.contains(n)).collect();
    let n = 10 - forced.len();
    for i in 0..n {
        let j = i + rng.below((names.len() - i) as u32) as usize;
        names.swap(i, j);
    }
    names.truncate(n);
    names.extend(forced);
    Kingdom::from_names(&names, &[]).expect("the self-check's cards")
}

/// What the decisions of one turn show it played, for `Played`, and the Throne Rooms among them:
/// each with the times it has still to ask for a card and whether it played a Caravan.
#[derive(Default)]
struct Tracker {
    played: Played,
    thrones: Vec<(u8, bool)>,
    /// Throne Rooms that still ask, the latest last.
    asking: Vec<usize>,
    /// A Throne Room played a Throne Room. With `auto_single`, a forced answer of the inner one
    /// is not returned, and the Throne Rooms' targets can no longer be told apart.
    nested: bool,
}

impl Tracker {
    fn card(&mut self, c: crate::ids::CardId, times: u16, by: Option<usize>) {
        let p = &mut self.played;
        if c == id::OUTPOST {
            if p.outposts == 0 {
                p.outpost_by_throne = by.is_some();
            }
            p.outposts += times;
        } else if c == id::POSSESSION {
            p.possessions += times;
        } else if c == id::CARAVAN {
            p.caravans += 1;
            p.caravan_plays += times;
            if let Some(i) = by {
                self.thrones[i].1 = true;
            }
        } else if c == id::THRONE_ROOM {
            self.nested |= times > 1;
            self.thrones.push((times as u8, false));
            self.asking.push(self.thrones.len() - 1);
        }
    }

    /// The Throne Room whose ask this is: the latest one with asks left.
    fn asker(&mut self) -> Option<usize> {
        while let Some(&i) = self.asking.last() {
            if self.thrones[i].0 == 0 {
                self.asking.pop();
            } else {
                self.thrones[i].0 -= 1;
                return Some(i);
            }
        }
        None
    }

    /// The cards a choice plays: an Action from hand, a card Throne Room plays twice
    /// (Dominion2nd p.14), the card Vassal turned up.
    fn record(&mut self, asker: Asker, step: u8, c: Choice) {
        let throne = asker == Asker::Card(id::THRONE_ROOM) && step == 0;
        match c {
            Choice::Card(card) if asker == Asker::Turn(Phase::Action) && step == 0 => self.card(card, 1, None),
            Choice::Card(card) if throne => {
                let by = self.asker();
                self.card(card, 2, by);
            }
            Choice::Card(card) if asker == Asker::Card(id::VASSAL) && step == 1 => self.card(card, 1, None),
            _ if throne => {
                self.asker();
            }
            _ => {}
        }
    }

    fn finish(mut self) -> Played {
        self.played.thrones_on_caravans = self.thrones.iter().filter(|t| t.1).count() as u16;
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
    hands: u64,
    /// Hands shorter than drawn because deck and discard pile ran out.
    short_hands: u64,
    in_play: u64,
    /// Boundaries whose Throne Rooms were not compared: nested Throne Rooms under `auto_single`.
    thrones_unseen: u64,
    decisions: u64,
    possessed_decisions: u64,
    /// Failures by what failed, each with its count and first example.
    wrong: BTreeMap<&'static str, (u64, String)>,
    seconds: f64,
}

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
        self.in_play += o.in_play;
        self.thrones_unseen += o.thrones_unseen;
        self.decisions += o.decisions;
        self.possessed_decisions += o.possessed_decisions;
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
            "{name}: hands={} short_hands={} in_play={} thrones_unseen={} decisions={} possessed_decisions={}",
            self.hands, self.short_hands, self.in_play, self.thrones_unseen, self.decisions, self.possessed_decisions
        );
        for (what, (n, e)) in &self.wrong {
            println!("  {what} ({n}): {e}");
        }
    }
}

fn end_condition(s: &State) -> bool {
    s.slot_of(id::PROVINCE).is_some_and(|k| s.count(Loc::Supply, k) == 0) || s.empty_supply_piles() >= 3
}

/// Copies of `p`'s draws at the start of its next turn still waiting (Caravan).
fn start_draws_waiting(s: &State, p: Player) -> u16 {
    let waiting = |e: &&PendingEffect| e.player == p && e.when == When::StartOfTurn && e.frame.is_some();
    s.pending.entries().iter().filter(waiting).map(|e| e.count).sum()
}

/// One game: its seeds, the documents' state, and the turns so far in words for a counterexample.
struct Game {
    g: u64,
    agent: Agent,
    auto_single: bool,
    s: State,
    spec: Spec,
    path: Vec<String>,
}

impl Game {
    fn fail(&self, t: &mut Tally, what: &'static str, detail: String) {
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

    /// `x`'s hand and in play after the Clean-up of its turn that played `played`, seen at the
    /// next decision. `next` is the turn that follows, if any. `set_aside` counts the cards a
    /// possessed turn set aside: they come back after the Clean-up draw.
    fn after_cleanup(&self, t: &mut Tally, x: Player, played: &Played, next: Option<T>, set_aside: u16, exact: bool) {
        let s = &self.s;
        let own = next.is_some_and(|n| n.0 == x.0);
        let draws = if own { played.caravan_plays as i32 - start_draws_waiting(s, x) as i32 } else { 0 };
        let want = Spec::hand(played) as i32 + draws;
        let hand = s.size(Loc::Hand(x)) as i32;
        let (deck, discard) = (s.size(Loc::Deck(x)), s.size(Loc::Discard(x)));
        let ran_out = deck == 0 && discard <= set_aside;
        t.hands += 1;
        t.short_hands += u64::from(hand < want && ran_out);
        if !(hand == want || hand < want && ran_out) {
            self.fail(
                t,
                "the hand",
                format!(
                    "P{}'s hand is {hand} cards with {deck} in its deck and {discard} in its discard pile, where the documents draw {want}",
                    x.0
                ),
            );
        }
        let Some(next) = next else { return };
        t.in_play += 1;
        let want = Spec::in_play_after(x.0, next, played);
        let n = |c| s.slot_of(c).map_or(0, |k| u16::from(s.count(Loc::InPlay(x), k)));
        let got = [n(id::OUTPOST), n(id::CARAVAN), n(id::THRONE_ROOM)];
        let total = s.size(Loc::InPlay(x));
        let others = total != got.iter().sum::<u16>();
        t.thrones_unseen += u64::from(!exact);
        if got[..2] != want[..2] || others || exact && got[2] != want[2] {
            self.fail(
                t,
                "what stays in play",
                format!(
                    "before {} P{} has in play Outpost, Caravan, Throne Room {got:?} of {total} cards, the documents {want:?}{}",
                    words(next),
                    x.0,
                    if exact { "" } else { " (Throne Rooms not compared)" }
                ),
            );
        }
    }
}

fn seeds(g: u64, agent: Agent) -> (u64, u64) {
    let mut r = Rng::new(0x7475_726e ^ g.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (agent as u64) << 60);
    (r.next_u64(), r.next_u64())
}

fn play(g: u64, agent: Agent, t: &mut Tally) {
    let (cs, ag) = seeds(g, agent);
    let mut chance = Capped::new(cs, DRAW_CAP);
    let mut pick = Rng::new(ag);
    let auto_single = g % 2 == 0;
    let s = kingdom(g, &mut pick).start(Rules { auto_single }, &mut chance).expect("setup");
    let spec = Spec { now: (0, N), prev_mine: false, waiting: Vec::new(), last_normal: 0 };
    let mut game = Game { g, agent, auto_single, s, spec, path: Vec::new() };
    let mut tracker = Tracker::default();
    let mut set_aside = 0;
    t.games += 1;
    while let Some(d) = game.s.decision() {
        if game.s.turn.number > TURN_CAP {
            t.capped += 1;
            return;
        }
        t.decisions += 1;
        t.possessed_decisions += u64::from(game.spec.now.1 == P);
        let want = Spec::actor(game.spec.now, d.subject.0);
        if d.actor.0 != want {
            let detail = format!(
                "{:?} for P{} was answered by P{} in {}",
                d.kind.asker,
                d.subject.0,
                d.actor.0,
                words(game.spec.now)
            );
            game.fail(t, "who answers", detail);
            return;
        }
        let c = choose(agent, d, &game.s.legal(), &mut pick);
        tracker.record(d.kind.asker, d.kind.step, c);
        let x = Player(game.spec.now.0);
        set_aside = set_aside.max(game.s.size(Loc::PossessedTrash(x)));
        let number = game.s.turn.number;
        game.s.step(c, &mut chance).expect("a legal choice");
        let started = game.s.turn.number - number;
        if started == 0 && game.s.result.is_none() {
            continue;
        }
        t.boundaries += 1;
        let exact = !(auto_single && tracker.nested);
        let played = std::mem::take(&mut tracker).finish();
        game.spec.reserve(&played);
        game.path.push(format!("{} (turn {number}) {played}", words(game.spec.now)));
        if !boundary(&mut game, t, x, &played, started, set_aside, exact) {
            return;
        }
        set_aside = 0;
    }
}

/// The checks at the end of `x`'s turn that played `played`, after which `started` turns began.
/// False when the game is over or a check failed, so the game stops.
fn boundary(
    game: &mut Game,
    t: &mut Tally,
    x: Player,
    played: &Played,
    started: u16,
    set_aside: u16,
    exact: bool,
) -> bool {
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
        game.after_cleanup(t, x, played, None, set_aside, exact);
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
    let mut queue: Vec<T> = game.s.extra.queue.as_slice().iter().map(|e| (e.player.0, code(e.kind))).collect();
    queue.sort();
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
    let Some(way) = to_engine.iter().find(|w| w.last().is_some_and(|l| l.1 == queue)) else {
        let named: Vec<String> =
            ways.iter().map(|w| w.iter().map(|(n, _)| words(*n)).collect::<Vec<_>>().join(" then ")).collect();
        if to_engine.is_empty() {
            game.fail(
                t,
                "the next turn",
                format!("the engine took {} where the documents name {}", words(engine), named.join(" or ")),
            );
        } else {
            let want: Vec<&Vec<T>> = to_engine.iter().filter_map(|w| w.last().map(|l| &l.1)).collect();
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
    for (n, rest) in way {
        t.outpost_turns += u64::from(n.1 == O);
        t.possessed_turns += u64::from(n.1 == P);
        game.spec = game.spec.then(n, rest);
    }
    if started == 1 {
        game.after_cleanup(t, x, played, Some(engine), set_aside, exact);
    }
    true
}

fn run(agent: Agent, games: u64) -> Tally {
    let start = Instant::now();
    let mut t = Tally::default();
    for g in 0..games {
        play(g, agent, &mut t);
    }
    t.seconds = start.elapsed().as_secs_f64();
    t
}

/// Plays `games` games per agent, prints every count, and fails on any difference from the
/// documents or on a kind of boundary the games never reached. Hands cut short by an empty deck
/// and discard pile are required only with `short_hands`: a small run seldom has one.
fn verify(name: &str, games: u64, short_hands: bool) {
    let mut all = Tally::default();
    for agent in [Agent::Uniform, Agent::Greedy] {
        let t = run(agent, games);
        t.print(&format!("{name} agent={agent:?}"));
        all.absorb(t);
    }
    all.print(&format!("{name} both agents"));
    let reached = [
        ("games", all.games),
        ("boundaries", all.boundaries),
        ("outpost_turns", all.outpost_turns),
        ("possessed_turns", all.possessed_turns),
        ("lapsed", all.lapsed),
        ("ends_with_turns_waiting", all.ends_with_turns_waiting),
        ("ties", all.ties),
        ("possessed_decisions", all.possessed_decisions),
        ("short_hands", if short_hands { all.short_hands } else { 1 }),
    ];
    for (what, n) in reached {
        assert!(n > 0, "{name}: no {what} in these games, so the check says nothing about them");
    }
    assert_eq!(all.wrong(), 0, "{name}: differences from the documents, printed above");
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
