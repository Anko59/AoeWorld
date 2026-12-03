use super::vectors::VectorFeature;
use crate::hydrology::{MAX_PAGE_FEATURES, MAX_PAGE_GEOMETRY_BYTES};
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// Prefer discharge and use stable reach and archive order for ties.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Rank(u64, Reverse<i64>, Reverse<usize>, Reverse<u64>);

impl Rank {
    pub(super) fn new(discharge: f64, id: i64, archive: usize, fid: u64) -> Self {
        Self(
            discharge.to_bits(),
            Reverse(id),
            Reverse(archive),
            Reverse(fid),
        )
    }
}

/// At global resolution a page can encounter tens of thousands of reaches.
/// Keep the strongest that fit the existing page feature and geometry bounds.
#[derive(Default)]
pub(super) struct RankedRivers {
    entries: BTreeMap<Rank, (usize, VectorFeature)>,
    bytes: usize,
}

impl RankedRivers {
    pub(super) fn can_improve(&self, rank: Rank) -> bool {
        !self.entries.contains_key(&rank)
            && (self.entries.len() < MAX_PAGE_FEATURES
                || self
                    .entries
                    .first_key_value()
                    .is_some_and(|(first, _)| *first < rank))
    }

    pub(super) fn insert(
        &mut self,
        rank: Rank,
        feature: VectorFeature,
        transient: usize,
        retained: usize,
    ) {
        let over_budget = |bytes: usize, count: usize| {
            count >= MAX_PAGE_FEATURES
                || bytes.saturating_add(transient).saturating_add(retained)
                    > MAX_PAGE_GEOMETRY_BYTES
        };
        let mut bytes = self.bytes;
        let mut remove = 0;
        for (previous, (size, _)) in &self.entries {
            if !over_budget(bytes, self.entries.len() - remove) || *previous >= rank {
                break;
            }
            bytes -= size;
            remove += 1;
        }
        if over_budget(bytes, self.entries.len() - remove) {
            return;
        }
        for _ in 0..remove {
            self.entries.pop_first();
        }
        self.entries.insert(rank, (retained, feature));
        self.bytes = bytes + retained;
    }

    pub(super) fn into_features(self) -> Vec<VectorFeature> {
        self.entries
            .into_values()
            .rev()
            .map(|(_, feature)| feature)
            .collect()
    }
}

#[cfg(test)]
#[path = "../tests/ranked_rivers.rs"]
mod tests;
