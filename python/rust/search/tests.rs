use std::collections::{BTreeMap, VecDeque};

use dominion_engine::{CardId, Kingdom, Rules};

use super::*;

const ROOT: Player = Player::P0;
const OTHER: Player = Player::P1;

fn card(name: &str) -> u16 {
    Choice::FIRST_CARD + CardId::by_name(name).expect("a card").index()
}

/// Draws the named cards for each player in turn, then at random.
struct Script {
    wanted: [VecDeque<&'static str>; 2],
    rng: Rng,
}

impl Chance for Script {
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
        if ev.kind() == DrawKind::Deck {
            if let Some(name) = self.wanted[ev.player().index()].pop_front() {
                return ev.find(CardId::by_name(name).expect("a card")).unwrap_or_else(|| panic!("no {name} left"));
            }
        }
        self.rng.card(ev)
    }

    fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8 {
        self.rng.fate(deck, remaining)
    }
}

const C: &str = "Copper";
const E: &str = "Estate";
/// The mode that plays every Treasure in hand at once.
const ALL_TREASURES: u16 = 0;

/// The game after `actions`, with the hands the script deals.
fn played(kingdom: &[&str], hands: [&[&'static str]; 2], actions: &[u16]) -> State {
    let mut script = Script { wanted: hands.map(|h| h.iter().copied().collect()), rng: Rng::new(5) };
    let kingdom = Kingdom::from_names(kingdom, &[]).expect("runs");
    let mut s = kingdom.start(Rules::default(), &mut script).expect("setup");
    for &a in actions {
        let choice = Choice::from_index(a).expect("an action");
        s.step(choice, &mut script).unwrap_or_else(|e| panic!("{}: {e:?}", name(a)));
    }
    s
}

fn name(action: u16) -> String {
    match Choice::from_index(action) {
        Some(Choice::Card(c)) => c.name().to_string(),
        other => format!("{other:?}"),
    }
}

/// Turn 3 of a game cut after turn 4: five Coppers to play. The other player ended turn 2 without
/// playing its Treasures, so its hand of turn 4 is unknown: 0 to 5 Coppers.
fn before_their_last_turn() -> (State, u16) {
    let mine = [C, C, E, E, E, C, C, C, C, C];
    let theirs = [C, C, C, E, E, C, C, C, C, E];
    (played(&[], [&mine, &theirs], &[Choice::STOP; 4]), 4)
}

/// Turn 5, the last: Smithy, two Coppers and two Estates in hand, 4 points against 5 with the
/// Estate two Coppers buy. A Duchy wins and needs what Smithy draws.
fn a_draw_decides() -> (State, u16) {
    let mine = [C, C, C, C, E, C, C, C, E, E, "Smithy", C, C, E, E];
    let theirs = [C, C, C, E, E, C, C, C, C, E];
    let (copper, estate, smithy, silver) = (card(C), card(E), card("Smithy"), card("Silver"));
    let turn = |coppers: usize, buy: u16| [vec![copper; coppers], vec![buy]].concat();
    let turns = [turn(4, smithy), turn(3, estate), turn(3, silver), turn(4, estate)].concat();
    (played(&["Smithy"], [&mine, &theirs], &turns), 5)
}

/// Every outcome of the chance moves of `f`, with its probability.
fn outcomes<T>(mut f: impl FnMut(&mut dyn Chance) -> T) -> Vec<(T, f64)> {
    struct Odometer {
        at: usize,
        picks: Vec<(usize, usize)>,
        p: f64,
    }
    impl Chance for Odometer {
        fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
            let mut kinds = Vec::new();
            ev.each(&mut |_, n, pick| kinds.push((n, pick)));
            if self.at == self.picks.len() {
                self.picks.push((0, kinds.len()));
            }
            let (n, pick) = kinds[self.picks[self.at].0];
            self.at += 1;
            self.p *= f64::from(n) / f64::from(ev.total());
            pick
        }

        fn fate(&mut self, _: FateDeck, _: u16) -> u8 {
            panic!("no Boon or Hex in the base set")
        }
    }
    let mut all = Vec::new();
    let mut o = Odometer { at: 0, picks: Vec::new(), p: 1.0 };
    loop {
        (o.at, o.p) = (0, 1.0);
        all.push((f(&mut o), o.p));
        while o.picks.last().is_some_and(|&(i, n)| i + 1 == n) {
            o.picks.pop();
        }
        match o.picks.last_mut() {
            Some(last) => last.0 += 1,
            None => return all,
        }
    }
}

struct Position {
    state: State,
    kinds: Kinds,
    limit: u16,
}

impl Position {
    fn new((state, limit): (State, u16)) -> Position {
        Position { state, kinds: Kinds::of(&state.observe(ROOT)), limit }
    }

    fn row(&self, s: &State, viewer: Player) -> Vec<i16> {
        let mut row = vec![0; encode::LEN];
        encode::encode(&s.observe(viewer), &self.kinds, &mut row).expect("fits");
        row
    }

    /// By root action, ascending, its value for the root's player when both play on as well as what
    /// each sees allows, counted over every deal and draw.
    fn counted(&self) -> Vec<(u16, f64)> {
        let seen = self.state.observe(ROOT);
        self.actions(&self.merged(outcomes(|c| seen.determinize(c))), false)
    }

    /// Worlds that both players see alike are one.
    fn merged(&self, worlds: Vec<(State, f64)>) -> Vec<(State, f64)> {
        let mut same: BTreeMap<[Vec<i16>; 2], (State, f64)> = BTreeMap::new();
        for (s, p) in worlds {
            same.entry([ROOT, OTHER].map(|v| self.row(&s, v))).or_insert((s, 0.0)).1 += p;
        }
        same.into_values().collect()
    }

    /// The value for the root's player where `worlds` decide.
    fn best(&self, worlds: &[(State, f64)], other_decided: bool) -> f64 {
        let values = self.actions(worlds, other_decided).into_iter().map(|(_, v)| v);
        match worlds[0].0.decision().expect("decides").actor {
            ROOT => values.fold(f64::NEG_INFINITY, f64::max),
            _ => values.fold(f64::INFINITY, f64::min),
        }
    }

    /// `worlds` look alike to the one who decides. The root's player must not decide again after the
    /// other did: its worlds would then have to be put together across the other's decisions.
    fn actions(&self, worlds: &[(State, f64)], other_decided: bool) -> Vec<(u16, f64)> {
        let actor = worlds[0].0.decision().expect("decides").actor;
        assert!(!(actor == ROOT && other_decided), "this position is outside what the count reads");
        let legal = worlds[0].0.observe(actor).legal().expect("decides");
        let value = |c: Choice| {
            let mut value = 0.0;
            let mut next: BTreeMap<Vec<i16>, Vec<(State, f64)>> = BTreeMap::new();
            for (s, p) in worlds {
                let step = |chance: &mut dyn Chance| {
                    let mut t = *s;
                    t.step(c, chance).expect("legal in every world");
                    t
                };
                // The hand drawn at the end of the last turn changes no points: one draw stands for all.
                let one = step(&mut Rng::new(0));
                let last = one.observe(ROOT).turn_number() > self.limit;
                let after = if last { vec![(one, 1.0)] } else { outcomes(step) };
                for (t, q) in after {
                    let over = match t.decision() {
                        None => t.status().over(),
                        Some(_) if t.observe(ROOT).turn_number() > self.limit => Some(cut_result(&t)),
                        Some(d) => {
                            next.entry(self.row(&t, d.actor)).or_default().push((t, p * q));
                            None
                        }
                    };
                    value += over.map_or(0.0, |r| p * q * f64::from(outcome(&r)[ROOT.index()]));
                }
            }
            for worlds in next.into_values() {
                value += self.best(&self.merged(worlds), other_decided || actor != ROOT);
            }
            value
        };
        let mut all: Vec<_> = legal.as_slice().iter().map(|&c| (c.index(), value(c))).collect();
        all.sort_by_key(|a| a.0);
        all
    }
}

type Net = fn(&[i16], &[usize]) -> (Vec<f32>, f32);

/// Even priors and no opinion.
fn even(_: &[i16], legal: &[usize]) -> (Vec<f32>, f32) {
    (vec![1.0 / legal.len() as f32; legal.len()], 0.0)
}

/// Priors and a value that change with every entry of the row.
fn from_row(row: &[i16], legal: &[usize]) -> (Vec<f32>, f32) {
    let seed = row.iter().fold(7u64, |h, &x| (h ^ u64::from(x as u16)).wrapping_mul(0x0100_0000_01b3).rotate_left(17));
    let mut rng = Rng::new(seed);
    let raw: Vec<f32> = legal.iter().map(|_| 1.0 + rng.below(1000) as f32).collect();
    let sum: f32 = raw.iter().sum();
    (raw.into_iter().map(|x| x / sum).collect(), rng.below(2001) as f32 / 1000.0 - 1.0)
}

fn config(simulations: u32) -> Config {
    Config { simulations, explore: 1.25, blind: false, paired: false, noise_share: 0.0, noise_total: 10.0, depth: 200, threads: 1 }
}

/// What a search answered and every row it asked about.
#[derive(PartialEq, Debug)]
struct Said {
    results: Vec<(Vec<i32>, u64)>,
    rows: Vec<Vec<i16>>,
    reach: Vec<Reach>,
}

/// Runs `search` to its end from what it has been started with.
fn finish(search: &mut Search, net: Net) -> Said {
    let mut obs = vec![0; search.live * encode::LEN];
    let mut mask = vec![false; search.live * Choice::SPACE];
    let (mut policy, mut value, mut width, mut rows) = (Vec::new(), Vec::new(), 0, Vec::new());
    loop {
        let m = search.walk(&Answers { policy: &policy, width, value: &value }, &mut obs, &mut mask).expect("walks");
        if m == 0 {
            break;
        }
        let asked: Vec<(&[i16], Vec<usize>)> = (0..m)
            .map(|i| {
                let mask = &mask[i * Choice::SPACE..][..Choice::SPACE];
                (&obs[i * encode::LEN..][..encode::LEN], (0..Choice::SPACE).filter(|&a| mask[a]).collect())
            })
            .collect();
        width = asked.iter().map(|(_, legal)| legal.len()).max().expect("a leaf");
        (policy, value) = (vec![0.0; m * width], Vec::new());
        for (i, (row, legal)) in asked.iter().enumerate() {
            let (p, v) = net(row, legal);
            policy[i * width..][..p.len()].copy_from_slice(&p);
            value.push(v);
        }
        rows.extend(asked.iter().map(|(row, _)| row.to_vec()));
    }
    let live = &search.roots[..search.live];
    Said {
        results: live.iter().map(|r| (r.result().0, r.result().1.to_bits())).collect(),
        rows,
        reach: live.iter().map(|r| r.reach).collect(),
    }
}

fn searched(p: &Position, config: Config, seed: u64, net: Net) -> Search {
    let mut search = Search::new(config);
    search.start([(&p.state, &p.kinds, p.limit, 0)].into_iter(), seed);
    finish(&mut search, net);
    search
}

/// By root action, ascending, its visits and the mean value of its walks.
fn root_edges(search: &Search) -> Vec<(u16, u32, f64)> {
    let root = &search.roots[0];
    root.edges[root.nodes[0].edges.clone()]
        .iter()
        .map(|e| (e.action, e.visits, e.total / f64::from(e.visits)))
        .collect()
}

fn best<T: Copy>(of: &[T], value: impl Fn(T) -> f64) -> T {
    *of.iter().max_by(|a, b| value(**a).total_cmp(&value(**b))).expect("not empty")
}

/// Positions read to the end over every deal: the root's best action is the counted one and its
/// value comes nearer to the counted value with more simulations.
#[test]
fn the_search_comes_to_what_a_count_over_all_deals_says() {
    for (what, position, best_actions) in [
        ("the other's hand decides", before_their_last_turn(), vec![ALL_TREASURES, card(C)]),
        ("an own draw decides", a_draw_decides(), vec![card("Smithy")]),
    ] {
        let p = Position::new(position);
        let clock = Instant::now();
        let counted = p.counted();
        println!("{:?}", clock.elapsed());
        println!("{what}: counted {:?}", counted.iter().map(|&(a, v)| (name(a), v)).collect::<Vec<_>>());
        let value = best(&counted, |a| a.1).1;
        let good: Vec<u16> = counted.iter().filter(|a| a.1 > value - 1e-9).map(|a| a.0).collect();
        assert_eq!(good, best_actions, "{what}: the count");
        assert!(value > -0.99 && value < 0.99, "{what}: chance decides, {value}");
        let errors = [100, 1000, 10_000].map(|n| {
            let runs = (0..6).map(|seed| {
                let edges = root_edges(&searched(&p, config(n), seed, even));
                let most = best(&edges, |e| f64::from(e.1));
                assert!(n < 1000 || good.contains(&most.0), "{what}, {n} simulations, seed {seed}: {edges:?}");
                (most.2 - value).abs()
            });
            runs.sum::<f64>() / 6.0
        });
        println!("{what}: error after 100, 1,000 and 10,000 simulations {errors:?}");
        assert!(errors[0] > errors[1] && errors[1] > errors[2], "{what}: {errors:?}");
        assert!(errors[2] < 0.05, "{what}: {errors:?}");
    }
}

/// Two games that differ only in cards the root's player cannot see give the same rows, visits and
/// value, bit for bit. A search that starts from the real game does not. The engine stores no order of
/// a deck's unseen part, so the hidden cards are the other player's hand, deck and discard pile.
#[test]
fn hidden_cards_change_nothing_and_a_planted_leak_does() {
    let mut positions = middles(24);
    positions.push(Position::new(before_their_last_turn()));
    for p in positions {
        let me = p.state.decision().expect("decides").actor;
        let seen = p.state.observe(me);
        let real = p.row(&p.state, me.other());
        let other = (0..200).map(|seed| seen.determinize(&mut Rng::new(seed))).find(|s| p.row(s, me.other()) != real);
        let other = other.expect("another hand");
        assert_eq!(p.row(&p.state, me), p.row(&other, me));
        let run = |state: &State, leak: bool| {
            let mut search = Search::new(config(200));
            search.start([(state, &p.kinds, p.limit, 3)].into_iter(), 11);
            search.roots[0].leak = leak.then_some(*state);
            finish(&mut search, from_row)
        };
        assert!(run(&p.state, false) == run(&other, false), "a hidden card reached the answer");
        assert!(run(&p.state, true) != run(&other, true), "the planted leak went unnoticed");
    }
}

/// The other player's rows show its own hand and none of the root player's, whose cards it did not see.
#[test]
fn the_other_player_s_nodes_do_not_see_the_root_player_s_hand() {
    let p = Position::new(before_their_last_turn());
    let mut search = Search::new(config(500));
    search.start([(&p.state, &p.kinds, p.limit, 0)].into_iter(), 1);
    let rows = finish(&mut search, even).rows;
    let mut theirs = 0;
    for row in rows.iter().map(|r| encode::Decoded::new(r)) {
        let shown = |p: Player| (row.size(Zone::Hand(p)), in_hand(&row, p));
        let viewer = row.viewer();
        assert_eq!(shown(viewer).0, shown(viewer).1, "the viewer sees its hand");
        let (size, seen) = shown(viewer.other());
        assert!(size > 0 && seen == 0, "{viewer:?} sees {seen} of {size}");
        theirs += u32::from(viewer == OTHER);
    }
    assert!(theirs > 20, "{theirs} rows of the other player");
}

/// The cards of `p`'s hand the row names.
fn in_hand(row: &encode::Decoded, p: Player) -> u16 {
    let known = |c| u16::from(row.known(Zone::Hand(p), CardId::by_name(c).expect("a card")));
    [C, E, "Silver", "Smithy", "Duchy"].map(known).iter().sum()
}

/// Games of ten kingdom cards at decisions of random play.
fn middles(count: u64) -> Vec<Position> {
    let kingdom =
        ["Cellar", "Chapel", "Militia", "Moat", "Throne Room", "Library", "Bureaucrat", "Sentry", "Village", "Witch"];
    let kingdom = Kingdom::from_names(&kingdom, &[]).expect("runs");
    (0..count)
        .map(|seed| {
            let mut rng = Rng::new(seed);
            let mut s = kingdom.start(Rules::default(), &mut rng).expect("setup");
            for _ in 0..20 + rng.below(120) {
                let d = s.decision().expect("a random game is longer");
                let legal = s.observe(d.actor).legal().expect("decides");
                s.step(legal.as_slice()[rng.below(legal.len() as u32) as usize], &mut rng).expect("legal");
            }
            Position { kinds: Kinds::of(&s.observe(ROOT)), state: s, limit: 200 }
        })
        .collect()
}

/// Rows, visits, values and reach are the same for 1, 4 and 8 threads, in memory used before as in
/// new, and a root's answer does not depend on the roots beside it. The debug check in `simulate`
/// holds the claim that a node's actions are the same in every deal.
#[test]
fn the_answer_depends_on_the_seed_alone() {
    let games = middles(37);
    let roots = || games.iter().zip(0..).map(|(p, id)| (&p.state, &p.kinds, p.limit, id));
    let noisy = Config { noise_share: 0.25, ..config(48) };
    let run = |threads: usize, seed: u64| {
        let mut search = Search::new(Config { threads, ..noisy });
        search.start(roots(), seed);
        finish(&mut search, from_row)
    };
    let one = run(1, 9);
    assert!(one == run(4, 9) && one == run(8, 9), "the number of threads changed the answer");
    assert!(one.results != run(1, 10).results, "the seed changes nothing");

    let mut search = Search::new(noisy);
    search.start(roots().skip(5), 1);
    finish(&mut search, from_row);
    let memory: Vec<_> = search.roots.iter().map(|r| r.nodes.capacity()).collect();
    search.start(roots().take(32), 9);
    let again = finish(&mut search, from_row);
    assert_eq!(again.results, one.results[..32]);
    for (root, had) in search.roots.iter().zip(memory) {
        assert!(root.nodes.len() <= 49 && root.nodes.capacity() >= had, "nodes at most simulations + 1, memory kept");
    }
}

/// A root with one legal action is answered at once; the others beside it are searched.
#[test]
fn a_root_with_one_legal_action_asks_nothing() {
    // Without `auto_single` the engine returns decisions that offer one action: here an empty Action phase.
    let forced = Kingdom::from_names(&[], &[]).expect("runs").start(Rules { auto_single: false }, &mut Rng::new(1));
    let forced = Position::new((forced.expect("setup"), 4));
    let free = Position::new(before_their_last_turn());
    let mut search = Search::new(config(16));
    search.start([&forced, &free].into_iter().zip(0..).map(|(p, id)| (&p.state, &p.kinds, p.limit, id)), 1);
    let said = finish(&mut search, even);
    assert_eq!(said.results[0].0, [16]);
    assert!(f64::from_bits(said.results[0].1).is_nan());
    assert_eq!(said.results[1].0.iter().sum::<i32>(), 16);
    assert!(said.rows[0] == free.row(&free.state, ROOT), "the first question is about the other root");
}

/// The row tells Chapel's picks of equal cards apart (`picked`): no walk meets a row twice, and the
/// root's visits stay one a simulation.
#[test]
fn each_pick_of_equal_cards_has_a_row_of_its_own() {
    let mine = [C, C, C, E, E, C, C, C, C, E, "Chapel", C, C, C, C];
    let theirs = [C; 5];
    let mut actions = vec![card(C); 3];
    actions.push(card("Chapel"));
    actions.extend([Choice::STOP; 2]);
    let s = played(&["Chapel"], [&mine, &theirs], &actions);
    let mut p = Position::new((s, 5));
    let mut rng = Rng::new(1);
    while p.state.observe(ROOT).turn_number() < 5 {
        p.state.step(Choice::Stop, &mut rng).expect("every decision can stop");
    }
    p.state.step(Choice::from_index(card("Chapel")).expect("a card"), &mut rng).expect("in hand");
    let search = searched(&p, config(300), 2, even);
    let root = &search.roots[0];
    assert!(root.reach.depth > 3, "the walks go through the picks");
    assert!(root.at.keys().all(|&(_, before)| before == 0), "a row was met twice in one walk");
    assert_eq!(root.result().0.iter().sum::<i32>(), 300);
}

/// Cartographer puts back four cards of two kinds. A Copper put where a Copper lay leaves the same row
/// before the next question: the second is a node of its own, so no walk turns back on itself and the
/// root's visits stay one a simulation.
#[test]
fn a_row_met_twice_in_a_walk_is_two_nodes() {
    let cart = "Cartographer";
    let mine = [C, C, C, C, C, C, C, E, E, E, cart, E, E, C, C, C, C, C, E, C];
    let actions = [vec![card(C); 5], vec![card(cart)], vec![Choice::STOP; 2]].concat();
    let s = played(&[cart], [&mine, &[C; 5]], &actions);
    let mut p = Position::new((s, 5));
    let mut script = Script { wanted: [mine[10..].iter().copied().collect(), VecDeque::new()], rng: Rng::new(1) };
    while p.state.observe(ROOT).turn_number() < 5 {
        p.state.step(Choice::Stop, &mut script).expect("every decision can stop");
    }
    p.state.step(Choice::from_index(card(cart)).expect("a card"), &mut script).expect("in hand");
    let search = searched(&p, config(300), 2, even);
    let root = &search.roots[0];
    assert!(root.at.keys().any(|&(_, before)| before > 0), "no row was met twice");
    assert_eq!(root.result().0.iter().sum::<i32>(), 300);
}

/// A walk past the bound takes the network's value there and is counted.
#[test]
fn a_walk_stops_at_the_depth_bound() {
    let p = Position::new(before_their_last_turn());
    let free = searched(&p, config(400), 4, even);
    assert_eq!(free.counts().stopped, 0);
    assert!(free.roots[0].reach.depth > 3);
    let bound = searched(&p, Config { depth: 3, ..config(400) }, 4, |_, legal| (even(&[], legal).0, 0.5));
    assert_eq!(bound.roots[0].reach.depth, 3);
    assert!(bound.counts().stopped > 100, "{:?}", bound.counts());
    let (visits, value) = bound.roots[0].result();
    assert_eq!(visits.iter().sum::<i32>(), 400);
    assert!(value.abs() <= 0.5, "every walk ended with the network's value or its opposite: {value}");
}

/// The reach of a root: the hand for turn 3 takes the last five cards of the first deck, the one for turn 5
/// needs a shuffle.
#[test]
fn the_reach_tells_a_shuffle_of_the_root_s_player_and_the_turns_after_the_root() {
    let mine = [C, C, E, E, E, C, C, C, C, C];
    let first = Position::new((played(&[], [&mine, &[]], &[]), 4));
    let third = Position::new(before_their_last_turn());
    let reach = |p: &Position, limit: u16| {
        let p = Position { limit, kinds: p.kinds, state: p.state };
        searched(&p, config(300), 1, even).roots[0].reach
    };
    let (one, two) = (reach(&first, 1), reach(&first, 2));
    assert_eq!((one.turns, one.shuffled, one.ended), (1, false, true));
    assert_eq!((two.turns, two.shuffled, two.ended), (2, false, true));
    let three = reach(&third, 3);
    assert_eq!((three.turns, three.shuffled, three.ended), (1, true, true));
}

/// PUCT by hand at a node of 9 visits, mean 0.2 and `explore` 1.25, so a prior's weight is 3.75.
#[test]
fn an_untried_action_starts_at_its_node_s_value() {
    let p = Position::new(before_their_last_turn());
    let mut root = Root::new(&p.state, &p.kinds, p.limit, 0);
    let edge = |visits, prior, total| Edge { action: visits as u16, visits, prior, total };
    let mut chosen = |edges: Vec<Edge>| {
        root.edges = edges;
        root.nodes = vec![Node { actor: ROOT, edges: 0..2, visits: 9, total: 1.8, value: 0.0, walk: 0 }];
        root.choose(0, 1.25)
    };
    // Tried: 2.4 / 8 + 3.75 * 0.9 / 9 = 0.675. Untried: 0.2 + 3.75 * prior, more from a prior of 0.1267.
    assert_eq!(chosen(vec![edge(8, 0.9, 2.4), edge(0, 0.12, 0.0)]), 8);
    assert_eq!(chosen(vec![edge(8, 0.9, 2.4), edge(0, 0.128, 0.0)]), 0);
}

/// Only the root's priors get noise, they still sum to 1, and it follows the seed.
#[test]
fn noise_moves_the_root_s_priors() {
    let p = Position::new(before_their_last_turn());
    let priors = |share: f64, seed: u64| {
        let s = searched(&p, Config { noise_share: share, ..config(8) }, seed, even);
        s.roots[0].edges[s.roots[0].nodes[0].edges.clone()].iter().map(|e| e.prior).collect::<Vec<_>>()
    };
    assert_eq!(priors(0.0, 1), even(&[], &[0; 3]).0);
    assert_eq!(priors(0.25, 1), priors(0.25, 1));
    assert_ne!(priors(0.25, 1), priors(0.25, 2));
    assert!((priors(0.25, 1).iter().sum::<f32>() - 1.0).abs() < 1e-6);
    // Dirichlet parameters 0.5, 3 and 0.5: the first share's mean is 1/8 and its variance 7/64/5.
    let mut rng = Rng::new(3);
    let shares: Vec<f64> = (0..40_000)
        .map(|_| {
            let g = [0.5, 3.0, 0.5].map(|a| gamma(&mut rng, a));
            g[0] / g.iter().sum::<f64>()
        })
        .collect();
    let mean = shares.iter().sum::<f64>() / 40_000.0;
    let variance = shares.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / 40_000.0;
    assert!((mean - 0.125).abs() < 0.004 && (variance - 7.0 / 320.0).abs() < 0.001, "{mean} {variance}");
}

/// Answers that are no probabilities or values are refused, and the search is over.
#[test]
fn a_wrong_answer_is_refused() {
    let p = Position::new(before_their_last_turn());
    for (policy, value) in [(vec![0.5, f32::NAN], 0.0), (vec![0.5, -0.5], 0.0), (vec![0.5, 0.5], 1.5), (vec![1.0], 0.0)]
    {
        let mut search = Search::new(config(8));
        search.start([(&p.state, &p.kinds, p.limit, 0)].into_iter(), 1);
        let (mut obs, mut mask) = (vec![0; encode::LEN], vec![false; Choice::SPACE]);
        let none = Answers { policy: &[], width: 0, value: &[] };
        assert_eq!(search.walk(&none, &mut obs, &mut mask), Ok(1));
        let shape = search.walk(&none, &mut obs, &mut mask);
        assert_eq!(shape, Err(Fault::Shape { what: "value", expected: 1, got: 0 }));
        let answer = Answers { policy: &policy, width: policy.len(), value: &[value] };
        assert_eq!(search.walk(&answer, &mut obs, &mut mask), Err(Fault::Answer { leaf: 0 }));
        assert_eq!(search.live, 0);
    }
}

/// A network that says something else at each row.
fn by_sum(row: &[i16], legal: &[usize]) -> (Vec<f32>, f32) {
    (even(row, legal).0, (row.iter().map(|&x| i64::from(x)).sum::<i64>().rem_euclid(199) as f32 - 99.0) / 100.0)
}

/// Each answer of the network counts once, for its own player, and the root's own answer is not in the root's value.
#[test]
fn each_answer_counts_once() {
    let p = Position::new(before_their_last_turn());
    for seed in 0..8 {
        let mut one = Search::new(config(1));
        one.start([(&p.state, &p.kinds, p.limit, 0)].into_iter(), seed);
        let said = finish(&mut one, by_sum);
        assert_eq!(f64::from_bits(said.results[0].1), f64::from(by_sum(&said.rows[1], &[0]).1));
    }
    let root = &searched(&p, config(300), 1, by_sum).roots[0];
    for n in &root.nodes {
        let (visits, total) = root.edges[n.edges.clone()].iter().fold((0, 0.0), |a, e| (a.0 + e.visits, a.1 + e.total));
        assert_eq!(n.visits, visits + 1);
        assert!((n.total - total - f64::from(n.value)).abs() < 1e-9);
    }
    let bound = searched(&p, Config { depth: 1, ..config(50) }, 1, |_, legal| (even(&[], legal).0, 0.5));
    assert_eq!(bound.roots[0].result().1, 0.5, "the root's player decides next after each of its actions");
}

/// Two roots at one position have streams of their own.
#[test]
fn roots_have_their_own_streams() {
    let p = Position::new(before_their_last_turn());
    let run = |share: f64| {
        let mut search = Search::new(Config { noise_share: share, ..config(40) });
        search.start([0, 1].map(|id| (&p.state, &p.kinds, p.limit, id)).into_iter(), 1);
        finish(&mut search, by_sum);
        let priors = |r: &Root| r.edges[r.nodes[0].edges.clone()].iter().map(|e| e.prior).collect::<Vec<_>>();
        [0, 1].map(|i| (priors(&search.roots[i]), search.roots[i].result().1))
    };
    let ([a, b], [c, d]) = (run(0.25), run(0.0));
    assert_ne!(a.0, b.0, "the noise");
    assert_ne!(c.1, d.1, "the deals");
}

/// Each entry of a row that is not past a deck's end reaches the fingerprint.
#[test]
fn every_entry_reaches_the_fingerprint() {
    let sizes = |p: &Position| [Player::P0, Player::P1].map(|q| p.state.observe(ROOT).size(Zone::Deck(q)));
    let p = middles(24).into_iter().find(|p| sizes(p).iter().all(|&n| n > 0)).expect("two decks");
    let v = p.state.observe(ROOT);
    let mut row = p.row(&p.state, ROOT);
    let decks = [Player::P0, Player::P1].map(|q| usize::from(v.size(Zone::Deck(q))));
    let at = encode::FIELDS.iter().find(|f| f.name == "deck_position").unwrap().offset;
    let real = fingerprint(&row, at, decks);
    for i in 0..row.len() {
        let tail = |d: usize| (at + d * DECK + decks[d]..at + (d + 1) * DECK).contains(&i);
        row[i] += 1;
        assert_eq!(fingerprint(&row, at, decks) == real, tail(0) || tail(1), "entry {i}");
        row[i] -= 1;
    }
}
