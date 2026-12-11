//! Incremental domain discovery. One block costs one ordinary search token.
use super::super::gathering::{BLOCK_TILES, ResourceSearchWork};
use super::{STEWARD_RULES, StewardWork, rules::Budget, snapshot::Snapshot};
use crate::{GameWorld, Terrain, TileVisibility};
use aoe_core::{EntityId, WorldPosition};
use aoe_map::{ObjectKind, ResourceKind, ResourceNode};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

const CANDIDATES: usize = 8;

#[derive(Clone, Debug, Default)]
pub(super) struct Search {
    after: usize,
    /// Queue order is authoritative: offered nodes rotate to the back, and
    /// new discoveries evict the oldest entry when this small queue is full.
    pub(super) candidates: [Vec<ResourceNode>; 4],
    dropoff_after: [Option<EntityId>; 4],
    /// At most 100 worker contexts, including prospective idle jobs. A failed
    /// admission never consumes a managed slot; eviction protects managed jobs.
    refused: BTreeMap<EntityId, [Option<u64>; 4]>,
}

impl Search {
    pub(super) fn forget_worker(&mut self, worker: EntityId) {
        self.refused.remove(&worker);
    }

    /// The discovered nodes, independent of their queue order.
    pub(super) fn candidate_digest(&self) -> u64 {
        self.candidates.iter().flatten().fold(0u64, |sum, node| {
            sum.wrapping_add(node.id.wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29))
        })
    }

    pub(super) fn clear_workers(&mut self) -> Vec<EntityId> {
        std::mem::take(&mut self.refused).into_keys().collect()
    }

    fn record_result(&mut self, worker: EntityId, kind: ResourceKind, node: u64, accepted: bool) {
        if accepted {
            if let Some(refused) = self.refused.get_mut(&worker) {
                refused[kind as usize] = None;
                if refused.iter().all(Option::is_none) {
                    self.refused.remove(&worker);
                }
            }
        } else {
            self.refused.entry(worker).or_insert([None; 4])[kind as usize] = Some(node);
        }
        debug_assert!(self.refused.len() <= STEWARD_RULES.max_villagers);
    }

    pub(super) fn update_hash(&self, h: &mut blake3::Hasher) {
        h.update(&(self.after as u64).to_le_bytes());
        h.update(&(self.refused.len() as u64).to_le_bytes());
        for (worker, refused) in &self.refused {
            h.update(&worker.0.to_le_bytes());
            for node in refused {
                h.update(&[u8::from(node.is_some())]);
                if let Some(node) = node {
                    h.update(&node.to_le_bytes());
                }
            }
        }
        for id in self.dropoff_after {
            h.update(&[u8::from(id.is_some())]);
            if let Some(id) = id {
                h.update(&id.0.to_le_bytes());
            }
        }
        for candidates in &self.candidates {
            h.update(&(candidates.len() as u64).to_le_bytes());
            for node in candidates {
                h.update(&node.id.to_le_bytes());
                h.update(&node.tile.x.to_le_bytes());
                h.update(&node.tile.y.to_le_bytes());
                h.update(&[node.kind as u8, node.object as u8, node.visual_variant]);
                h.update(&node.initial_amount.to_le_bytes());
            }
        }
    }
}

impl GameWorld {
    pub(super) fn steward_resource_result(
        &mut self,
        worker: EntityId,
        kind: ResourceKind,
        node: u64,
        accepted: bool,
        s: &mut Snapshot,
    ) {
        if self
            .economy
            .stewards
            .refusal_owners
            .get(&worker)
            .is_some_and(|owner| *owner != s.steward)
        {
            self.forget_steward_refusals(worker);
        }
        if !accepted {
            let home = &self.economy.steward_homes[&s.steward];
            if !home.resources.refused.contains_key(&worker)
                && home.resources.refused.len() >= STEWARD_RULES.max_villagers
            {
                // Fixed-size context replacement, never an admission cap. A
                // later productive idle villager may still obtain a real job.
                let evicted = home
                    .resources
                    .refused
                    .keys()
                    .find(|id| !home.workers.contains(*id))
                    .copied();
                let Some(evicted) = evicted else { return };
                self.forget_steward_refusals(evicted);
                s.home.resources.forget_worker(evicted);
            }
        }
        s.home.resources.record_result(worker, kind, node, accepted);
        if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
            home.resources.record_result(worker, kind, node, accepted);
        }
        if s.home.resources.refused.contains_key(&worker) {
            self.economy
                .stewards
                .refusal_owners
                .insert(worker, s.steward);
        } else {
            self.economy.stewards.refusal_owners.remove(&worker);
        }
    }

    /// Reverse lookup keeps release/death/manual cleanup independent of the
    /// number of active domains, including contexts of unclaimed idle workers.
    pub(super) fn forget_steward_refusals(&mut self, worker: EntityId) {
        if let Some(owner) = self.economy.stewards.refusal_owners.remove(&worker)
            && let Some(home) = self.economy.steward_homes.get_mut(&owner)
        {
            home.resources.forget_worker(worker);
        }
    }

    pub(super) fn steward_needs_discovery(&self, s: &Snapshot) -> bool {
        if !matches!(self.terrain, Terrain::Map { .. }) {
            return false;
        }
        let Some(priority) = self.steward_priority(s.player, s.home.settings.weights) else {
            return false;
        };
        let wanted = priority.kinds()[0];
        s.units.iter().any(|u| {
            self.steward_worker_idle(u.id, s.steward)
                || (self.steward_controller(u.id) == Some(s.steward)
                    && self
                        .gathering_kind(u.id)
                        .is_some_and(|kind| priority.improves(wanted, kind)))
        })
    }

    fn steward_node_in_domain(&self, n: ResourceNode, s: &Snapshot) -> bool {
        // Fish belong to boats and Docks; a walking fisher earns a fraction of
        // a Farmer and would stand in for Farms while Food runs dry.
        !matches!(n.object, ObjectKind::DeepFish | ObjectKind::ShoreFish)
            && WorldPosition::from_tile_center(n.tile).is_ok_and(|at| s.home.owns(at))
            && (self.realm_knows_map(s.player)
                || self.visibility(s.player, n.tile) != TileVisibility::Unexplored)
    }

    // Queue entries come from resolved map blocks. Only their amount can change.
    fn steward_node_available(&self, n: ResourceNode) -> bool {
        matches!(&self.terrain, Terrain::Map { overlay, .. } if overlay.resource_available(n))
    }

    pub(super) fn steward_node_known(&self, n: ResourceNode, s: &Snapshot) -> bool {
        self.steward_node_in_domain(n, s) && self.steward_node_available(n)
    }

    /// The worker can walk to `tile` without leaving this Steward's territory.
    pub(super) fn steward_can_walk_to(
        &self,
        worker: EntityId,
        tile: aoe_core::TileCoord,
        s: &Snapshot,
    ) -> bool {
        self.unit(worker).is_some_and(|u| {
            let from = u.position.tile_floor();
            self.walking_resource_reachable_in(worker, tile, |contact| {
                s.home.connects_contact(from, contact)
            })
        })
    }

    fn steward_node_eligible(&self, node: ResourceNode, worker: EntityId, s: &Snapshot) -> bool {
        self.steward_node_available(node) && self.steward_available_node_eligible(node, worker, s)
    }

    // Both nearest-resource finders check the overlay before calling us.
    fn steward_available_node_eligible(
        &self,
        node: ResourceNode,
        worker: EntityId,
        s: &Snapshot,
    ) -> bool {
        self.steward_node_in_domain(node, s)
            && s.avoid.is_none_or(|a| a.avoid_tile != Some(node.tile))
            && self.node_has_work_slot(node.id, worker)
            && self.steward_can_walk_to(worker, node.tile, s)
    }

    /// A completed camp is useful existing knowledge when the worker has
    /// moved away from its resource. Rotate stable IDs so a barren first camp
    /// cannot hide another, without resetting the domain block sweep.
    fn steward_camp_resource(
        &mut self,
        worker: EntityId,
        kind: ResourceKind,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> Option<ResourceNode> {
        let _span = self.steward_span("steward_j_camp_resource");
        let from = self.unit(worker)?.position.tile_floor();
        let anchors: Vec<_> = s
            .buildings
            .iter()
            .filter(|b| b.is_complete() && b.kind.accepts(kind))
            .collect();
        let anchor = if let Some(after) = s.home.resources.dropoff_after[kind as usize] {
            anchors
                .iter()
                .find(|b| b.id > after)
                .or_else(|| anchors.first())
        } else {
            anchors.iter().min_by_key(|b| {
                (
                    super::super::dropoff::ring_distance(b.footprint, from),
                    b.id,
                )
            })
        }?;
        budget.search(work);
        let (id, origin) = (anchor.id, anchor.footprint.min);
        s.home.resources.dropoff_after[kind as usize] = Some(id);
        if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
            home.resources.dropoff_after[kind as usize] = Some(id);
        }
        let mut counted = ResourceSearchWork::default();
        let nodes = self.nearest_resources_matching_counted::<CANDIDATES>(
            origin,
            kind,
            10,
            None,
            |node| self.steward_available_node_eligible(*node, worker, s),
            &mut counted,
        );
        work.resource_blocks += counted.blocks;
        budget.queried_nodes(work, counted.nodes);
        let node = nodes[0];
        if node.is_some() {
            s.offers[kind as usize] = nodes.into_iter().flatten().collect();
        }
        node
    }

    /// Stable center-out block identities are independent of worker positions.
    /// Every advance, including an empty or out-of-map block, spends a token.
    pub(super) fn steward_discover(
        &mut self,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> bool {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return false;
        };
        budget.search(work);
        // Keep full caches from permanently hiding later live candidates.
        for kind in super::priority::KINDS {
            let mut candidates = std::mem::take(&mut s.home.resources.candidates[kind as usize]);
            candidates.retain(|node| {
                budget.queried_nodes(work, 1);
                self.steward_node_known(*node, s)
            });
            s.home.resources.candidates[kind as usize] = candidates;
        }
        let center = s.home.center.tile_floor();
        let r = STEWARD_RULES.radius_tiles;
        let rings = (r as usize).div_ceil(BLOCK_TILES as usize) + 1;
        let count = (2 * rings + 1).pow(2);
        let cursor = s.home.resources.after % count;
        let (dx, dy) = block_offset(cursor);
        let block = (
            center.x.div_euclid(BLOCK_TILES) + dx,
            center.y.div_euclid(BLOCK_TILES) + dy,
        );
        s.home.resources.after = (cursor + 1) % count;
        work.resource_blocks += 1;
        let nodes = self.block_resource_nodes(generator, overlay, block);
        for node in nodes.iter().copied() {
            budget.queried_nodes(work, 1);
            self.steward_remember_fish(node, s, budget, work);
            if !self.steward_node_known(node, s) {
                continue;
            }
            let candidates = &mut s.home.resources.candidates[node.kind as usize];
            if candidates.iter().any(|old| {
                budget.queried_nodes(work, 1);
                old.id == node.id
            }) {
                continue;
            }
            if candidates.len() == CANDIDATES {
                candidates.remove(0);
            }
            candidates.push(node);
        }
        if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
            home.resources = s.home.resources.clone()
        }
        true
    }

    /// Each finder admission also funds a bounded pool of cache inspections;
    /// later workers can reuse known offers without another map query.
    pub(super) fn steward_resource(
        &mut self,
        worker: EntityId,
        kind: ResourceKind,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> Option<ResourceNode> {
        let _span = self.steward_span("steward_j_resource");
        let ore = matches!(kind, ResourceKind::Gold | ResourceKind::Stone);
        let from = self.unit(worker)?.position.tile_floor();
        for preference in if ore { 2..3 } else { 0..3 } {
            if preference == 1
                && let Some(node) = self.steward_camp_resource(worker, kind, s, budget, work)
            {
                return self.steward_offer_resource(worker, kind, Some(node), s, budget, work);
            }
            budget.search(work);
            let mut counted = ResourceSearchWork::default();
            let nodes = self.nearest_resources_matching_counted::<CANDIDATES>(
                from,
                kind,
                10,
                None,
                |node| {
                    self.steward_available_node_eligible(*node, worker, s)
                        && (preference > 0 || !self.tree_is_crowded(node, None))
                        && (preference > 1 || !self.steward_crosses_water(from, node.tile))
                },
                &mut counted,
            );
            work.resource_blocks += counted.blocks;
            budget.queried_nodes(work, counted.nodes);
            let local = nodes[0];
            if local.is_some() {
                s.offers[kind as usize] = nodes.into_iter().flatten().collect();
                return self.steward_offer_resource(worker, kind, local, s, budget, work);
            }
        }
        let refused = s
            .home
            .resources
            .refused
            .get(&worker)
            .and_then(|nodes| nodes[kind as usize]);
        let retained = self.steward_offer_resource(worker, kind, None, s, budget, work);
        if retained.is_some_and(|node| Some(node.id) != refused) {
            return retained;
        }
        let mut chosen = None;
        for node in &s.offers[kind as usize] {
            if !budget.inspect(work, 1) {
                break;
            }
            if Some(node.id) != refused && self.steward_node_eligible(*node, worker, s) {
                chosen = Some(*node);
                break;
            }
        }
        if let Some(node) = chosen {
            // Retain and rotate every offered node, even after a refused order.
            self.steward_offer_resource(worker, kind, Some(node), s, budget, work)
                .or(retained)
        } else if ore && retained.is_none() {
            if let Some(node) = self.steward_camp_resource(worker, kind, s, budget, work) {
                return self.steward_offer_resource(worker, kind, Some(node), s, budget, work);
            }
            None
        } else {
            retained
        }
    }

    /// Local and camp probes contribute knowledge to the same rotating queue.
    /// Prefer the probe unless this worker actually had that node refused.
    /// Other workers keep their own useful local/camp preferences.
    fn steward_offer_resource(
        &mut self,
        worker: EntityId,
        kind: ResourceKind,
        incoming: Option<ResourceNode>,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> Option<ResourceNode> {
        // Charge the entire pre-eviction queue even if we can answer early.
        if !budget.inspect(work, s.home.resources.candidates[kind as usize].len()) {
            return None;
        }
        let refused = s
            .home
            .resources
            .refused
            .get(&worker)
            .and_then(|nodes| nodes[kind as usize]);
        let mut candidates = std::mem::take(&mut s.home.resources.candidates[kind as usize]);
        let result = rotate_offer(&mut candidates, incoming, refused, |node| {
            self.steward_node_eligible(node, worker, s)
        });
        // Rotate even on a later ordinary refusal. Snapshot and live state
        // must agree before another worker or discovery step uses this queue.
        s.home.resources.candidates[kind as usize] = candidates;
        if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
            home.resources.candidates[kind as usize]
                .clone_from(&s.home.resources.candidates[kind as usize]);
        }
        result
    }
}

/// Each incoming node already passed eligibility for this worker. Apply FIFO
/// eviction before considering alternatives so a discarded node cannot win.
fn rotate_offer(
    candidates: &mut Vec<ResourceNode>,
    incoming: Option<ResourceNode>,
    refused: Option<u64>,
    mut eligible: impl FnMut(ResourceNode) -> bool,
) -> Option<ResourceNode> {
    let probe = incoming.map(|node| {
        if let Some(index) = candidates.iter().position(|old| old.id == node.id) {
            return (index, node);
        }
        if candidates.len() == CANDIDATES {
            candidates.remove(0);
        }
        candidates.push(node);
        (candidates.len() - 1, node)
    });
    let (index, node) = probe
        .filter(|(_, node)| Some(node.id) != refused)
        .or_else(|| {
            let mut fallback = None;
            for (index, node) in candidates.iter().copied().enumerate() {
                if Some(node.id) == refused {
                    fallback = Some((index, node));
                } else if eligible(node) {
                    return Some((index, node));
                }
            }
            probe.or_else(|| fallback.filter(|&(_, node)| eligible(node)))
        })?;
    candidates[index..].rotate_left(1);
    Some(node)
}

fn block_offset(index: usize) -> (i32, i32) {
    if index == 0 {
        return (0, 0);
    }
    let ring = index.isqrt().div_ceil(2);
    let offset = index - (2 * ring - 1).pow(2);
    let side = 2 * ring;
    let at = (offset % side) as i32;
    let r = ring as i32;
    match offset / side {
        0 => (-r + at, -r),
        1 => (r, -r + at),
        2 => (r - at, r),
        _ => (-r, r - at),
    }
}
