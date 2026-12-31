use super::GameWorld;
use crate::Terrain;
use aoe_map::{
    Depletion, ResourceNode, ResourceOverlay, ResourceOverlayError, ResourceOverlaySnapshot,
};

pub(crate) mod regeneration;

/// An exclusive, validated mutation. Dropping it preserves the live world.
/// The server can persist `snapshot()` before calling the infallible commit.
pub struct PreparedResourceDepletion<'a> {
    world: &'a mut GameWorld,
    depletion: Depletion,
    previous_revision: u64,
    node: ResourceNode,
}

impl PreparedResourceDepletion<'_> {
    /// Simulation tick at which this mutation would commit.
    pub fn tick(&self) -> aoe_core::Tick {
        self.world.tick()
    }

    pub fn previous_revision(&self) -> u64 {
        self.previous_revision
    }

    pub fn snapshot(&self, content_hash: [u8; 32]) -> ResourceOverlaySnapshot {
        // Built on demand: most consumers never persist, and cloning the
        // overlay for each harvest would cost O(touched resources) per hit.
        let Terrain::Map { overlay, .. } = &self.world.terrain else {
            unreachable!("prepared mutation exclusively borrows a map world");
        };
        let mut next = overlay.clone();
        next.apply_depletion(&self.depletion);
        let mut snapshot = next.snapshot(content_hash);
        let mut recovery = self.world.economy.resource_recovery.clone();
        self.world
            .update_resource_recovery(&mut recovery, self.node, self.depletion);
        recovery.write_snapshot(&mut snapshot, self.world.tick.0, self.world.config.tick_hz);
        snapshot
    }

    pub fn commit(self) -> Depletion {
        let Terrain::Map { overlay, .. } = &mut self.world.terrain else {
            unreachable!("prepared mutation exclusively borrows a map world");
        };
        overlay.apply_depletion(&self.depletion);
        // Mirrors the overlay's navigation toggle: regrowth from zero re-blocks
        // the tile for any object kind (trees, bushes, shoals).
        if self.depletion.added > 0 && self.depletion.remaining == self.depletion.added {
            self.world.collision_closed(resource_area(self.node.id));
        } else if self.depletion.became_nonblocking {
            self.world
                .collision_opened(resource_area(self.depletion.id));
        }
        self.world
            .record_observed_resource(self.depletion.id, self.depletion.remaining);
        if self.depletion.remaining == 0 {
            self.world
                .economy
                .gatherers
                .wake_target(crate::game_world::economy::WorkTarget::Node(
                    self.depletion.id,
                ));
        }
        let mut recovery = std::mem::take(&mut self.world.economy.resource_recovery);
        self.world
            .update_resource_recovery(&mut recovery, self.node, self.depletion);
        self.world.economy.resource_recovery = recovery;
        self.depletion
    }
}

impl GameWorld {
    /// Next resource recovery deadline on the simulation clock.
    pub fn resource_recovery_deadline(&self) -> Option<aoe_core::Tick> {
        self.economy
            .resource_recovery
            .next_deadline()
            .map(aoe_core::Tick)
    }

    pub fn resource_revision(&self) -> Option<u64> {
        let Terrain::Map { overlay, .. } = &self.terrain else {
            return None;
        };
        Some(overlay.revision())
    }

    pub fn resource_snapshot(&self, content_hash: [u8; 32]) -> Option<ResourceOverlaySnapshot> {
        let Terrain::Map { overlay, .. } = &self.terrain else {
            return None;
        };
        let mut snapshot = overlay.snapshot(content_hash);
        self.economy.resource_recovery.write_snapshot(
            &mut snapshot,
            self.tick.0,
            self.config.tick_hz,
        );
        Some(snapshot)
    }

    /// Restore only before spawning units, so restored obstacles cannot cover
    /// an occupied position. The caller supplies the immutable package hash.
    pub fn restore_resources(
        &mut self,
        snapshot: &ResourceOverlaySnapshot,
        content_hash: [u8; 32],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), ResourceOverlayError> {
        self.restore_resources_at(snapshot, content_hash, cancelled, self.tick.0)
    }

    pub(super) fn restore_resources_at(
        &mut self,
        snapshot: &ResourceOverlaySnapshot,
        content_hash: [u8; 32],
        cancelled: &dyn Fn() -> bool,
        tick: u64,
    ) -> Result<(), ResourceOverlayError> {
        if !self.units.is_empty() || !self.economy.buildings.is_empty() {
            return Err(ResourceOverlayError::InvalidSnapshot);
        }
        let Terrain::Map { generator, overlay } = &mut self.terrain else {
            return Err(ResourceOverlayError::WrongMap);
        };
        let replacement =
            ResourceOverlay::from_snapshot(snapshot, content_hash, generator, cancelled)?;
        let recovery = regeneration::ResourceRecovery::from_snapshot(
            snapshot,
            &replacement,
            tick,
            self.config.tick_hz,
        )
        .ok_or(ResourceOverlayError::InvalidSnapshot)?;
        *overlay = replacement;
        self.economy.resource_recovery = recovery;
        if let Ok(cache) = self.resource_chunks.get_mut() {
            cache.clear();
        }
        self.navigation_cache.clear();
        self.economy
            .water_ground
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        self.economy.land_samples.clear();
        self.economy.step_masks.clear();
        self.economy.work_positions.clear();
        self.combat.ground.changed_everywhere();
        self.clearance.clear();
        Ok(())
    }

    pub fn prepare_resource_depletion(
        &mut self,
        id: u64,
        requested: u16,
    ) -> Result<PreparedResourceDepletion<'_>, ResourceOverlayError> {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return Err(ResourceOverlayError::UnknownResource);
        };
        let previous_revision = overlay.revision();
        let node = overlay
            .resource_by_id_with_cancel(generator, id, &|| false)?
            .ok_or(ResourceOverlayError::UnknownResource)?;
        let depletion = overlay.plan_resolved_depletion(node, requested)?;
        Ok(PreparedResourceDepletion {
            world: self,
            depletion,
            previous_revision,
            node,
        })
    }

    pub(super) fn resource_collision_changed(&mut self) {
        self.management_resources_changed();
        self.navigation_cache.clear();
        self.economy
            .water_ground
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        self.economy.land_samples.clear();
        self.economy.step_masks.clear();
        self.regions_changed_everywhere();
        self.economy.army_orders.forget_walks();
        self.economy.work_positions.clear();
        self.combat.ground.changed_everywhere();
        self.clearance.clear();
        for index in 0..self.units.len() {
            self.invalidate_route_planner(index);
            self.set_movement_error(index, None);
        }
    }

    /// Ground became walkable (a resource exhausted, a building removed, a
    /// gate opened). Keep planned routes and searches unless the opening
    /// can invalidate a suspended reverse flood's sealed-destination proof.
    /// Restart those planners through the scheduler's normal budget; clearing
    /// every planner whenever a tree fell caused the long-game freeze.
    /// Only the subscribed units are visited, never every unit.
    pub(crate) fn collision_opened(&mut self, area: aoe_core::TileRect) {
        let _span = self
            .planning_probe
            .as_ref()
            .and_then(|probe| probe.cache_span());
        self.invalidate_collision_caches(area);
        self.reopen_attack_plans(area);
        if let Some(areas) = &mut self.collision_subscribers.opening {
            areas.push(area);
            return;
        }
        self.finish_opened(&[area]);
    }

    /// The same for ground that opens while `open` runs: woodcutters fell many
    /// trees in one tick. Until its end a cached answer may miss a way that
    /// opened on this very tick.
    pub(crate) fn opening_together(&mut self, open: impl FnOnce(&mut Self)) {
        self.collision_subscribers.opening = Some(Vec::new());
        open(self);
        let areas = self.collision_subscribers.opening.take();
        let areas = areas.unwrap_or_default();
        if areas.is_empty() {
            return;
        }
        let _span = self.part_span("gather_opened");
        self.navigation_cache.invalidate_all(&areas);
        self.economy.work_positions.invalidate_all(&areas);
        self.finish_opened(&areas);
    }

    fn finish_opened(&mut self, areas: &[aoe_core::TileRect]) {
        let mut visited = self.clear_affected_planners(areas, true);
        visited += self.clear_movement_errors();
        // Opened ground can make a refused target reachable.
        let memos = std::mem::take(&mut self.collision_subscribers.memos);
        visited += memos.len();
        for id in memos {
            if let Some(&index) = self.lookup.get(&id) {
                self.units[index].unreachable_memo = None;
            }
        }
        self.passes
            .record(crate::game_world::Pass::CollisionOpened, visited);
        #[cfg(test)]
        for &area in areas {
            self.assert_collision_subscribers_complete(area, true);
        }
    }

    /// `area` became blocked (a building placed, a gate closed): only the
    /// planners whose search or planned route touches it are planned again.
    pub(crate) fn collision_closed(&mut self, area: aoe_core::TileRect) {
        let _span = self
            .planning_probe
            .as_ref()
            .and_then(|probe| probe.cache_span());
        self.invalidate_collision_caches(area);
        self.army_ground_closed(area);
        self.discard_attack_plans();
        if let Some(areas) = &mut self.collision_subscribers.closing {
            areas.push(area);
            return;
        }
        self.finish_closed(&[area]);
    }

    /// Ground that closes while `close` runs is looked up in every cache and
    /// planner once, at its end: a forest that regrows closes thousands of
    /// tiles in one tick. `close` itself may ask for no route or work place.
    pub(crate) fn closing_together(&mut self, close: impl FnOnce(&mut Self)) {
        self.collision_subscribers.closing = Some(Vec::new());
        close(self);
        let areas = self.collision_subscribers.closing.take();
        let areas = areas.unwrap_or_default();
        if areas.is_empty() {
            return;
        }
        self.navigation_cache.invalidate_all(&areas);
        self.economy.work_positions.invalidate_all(&areas);
        self.finish_closed(&areas);
    }

    fn finish_closed(&mut self, areas: &[aoe_core::TileRect]) {
        self.army_ground_closed(areas);
        let visited = self.clear_affected_planners(areas, false) + self.clear_movement_errors();
        self.passes
            .record(crate::game_world::Pass::CollisionClosed, visited);
        #[cfg(test)]
        for &area in areas {
            self.assert_collision_subscribers_complete(area, false);
        }
    }

    fn invalidate_collision_caches(&mut self, area: aoe_core::TileRect) {
        self.economy
            .water_ground
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .invalidate(area);
        self.economy.land_samples.invalidate(area);
        self.economy.step_masks.invalidate(area);
        self.economy.gatherers.notify_walker_ground(area);
        self.wake_queue_ground(area);
        let subscribers = &self.collision_subscribers;
        if subscribers.closing.is_none() && subscribers.opening.is_none() {
            self.navigation_cache.invalidate_all(&[area]);
            self.economy.work_positions.invalidate_all(&[area]);
        }
        self.regions_changed(area);
        self.combat.ground.changed(area);
        self.clearance.invalidate(area);
    }

    /// Check the compact subscription before reading a unit or walking a
    /// route. Proofs and searches have no such shortcut. Clear in unit
    /// order, as in the full scan, and count every subscription visited.
    fn clear_affected_planners(&mut self, areas: &[aoe_core::TileRect], opened: bool) -> usize {
        let holders = &self.collision_subscribers.planners;
        let visited = holders.len();
        let found = holders.par_filter_map(|id, bounds| {
            if let Some(b) = bounds
                && (opened
                    || !areas.iter().any(|a| {
                        a.min.x < b.max.x
                            && a.max.x > b.min.x
                            && a.min.y < b.max.y
                            && a.max.y > b.min.y
                    }))
            {
                return None;
            }
            let Some(&index) = self.lookup.get(&id) else {
                return Some(Err(id));
            };
            let planner = self.units[index].planner.as_deref()?;
            let invalid = areas.iter().any(|&area| {
                if opened {
                    planner.opening_invalidates_proof(area)
                } else {
                    planner.touches(area)
                }
            });
            invalid.then_some(Ok(index))
        });
        let mut cleared = Vec::new();
        for result in found {
            match result {
                Ok(index) => cleared.push(index),
                Err(id) => {
                    self.collision_subscribers.planners.remove(&id);
                }
            }
        }
        cleared.sort_unstable();
        for index in cleared {
            self.invalidate_route_planner(index);
        }
        visited
    }

    fn clear_movement_errors(&mut self) -> usize {
        let errors = std::mem::take(&mut self.collision_subscribers.errors);
        let visited = errors.len();
        for id in errors {
            if let Some(&index) = self.lookup.get(&id) {
                self.units[index].last_movement_error = None;
            }
        }
        visited
    }

    /// Sets a unit's movement error; an error subscribes it to the next
    /// collision change, which clears it.
    pub(crate) fn set_movement_error(
        &mut self,
        index: usize,
        error: Option<crate::GameWorldError>,
    ) {
        self.units[index].last_movement_error = error;
        let id = self.units[index].state.id;
        if error.is_some() {
            self.economy.gatherers.wake_walking(id);
            self.collision_subscribers.errors.insert(id);
        } else {
            self.collision_subscribers.errors.remove(&id);
        }
    }

    /// Test oracle: the full unit scan this replaced would change nothing more.
    #[cfg(test)]
    fn assert_collision_subscribers_complete(&self, area: aoe_core::TileRect, opened: bool) {
        for unit in self.units.oracle_slice() {
            let id = unit.state.id;
            assert!(
                unit.planner.as_deref().is_none_or(|planner| {
                    if opened {
                        !planner.opening_invalidates_proof(area)
                    } else {
                        !planner.touches(area)
                    }
                }),
                "{id:?} kept an invalidated planner"
            );
            assert!(unit.last_movement_error.is_none(), "{id:?} kept its error");
            assert!(
                !opened || unit.unreachable_memo.is_none(),
                "{id:?} kept its memo"
            );
            assert_eq!(
                unit.planner.is_some(),
                self.collision_subscribers.planners.contains_key(&id),
                "{id:?} planner subscription"
            );
        }
    }
}

/// The units a collision change can affect: planner holders (their search
/// or route may cross the area), and the units holding a movement error or
/// an unreachable memo (cleared on openings). Entries leave with their state
/// or their unit, so storage is bounded by the live unit slots.
#[derive(Debug, Default)]
pub(crate) struct CollisionSubscribers {
    /// Ground closed so far, while `closing_together` runs.
    closing: Option<Vec<aoe_core::TileRect>>,
    /// Ground opened so far, while `opening_together` runs.
    opening: Option<Vec<aoe_core::TileRect>>,
    /// Only closures inside the stored rectangle can affect a paid
    /// route. A planner with a proof or a frontier stores no rectangle.
    pub(crate) planners: crate::game_world::IdMap<Option<aoe_core::TileRect>>,
    pub(crate) errors: crate::game_world::IdTree,
    pub(crate) memos: crate::game_world::IdTree,
}

/// The ground a resource node blocks: its tile (natural and starting node
/// identities both encode it), with a tile of margin.
pub(crate) fn resource_area(id: u64) -> aoe_core::TileRect {
    let x = ((id >> 1) & 0x3_ffff) as i32;
    let y = ((id >> 19) & 0x3_ffff) as i32;
    aoe_core::TileRect::new(
        aoe_core::TileCoord::new(x - 1, y - 1),
        aoe_core::TileCoord::new(x + 2, y + 2),
    )
}

#[cfg(test)]
mod tests;
