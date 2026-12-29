//! Bounded local resource replacement ranked from the actual drop-off.
use super::super::VILLAGE_RULES;
use super::*;
use aoe_map::ResourceNode;

/// Gatherers on one tree beyond which automatic retargeting avoids it.
pub(crate) const AUTO_TREE_CUTTERS: usize = 2;
/// A computer woodcutter or a new order pointing at a spent wood can
/// reach this many times as far as a person’s uncommanded continuation.
/// A Steward sends its own to their next work itself.
const FARTHER_TREES: i32 = 2;

/// The first ranking favours a free tree, then proximity to the drop-off
/// (or the worker if there is none), then the unique node id.
#[derive(Eq, Ord, PartialEq, PartialOrd)]
struct Candidate {
    crowded: bool,
    distance: u64,
    id: u64,
    tile: TileCoord,
}

impl GameWorld {
    fn other_workers_at(&self, id: u64, own: Option<WorkTarget>) -> usize {
        let target = WorkTarget::Node(id);
        self.economy.gatherers.count_target(target) - usize::from(own == Some(target))
    }

    /// Whether an automatic pick should skip this tree for a freer one.
    pub(crate) fn tree_is_crowded(&self, n: &ResourceNode, own: Option<WorkTarget>) -> bool {
        n.kind == ResourceKind::Wood && self.other_workers_at(n.id, own) >= AUTO_TREE_CUTTERS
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
        // A person expects the cutter to wait when the local wood runs out.
        // Computer crews still follow a receding tree line across the camp.
        if task.kind == ResourceKind::Wood
            && self
                .unit(id)
                .is_some_and(|u| !self.vision.human_seats.contains(&u.player))
        {
            return self.replacement_resource_in(id, task, false, task.tile, false);
        }
        self.replacement_between(
            id,
            task,
            false,
            task.tile,
            false,
            (-1, VILLAGE_RULES.replacement_radius_tiles),
        )
    }

    /// A rally point or remembered order points at a spent resource.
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
        // A new rally or Back to Work order still names the spent wood.
        let resumed = if task.fish.is_some() {
            self.resume_resource(id, &mut task)
        } else {
            self.replacement_resource_in(id, &mut task, false, spent.tile, false)
        };
        if resumed {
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
            .and_then(|id| self.economy.buildings.get(&id))
            .filter(|b| {
                b.player == unit.player
                    && b.is_complete()
                    && self.accepts_delivery(b.player, b.kind, task.kind)
            })
            .map(|b| b.footprint);
        let radius_squared = (radius as u64).pow(2);
        let inner = u64::try_from(beyond).ok().map(|r| r.pow(2));
        // Probe one work area at a time, even when the drop-off is far away. At
        // most (2r+1)^2 tiles and their cached resource blocks are inspected.
        let mut candidates = Vec::new();
        let slots = jobs::slot_limit(task.kind, unit.kind);
        if let Terrain::Map { generator, overlay } = &self.terrain {
            let allowed = self.managed_targets(id);
            let rank = |n: &ResourceNode| {
                if n.id == task.node
                    || n.kind != task.kind
                    || (n.kind == ResourceKind::Food && n.object != aoe_map::ObjectKind::ForageBush)
                {
                    return None;
                }
                let distance = distance_squared(n.tile, center);
                if distance > radius_squared
                    || inner.is_some_and(|r| distance <= r)
                    || (nearby && distance_squared(n.tile, from) > radius_squared)
                    || !overlay.resource_available(*n)
                {
                    return None;
                }
                let taken = self.other_workers_at(n.id, reserved);
                if taken >= slots || !allowed(position(n.tile).unwrap_or(unit.position)) {
                    return None;
                }
                Some(Candidate {
                    crowded: self.tree_is_crowded(n, reserved),
                    distance: dropoff.map_or_else(
                        || distance_squared(n.tile, from),
                        |rect| super::super::dropoff::ring_distance(rect, n.tile),
                    ),
                    id: n.id,
                    tile: n.tile,
                })
            };
            let low = TileCoord::new(center.x - radius, center.y - radius);
            let high = TileCoord::new(center.x + radius, center.y + radius);
            for by in low.y.div_euclid(chunks::BLOCK_TILES)..=high.y.div_euclid(chunks::BLOCK_TILES)
            {
                for bx in
                    low.x.div_euclid(chunks::BLOCK_TILES)..=high.x.div_euclid(chunks::BLOCK_TILES)
                {
                    let nodes = self.block_resource_nodes(generator, overlay, (bx, by));
                    candidates.extend(nodes.iter().filter_map(rank));
                }
            }
        }
        // Automatic retargeting spreads cutters: trees that already carry
        // `AUTO_TREE_CUTTERS` gatherers rank after every freer tree in the
        // radius. Manual orders are not routed through here and may stack.
        self.count_gather(Count::Replacements, 1);
        self.count_gather(Count::ReplacementCandidates, candidates.len() as u64);
        candidates.sort_unstable();
        if candidates.is_empty() {
            return false;
        }
        let mut candidates = candidates.into_iter().peekable();
        let mut reachable = 0;
        let mut best = None;
        let mut tried_park = None;
        let mut parked = None;
        let mut choices = std::iter::from_fn(|| {
            // A blocked worker looks at eight reachable sites.
            while !direct || reachable < 8 {
                let node = candidates.next()?;
                if !self.walking_resource_in_place_of(id, center, node.tile) {
                    continue;
                }
                reachable += 1;
                let Some((at, clear, points)) = self.ranked_work_spots(id, node.tile) else {
                    continue;
                };
                let key = (
                    node.crowded,
                    if dropoff.is_some() { node.distance } else { 0 },
                    !clear,
                    crate::game_world::movement_step::slots::squared(unit.position, at),
                    node.id,
                );
                // With a depot both rankings start with crowding and haul
                // distance. After the last tie, no later site can win.
                if !direct && dropoff.is_some() && tried_park.is_none() {
                    if best.is_none_or(|(k, _)| key < k) {
                        best = Some((key, node.tile));
                    }
                    if candidates
                        .peek()
                        .is_some_and(|n| (n.crowded, n.distance) != (key.0, key.1))
                        && let Some((winner, tile)) = best
                    {
                        let mut next = GatherTask::new(winner.4, tile, task.kind, None);
                        if self.office_approach(id, &mut next) {
                            parked = Some(next);
                            return None;
                        }
                        // A refusal leaves the worker in place. Finish the
                        // ranking before issuing any movement order.
                        tried_park = Some(winner.4);
                    }
                }
                return Some((key, node, points));
            }
            None
        })
        // A worker without a tree tries eight with a free place.
        .take(8)
        .collect::<Vec<_>>();
        if let Some(next) = parked {
            self.take_replacement(id, task, next, true);
            return true;
        }
        choices.sort_unstable_by_key(|(key, _, _)| *key);
        let mut attempted = false;
        for (key, node, mut points) in choices {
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
            // Until the first order nothing has changed the reservations
            // or bodies. After a failed order, check the next site afresh.
            if attempted {
                points = self.resource_work_positions(id, node.tile);
            }
            attempted = true;
            // A replacement owes the same approach as a fresh assignment.
            // Reserve its spot before sending an unseen worker into a crowd.
            // The first delivery includes the walk from the previous post.
            let mut next = GatherTask::new(node.id, node.tile, task.kind, None);
            let parked = dropoff.is_some()
                && tried_park != Some(node.id)
                && self.office_approach(id, &mut next);
            if parked || self.approach_work_spots(id, &points, true).is_ok() {
                self.take_replacement(id, task, next, parked);
                return true;
            }
        }
        false
    }

    fn take_replacement(
        &mut self,
        id: EntityId,
        task: &mut GatherTask,
        next: GatherTask,
        parked: bool,
    ) {
        task.work_position = self
            .movement_order(id)
            .map(|o| o.destination)
            .or_else(|| self.unit(id).map(|u| u.position));
        task.office_spot = next.office_spot;
        if parked {
            task.walk_started = None;
        }
        task.node = next.node;
        task.tile = next.tile;
        task.fish = self.fish_object(next.node);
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
    }
}
