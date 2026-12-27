//! Versioned chunks (#1524 W4 item 1). Every 32-tile chunk carries the stamp
//! of its last ground or gate edit; every kept answer carries the chunks it
//! read, its witness. An answer stands while none of them changed since it
//! was proved, so an edit elsewhere on the map no longer drops it, as one
//! global generation did (#978: in a busy game some ground changes nearly
//! every tick).
//!
//! The stamps are a pure cache of edit order: they never reach a hash, and
//! an answer they keep is the answer a fresh search on today's ground gives.
use super::super::SUPER;

/// Witnesses that read more chunks keep only their super-chunks: coarser,
/// but a continent-wide flood then costs a few words instead of a list.
const FINE_LIMIT: usize = 512;

/// The chunks of one super-chunk.
const PAGE: usize = (SUPER * SUPER) as usize;

/// The chunks an answer read, and the edit clock when it last held.
#[derive(Clone, Debug)]
pub(in super::super) struct Witness {
    stamp: u64,
    shape: Shape,
}

#[derive(Clone, Debug)]
enum Shape {
    /// Super-chunks read, each with the end of its chunks in `chunks`.
    Fine {
        supers: Box<[(u32, u32)]>,
        chunks: Box<[u32]>,
    },
    /// Only the super-chunks: any edit inside one voids the answer.
    Coarse(Box<[u32]>),
    /// Proved from map-wide state: any edit anywhere voids the answer.
    Whole,
}

/// The edit clock of one region layer.
#[derive(Debug, Default)]
pub(in super::super) struct Stamps {
    /// Edits so far; a witness taken at `clock` has seen every one of them.
    clock: u64,
    /// Witnesses taken before this are void: everything changed at once.
    floor: u64,
    /// The last edit inside each super-chunk.
    supers: Vec<u64>,
    /// The last edit of each chunk, by super-chunk. Only edited ones have a
    /// page: every realm carries a layer, and sees little of a large map.
    pages: Vec<Option<Box<[u64; PAGE]>>>,
    chunks_x: i32,
    chunks_y: i32,
}

impl Stamps {
    pub(in super::super) fn new(chunks_x: i32, chunks_y: i32) -> Self {
        Self {
            chunks_x,
            chunks_y,
            ..Self::default()
        }
    }

    fn super_of(&self, chunk: u32) -> u32 {
        let (cx, cy) = (chunk as i32 % self.chunks_x, chunk as i32 / self.chunks_x);
        let supers_x = (self.chunks_x + SUPER - 1) / SUPER;
        ((cy / SUPER) * supers_x + cx / SUPER) as u32
    }

    /// Where a chunk's stamp lies on its super-chunk's page.
    fn on_page(&self, chunk: u32) -> usize {
        let (cx, cy) = (chunk as i32 % self.chunks_x, chunk as i32 / self.chunks_x);
        ((cy % SUPER) * SUPER + cx % SUPER) as usize
    }

    /// One edit that changed `chunks`. The stamps are allocated where edits
    /// come, so a layer nothing edits carries none.
    pub(in super::super) fn edit(&mut self, chunks: impl IntoIterator<Item = u32>) {
        self.clock += 1;
        if self.supers.is_empty() {
            let supers_x = (self.chunks_x + SUPER - 1) / SUPER;
            let supers_y = (self.chunks_y + SUPER - 1) / SUPER;
            let count = (supers_x * supers_y).max(0) as usize;
            self.supers = vec![0; count];
            self.pages = vec![None; count];
        }
        let count = (self.chunks_x * self.chunks_y).max(0) as u32;
        for chunk in chunks.into_iter().filter(|&chunk| chunk < count) {
            let (at, place) = (self.super_of(chunk) as usize, self.on_page(chunk));
            self.supers[at] = self.clock;
            self.pages[at].get_or_insert_with(|| Box::new([0; PAGE]))[place] = self.clock;
        }
    }

    /// Super-chunks that carry the stamps of their chunks.
    #[cfg(test)]
    pub(in super::super) fn paged(&self) -> usize {
        self.pages.iter().flatten().count()
    }

    /// Everything may have changed: every witness taken so far is void.
    pub(in super::super) fn edit_all(&mut self) {
        self.clock += 1;
        self.floor = self.clock;
    }

    /// `chunks` and their eight neighbours: what a closed set of regions read
    /// besides itself (a crossing into a neighbour that is blocked, or whose
    /// labels another edit could join, is not in the set).
    pub(in super::super) fn dilated(&self, chunks: impl IntoIterator<Item = u32>) -> Vec<u32> {
        let mut out = Vec::new();
        for chunk in chunks {
            let (cx, cy) = (chunk as i32 % self.chunks_x, chunk as i32 / self.chunks_x);
            for y in (cy - 1).max(0)..=(cy + 1).min(self.chunks_y - 1) {
                for x in (cx - 1).max(0)..=(cx + 1).min(self.chunks_x - 1) {
                    out.push((y * self.chunks_x + x) as u32);
                }
            }
        }
        out
    }

    /// A witness of `chunks` (any order, repeats allowed) at today's clock.
    pub(in super::super) fn witness(&self, chunks: Vec<u32>) -> Witness {
        let mut keyed: Vec<(u32, u32)> = chunks
            .into_iter()
            .map(|chunk| (self.super_of(chunk), chunk))
            .collect();
        keyed.sort_unstable();
        keyed.dedup();
        let shape = if keyed.len() > FINE_LIMIT {
            let mut supers: Vec<u32> = keyed.iter().map(|&(at, _)| at).collect();
            supers.dedup();
            Shape::Coarse(supers.into_boxed_slice())
        } else {
            let mut supers: Vec<(u32, u32)> = Vec::new();
            for (index, &(at, _)) in keyed.iter().enumerate() {
                match supers.last_mut() {
                    Some((last, end)) if *last == at => *end = index as u32 + 1,
                    _ => supers.push((at, index as u32 + 1)),
                }
            }
            Shape::Fine {
                supers: supers.into_boxed_slice(),
                chunks: keyed.into_iter().map(|(_, chunk)| chunk).collect(),
            }
        };
        Witness {
            stamp: self.clock,
            shape,
        }
    }

    /// A witness that any edit voids, for answers proved from map-wide state.
    pub(in super::super) fn whole(&self) -> Witness {
        Witness {
            stamp: self.clock,
            shape: Shape::Whole,
        }
    }

    fn super_changed(&self, at: u32, since: u64) -> bool {
        self.supers.get(at as usize).is_some_and(|&s| s > since)
    }

    fn chunk_changed(&self, at: u32, chunk: u32, since: u64) -> bool {
        let page = self.pages.get(at as usize).and_then(Option::as_deref);
        page.is_some_and(|page| page[self.on_page(chunk)] > since)
    }

    /// True while nothing `witness` read has changed.
    #[cfg(test)]
    pub(in super::super) fn current(&self, witness: &mut Witness) -> bool {
        self.hold(witness).is_some()
    }

    /// `Some` while nothing `witness` read has changed: `Some(true)` when
    /// edits elsewhere came since it was last asked (one global generation
    /// would have dropped it). A witness that holds is moved to today's
    /// clock, so the next check costs nothing until another edit.
    pub(in super::super) fn hold(&self, witness: &mut Witness) -> Option<bool> {
        if witness.stamp < self.floor {
            return None;
        }
        if witness.stamp >= self.clock {
            return Some(false);
        }
        let since = witness.stamp;
        let held = match &witness.shape {
            Shape::Whole => false,
            Shape::Coarse(supers) => supers.iter().all(|&at| !self.super_changed(at, since)),
            Shape::Fine { supers, chunks } => {
                let mut start = 0;
                supers.iter().all(|&(at, end)| {
                    let range = start as usize..end as usize;
                    start = end;
                    !self.super_changed(at, since)
                        || chunks[range]
                            .iter()
                            .all(|&chunk| !self.chunk_changed(at, chunk, since))
                })
            }
        };
        if held {
            witness.stamp = self.clock;
        }
        held.then_some(true)
    }
}
