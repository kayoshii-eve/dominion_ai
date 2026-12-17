//! Runs the independent indices of a check on several threads, and hands the results back in
//! index order, so that the caller merges them as one thread would have built them.
//!
//! The indices `0..n` are cut into contiguous ranges, several per thread, and the threads take
//! the ranges one after the other. Which thread ran a range does not show in the result, and the
//! cut does not decide what a merge reads: the caller merges sums, maxima and keyed sums, which
//! do not depend on where the ranges end, and the first failure of the first range that has one.

use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The most threads a check starts by default.
const DEFAULT_CAP: usize = 12;

/// Ranges cut per thread, so that a thread that drew slow games does not leave the others idle.
const RANGES_PER_THREAD: u64 = 16;

/// A worker's stack: a thread built here does not inherit the main thread's 8 MiB.
const STACK_BYTES: usize = 64 << 20;

/// The worker count: `CHECK_THREADS` when it is set, else the machine's available parallelism,
/// at most 12.
///
/// # Panics
/// When `CHECK_THREADS` is set to anything but a positive integer.
pub fn threads() -> usize {
    match std::env::var("CHECK_THREADS") {
        Ok(v) => match v.trim().parse::<usize>() {
            Ok(n) if n > 0 => n,
            _ => panic!("CHECK_THREADS must be a positive integer, not {v:?}"),
        },
        Err(std::env::VarError::NotPresent) => {
            std::thread::available_parallelism().map_or(1, |n| n.get()).min(DEFAULT_CAP)
        }
        Err(e) => panic!("CHECK_THREADS must be a positive integer: {e}"),
    }
}

/// Contiguous, non-empty ranges that cover `0..n` in order.
pub fn ranges(n: u64, threads: usize) -> Vec<Range<u64>> {
    let size = n.div_ceil((threads as u64).saturating_mul(RANGES_PER_THREAD).max(1)).max(1);
    (0..n.div_ceil(size)).map(|k| k * size..((k + 1) * size).min(n)).collect()
}

/// `f` applied to every range on `threads` workers (at least one), the results in range order.
/// A panic in `f` stops the call with that panic once every worker has ended.
pub fn map<T: Send>(ranges: &[Range<u64>], threads: usize, f: impl Fn(Range<u64>) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let k = next.fetch_add(1, Ordering::Relaxed);
            let Some(range) = ranges.get(k) else { break done };
            done.push((k, f(range.clone())));
        }
    };
    let mut done: Vec<(usize, T)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads.clamp(1, ranges.len().max(1)))
            .map(|_| {
                std::thread::Builder::new()
                    .stack_size(STACK_BYTES)
                    .spawn_scoped(scope, work)
                    .expect("a worker thread starts")
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    done.sort_by_key(|&(k, _)| k);
    done.into_iter().map(|(_, t)| t).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every size and thread count: the ranges are non-empty, in order, and cover `0..n` once.
    #[test]
    fn ranges_cover_the_indices_once_in_order() {
        for n in (0..300).chain([1000, 3000, 60_000]) {
            for threads in 1..=13 {
                let ranges = ranges(n, threads);
                let mut next = 0;
                for r in &ranges {
                    assert!(r.start == next && r.end > r.start, "{n} {threads} {r:?}");
                    next = r.end;
                }
                assert_eq!(next, n, "{n} {threads}");
                assert!(ranges.len() as u64 <= (threads as u64 * RANGES_PER_THREAD).max(1), "{n} {threads}");
            }
        }
    }

    /// The results come back in range order whatever the worker count, also with fewer ranges
    /// than workers and with none.
    #[test]
    fn results_come_back_in_range_order() {
        for n in [0, 1, 2, 5, 23, 500] {
            for threads in [1, 2, 3, 7] {
                let ranges = ranges(n, threads);
                let sums = map(&ranges, threads, |r| r.sum::<u64>());
                let expected: Vec<u64> = ranges.iter().cloned().map(|r| r.sum()).collect();
                assert_eq!(sums, expected, "{n} {threads}");
            }
        }
    }

    #[test]
    #[should_panic(expected = "planted")]
    fn a_panic_in_a_worker_stops_the_call() {
        let ranges = ranges(10, 2);
        map(&ranges, 2, |r| assert!(r.start != 3, "planted"));
    }
}
