//! Bounded local resource replacement ranked from the actual drop-off.
use super::super::VILLAGE_RULES;
use super::*;
use aoe_map::ResourceNode;

/// Gatherers on one tree beyond which automatic retargeting avoids it.
pub(crate) const AUTO_TREE_CUTTERS: usize = 2;
/// A woodcutter who finds no tree in the usual radius looks this many times as
/// far from the last one: a wood's edge moves away as it is cut.
/// A Steward sends its own to their next work itself.
const FARTHER_TREES: i32 = 2;

impl GameWorld {
    /// Whether an automatic pick should skip this tree for a freer one.
    pub(crate) fn tree_is_crowded(&self, n: &ResourceNode, own: Option<WorkTarget>) -> bool {
        n.kind == ResourceKind::Wood
            && self.economy.gatherers.count_target(WorkTarget::Node(n.id))
                - usize::from(own == Some(WorkTarget::Node(n.id)))
                >= AUTO_TREE_CUTTERS
    }

    /// Re-pick before a crowded approach gives up, on the worker's own clock.
    pub(crate) fn repick_obstructed_gatherer(&mut self, id: EntityId) -> bool {
        let Some(task) = self.economy.gatherers.get(&id) else {
            return false;
        };
        if task.phase != GatherPhase::Approaching
            || !(task.crowded || self.blocked_at_worksite(id, task.tile))
            || task.farm.is_some()
            || task.animal.is_some()
            || task.fish.is_some()
            || self.tick.0 < task.retry_tick
            || !self
                .unit(id)
                .is_some_and(|u| self.constrained_worksite(u.kind, task.tile))
        {
            return false;
        }
        let Some(mut task) = self.economy.gatherers.remove(&id) else {
            return false;
        };
        let tile = task.tile;
        let changed = self.replacement_resource_in(id, &mut task, true, tile, false);
        // Contact resets the pause, so a worker switching among crowded
        // alternatives asks less often until it actually reaches one.
        let backoff = task.repick_backoff;
        task.retry_tick = self.tick.0 + (u64::from(self.config.tick_hz) << backoff);
        task.repick_backoff = (backoff + 1).min(3);
        self.stop_stray_clock(id);
        self.economy.gatherers.insert(id, task);
        if changed {
            self.index_destination(id);
        }
        changed
    }

    pub(super) fn replacement_resource(&mut self, id: EntityId, task: &mut GatherTask) -> bool {
        self.replacement_resource_in(id, task, false, task.tile, false)
    }

    /// The resource of a worker without a job was used up meanwhile: it goes on
    /// like one who finds it so at work.
    pub(in super::super) fn gather_on_from_spent(&mut self, id: EntityId, node: u64) {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return;
        };
        let Ok(Some(spent)) = overlay.resource_by_id_with_cancel(generator, node, &|| false) else {
            return;
        };
        if overlay.resource_available(spent) {
            return;
        }
        let mut task = GatherTask::new(node, spent.tile, spent.kind, None);
        task.fish = self.fish_object(node);
        if self.resume_resource(id, &mut task) {
            self.stop_stray_clock(id);
            self.economy.gatherers.insert(id, task);
            self.index_destination(id);
        }
    }

    pub(super) fn replacement_initial_resource(
        &mut self,
        id: EntityId,
        task: &mut GatherTask,
    ) -> bool {
        // A refused click can redirect to a nearby alternative where the
        // worker already stands. A distant, unreachable click leaves its job.
        let nearby = self.walking_resource_refused(id, task.tile);
        self.replacement_resource_in(id, task, false, task.tile, nearby)
    }

    pub(super) fn replacement_failed_resource(
        &mut self,
        id: EntityId,
        task: &mut GatherTask,
    ) -> bool {
        let old = task.tile;
        self.replacement_resource(id, task)
            || self.unit(id).is_some_and(|unit| {
                let from = unit.position.tile_floor();
                from != old && self.replacement_resource_in(id, task, false, from, false)
            })
    }

    fn replacement_resource_in(
        &mut self,
        id: EntityId,
        task: &mut GatherTask,
        direct: bool,
        center: TileCoord,
        nearby: bool,
    ) -> bool {
        let radius = VILLAGE_RULES.replacement_radius_tiles;
        if self.replacement_between(id, task, direct, center, nearby, (-1, radius)) {
            return true;
        }
        let farther = !direct
            && !nearby
            && task.kind == ResourceKind::Wood
            && self.steward_controller(id).is_none()
            && self.replacement_between(
                id,
                task,
                direct,
                center,
                nearby,
                (radius, FARTHER_TREES * radius),
            );
        self.count_gather(Count::FartherTrees, u64::from(farther));
        farther
    }

    /// The best node farther from the centre than the first radius and no
    /// farther than the second.
    fn replacement_between(
        &mut self,
        id: EntityId,
        task: &mut GatherTask,
        direct: bool,
        center: TileCoord,
        nearby: bool,
        (beyond, radius): (i32, i32),
    ) -> bool {
        let Some(unit) = self.unit(id) else {
            return false;
        };
        let from = unit.position.tile_floor();
        let reserved = self.economy.gatherers.reserved_target(&id);
        let dropoff = task
            .dropoff
            .or_else(|| self.nearest_dropoff(unit.player, from, task.kind))
            .and_then(|id| self.building(id))
            .filter(|b| {
                b.player == unit.player
                    && b.is_complete()
                    && self.accepts_delivery(b.player, b.kind, task.kind)
            })
            .map(|b| b.footprint);
        let radius_squared = (radius as u64).pow(2);
        let searched =
            |tile| u64::try_from(beyond).is_ok_and(|r| distance_squared(tile, center) <= r.pow(2));
        // Probe one work area at a time, even when the drop-off is far away. At
        // most (2r+1)^2 tiles and their cached resource blocks are inspected.
        let mut candidates: Vec<ResourceNode> = Vec::new();
        if let Terrain::Map { generator, overlay } = &self.terrain {
            let low = TileCoord::new(center.x - radius, center.y - radius);
            let high = TileCoord::new(center.x + radius, center.y + radius);
            for by in low.y.div_euclid(chunks::BLOCK_TILES)..=high.y.div_euclid(chunks::BLOCK_TILES)
            {
                for bx in
                    low.x.div_euclid(chunks::BLOCK_TILES)..=high.x.div_euclid(chunks::BLOCK_TILES)
                {
                    candidates.extend(
                        self.block_resource_nodes(generator, overlay, (bx, by))
                            .iter()
                            .copied()
                            .filter(|n| {
                                n.id != task.node
                                    && n.kind == task.kind
                                    && (n.kind != ResourceKind::Food
                                        || n.object == aoe_map::ObjectKind::ForageBush)
                                    && distance_squared(n.tile, center) <= radius_squared
                                    && !searched(n.tile)
                                    && (!nearby || distance_squared(n.tile, from) <= radius_squared)
                                    && overlay.resource_available(*n)
                                    && (self.economy.gatherers.count_target(WorkTarget::Node(n.id))
                                        - usize::from(reserved == Some(WorkTarget::Node(n.id))))
                                        < jobs::slot_limit(n.kind, unit.kind)
                                    && self.managed_target_allowed(
                                        id,
                                        position(n.tile).unwrap_or(unit.position),
                                    )
                            }),
                    );
                }
            }
        }
        // Automatic retargeting spreads cutters: trees that already carry
        // `AUTO_TREE_CUTTERS` gatherers rank after every freer tree in the
        // radius. Manual orders are not routed through here and may stack.
        self.count_gather(Count::Replacements, 1);
        self.count_gather(Count::ReplacementCandidates, candidates.len() as u64);
        let crowded = |n: &ResourceNode| self.tree_is_crowded(n, reserved);
        candidates.sort_unstable_by_key(|n| {
            (
                crowded(n),
                dropoff.map_or_else(
                    || distance_squared(n.tile, from),
                    |rect| super::super::dropoff::ring_distance(rect, n.tile),
                ),
                n.id,
            )
        });
        if candidates.is_empty() {
            return false;
        }
        let mut choices = candidates
            .into_iter()
            .filter(|node| self.walking_resource_in_place_of(id, center, node.tile))
            // A blocked worker asks again every few seconds: it looks at eight.
            .take(if direct { 8 } else { usize::MAX })
            .filter_map(|node| {
                self.resource_work_spot(id, node.tile).map(|at| {
                    let key = (
                        crowded(&node),
                        dropoff.map_or(0, |rect| {
                            super::super::dropoff::ring_distance(rect, node.tile)
                        }),
                        !self.interaction_line_clear(unit.kind, unit.position, at),
                        crate::game_world::movement_step::slots::squared(unit.position, at),
                        node.id,
                    );
                    (key, node)
                })
            })
            // One without a tree tries eight that have a free place: in a
            // crowd the first ones have none.
            .take(8)
            .collect::<Vec<_>>();
        choices.sort_unstable_by_key(|(key, _)| *key);
        for (key, node) in choices {
            if direct
                && (key.2
                    || task.work_position.is_some_and(|at| {
                        key.3
                            > crate::game_world::movement_step::slots::squared(unit.position, at)
                                + 1024 * 1024
                    }))
            {
                continue;
            }
            if self.approach_resource_in(id, node.tile, true).is_ok() {
                task.work_position = self
                    .movement_order(id)
                    .map(|o| o.destination)
                    .or_else(|| self.unit(id).map(|u| u.position));
                task.office_spot = None;
                task.node = node.id;
                task.tile = node.tile;
                task.fish = self.fish_object(node.id);
                task.phase = GatherPhase::Approaching;
                task.approach_backoff = 0;
                task.return_target = None;
                // Under a piece is the ordinary remainder. More is work done on
                // an emptied tree, which counts at this one.
                if task.credits < u64::from(self.config.tick_hz) * 1_000_000 {
                    task.credits = 0;
                }
                task.retry_tick = 0;
                if let Some(&index) = self.lookup.get(&id) {
                    self.units[index].state.task = UnitTask::Moving;
                }
                return true;
            }
        }
        false
    }
}
