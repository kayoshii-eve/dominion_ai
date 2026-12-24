//! Way B's tree (`docs/design/selfplay-base.md`, section 5): IS-MCTS over what the deciding player
//! sees, the hidden cards dealt again for every simulation, many roots walked together.
//!
//! A call of `Search::walk` gives each root the network's answer to its last leaf and walks it to
//! its next one. A walk goes through known nodes and ends at the first decision that has none, at
//! the end of the game or at the depth bound, so a root has at most one node a simulation and one
//! for itself. A root keeps an `Observation` and no `State`: the game it was made from cannot
//! reach the answer except through what its deciding player knows.
//!
//! A node is one decision as its deciding player sees it: the encoded row, and how often this walk
//! met the same row before. The second part keeps two decisions of one walk apart when the encoding
//! leaves out what tells them apart, as version 7 does for some expansion cards.
//!
//! The row lists the legal actions, so all deals that meet in a node offer the same ones. An
//! action's availability, which IS-MCTS counts where they differ (Cowling, Powley and Whitehouse
//! 2012), is therefore the node's number of visits, and PUCT uses that.
//!
//! What this search does not give: the statistics of an opponent's node come from deals that all
//! hold the root player's true hand, so the opponent's average answer there is the best one against
//! that hand, though no single choice reads it.

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;
use std::time::Instant;

use dominion_engine::encode::{self, EncodeError, Kinds, DECK};
use dominion_engine::{
    cut_result, outcome, Chance, Choice, DrawEvent, DrawKind, DrawPick, FateDeck, Observation, Player, Position, Rng,
    State, Zone,
};
use numpy::{PyArray1, PyReadonlyArray1, PyReadonlyArray2, PyReadwriteArray2};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;

use crate::Game;

#[cfg(test)]
mod tests;

/// Roots a thread takes at a time.
const GRAIN: usize = 4;

#[derive(Clone, Copy, Debug)]
struct Config {
    simulations: u32,
    /// The weight of the prior in PUCT.
    explore: f64,
    /// The other player's nodes choose by priors and visits alone.
    blind: bool,
    /// The n-th walk through a root action has the deal of the n-th through every other.
    paired: bool,
    /// The share of Dirichlet noise in the root's prior; 0 outside training.
    noise_share: f64,
    /// The Dirichlet parameters' sum over the root's legal actions.
    noise_total: f64,
    /// The decisions one walk may pass before it takes the network's value where it stands.
    depth: u32,
    threads: usize,
}

struct Edge {
    action: u16,
    visits: u32,
    prior: f32,
    /// The sum of the values of the walks through here, for the node's player.
    total: f64,
}

struct Node {
    actor: Player,
    edges: std::ops::Range<usize>,
    /// Walks that came here, the one that made the node included.
    visits: u32,
    /// The sum of their values for `actor`, the network's own included.
    total: f64,
    /// The network's value for `actor`.
    value: f32,
    /// The last simulation that came here.
    walk: u32,
}

/// What the walks of one search met, summed over its roots.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Counts {
    simulations: u64,
    /// Actions chosen, over all walks: divided by `simulations`, the mean depth.
    chosen: u64,
    nodes: u64,
    /// Walks stopped at the depth bound.
    stopped: u64,
    deal_ns: u64,
    step_ns: u64,
    row_ns: u64,
}

/// How far the walks of one root went.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Reach {
    depth: u32,
    /// Turns after the root's.
    turns: u16,
    /// The root's player shuffled.
    shuffled: bool,
    /// The game ended, by its rules or at the turn limit.
    ended: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Fault {
    Encode(EncodeError),
    Illegal { action: u16 },
    Answer { leaf: usize },
    Shape { what: &'static str, expected: usize, got: usize },
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Encode(e) => write!(f, "a position of the search: {e}"),
            Fault::Illegal { action } => write!(f, "a node offers action {action}, which its position does not"),
            Fault::Answer { leaf } => write!(
                f,
                "leaf {leaf}: the priors must be finite and not below 0, one a legal action, and the value in -1..1"
            ),
            Fault::Shape { what, expected, got } => write!(f, "{what}: {got} entries where {expected} are needed"),
        }
    }
}

/// The stream of simulation `n` of root `id`; `n` is 0 for the root's noise.
fn stream(seed: u64, id: u64, n: u32) -> Rng {
    let mix = |x: u64| Rng::new(x).next_u64();
    Rng::new(mix(mix(mix(seed) ^ id) ^ u64::from(n)))
}

/// A walk's chance source. It notices a shuffle of `me`: the set the deck draws from never grows
/// otherwise.
struct Dice {
    rng: Rng,
    me: Player,
    left: u16,
    shuffled: bool,
}

impl Chance for Dice {
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
        if ev.player() == self.me && ev.kind() == DrawKind::Deck {
            self.shuffled |= ev.total() > self.left;
            self.left = ev.total() - 1;
        }
        self.rng.card(ev)
    }

    fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8 {
        self.rng.fate(deck, remaining)
    }
}

/// 128 bits of `row`, which holds `decks` cards in the two decks. The row's constant tail past each
/// deck is left out; the deck sizes are in the row. Two different rows of one tree share a value
/// with a chance of about 2^-128.
fn fingerprint(row: &[i16], positions: usize, decks: [usize; 2]) -> u128 {
    const K: [u64; 4] = [0xa076_1d64_78bd_642f, 0xe703_7ed1_a0b4_28db, 0x8ebc_6af0_9c88_c6e3, 0x5899_65cc_7537_4cc3];
    let fold = |a: u64, b: u64| {
        let m = u128::from(a) * u128::from(b);
        (m as u64) ^ (m >> 64) as u64
    };
    let word = |c: &[i16]| c.iter().rev().fold(0, |w, &x| w << 16 | u64::from(x as u16));
    let mut h = [K[0], K[1]];
    let second = positions + DECK;
    let parts = [0..positions, positions..positions + decks[0], second..second + decks[1], second + DECK..row.len()];
    for part in parts {
        for c in row[part].chunks(8) {
            let (a, b) = c.split_at(c.len().min(4));
            let (a, b) = (word(a), word(b));
            h = [fold(a ^ K[2], b ^ h[0]) ^ h[0].rotate_left(23), fold(b ^ K[3], a ^ h[1]) ^ h[1].rotate_left(29)];
        }
    }
    u128::from(h[0]) << 64 | u128::from(h[1])
}

/// A gamma variate of shape `a` and scale 1 (Marsaglia and Tsang 2000).
fn gamma(rng: &mut Rng, a: f64) -> f64 {
    // In (0, 1]: its logarithm is finite.
    let unit = |rng: &mut Rng| ((rng.next_u64() >> 11) + 1) as f64 / (1u64 << 53) as f64;
    if a < 1.0 {
        let u = unit(rng);
        return gamma(rng, a + 1.0) * u.powf(1.0 / a);
    }
    let d = a - 1.0 / 3.0;
    let c = 1.0 / (9.0 * d).sqrt();
    loop {
        let x = (-2.0 * unit(rng).ln()).sqrt() * (std::f64::consts::TAU * unit(rng)).cos();
        let v = (1.0 + c * x).powi(3);
        if v > 0.0 && unit(rng).ln() < 0.5 * x * x + d - d * v + d * v.ln() {
            return d * v;
        }
    }
}

/// Where a walk ended.
enum End {
    /// At a decision without a node, whose row is written: the network answers it.
    Leaf,
    /// With a value for a player.
    Value(f64, Player),
}

struct Root {
    /// What the deciding player knows; every simulation deals its game from it.
    seen: Observation,
    kinds: Kinds,
    limit: u16,
    id: u64,
    /// The cards of the player's own deck whose place it does not know.
    unseen: u16,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    at: HashMap<(u128, u32), usize>,
    /// The actions of the walk in progress, as indices into `edges`, with their nodes.
    path: Vec<(usize, usize)>,
    /// Simulations finished.
    done: u32,
    /// The place of this root's row among the last leaves.
    leaf: Option<usize>,
    counts: Counts,
    reach: Reach,
    /// The real game, searched without dealing: the leak the tests must notice.
    #[cfg(test)]
    leak: Option<State>,
}

impl Root {
    fn new(state: &State, kinds: &Kinds, limit: u16, id: u64) -> Root {
        let me = state.decision().expect("a root is at a decision").actor;
        let seen = state.observe(me);
        let deck = seen.size(Zone::Deck(me));
        let known = (0..deck).filter(|&i| matches!(seen.deck_position(me, i), Some(Position::Known(_)))).count();
        Root {
            seen,
            kinds: *kinds,
            limit,
            id,
            unseen: deck - known as u16,
            nodes: Vec::new(),
            edges: Vec::new(),
            at: HashMap::new(),
            path: Vec::new(),
            done: 0,
            leaf: None,
            counts: Counts::default(),
            reach: Reach::default(),
            #[cfg(test)]
            leak: None,
        }
    }

    /// The same root as `new` makes, in the memory of this one.
    fn renew(&mut self, state: &State, kinds: &Kinds, limit: u16, id: u64) {
        let old = std::mem::replace(self, Root::new(state, kinds, limit, id));
        (self.nodes, self.edges, self.at, self.path) = (old.nodes, old.edges, old.at, old.path);
        self.nodes.clear();
        self.edges.clear();
        self.at.clear();
        self.path.clear();
    }

    /// Takes the network's answer to the last leaf, then walks until the next one, whose row and
    /// mask it writes. False when the simulations are done.
    fn walk(
        &mut self,
        c: &Config,
        seed: u64,
        answers: &Answers,
        obs: &mut [i16],
        mask: &mut [bool],
    ) -> Result<bool, Fault> {
        if let Some(leaf) = self.leaf.take() {
            self.open(c, seed, answers, leaf)?;
        } else if self.nodes.is_empty() {
            let legal = self.seen.legal().expect("the root's player decides");
            if legal.len() == 1 {
                self.add(self.seen.viewer(), legal.as_slice());
                self.edges[0].visits = c.simulations;
                self.done = c.simulations;
                return Ok(false);
            }
            let key = write(&self.seen, &self.kinds, obs)?;
            self.at.insert((key, 0), 0);
            self.add(self.seen.viewer(), legal.as_slice());
            self.offer(mask);
            return Ok(true);
        }
        while self.done < c.simulations {
            match self.simulate(c, seed, obs)? {
                End::Leaf => {
                    self.offer(mask);
                    return Ok(true);
                }
                End::Value(value, player) => self.back_up(value, player),
            }
        }
        Ok(false)
    }

    /// Adds a node without priors.
    fn add(&mut self, actor: Player, legal: &[Choice]) {
        let first = self.edges.len();
        self.edges.extend(legal.iter().map(|c| Edge { action: c.index(), visits: 0, prior: 0.0, total: 0.0 }));
        self.edges[first..].sort_unstable_by_key(|e| e.action);
        let edges = first..self.edges.len();
        self.nodes.push(Node { actor, edges, visits: 0, total: 0.0, value: 0.0, walk: self.done + 1 });
        self.counts.nodes += 1;
    }

    /// Writes the last node's actions as the mask of the leaf.
    fn offer(&self, mask: &mut [bool]) {
        mask.fill(false);
        for e in &self.edges[self.nodes.last().expect("a leaf is a node").edges.clone()] {
            mask[usize::from(e.action)] = true;
        }
    }

    /// Gives the last node the network's answer and passes its value up the walk that found it.
    fn open(&mut self, c: &Config, seed: u64, answers: &Answers, leaf: usize) -> Result<(), Fault> {
        let node = self.nodes.last_mut().expect("a leaf is a node");
        let edges = &mut self.edges[node.edges.clone()];
        let row = &answers.policy[leaf * answers.width..][..answers.width];
        let value = answers.value[leaf];
        let priors = row.get(..edges.len()).filter(|p| p.iter().all(|x| x.is_finite() && *x >= 0.0));
        let (Some(priors), true) = (priors, (-1.0..=1.0).contains(&value)) else {
            return Err(Fault::Answer { leaf });
        };
        for (e, &p) in edges.iter_mut().zip(priors) {
            e.prior = p;
        }
        (node.value, node.visits, node.total) = (value, 1, f64::from(value));
        let actor = node.actor;
        if self.path.is_empty() {
            self.stir(c, seed);
        } else {
            self.back_up(f64::from(value), actor);
        }
        Ok(())
    }

    /// Mixes the noise into the root's priors.
    fn stir(&mut self, c: &Config, seed: u64) {
        if c.noise_share == 0.0 {
            return;
        }
        let edges = &mut self.edges[self.nodes[0].edges.clone()];
        let mut rng = stream(seed, self.id, 0);
        let each = c.noise_total / edges.len() as f64;
        let noise: Vec<f64> = edges.iter().map(|_| gamma(&mut rng, each)).collect();
        let sum: f64 = noise.iter().sum();
        if sum > 0.0 {
            for (e, x) in edges.iter_mut().zip(noise) {
                e.prior = ((1.0 - c.noise_share) * f64::from(e.prior) + c.noise_share * x / sum) as f32;
            }
        }
    }

    /// Ends a simulation: every node of its path gets the value as its own player sees it.
    fn back_up(&mut self, value: f64, player: Player) {
        for &(node, edge) in &self.path {
            let (node, edge) = (&mut self.nodes[node], &mut self.edges[edge]);
            let value = if node.actor == player { value } else { -value };
            node.visits += 1;
            node.total += value;
            edge.visits += 1;
            edge.total += value;
        }
        self.counts.simulations += 1;
        self.counts.chosen += self.path.len() as u64;
        self.reach.depth = self.reach.depth.max(self.path.len() as u32);
        self.done += 1;
    }

    /// PUCT at node `at`: the value of the action, or of the node while the action is untried, and
    /// `explore * prior * sqrt(visits of the node) / (1 + visits of the action)`. The first of equals.
    fn choose(&mut self, at: usize, c: &Config) -> u16 {
        let node = &mut self.nodes[at];
        let (explore, blind) = (c.explore, c.blind && node.actor != self.seen.viewer());
        node.walk = self.done + 1;
        let mean = node.total / f64::from(node.visits);
        let scale = explore * f64::from(node.visits).sqrt();
        let mut best = (f64::NEG_INFINITY, node.edges.start);
        for i in node.edges.clone() {
            let e = &self.edges[i];
            let value = if blind { 0.0 } else if e.visits > 0 { e.total / f64::from(e.visits) } else { mean };
            let score = value + scale * f64::from(e.prior) / f64::from(1 + e.visits);
            if score > best.0 {
                best = (score, i);
            }
        }
        self.path.push((at, best.1));
        self.edges[best.1].action
    }

    fn deal(&self, rng: &mut Rng) -> State {
        #[cfg(test)]
        if let Some(real) = self.leak {
            return real;
        }
        self.seen.determinize(rng)
    }

    /// One walk from a fresh deal at the root. A decision with one legal action is passed without a
    /// node.
    fn simulate(&mut self, c: &Config, seed: u64, obs: &mut [i16]) -> Result<End, Fault> {
        let mut clock = Instant::now();
        let mut lap = |ns: &mut u64| {
            let now = Instant::now();
            *ns += (now - clock).as_nanos() as u64;
            clock = now;
        };
        let walk = self.done + 1;
        self.path.clear();
        let mut action = self.choose(0, c);
        let number = if c.paired { self.edges[self.path[0].1].visits + 1 } else { walk };
        let mut rng = stream(seed, self.id, number);
        let mut state = self.deal(&mut rng);
        let mut dice = Dice { rng, me: self.seen.viewer(), left: self.unseen, shuffled: false };
        lap(&mut self.counts.deal_ns);
        let mut passed = 1;
        loop {
            let choice = Choice::from_index(action).expect("an edge's action came from a choice");
            state.step(choice, &mut dice).map_err(|_| Fault::Illegal { action })?;
            lap(&mut self.counts.step_ns);
            self.reach.shuffled |= dice.shuffled;
            let root_turn = self.seen.turn_number();
            let Some(d) = state.decision() else {
                let r = state.status().over().expect("a game without a decision is over");
                self.reach.turns = self.reach.turns.max(r.turns.saturating_sub(root_turn));
                self.reach.ended = true;
                return Ok(End::Value(f64::from(outcome(&r)[0]), Player::P0));
            };
            let view = state.observe(d.actor);
            self.reach.turns = self.reach.turns.max(view.turn_number() - root_turn);
            if view.turn_number() > self.limit {
                self.reach.ended = true;
                return Ok(End::Value(f64::from(outcome(&cut_result(&state))[0]), Player::P0));
            }
            let legal = view.legal().expect("the deciding player's observation lists its legal choices");
            let deep = passed >= c.depth;
            passed += 1;
            if let ([only], false) = (legal.as_slice(), deep) {
                action = only.index();
                lap(&mut self.counts.row_ns);
                continue;
            }
            let key = write(&view, &self.kinds, obs)?;
            lap(&mut self.counts.row_ns);
            let mut before = 0;
            let found = loop {
                match self.at.get(&(key, before)) {
                    Some(&i) if self.nodes[i].walk == walk => before += 1,
                    other => break other.copied(),
                }
            };
            debug_assert!(
                found.is_none_or(|i| {
                    let offered = &self.edges[self.nodes[i].edges.clone()];
                    offered.len() == legal.len()
                        && offered.iter().all(|e| legal.as_slice().iter().any(|c| c.index() == e.action))
                }),
                "two deals of one node offer different actions"
            );
            self.counts.stopped += u64::from(deep && (found.is_some() || legal.len() == 1));
            match found {
                None => {
                    self.at.insert((key, before), self.nodes.len());
                    self.add(d.actor, legal.as_slice());
                    return Ok(End::Leaf);
                }
                Some(i) if deep => return Ok(End::Value(f64::from(self.nodes[i].value), d.actor)),
                Some(i) => action = self.choose(i, c),
            }
        }
    }

    /// Visits by the root's legal actions, ascending, and the mean value of the walks for its
    /// player; NaN for a root with one legal action, where nothing was asked.
    fn result(&self) -> (Vec<i32>, f64) {
        let Some(node) = self.nodes.first() else { return (Vec::new(), f64::NAN) };
        let edges = &self.edges[node.edges.clone()];
        let total: f64 = edges.iter().map(|e| e.total).sum();
        let value = if edges.len() == 1 { f64::NAN } else { total / f64::from(self.done) };
        (edges.iter().map(|e| e.visits as i32).collect(), value)
    }
}

/// Writes the row of `view` and returns its fingerprint.
fn write(view: &Observation, kinds: &Kinds, obs: &mut [i16]) -> Result<u128, Fault> {
    encode::encode(view, kinds, obs).map_err(Fault::Encode)?;
    let decks = [Player::P0, Player::P1].map(|p| usize::from(view.size(Zone::Deck(p))));
    let positions = encode::FIELDS.iter().find(|f| f.name == "deck_position").expect("a field of the row").offset;
    Ok(fingerprint(obs, positions, decks))
}

/// The network's answers to the last leaves: `width` priors a leaf, for its legal actions in
/// ascending order, and its value.
struct Answers<'a> {
    policy: &'a [f32],
    width: usize,
    value: &'a [f32],
}

struct Search {
    config: Config,
    seed: u64,
    /// The roots of this search, then unused ones whose memory the next search takes.
    roots: Vec<Root>,
    live: usize,
    leaves: usize,
}

impl Search {
    fn new(config: Config) -> Search {
        Search { config, seed: 0, roots: Vec::new(), live: 0, leaves: 0 }
    }

    /// Begins a search from the decisions of `games`, each with the number its random stream has.
    fn start<'a>(&mut self, games: impl Iterator<Item = (&'a State, &'a Kinds, u16, u64)>, seed: u64) {
        (self.seed, self.live, self.leaves) = (seed, 0, 0);
        for (state, kinds, limit, id) in games {
            match self.roots.get_mut(self.live) {
                Some(root) => root.renew(state, kinds, limit, id),
                None => self.roots.push(Root::new(state, kinds, limit, id)),
            }
            self.live += 1;
        }
    }

    /// Walks every root to its next leaf and returns how many there are; their rows and masks are
    /// the first of `obs` and `mask`, in the order of the roots. 0 when the search is done. The
    /// first call has no answers. An error ends the search.
    fn walk(&mut self, answers: &Answers, obs: &mut [i16], mask: &mut [bool]) -> Result<usize, Fault> {
        let shape = [
            ("value", answers.value.len(), self.leaves),
            ("policy", answers.policy.len(), self.leaves * answers.width),
            ("obs", obs.len(), self.live * encode::LEN),
            ("mask", mask.len(), self.live * Choice::SPACE),
        ];
        if let Some((what, got, expected)) = shape.into_iter().find(|&(_, got, expected)| got != expected) {
            return Err(Fault::Shape { what, expected, got });
        }
        let (config, seed) = (&self.config, self.seed);
        let roots = &mut self.roots[..self.live];
        let threads = config.threads.min(roots.len().div_ceil(GRAIN)).max(1);
        let mut asks = vec![Ok(false); roots.len()];
        let jobs = Mutex::new(
            roots
                .chunks_mut(GRAIN)
                .zip(asks.chunks_mut(GRAIN))
                .zip(obs.chunks_mut(GRAIN * encode::LEN))
                .zip(mask.chunks_mut(GRAIN * Choice::SPACE)),
        );
        let work = || loop {
            let job = jobs.lock().expect("no walk panics while it holds the queue").next();
            let Some((((roots, asks), obs), mask)) = job else { break };
            let rows = obs.chunks_mut(encode::LEN).zip(mask.chunks_mut(Choice::SPACE));
            for ((root, ask), (obs, mask)) in roots.iter_mut().zip(asks).zip(rows) {
                *ask = root.walk(config, seed, answers, obs, mask);
            }
        };
        std::thread::scope(|s| {
            for _ in 1..threads {
                s.spawn(work);
            }
            work();
        });
        self.leaves = 0;
        if let Some(fault) = asks.iter().find_map(|a| a.as_ref().err()) {
            self.live = 0;
            return Err(fault.clone());
        }
        for (i, ask) in asks.into_iter().enumerate() {
            if ask == Ok(true) {
                let to = self.leaves;
                if to != i {
                    obs.copy_within(i * encode::LEN..(i + 1) * encode::LEN, to * encode::LEN);
                    mask.copy_within(i * Choice::SPACE..(i + 1) * Choice::SPACE, to * Choice::SPACE);
                }
                self.roots[i].leaf = Some(to);
                self.leaves += 1;
            }
        }
        Ok(self.leaves)
    }

    fn counts(&self) -> Counts {
        self.roots[..self.live].iter().fold(Counts::default(), |a, r| Counts {
            simulations: a.simulations + r.counts.simulations,
            chosen: a.chosen + r.counts.chosen,
            nodes: a.nodes + r.counts.nodes,
            stopped: a.stopped + r.counts.stopped,
            deal_ns: a.deal_ns + r.counts.deal_ns,
            step_ns: a.step_ns + r.counts.step_ns,
            row_ns: a.row_ns + r.counts.row_ns,
        })
    }
}

/// The tree behind `dominion.selfplay.tree.Tree`, which allocates the arrays and asks the network.
#[pyclass(module = "dominion._core")]
pub struct NativeSearch {
    search: Search,
}

#[pymethods]
impl NativeSearch {
    #[new]
    fn new(
        simulations: u32,
        explore: f64,
        blind: bool,
        paired: bool,
        noise_share: f64,
        noise_total: f64,
        depth: u32,
        threads: usize,
    ) -> PyResult<Self> {
        let refuse = |what: &str| Err(PyValueError::new_err(what.to_string()));
        if simulations == 0 || simulations > i32::MAX as u32 {
            return refuse("simulations must be from 1 to 2**31 - 1");
        }
        if !(explore.is_finite() && explore >= 0.0) {
            return refuse("explore must be finite and not below 0");
        }
        if !(0.0..=1.0).contains(&noise_share) {
            return refuse("noise_share must be from 0 to 1");
        }
        if !(noise_total.is_finite() && noise_total > 0.0) {
            return refuse("noise_total must be finite and above 0");
        }
        if depth == 0 || threads == 0 {
            return refuse("depth and threads must be at least 1");
        }
        let config = Config { simulations, explore, blind, paired, noise_share, noise_total, depth, threads };
        Ok(NativeSearch { search: Search::new(config) })
    }

    /// Begins a search from what the deciding player of each game knows. `GameOverError` for a game
    /// that has ended.
    fn start(&mut self, games: Vec<PyRef<'_, Game>>, ids: PyReadonlyArray1<'_, u64>, seed: u64) -> PyResult<()> {
        let ids = ids.as_slice()?;
        if ids.len() != games.len() {
            return Err(PyValueError::new_err(format!("{} games and {} numbers", games.len(), ids.len())));
        }
        for game in &games {
            game.deciding()?;
        }
        self.search.start(games.iter().zip(ids).map(|(g, &id)| (&g.state, &g.kinds, g.limit, id)), seed);
        Ok(())
    }

    /// `Search::walk`.
    fn walk(
        &mut self,
        py: Python<'_>,
        policy: PyReadonlyArray2<'_, f32>,
        value: PyReadonlyArray1<'_, f32>,
        mut obs: PyReadwriteArray2<'_, i16>,
        mut mask: PyReadwriteArray2<'_, bool>,
    ) -> PyResult<usize> {
        let width = policy.as_array().ncols();
        let answers = Answers { policy: policy.as_slice()?, width, value: value.as_slice()? };
        let (obs, mask) = (obs.as_slice_mut()?, mask.as_slice_mut()?);
        let search = &mut self.search;
        py.detach(|| search.walk(&answers, obs, mask)).map_err(|e| match e {
            Fault::Answer { .. } | Fault::Shape { .. } => PyValueError::new_err(e.to_string()),
            Fault::Encode(_) | Fault::Illegal { .. } => PyRuntimeError::new_err(e.to_string()),
        })
    }

    /// `Root::result` of root `i`.
    fn result<'py>(&self, py: Python<'py>, i: usize) -> PyResult<(Bound<'py, PyArray1<i32>>, f64)> {
        let (visits, value) = self.root(i)?.result();
        Ok((PyArray1::from_vec(py, visits), value))
    }

    /// `(depth, turns, shuffled, ended)` of root `i` (`Reach`).
    fn reach(&self, i: usize) -> PyResult<(u32, u16, bool, bool)> {
        let r = self.root(i)?.reach;
        Ok((r.depth, r.turns, r.shuffled, r.ended))
    }

    /// `(simulations, chosen, nodes, stopped, deal_ns, step_ns, row_ns)` of the search (`Counts`).
    fn counts(&self) -> (u64, u64, u64, u64, u64, u64, u64) {
        let c = self.search.counts();
        (c.simulations, c.chosen, c.nodes, c.stopped, c.deal_ns, c.step_ns, c.row_ns)
    }
}

impl NativeSearch {
    fn root(&self, i: usize) -> PyResult<&Root> {
        let live = &self.search.roots[..self.search.live];
        live.get(i).ok_or_else(|| PyValueError::new_err(format!("root {i} is outside 0..{}", live.len())))
    }
}
