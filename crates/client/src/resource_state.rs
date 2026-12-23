#[cfg(test)]
use aoe_protocol::MAX_RESOURCE_CHANGES;
use aoe_protocol::{MAX_RESOURCE_CACHE, ResourceAmount, ResourceState};

mod felled;

#[cfg(test)]
#[path = "resource_state/tests/felled.rs"]
mod felled_tests;
#[cfg(test)]
#[path = "resource_state/tests/paging.rs"]
mod paging_tests;
#[cfg(test)]
#[path = "resource_state/tests/tree_stages.rs"]
mod tree_tests;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TreeStage {
    Full,
    Chopped,
    Stump,
    Hidden,
}

/// Independent of immutable chunk residency, so evicting terrain never
/// resurrects a depleted resource. Unknown state is hidden until synchronized.
#[derive(Default)]
pub struct ResourceStateCache {
    revision: Option<u64>,
    pending: Option<(u64, u64, usize, Vec<ResourceAmount>)>,
    amounts: Vec<ResourceAmount>,
    /// The starting nodes among `amounts`, by ID: every frame asks for them,
    /// and a late map has changed two hundred thousand other nodes.
    #[cfg(target_arch = "wasm32")]
    starting: Vec<(aoe_map::ResourceNode, u16)>,
    exhausted_at: std::collections::BTreeMap<u64, f64>,
    effect_order: std::collections::VecDeque<u64>,
    felled: felled::Felled,
    /// Counts what was applied or cleared: a new view resends the list under the
    /// revision it already had.
    applied: u64,
}

impl ResourceStateCache {
    pub fn memory_usage(&self) -> (usize, usize, usize) {
        (
            self.amounts.len(),
            self.amounts.capacity() * std::mem::size_of::<ResourceAmount>(),
            self.exhausted_at.len(),
        )
    }

    #[cfg(target_arch = "wasm32")]
    pub fn starting_nodes(&self) -> impl Iterator<Item = aoe_map::ResourceNode> + '_ {
        self.starting
            .iter()
            .filter(|(_, remaining)| *remaining > 0)
            .map(|(node, _)| *node)
    }
    /// Includes exhausted records, so discovery and depletion share exact IDs.
    #[cfg(target_arch = "wasm32")]
    pub fn starting_records(&self) -> impl Iterator<Item = aoe_map::ResourceNode> + '_ {
        self.starting.iter().map(|(node, _)| *node)
    }
    #[cfg(target_arch = "wasm32")]
    fn list_starting(&mut self) {
        let node = |amount: &ResourceAmount| {
            Some((
                aoe_map::ResourceNode::starting_from_id(amount.id)?,
                amount.remaining,
            ))
        };
        self.starting = self.amounts.iter().filter_map(node).collect();
    }
    #[cfg(target_arch = "wasm32")]
    fn change_starting(&mut self, changes: &[ResourceAmount]) {
        for change in changes {
            let Some(node) = aoe_map::ResourceNode::starting_from_id(change.id) else {
                continue;
            };
            let known = &mut self.starting;
            match known.binary_search_by_key(&change.id, |(node, _)| node.id) {
                Ok(at) => known[at].1 = change.remaining,
                Err(at) => known.insert(at, (node, change.remaining)),
            }
        }
    }
    pub fn clear(&mut self) {
        self.applied += 1;
        self.revision = None;
        self.pending = None;
        self.amounts.clear();
        #[cfg(target_arch = "wasm32")]
        self.starting.clear();
        self.exhausted_at.clear();
        self.effect_order.clear();
    }
    #[inline(never)]
    pub fn remaining(&self, id: u64, initial: u16) -> u16 {
        self.amounts
            .binary_search_by_key(&id, |value| value.id)
            .map_or(initial, |index| self.amounts[index].remaining)
    }
    pub fn visible(&self, id: u64) -> bool {
        self.revision.is_some() && self.remaining(id, 1) > 0
    }
    pub fn apply(&mut self, state: ResourceState) -> bool {
        self.apply_at(state, 0.0)
    }
    /// Local presentation time only; snapshots never replay historical effects.
    pub fn apply_at(&mut self, state: ResourceState, now_ms: f64) -> bool {
        if state.snapshot_page.is_some() {
            return self.apply_page(state);
        }
        self.pending = None;
        let snapshot = state.from_revision.is_none();
        let exhausted = state
            .changes
            .iter()
            .filter(|change| !snapshot && change.remaining == 0 && self.remaining(change.id, 1) > 0)
            .map(|change| change.id)
            .collect::<Vec<_>>();
        if !self.apply_amounts(state) {
            return false;
        }
        if snapshot {
            self.exhausted_at.clear();
            self.effect_order.clear();
        }
        self.expire_effects(now_ms);
        for id in exhausted {
            if self.effect_order.len() == 4096
                && let Some(oldest) = self.effect_order.pop_front()
            {
                self.exhausted_at.remove(&oldest);
            }
            self.exhausted_at.insert(id, now_ms);
            self.effect_order.push_back(id);
        }
        true
    }
    /// Cosmetic history expires even when no more resource messages arrive.
    pub fn expire_effects(&mut self, now_ms: f64) {
        self.exhausted_at.retain(|_, at| now_ms - *at < 3000.0);
        self.effect_order
            .retain(|id| self.exhausted_at.contains_key(id));
    }
    pub fn tree_stage(&self, id: u64, initial: u16, now_ms: f64) -> TreeStage {
        if self.revision.is_none() {
            return TreeStage::Hidden;
        }
        match self.remaining(id, initial) {
            0 if self
                .exhausted_at
                .get(&id)
                .is_some_and(|at| now_ms - at < 3000.0) =>
            {
                TreeStage::Stump
            }
            0 => TreeStage::Hidden,
            remaining if remaining < initial => TreeStage::Chopped,
            _ => TreeStage::Full,
        }
    }
    #[cfg(target_arch = "wasm32")]
    pub fn rendered_starting_nodes(
        &self,
        now_ms: f64,
    ) -> impl Iterator<Item = aoe_map::ResourceNode> + '_ {
        self.starting
            .iter()
            .filter(move |(node, remaining)| {
                *remaining > 0
                    || (node.kind == aoe_map::ResourceKind::Wood
                        && self.tree_stage(node.id, node.initial_amount, now_ms)
                            == TreeStage::Stump)
            })
            .map(|(node, _)| *node)
    }
    fn apply_page(&mut self, mut state: ResourceState) -> bool {
        if !state.valid() || self.revision.is_some_and(|old| state.revision < old) {
            return false;
        }
        let Some((offset, total)) = state.snapshot_page else {
            return false;
        };
        let mut pending = if offset == 0 {
            Vec::with_capacity(total as usize)
        } else {
            let Some((subscription, revision, count, amounts)) = self.pending.take() else {
                return false;
            };
            if subscription != state.subscription_revision
                || revision != state.revision
                || count != total as usize
                || amounts.len() != offset as usize
                || amounts
                    .last()
                    .zip(state.changes.first())
                    .is_some_and(|(a, b)| a.id >= b.id)
            {
                return false;
            }
            amounts
        };
        pending.append(&mut state.changes);
        if pending.len() < total as usize {
            self.pending = Some((
                state.subscription_revision,
                state.revision,
                total as usize,
                pending,
            ));
            return true;
        }
        state.changes = pending;
        state.snapshot_page = None;
        // Each page already passed the per-message bound; the assembled state
        // is retained data, validated here without pretending it is one frame.
        if state
            .changes
            .iter()
            .filter(|c| c.id & (1 << 37) == 0)
            .count() as u64
            > state.revision
        {
            return false;
        }
        self.amounts = state.changes;
        #[cfg(target_arch = "wasm32")]
        self.list_starting();
        self.applied += 1;
        self.revision = Some(state.revision);
        self.exhausted_at.clear();
        true
    }
    fn apply_amounts(&mut self, state: ResourceState) -> bool {
        if !state.valid()
            || self
                .revision
                .is_some_and(|revision| state.revision < revision)
            || state
                .from_revision
                .is_some_and(|from| self.revision != Some(from))
        {
            return false;
        }
        if state.from_revision.is_none() {
            self.amounts = state.changes;
            #[cfg(target_arch = "wasm32")]
            self.list_starting();
        } else {
            // Few nodes change at a time, and most are new to the list.
            let mut added = Vec::new();
            for change in &state.changes {
                if let Err(at) = self
                    .amounts
                    .binary_search_by_key(&change.id, |value| value.id)
                {
                    added.push((at, *change));
                }
            }
            if self.amounts.len() + added.len() > MAX_RESOURCE_CACHE {
                return false;
            }
            for change in &state.changes {
                if let Ok(at) = self
                    .amounts
                    .binary_search_by_key(&change.id, |value| value.id)
                {
                    self.amounts[at] = *change;
                }
            }
            // From the back, each stretch between two new nodes moves once.
            let mut end = self.amounts.len();
            if let Some(&(_, filler)) = added.first() {
                self.amounts.resize(end + added.len(), filler);
            }
            for (before, (at, change)) in added.into_iter().enumerate().rev() {
                self.amounts.copy_within(at..end, at + before + 1);
                self.amounts[at + before] = change;
                end = at;
            }
            #[cfg(target_arch = "wasm32")]
            self.change_starting(&state.changes);
        }
        self.applied += 1;
        self.revision = Some(state.revision);
        true
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[cfg(target_arch = "wasm32")]
#[path = "resource_state/tests/starting_nodes.rs"]
mod starting_tests;
