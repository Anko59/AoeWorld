//! What the far view must know of trees beyond the prepared map: those that are
//! felled, and those the match itself placed around the starts. Told as what
//! changed since it last asked. A camera move resends every known amount, so
//! the far view would otherwise repaint its whole ground each time.
use super::ResourceStateCache;

/// Set on resources the match placed; the static ground does not show them.
const PLACED: u64 = 1 << 37;
/// The two bits of a placed resource that give its kind, and wood's value.
const KIND: u64 = 3 << 38;
const WOOD: u64 = 1 << 38;

#[derive(Default)]
pub(super) struct Felled {
    /// The cache's `applied` when it was last asked.
    applied: u64,
    felled: Vec<u64>,
    planted: Vec<u64>,
}

/// Tiles as `x, y` pairs.
#[derive(Debug, Default, Eq, PartialEq)]
pub struct FelledChange {
    pub felled: Vec<i32>,
    pub standing: Vec<i32>,
    /// Trees the match placed, felled or not, and those it holds no longer.
    pub planted: Vec<i32>,
    pub removed: Vec<i32>,
}

fn push(tiles: &mut Vec<i32>, id: u64) {
    tiles.extend([(id >> 1 & 0x3_ffff) as i32, (id >> 19 & 0x3_ffff) as i32]);
}

/// The tiles that joined and that left a list sorted by ID, which it replaces.
fn replace(known: &mut Vec<u64>, ids: Vec<u64>) -> [Vec<i32>; 2] {
    let [mut joined, mut left] = [const { Vec::new() }; 2];
    let mut before = known.iter().copied().peekable();
    for &id in &ids {
        while let Some(gone) = before.next_if(|&old| old < id) {
            push(&mut left, gone);
        }
        if before.next_if_eq(&id).is_none() {
            push(&mut joined, id);
        }
    }
    before.for_each(|gone| push(&mut left, gone));
    *known = ids;
    [joined, left]
}

fn placed_tree(id: u64) -> bool {
    id & (PLACED | KIND) == PLACED | WOOD
}

impl ResourceStateCache {
    /// What was felled, grew back or was found placed since the last call.
    pub fn felled_change(&mut self) -> Option<FelledChange> {
        if self.felled.applied == self.applied {
            return None;
        }
        self.felled.applied = self.applied;
        let (mut gone, mut trees) = (Vec::new(), Vec::new());
        for amount in &self.amounts {
            let placed = placed_tree(amount.id);
            if placed {
                trees.push(amount.id);
            }
            if amount.remaining == 0 && (placed || amount.id & PLACED == 0) {
                gone.push(amount.id);
            }
        }
        let [felled, standing] = replace(&mut self.felled.felled, gone);
        let [planted, removed] = replace(&mut self.felled.planted, trees);
        let change = FelledChange {
            felled,
            standing,
            planted,
            removed,
        };
        (change != FelledChange::default()).then_some(change)
    }
}
