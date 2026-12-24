//! Which decisions of real games look the same in an encoded row and are not the same.
//!
//! `decisions GAMES NODES SEED [POOL]`: random games over the cards of a pool of the self-check (0,
//! all the accepted ones, when left out). Each game has the next card of the pool in its kingdom and
//! buys it more often. From some of its decisions a small tree of continuations is searched, every
//! step of a tree with the same chance, so that different ways to one row meet. Two decisions of
//! one game or tree with equal rows (the legal choices are part of the row) and unequal
//! observations are a pair the deciding player can tell apart and a reader of the row cannot.
//! Prints, by what asks and by what differs, how many pairs were met and one of them
//! (docs/design/decisions.md). `row` compares whole rows, `net` leaves out the fields that
//! `python/src/dominion/selfplay/tokens.py` does not read (its `FACTS` are read by a network that
//! is told to: `net.NetConfig.facts`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};

use dominion_engine::encode::{encode, Kinds, FIELDS, LEN};
use dominion_engine::selfcheck::{choose, pool, random_kingdom_with, seeds, Agent};
use dominion_engine::{Asker, CardId, Choice, Decision, Phase, Rng, Rules, State};

/// The fields `tokens.py` reads, beside the legal choices.
const NET_READS: [&str; 31] = [
    "viewer",
    "asker_kind",
    "asker",
    "step",
    "legal",
    "phase",
    "turn_player",
    "turn_number",
    "discard_top",
    "debt",
    "landscapes",
    "kinds",
    "size",
    "card",
    "known",
    "unknown",
    "deck_position",
    "turn_actions",
    "turn_buys",
    "turn_coins",
    "turn_potions",
    "turn_bought",
    "turn_played",
    "legal_len",
    "picked",
    "answered",
    "plays_owed",
    "owed_at",
    "hand_shown",
    "discard_shown",
    "deck_shown",
];
const LEAVES: usize = 6000;

#[derive(Default)]
struct Found {
    pairs: u64,
    example: String,
}

type Report = BTreeMap<(&'static str, String, String), Found>;

fn asker(d: Decision) -> String {
    match d.kind.asker {
        Asker::Card(c) => format!("{}/{}", c.name(), d.kind.step),
        Asker::Turn(p) => format!("{p:?} phase/{}", d.kind.step),
    }
}

/// Each leaf of a pretty debug print as its path without indices, and its value.
fn leaves(text: &str) -> Vec<(String, String)> {
    let mut path: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let depth = (line.len() - line.trim_start().len()) / 4;
        let item = line.trim().trim_end_matches(',');
        path.truncate(depth);
        if item.ends_with(['{', '(', '[']) {
            path.push(item.trim_end_matches(['{', '(', '[', ' ']).to_string());
        } else if !item.starts_with(['}', ')', ']']) {
            let (name, value) = item.split_once(": ").unwrap_or(("", item));
            out.push((format!("{}.{name}", path.join(".")), value.to_string()));
        }
    }
    out
}

/// What of two observations differs, as the state's part, then the paused steps or the field.
fn differs(a: &str, b: &str) -> (String, String) {
    let (a, b) = (leaves(a), leaves(b));
    let mut parts = BTreeSet::new();
    let mut shown = Vec::new();
    let short = |p: &str| {
        let p = p.replace("Observation.masked: State.", "").replace("Some.", "");
        p.split('.').filter(|s| !s.is_empty()).map(|s| s.trim()).collect::<Vec<_>>().join(".")
    };
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i), b.get(i));
        if x == y {
            continue;
        }
        let p = short(x.or(y).map_or("", |l| &l.0));
        let head: Vec<&str> = p.split('.').take(5).collect();
        if a.len() != b.len() && parts.len() > 3 {
            break;
        }
        parts.insert(head.join("."));
        if shown.len() < 6 {
            let v = |l: Option<&(String, String)>| l.map_or("-".to_string(), |l| l.1.clone());
            shown.push(format!("{p}: {} | {}", v(x), v(y)));
        }
    }
    (parts.into_iter().collect::<Vec<_>>().join(" + "), shown.join("; "))
}

struct Seen {
    full: HashMap<u64, Vec<usize>>,
    net: HashMap<u64, Vec<usize>>,
    states: Vec<State>,
    kinds: Kinds,
}

impl Seen {
    /// Compares the decision of `s` with those met before whose rows are equal.
    fn add(&mut self, s: &State, d: Decision, report: &mut Report) -> bool {
        let obs = s.observe(d.actor);
        let mut row = vec![0i16; LEN];
        if encode(&obs, &self.kinds, &mut row).is_err() {
            return false;
        }
        let key = |net: bool| {
            let mut h = DefaultHasher::new();
            for f in FIELDS.iter().filter(|f| !net || NET_READS.contains(&f.name)) {
                row[f.offset..f.offset + f.len].hash(&mut h);
            }
            h.finish()
        };
        let (full, net) = (key(false), key(true));
        let mut new = true;
        for (view, map, k) in [("row", &mut self.full, full), ("net", &mut self.net, net)] {
            let same = map.entry(k).or_default();
            let mut known = false;
            for &i in same.iter() {
                let other = self.states[i].observe(d.actor);
                if other == obs {
                    known = true;
                    break;
                }
                let (what, example) = differs(&format!("{other:#?}"), &format!("{obs:#?}"));
                let e = report.entry((view, asker(d), what)).or_default();
                e.pairs += 1;
                if e.example.is_empty() {
                    e.example = example;
                }
            }
            if !known && same.len() < 4 {
                same.push(self.states.len());
            }
            new &= !known;
        }
        self.states.push(*s);
        new
    }
}

fn game(
    cards: &[&'static str],
    nodes: usize,
    seed: u64,
    g: u64,
    report: &mut Report,
    asked: &mut BTreeMap<String, u64>,
) {
    let (a, b) = seeds(seed, g);
    let (mut rng, mut pick) = (Rng::new(a), Rng::new(b));
    let name = cards[g as usize % cards.len()];
    let kingdom = random_kingdom_with(&mut rng, cards, name);
    let kingdom = kingdom.with_landscape(name).unwrap_or(kingdom);
    let wanted = CardId::by_name(name).map(Choice::Card);
    let Ok(mut s) = kingdom.start(Rules::default(), &mut rng) else { return };
    let viewer = s.decision().expect("a game starts at a decision").actor;
    let mut seen =
        Seen { full: HashMap::new(), net: HashMap::new(), states: Vec::new(), kinds: Kinds::of(&s.observe(viewer)) };
    let agent = if g % 2 == 0 { Agent::Greedy } else { Agent::Uniform };
    while let Some(d) = s.decision() {
        *asked.entry(asker(d)).or_default() += 1;
        if seen.states.len() > LEAVES {
            break;
        }
        let asks_card = matches!(d.kind.asker, Asker::Card(_)) || d.kind.step > 0;
        let turns = dominion_engine::selfcheck::turn_number(&s);
        if turns > 60 {
            break;
        }
        if (asks_card && pick.below(3) == 0) || pick.below(12) == 0 {
            let mut open = std::collections::VecDeque::from([s]);
            let mut n = 0;
            while let Some(t) = open.pop_front() {
                let Some(d) = t.decision() else { continue };
                n += 1;
                if !seen.add(&t, d, report) || n + open.len() > nodes {
                    continue;
                }
                for &c in t.legal().as_slice() {
                    let mut next = t;
                    next.step(c, &mut Rng::new(a ^ 0x55)).expect("a legal choice");
                    open.push_back(next);
                }
            }
        }
        let legal = s.legal();
        let buys = d.kind.asker == Asker::Turn(Phase::Buy);
        let c = match wanted {
            Some(c) if buys && legal.contains(c) && pick.below(2) == 0 => c,
            _ => choose(agent, d, &legal, &mut pick),
        };
        s.step(c, &mut rng).expect("a legal choice");
    }
}

fn main() {
    let arg: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, default: u64| arg.get(i).map_or(default, |x| x.parse().expect("a number"));
    let (games, nodes, seed) = (number(0, 200), number(1, 150) as usize, number(2, 1));
    let all = pool(number(3, 0) as usize).expect("a pool of the self-check");
    let threads = std::env::var("CHECK_THREADS").ok().and_then(|n| n.parse().ok()).unwrap_or(1u64);
    let parts: Vec<(Report, BTreeMap<String, u64>)> = std::thread::scope(|scope| {
        let work: Vec<_> = (0..threads)
            .map(|t| {
                scope.spawn(move || {
                    let (mut r, mut asked) = (Report::new(), BTreeMap::new());
                    for g in (t..games).step_by(threads as usize) {
                        game(all, nodes, seed, g, &mut r, &mut asked);
                    }
                    (r, asked)
                })
            })
            .collect();
        work.into_iter().map(|w| w.join().expect("a thread")).collect()
    });
    let (mut report, mut asked) = (Report::new(), BTreeMap::<String, u64>::new());
    for (r, a) in parts {
        for (k, f) in r {
            let e = report.entry(k).or_default();
            e.pairs += f.pairs;
            if e.example.is_empty() {
                e.example = f.example;
            }
        }
        for (k, n) in a {
            *asked.entry(k).or_default() += n;
        }
    }
    for (k, n) in &asked {
        println!("asked\t{k}\t{n}");
    }
    for ((view, asker, what), f) in &report {
        println!("{view}\t{asker}\t{}\t{what}\t{}", f.pairs, f.example);
    }
}
