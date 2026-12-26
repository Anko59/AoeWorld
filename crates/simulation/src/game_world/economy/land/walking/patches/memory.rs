//! Claims, winning patches and the current catalog share immutable geography.
//! The catalog can be replaced while older claims still use their own copies.
use super::{Claim, Owners, Patch, PatchCatalog, PatchData, PatchOwners};
use crate::game_world::changes::memory::{tree, vector};
use std::sync::Arc;

#[derive(Default)]
pub(in super::super) struct Geography {
    seen: std::collections::HashSet<*const PatchData>,
    pub(in super::super) bytes: usize,
}

impl Geography {
    fn record(&mut self, patch: &Patch) {
        if !self.seen.insert(Arc::as_ptr(&patch.data)) {
            return;
        }
        let data = &patch.data;
        self.bytes +=
            size_of::<PatchData>() + 2 * size_of::<usize>() + std::mem::size_of_val(&*data.tiles);
        if let Some(clearings) = data.clearings.get() {
            self.bytes += std::mem::size_of_val(&**clearings)
                + clearings
                    .iter()
                    .map(|tiles| std::mem::size_of_val(&**tiles))
                    .sum::<usize>();
        }
        if let Some(ids) = data.tree_ids.get() {
            self.bytes += 2 * size_of::<usize>() + std::mem::size_of_val(&**ids);
        }
    }

    pub(in super::super) fn claims(&mut self, claims: &[Claim]) {
        for claim in claims {
            self.record(&claim.patch);
        }
    }
}

impl PatchOwners {
    pub(in super::super) fn storage_bytes(&self, geography: &mut Geography) -> usize {
        for winner in self.winners.values() {
            geography.record(&winner.patch);
        }
        tree(&self.winners)
            + tree(&self.tiles)
            + self.tiles.len() * (size_of::<Owners>() + 2 * size_of::<usize>())
            + self
                .tiles
                .values()
                .map(|block| match &**block {
                    Owners::One { .. } => 0,
                    Owners::Mixed(ids) => std::mem::size_of_val(&**ids),
                })
                .sum::<usize>()
    }
}

impl PatchCatalog {
    pub(in super::super) fn storage_bytes(&self, geography: &mut Geography) -> usize {
        for patch in &self.patches {
            geography.record(patch);
        }
        tree(&self.blocks) + vector(&self.patches)
    }
}

#[cfg(test)]
mod tests;
