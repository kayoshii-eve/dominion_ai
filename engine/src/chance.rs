//! The source of every random outcome.
//!
//! The engine never shuffles. A deck's unknown part is a multiset, and its order is decided one
//! card at a time, when a card is drawn or looked at. Each such moment asks the caller's
//! `Chance` for one card. Drawing uniformly from the remaining multiset at each draw gives the
//! same distribution as shuffling first and drawing in order, as long as nobody saw the order
//! in between, which is exactly when the pool is used.
//!
//! Three sources plug in without the engine knowing which:
//! - `Rng`: a seeded generator. A seed and the list of choices replay the same game.
//! - `log::Script`: answers from a recorded game, in log order. Human logs record the order of
//!   drawn cards, which is this interface's unit.
//! - A searcher's own `Rng` after `Observation::determinize`, so search never reads the real
//!   game's future: the real game has none stored.

use crate::ids::{CardId, Player, Slot};
use crate::state::KindTable;
use crate::zones::Counts;

pub trait Chance {
    /// Picks the next card out of a set whose order nobody knows.
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick;

    /// Picks the next Boon or Hex, or Obelisk's pile, out of `remaining`, a set of indices 0..12.
    /// The engine asks only with a set that is not empty.
    fn fate(&mut self, deck: FateDeck, remaining: u16) -> u8;

    /// Where the engine reports each act it performs (a card moved, looked at, shown or played),
    /// for the log a player may see (`view.rs`). `None`, the default: nothing is kept. The engine
    /// asks once per move and once per card played, and the answer `None` ends it: no copy of the
    /// zones, no allocation, no formatting.
    fn journal(&mut self) -> Option<&mut crate::view::Journal> {
        None
    }
}

/// One draw from an unknown set: whose cards, what the card is for, and how many of each kind
/// remain.
pub struct DrawEvent<'a> {
    pub(in crate::kernel) player: Player,
    pub(in crate::kernel) kind: DrawKind,
    pub(in crate::kernel) kinds: &'a KindTable,
    pub(in crate::kernel) pool: &'a Counts,
}

/// What a `DrawEvent` picks a card for. A log keeps the two apart, so a script cannot answer
/// one with the other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DrawKind {
    /// A deck position nobody has seen: a draw, a look, a reveal, a move from the deck, or a
    /// position a shuffle fixes.
    Deck,
    /// The card shown on top of a discard pile: out of the cards discarded together, or out of
    /// what is left after a card left the pile.
    Top,
    /// The next card of a shuffled pile, turned up for both players: when the one above it leaves
    /// (Ruins, Knights), or as it is gained (Loot). It is
    /// no player's: the event names P0.
    Pile,
}

/// An answer to a `DrawEvent`: one of its kinds. Opaque so that a source cannot name a kind
/// the pool lacks; `DrawEvent` hands them out. A pick kept from an earlier event may name a kind
/// this event's set lacks; the engine then takes the lowest kind the set holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DrawPick(pub(in crate::kernel) Slot);

impl DrawEvent<'_> {
    pub fn player(&self) -> Player {
        self.player
    }

    pub fn kind(&self) -> DrawKind {
        self.kind
    }

    /// Cards left in the set.
    pub fn total(&self) -> u16 {
        self.pool.total()
    }

    /// The kind at position `r` when the set is laid out by kind, `r < total()`. A uniform `r`
    /// gives a uniform card. A larger `r` gives the last kind; an empty set gives the first slot,
    /// which the engine never asks for.
    pub fn nth(&self, r: u16) -> DrawPick {
        let mut left = r;
        let mut last = Slot::FIRST;
        for (s, n) in self.pool.iter() {
            if left < n as u16 {
                return DrawPick(s);
            }
            left -= n as u16;
            last = s;
        }
        DrawPick(last)
    }

    /// The pick for a named card, if the set holds one. Used by `Script`.
    pub fn find(&self, card: CardId) -> Option<DrawPick> {
        self.pool.iter().find(|&(s, _)| self.kinds.id_of(s) == card).map(|(s, _)| DrawPick(s))
    }

    /// Kinds with their counts, for a searcher that enumerates chance outcomes.
    pub fn each(&self, f: &mut dyn FnMut(CardId, u8, DrawPick)) {
        for (s, n) in self.pool.iter() {
            f(self.kinds.id_of(s), n, DrawPick(s));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FateDeck {
    Boons,
    Hexes,
    /// Obelisk's pile, drawn at setup: an index is a kingdom pile's place in the kingdom, the number
    /// of kingdom piles for the Ruins.
    ObeliskPiles,
}

/// SplitMix64 (Steele, Lea and Flood, "Fast splittable pseudorandom number generators",
/// OOPSLA 2014), as in Sebastiano Vigna's reference `splitmix64.c`. 8 bytes, `Copy`, no
/// dependency, the same sequence on every platform. The state is the seed itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rng {
    s: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng { s: seed }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.s = self.s.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.s;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform in `0..n`, exactly: Lemire's multiply-and-reject method ("Fast Random Integer
    /// Generation in an Interval", ACM TOMACS 29(1), 2019). `n == 0` gives 0.
    pub fn below(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        // The high half of a 64 x 32 bit product is below n < 2^32, so the cast keeps it whole.
        below_with(n as u64, || self.next_u64()) as u32
    }
}

/// The multiply-and-reject step on any 64-bit source, so a test can feed it the values that the
/// rejection must skip. `n > 0`. Of the 2^64 inputs, the `2^64 mod n` whose product's low half
/// falls below that threshold are drawn again, which leaves exactly `floor(2^64 / n)` inputs for
/// each result.
fn below_with(n: u64, mut next: impl FnMut() -> u64) -> u64 {
    let mut m = next() as u128 * n as u128;
    if (m as u64) < n {
        let threshold = n.wrapping_neg() % n;
        while (m as u64) < threshold {
            m = next() as u128 * n as u128;
        }
    }
    (m >> 64) as u64
}

/// The index of the `r`-th set bit of `set`, counted from bit 0; 0 when there is no such bit.
fn nth_bit(set: u16, r: u32) -> u8 {
    let mut rest = set;
    for _ in 0..r {
        rest &= rest.wrapping_sub(1);
    }
    if rest == 0 {
        0
    } else {
        rest.trailing_zeros() as u8
    }
}

impl Chance for Rng {
    fn card(&mut self, ev: &DrawEvent<'_>) -> DrawPick {
        let r = self.below(ev.total() as u32) as u16;
        ev.nth(r)
    }

    fn fate(&mut self, _deck: FateDeck, remaining: u16) -> u8 {
        let r = self.below(remaining.count_ones());
        nth_bit(remaining, r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reference values of SplitMix64 published in the `reference` test of the `rand_xoshiro`
    /// crate (github.com/rust-random/rngs, `rand_xoshiro/src/splitmix64.rs`, read at commit
    /// 4ad02d19b56e), which says they were produced with Vigna's `splitmix64.c`. Its
    /// `seed_from_u64` puts the seed in the state unchanged, as `Rng::new` does.
    #[test]
    fn rng_reproduces_the_published_splitmix64_values() {
        const EXPECTED: [u64; 50] = [
            1985237415132408290,
            2979275885539914483,
            13511426838097143398,
            8488337342461049707,
            15141737807933549159,
            17093170987380407015,
            16389528042912955399,
            13177319091862933652,
            10841969400225389492,
            17094824097954834098,
            3336622647361835228,
            9678412372263018368,
            11111587619974030187,
            7882215801036322410,
            5709234165213761869,
            7799681907651786826,
            4616320717312661886,
            4251077652075509767,
            7836757050122171900,
            5054003328188417616,
            12919285918354108358,
            16477564761813870717,
            5124667218451240549,
            18099554314556827626,
            7603784838804469118,
            6358551455431362471,
            3037176434532249502,
            3217550417701719149,
            9958699920490216947,
            5965803675992506258,
            12000828378049868312,
            12720568162811471118,
            245696019213873792,
            8351371993958923852,
            14378754021282935786,
            5655432093647472106,
            5508031680350692005,
            8515198786865082103,
            6287793597487164412,
            14963046237722101617,
            3630795823534910476,
            8422285279403485710,
            10554287778700714153,
            10871906555720704584,
            8659066966120258468,
            9420238805069527062,
            10338115333623340156,
            13514802760105037173,
            14635952304031724449,
            15419692541594102413,
        ];
        let mut rng = Rng::new(1477776061723855037);
        for (i, &e) in EXPECTED.iter().enumerate() {
            assert_eq!(rng.next_u64(), e, "value {i}");
        }
    }

    /// `next_u64` and `Rng::below` against an independent Python implementation of SplitMix64
    /// (64-bit masking, the steps of Vigna's `splitmix64.c`) and of Lemire's method as published,
    /// written from the descriptions and not from this file: 5 values from each of 5 seeds, and
    /// 8 values of `below(n)` from seed 12345 for 9 values of `n`.
    #[test]
    fn rng_and_below_match_an_independent_reference() {
        let seeds: [(u64, [u64; 5]); 5] = [
            (
                0,
                [
                    16294208416658607535,
                    7960286522194355700,
                    487617019471545679,
                    17909611376780542444,
                    1961750202426094747,
                ],
            ),
            (
                1,
                [
                    10451216379200822465,
                    13757245211066428519,
                    17911839290282890590,
                    8196980753821780235,
                    8195237237126968761,
                ],
            ),
            (
                42,
                [
                    13679457532755275413,
                    2949826092126892291,
                    5139283748462763858,
                    6349198060258255764,
                    701532786141963250,
                ],
            ),
            (
                1477776061723855037,
                [
                    1985237415132408290,
                    2979275885539914483,
                    13511426838097143398,
                    8488337342461049707,
                    15141737807933549159,
                ],
            ),
            (
                16045690984503098046,
                [
                    972095092378118610,
                    5268643614968304703,
                    4787937682015542909,
                    15477334834514230341,
                    12885830976614912075,
                ],
            ),
        ];
        for (seed, values) in seeds {
            let mut rng = Rng::new(seed);
            for (i, v) in values.into_iter().enumerate() {
                assert_eq!(rng.next_u64(), v, "seed {seed} value {i}");
            }
        }
        let below: [(u32, [u32; 8]); 9] = [
            (1, [0, 0, 0, 0, 0, 0, 0, 0]),
            (2, [0, 0, 0, 0, 1, 0, 0, 0]),
            (3, [0, 0, 0, 0, 1, 1, 0, 1]),
            (7, [0, 1, 0, 1, 3, 2, 0, 3]),
            (10, [1, 2, 1, 1, 5, 3, 1, 4]),
            (65536, [8721, 13422, 7834, 11542, 33218, 22087, 8038, 28276]),
            (4294967295, [571572824, 879680741, 513431484, 756420222, 2177033948, 1447552346, 526787251, 1853100463]),
            (3221225472, [428679618, 659760556, 385073613, 567315166, 1632775461, 1085664260, 395090439, 1389825348]),
            (2147483648, [285786412, 439840370, 256715742, 378210111, 1088516974, 723776173, 263393626, 926550232]),
        ];
        for (n, values) in below {
            let mut rng = Rng::new(12345);
            let got: Vec<u32> = (0..8).map(|_| rng.below(n)).collect();
            assert_eq!(got, values, "Rng::below({n}) from seed 12345");
        }
    }

    /// The seed whose first `next_u64` is `x`. SplitMix64's output step is a bijection: each
    /// xor-shift is undone by repeating it, each odd multiplier by its inverse modulo 2^64
    /// (Newton's iteration), and the seed is the state before the first increment.
    fn seed_whose_first_value_is(x: u64) -> u64 {
        let unshift = |y: u64, k: u32| (0..64 / k + 1).fold(y, |z, _| y ^ (z >> k));
        let inverse = |c: u64| (0..6).fold(c, |i: u64, _| i.wrapping_mul(2u64.wrapping_sub(c.wrapping_mul(i))));
        let mut z = unshift(x, 31).wrapping_mul(inverse(0x94d0_49bb_1331_11eb));
        z = unshift(z, 27).wrapping_mul(inverse(0xbf58_476d_1ce4_e5b9));
        unshift(z, 30).wrapping_sub(0x9e37_79b9_7f4a_7c15)
    }

    /// The rejection edges of `Rng::below`, through the public method: a seed is built so that
    /// the first value is the chosen input, whose product with `n` has a low half at 0, below,
    /// at, and above the threshold `2^64 mod n`, at `n - 1` or `n`. Each case gives the result
    /// and the number of values read, from the independent Python implementation; a rejected
    /// first value makes the result come from the seed's second value.
    #[test]
    fn below_rejects_exactly_the_inputs_lemire_s_method_rejects() {
        // (n, first value, result, values read). Low half of the product, then the threshold.
        const CASES: [(u32, u64, u32, usize); 22] = [
            (3, 0, 2, 2),                                      // 0, 1
            (3, 12297829382473034411, 2, 1),                   // 1, 1
            (3, 6148914691236517206, 1, 1),                    // 2, 1
            (3, 1, 0, 1),                                      // 3, 1
            (7, 0, 6, 2),                                      // 0, 2
            (7, 7905747460161236407, 1, 2),                    // 1, 2
            (7, 15811494920322472814, 6, 1),                   // 2, 2
            (7, 5270498306774157605, 2, 1),                    // 3, 2
            (7, 10540996613548315210, 4, 1),                   // 6, 2
            (7, 1, 0, 1),                                      // 7, 2
            (4294967295, 0, 3793791032, 2),                    // 0, 1
            (4294967295, 18446744069414584319, 4294967294, 1), // 1, 1
            (4294967295, 18446744065119617022, 4294967293, 1), // 2, 1
            (4294967295, 4294967298, 1, 1),                    // n - 1, 1
            (4294967295, 1, 0, 1),                             // n, 1
            (3221225472, 0, 2845343275, 2),                    // 0, 2^30
            (3221225472, 12297829382473034411, 2147483648, 1), // 2^30, 2^30
            (3221225472, 1, 0, 1),                             // n, 2^30
            (2147483648, 0, 0, 1),                             // 0, 0
            (2147483648, 1, 0, 1),                             // n, 0
            (1, 0, 0, 1),                                      // 0, 0
            (1, 1, 0, 1),                                      // 1, 0
        ];
        for (n, x, result, read) in CASES {
            let seed = seed_whose_first_value_is(x);
            assert_eq!(Rng::new(seed).next_u64(), x, "seed {seed} starts with {x}");
            let mut rng = Rng::new(seed);
            assert_eq!(rng.below(n), result, "n {n}, first value {x}");
            let mut after = Rng::new(seed);
            for _ in 0..read {
                after.next_u64();
            }
            assert_eq!(rng, after, "n {n}, first value {x}: {read} values read");
        }
    }

    #[test]
    fn same_seed_same_sequence() {
        let (mut a, mut b, mut c) = (Rng::new(7), Rng::new(7), Rng::new(8));
        let xs: Vec<u64> = (0..1000).map(|_| a.next_u64()).collect();
        let ys: Vec<u64> = (0..1000).map(|_| b.next_u64()).collect();
        let zs: Vec<u64> = (0..1000).map(|_| c.next_u64()).collect();
        assert_eq!(xs, ys);
        assert_ne!(xs, zs);
        let (mut a, mut b) = (Rng::new(7), Rng::new(7));
        let xs: Vec<u32> = (1..1000).map(|n| a.below(n)).collect();
        let ys: Vec<u32> = (1..1000).map(|n| b.below(n)).collect();
        assert_eq!(xs, ys);
    }

    /// For n = 3, 2^64 mod 3 = 1: the one input whose product has a low half below 1 is 0, and it
    /// must be drawn again. Every other input is kept.
    #[test]
    fn below_rejects_exactly_the_surplus_inputs() {
        let mut feed = [0u64, 0, u64::MAX / 2].into_iter();
        assert_eq!(below_with(3, || feed.next().unwrap_or(0)), 1, "0 and 0 rejected, 2^63 - 1 kept");
        assert_eq!(feed.next(), None, "all three inputs read");
        let mut feed = [1u64, 9].into_iter();
        assert_eq!(below_with(3, || feed.next().unwrap_or(0)), 0, "1 kept");
        assert_eq!(feed.next(), Some(9), "only one input read");
        // n = 2^63 + 1 does not divide 2^64: 2^64 mod n = 2^63 - 1. Input 1 gives a low half of
        // 2^63 + 1, kept; input 2 gives 2, rejected.
        let n = (1u64 << 63) + 1;
        let mut feed = [2u64, 1].into_iter();
        assert_eq!(below_with(n, || feed.next().unwrap_or(0)), 0);
        assert_eq!(feed.next(), None, "2 rejected, 1 kept");
    }

    /// n = 3 * 2^30 does not divide 2^32 or 2^64. Taking 32 random bits modulo n would put
    /// probability 1/2 on [0, 2^30); the exact value is 1/3. 300,000 draws from fixed seeds: the
    /// standard deviation of the count is sqrt(300000 * 1/3 * 2/3) = 258.2, and the test allows
    /// 6 of them (1,549); the modulo bias would put the count 50,000 too high. Small n are
    /// checked the same way, each value within 6 standard deviations of N/n. Each of the 27
    /// counts leaves its band with probability below 2e-9 (normal tail), so a correct generator
    /// fails the test with probability below 6e-8.
    #[test]
    fn below_is_unbiased_on_ranges_that_do_not_divide_the_generator() {
        let n = 3u32 << 30;
        let draws = 300_000u32;
        let mut rng = Rng::new(0x5eed);
        let low = (0..draws).filter(|_| rng.below(n) < 1 << 30).count() as f64;
        let expected = draws as f64 / 3.0;
        let sd = (draws as f64 * (1.0 / 3.0) * (2.0 / 3.0)).sqrt();
        assert!((low - expected).abs() < 6.0 * sd, "low third {low}, expected {expected}");

        for n in [3u32, 6, 7, 10] {
            let mut rng = Rng::new(u64::from(n));
            let mut seen = vec![0u32; n as usize];
            for _ in 0..draws {
                let r = rng.below(n);
                assert!(r < n);
                seen[r as usize] += 1;
            }
            let p = 1.0 / n as f64;
            let sd = (draws as f64 * p * (1.0 - p)).sqrt();
            for (v, &c) in seen.iter().enumerate() {
                assert!((c as f64 - draws as f64 * p).abs() < 6.0 * sd, "n {n} value {v} drawn {c} times");
            }
        }
        assert_eq!(Rng::new(1).below(0), 0);
        assert_eq!(Rng::new(1).below(1), 0);
    }

    /// Boon and Hex draws: only set bits, each about equally often. 120,000 draws from a fixed
    /// seed over 4 bits, each count within 6 standard deviations of 30,000 (false alarm below
    /// 1e-8).
    #[test]
    fn fate_picks_uniformly_among_the_set_bits() {
        let remaining: u16 = (1 << 1) | (1 << 4) | (1 << 7) | (1 << 11);
        let mut rng = Rng::new(42);
        let mut seen = [0u32; 16];
        let draws = 120_000u32;
        for _ in 0..draws {
            let i = rng.fate(FateDeck::Boons, remaining);
            assert!(remaining & (1 << i) != 0, "index {i} is not in the set");
            seen[i as usize] += 1;
        }
        let sd = (draws as f64 * 0.25 * 0.75).sqrt();
        for i in [1usize, 4, 7, 11] {
            assert!((seen[i] as f64 - draws as f64 / 4.0).abs() < 6.0 * sd, "index {i} drawn {} times", seen[i]);
        }
        for single in 0..12u8 {
            assert_eq!(rng.fate(FateDeck::Hexes, 1 << single), single);
        }
        assert_eq!(nth_bit(0b1010_0100, 0), 2);
        assert_eq!(nth_bit(0b1010_0100, 2), 7);
    }

    /// Boon and Hex draws stay inside the set for every non-empty subset of the 12 indices,
    /// 4 draws each.
    #[test]
    fn fate_on_every_subset_of_twelve_stays_inside_the_set() {
        let mut rng = Rng::new(9);
        for set in 1u16..1 << 12 {
            for _ in 0..4 {
                let i = rng.fate(FateDeck::Hexes, set);
                assert!(set >> i & 1 == 1, "set {set:#014b} gave {i}");
            }
        }
    }

    fn table() -> KindTable {
        use crate::ids::id;
        KindTable::new(&[id::COPPER, id::SILVER, id::GOLD]).expect("three kinds with card files")
    }

    fn slot(i: usize) -> Slot {
        Slot::new(i).expect("below MAX_KINDS")
    }

    #[test]
    fn a_draw_event_lays_its_cards_out_by_slot() {
        let kinds = table();
        let pool = Counts::default().with(slot(0), 2).with(slot(2), 3);
        let ev = DrawEvent { player: Player::P1, kind: DrawKind::Top, kinds: &kinds, pool: &pool };
        assert_eq!(ev.total(), 5);
        assert_eq!(ev.player(), Player::P1);
        assert_eq!(ev.kind(), DrawKind::Top);
        let laid: Vec<usize> = (0..5).map(|r| ev.nth(r).0.index()).collect();
        assert_eq!(laid, [0, 0, 2, 2, 2]);
        assert_eq!(ev.nth(9), DrawPick(slot(2)), "past the end: the last kind");
        assert_eq!(ev.find(crate::ids::id::GOLD), Some(DrawPick(slot(2))));
        assert_eq!(ev.find(crate::ids::id::SILVER), None, "none left");
        let mut each = Vec::new();
        ev.each(&mut |id, n, pick| each.push((id, n, pick)));
        assert_eq!(
            each,
            [(crate::ids::id::COPPER, 2, DrawPick(slot(0))), (crate::ids::id::GOLD, 3, DrawPick(slot(2)))]
        );
    }
}
