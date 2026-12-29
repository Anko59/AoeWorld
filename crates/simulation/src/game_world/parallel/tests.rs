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
