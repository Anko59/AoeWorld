//! The tiles whose natural resource is used up, told to the far view as what
//! changed since it last asked. A camera move resends every known amount, so
//! the far view would otherwise repaint its whole ground each time.
use super::ResourceStateCache;

/// Set on resources the match placed; the static ground does not show them.
const PLACED: u64 = 1 << 37;

#[derive(Default)]
pub(super) struct Felled {
    /// The cache's `applied` when it was last asked.
    applied: u64,
    ids: Vec<u64>,
}

/// Tiles as `x, y` pairs.
#[derive(Debug, Default, Eq, PartialEq)]
pub struct FelledChange {
    pub felled: Vec<i32>,
    pub standing: Vec<i32>,
}

fn push(tiles: &mut Vec<i32>, id: u64) {
    tiles.extend([(id >> 1 & 0x3_ffff) as i32, (id >> 19 & 0x3_ffff) as i32]);
}

impl ResourceStateCache {
    /// What was felled or grew back since the last call.
    pub fn felled_change(&mut self) -> Option<FelledChange> {
        if self.felled.applied == self.applied {
            return None;
        }
        self.felled.applied = self.applied;
        let ids: Vec<u64> = self
            .amounts
            .iter()
            .filter(|amount| amount.remaining == 0 && amount.id & PLACED == 0)
            .map(|amount| amount.id)
            .collect();
        let mut change = FelledChange::default();
        let mut before = self.felled.ids.iter().copied().peekable();
        for &id in &ids {
            while let Some(gone) = before.next_if(|&old| old < id) {
                push(&mut change.standing, gone);
            }
            if before.next_if_eq(&id).is_none() {
                push(&mut change.felled, id);
            }
        }
        before.for_each(|gone| push(&mut change.standing, gone));
        self.felled.ids = ids;
        (change != FelledChange::default()).then_some(change)
    }
}
