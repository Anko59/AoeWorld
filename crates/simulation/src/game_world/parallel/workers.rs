//! Drive Rayon's indexed producers and consumers on the tick's sleeping
//! helpers. This keeps the existing one-allocation, ordered collection into
//! disjoint slots. Neither splitting nor combining a result wakes a thread.
use super::team::Helpers;
use rayon::iter::{
    IndexedParallelIterator, ParallelExtend, ParallelIterator,
    plumbing::{Consumer, Folder, Producer, ProducerCallback, Reducer, UnindexedConsumer},
};
use std::{panic::Location, sync::Mutex};

/// Give every participant, including the caller, at least `grain` items
/// when sharing. Respect a larger minimum from the producer. Results
/// always have input order.
#[track_caller]
pub fn collect<I: IndexedParallelIterator>(input: I, grain: usize) -> Vec<I::Item> {
    let mut output = Vec::new();
    collect_into(input, grain, &mut output);
    output
}

#[track_caller]
pub(super) fn collect_into<I: IndexedParallelIterator>(
    input: I,
    grain: usize,
    out: &mut Vec<I::Item>,
) {
    out.clear();
    out.par_extend(Batch {
        input,
        site: Location::caller(),
        grain,
    });
}

/// A fork with just two branches. The caller runs the first one.
#[track_caller]
pub fn join<A: Send, B: Send>(
    fork: bool,
    left: impl FnOnce() -> A,
    right: impl FnOnce() -> B + Send,
) -> (A, B) {
    let Some(helpers) = Helpers::split(Location::caller(), 2, fork) else {
        return (left(), right());
    };
    let mut slot = [(Some(right), None)];
    let a = helpers.run(
        &mut slot,
        |part| {
            if let Some(run) = part.0.take() {
                part.1 = Some(run());
            }
        },
        left,
    );
    match slot {
        [(_, Some(b))] => (a, b),
        [(_, None)] => unreachable!("joined a branch without executing it"),
    }
}

struct Batch<I> {
    input: I,
    site: &'static Location<'static>,
    grain: usize,
}

// This private adapter is only used to extend a Vec. opt_len lets Rayon
// reserve the output and hand us a splittable consumer of exactly that size.
impl<I: IndexedParallelIterator> ParallelIterator for Batch<I> {
    type Item = I::Item;

    fn opt_len(&self) -> Option<usize> {
        Some(self.input.len())
    }

    fn drive_unindexed<C: UnindexedConsumer<I::Item>>(self, output: C) -> C::Result {
        let len = self.input.len();
        self.input.with_producer(Drive {
            len,
            output,
            site: self.site,
            grain: self.grain,
        })
    }
}

struct Drive<C> {
    len: usize,
    output: C,
    site: &'static Location<'static>,
    grain: usize,
}

struct Part<P, C, R> {
    input: Option<(P, C)>,
    result: Option<R>,
}

impl<T, C: Consumer<T>> ProducerCallback<T> for Drive<C> {
    type Output = C::Result;

    fn callback<P: Producer<Item = T>>(self, mut input: P) -> Self::Output {
        let mut output = self.output;
        // Only now do we know the producer's minimum. Use the same grain
        // for the reservation and for every seed and subsequent part.
        let grain = self.grain.max(input.min_len()).max(1);
        let Some(helpers) = Helpers::take(self.site, self.len, grain) else {
            return input.fold_with(output.into_folder()).complete();
        };
        // Enough parts to redistribute uneven searches, but independent of
        // population size. No idle worker loops looking for another queue.
        let width = helpers.count + 1;
        let pieces = (self.len / grain).min(width * 8);
        let mut parts = Vec::with_capacity(pieces);
        let mut reducers = Vec::with_capacity(pieces - 1);
        for at in 0..pieces - 1 {
            let size = self.len / pieces + usize::from(at < self.len % pieces);
            let (head, rest) = input.split_at(size);
            let (dest, tail, reduce) = output.split_at(size);
            parts.push(Part {
                input: Some((head, dest)),
                result: None,
            });
            reducers.push(reduce);
            (input, output) = (rest, tail);
        }
        parts.push(Part {
            input: Some((input, output)),
            result: None,
        });

        let (first, rest) = parts.split_at_mut(width);
        let (own, seeds) = first.split_at_mut(1);
        let next = (!rest.is_empty()).then(|| Mutex::new(rest.iter_mut()));
        let complete = |part: &mut Part<P, C, C::Result>| {
            let Some((source, dest)) = part.input.take() else {
                unreachable!("a part can only be taken once")
            };
            part.result = Some(source.fold_with(dest.into_folder()).complete());
        };
        let run = |first: &mut Part<P, C, C::Result>| {
            complete(first);
            let Some(next) = &next else { return };
            loop {
                let more = next.lock().unwrap_or_else(|e| e.into_inner()).next();
                let Some(part) = more else { break };
                complete(part);
            }
        };
        helpers.run(seeds, run, || run(&mut own[0]));

        // Each split took the head off the remaining tail. Rejoin in reverse
        // split order, even when the last part was finished first.
        let mut results = parts.into_iter().rev().map(|part| match part.result {
            Some(result) => result,
            None => unreachable!("all participants have joined"),
        });
        let Some(tail) = results.next() else {
            unreachable!("at least two participants")
        };
        reducers
            .into_iter()
            .rev()
            .zip(results)
            .fold(tail, |tail, (reduce, head)| reduce.reduce(head, tail))
    }
}

/// Width configured by the outer caller, also inside nested batches.
pub fn width() -> usize {
    super::team::width()
}

/// Sort independent halves on the same budget as the surrounding view.
/// A median split keeps both sides substantial even with many equal keys.
/// With no spare worker, use the standard in-place sort immediately.
#[track_caller]
pub fn sort_unstable_by_key<T: Send, K: Ord>(rows: &mut [T], key: impl Fn(&T) -> K + Sync) {
    sort(rows, &key, width(), Location::caller());
}

fn sort<T: Send, K: Ord>(
    rows: &mut [T],
    key: &(impl Fn(&T) -> K + Sync),
    lanes: usize,
    site: &'static Location<'static>,
) {
    let len = rows.len();
    let Some(helper) = Helpers::split(site, len, lanes > 1 && len >= 16_384) else {
        rows.sort_unstable_by_key(key);
        return;
    };
    let (left, _, right) = rows.select_nth_unstable_by_key(len / 2, key);
    helper.run(
        &mut [right],
        |part| sort(part, key, lanes / 2, site),
        || sort(left, key, lanes - lanes / 2, site),
    );
}
