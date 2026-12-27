use super::*;
use rayon::prelude::*;
use std::sync::atomic::{AtomicUsize, Ordering};

fn with_width(n: usize, work: impl FnOnce() + Send) {
    rayon::ThreadPoolBuilder::new()
        .num_threads(n)
        .build()
        .unwrap()
        .install(work);
}

#[test]
fn small_batches_and_disabled_joins_stay_on_the_caller() {
    with_width(12, || {
        let me = std::thread::current().id();
        let same = || assert_eq!(me, std::thread::current().id());
        let none = workers::collect((0..0usize).into_par_iter().map(|_| same()), 1);
        assert!(none.is_empty());
        par_each_mut(&mut [0], |_| same());
        par_each_mut_with_grain(&mut [0; 7], 4, |_| same());
        par_map_each(&[0; 7], |_| same());
        check_groups(&[0; 63], |_| same());
        scan(&[0; 255], |_| same());
        scan(&[0; 1023], |_| same());
        par_map_into(255, &mut Vec::new(), |_| same());
        par_map_into_with_grain(15, 8, &mut Vec::new(), |_| same());
        join(false, same, same);
    });
}

#[test]
fn mutating_groups_visit_every_record_once_across_the_split() {
    for width in [1, 2, 4, 12] {
        with_width(width, move || {
            for len in [0, 7, 8, 9, 15, 16, 97, 1025] {
                let mut values: Vec<_> = (0..len).collect();
                par_each_mut_with_grain(&mut values, 4, |i| *i += 1);
                assert!(values.into_iter().eq(1..=len));
            }
        });
    }
}

#[test]
fn ordered_splits_reuse_storage_and_mutate_each_item_once() {
    for width in [1, 2, 4, 12] {
        with_width(width, move || {
            let mut out = Vec::with_capacity(4097);
            let start = out.as_ptr();
            for len in [0, 1, 255, 256, 257, 1024, 4097, 509] {
                par_map_into(len, &mut out, |i| {
                    assert_eq!(team::width(), width);
                    i.to_string()
                });
                assert_eq!(out.as_ptr(), start);
                assert_eq!(out.len(), len);
                par_each_mut(&mut out, |s| s.push('!'));
                let got = workers::collect(out.par_iter().cloned(), 1);
                assert!(got.iter().enumerate().all(|(i, s)| *s == format!("{i}!")));
            }
        });
    }
}

#[test]
fn nested_saturated_batches_finish_in_input_order() {
    for width in [1, 2, 4, 12] {
        with_width(width, move || {
            let start = (0..97).map(Box::new).collect::<Vec<_>>();
            let nested = workers::collect(
                start.into_par_iter().map(|i| {
                    assert_eq!(team::width(), width);
                    join(
                        true,
                        || *i,
                        || workers::collect((0..13usize).into_par_iter().map(|j| *i * 13 + j), 1),
                    )
                }),
                1,
            );
            for (i, (source, row)) in nested.into_iter().enumerate() {
                assert_eq!(i, source);
                assert_eq!(row, (i * 13..(i + 1) * 13).collect::<Vec<_>>());
            }
        });
    }
}

#[test]
fn either_branch_can_unwind_and_drop_borrowed_work_before_return() {
    struct Counted<'a>(&'a AtomicUsize);
    impl Drop for Counted<'_> {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    with_width(4, || {
        let drops = AtomicUsize::new(0);
        for at in [0, 1, 2, 21] {
            let failure = std::panic::catch_unwind(|| {
                let input = (0..25).map(|_| Counted(&drops)).collect::<Vec<_>>();
                workers::collect(
                    input.into_par_iter().enumerate().map(|(i, v)| {
                        assert_ne!(i, at, "test failure");
                        v
                    }),
                    1,
                )
            });
            assert!(failure.is_err());
            assert_eq!(drops.swap(0, Ordering::Relaxed), 25);
            assert_eq!(join(true, || 23, || 42), (23, 42));
        }
    });
}

#[test]
fn nested_sorts_preserve_all_rows_and_group_equal_keys() {
    let input = (0..100_003)
        .rev()
        .map(|n| (n % 11, n % 23, n))
        .collect::<Vec<_>>();
    let mut expected = input.clone();
    expected.sort_unstable();
    with_width(12, || {
        let mut rows = input;
        workers::sort_unstable_by_key(&mut rows, |r| (r.0, r.1));
        assert!(rows.is_sorted_by_key(|r| (r.0, r.1)));
        for group in rows.chunk_by_mut(|a, b| (a.0, a.1) == (b.0, b.1)) {
            group.sort_unstable_by_key(|r| r.2);
        }
        assert_eq!(rows, expected);
    });
}

#[test]
fn simultaneous_callers_share_the_limit_on_helpers() {
    let calls = AtomicUsize::new(0);
    let active = AtomicUsize::new(0);
    let most = AtomicUsize::new(0);
    let batch = || {
        with_width(4, || {
            let caller = std::thread::current().id();
            let rows = workers::collect(
                (0..513usize).into_par_iter().map(|n| {
                    let helper = std::thread::current().id() != caller;
                    if helper {
                        most.fetch_max(
                            active.fetch_add(1, Ordering::SeqCst) + 1,
                            Ordering::Relaxed,
                        );
                    }
                    calls.fetch_add(1, Ordering::Relaxed);
                    if helper {
                        active.fetch_sub(1, Ordering::SeqCst);
                    }
                    n
                }),
                1,
            );
            assert!(rows.into_iter().eq(0..513));
        });
    };
    std::thread::scope(|scope| {
        scope.spawn(batch);
        batch();
    });
    assert_eq!(calls.load(Ordering::Relaxed), 2 * 513);
    assert!(most.load(Ordering::Relaxed) < 4);
    assert_eq!(active.load(Ordering::Relaxed), 0);
}

#[test]
fn every_reserved_helper_gets_a_full_part_and_the_caller_owns_the_first() {
    #[track_caller]
    fn inspect(len: usize, requested: usize, producer: usize) {
        let at = std::panic::Location::caller();
        let site = format!("{}:{}", at.file(), at.line());
        let caller = std::thread::current().id();
        let id = AtomicUsize::new(0);
        let source = (0..len).into_par_iter().with_min_len(producer).map_init(
            || {
                (
                    id.fetch_add(1, Ordering::Relaxed),
                    std::thread::current().id(),
                )
            },
            |part, _| *part,
        );
        dispatch::start();
        let rows = workers::collect(source, requested);
        let totals = dispatch::finish();
        let observed = &totals[&site];
        assert_eq!(observed.calls, 1);
        assert_eq!(observed.items, len as u64);
        let grain = requested.max(producer);
        assert!(observed.widest < team::width());
        assert!(observed.widest < (len / grain).max(1));
        assert_eq!(rows.len(), len);
        let parts: Vec<_> = rows.chunk_by(|a, b| a.0 == b.0).collect();
        assert_eq!(parts[0][0].1, caller);
        assert!(parts.iter().all(|part| part.len() >= grain.min(len)));
        if observed.widest == 0 {
            assert_eq!(parts.len(), 1);
        } else {
            for part in &parts[1..=observed.widest] {
                assert_ne!(part[0].1, caller);
            }
        }
    }

    for width in [1, 2, 4, 12] {
        with_width(width, || {
            for len in [1, 15, 16, 31, 32, 33, 63, 64, 191, 192, 209, 2049] {
                inspect(len, 16, 1);
                inspect(len, 1, 16);
            }
        });
    }
}
