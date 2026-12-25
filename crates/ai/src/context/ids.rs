//! The ids of the units or buildings a decision sees, to prune the seat's
//! memory of those that are gone.
use std::collections::BTreeMap;

/// A set of ids, ascending. The view lists units and buildings by id, so
/// making it is one pass, and pruning a memory kept by id is one walk along
/// both: an ordered set asked about each remembered soldier searched its
/// tree once per soldier, at every decision.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ids(Vec<u32>);

impl Ids {
    pub fn new(ids: impl IntoIterator<Item = u32>) -> Self {
        let mut ids: Vec<u32> = ids.into_iter().collect();
        if !ids.is_sorted() {
            // The stable sort keeps the ascending run of the units and only
            // merges the garrisons listed after it.
            ids.sort();
        }
        ids.dedup();
        Self(ids)
    }

    pub fn contains(&self, id: u32) -> bool {
        self.0.binary_search(&id).is_ok()
    }

    /// Forget the entries of `memory` whose key is not one of these ids.
    pub fn prune<V>(&self, memory: &mut BTreeMap<u32, V>) {
        let mut at = 0;
        // `retain` visits the keys in ascending order, as the ids are.
        memory.retain(|id, _| {
            while self.0.get(at).is_some_and(|known| known < id) {
                at += 1;
            }
            self.0.get(at) == Some(id)
        });
    }
}
