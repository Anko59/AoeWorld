//! Deterministic parallel movement. The proposal phase computes, for every
//! mover whose tick needs no shared planning state, the unit's next state from
//! an immutable snapshot of the world (positions, orders, terrain cache,
//! buildings, research, vision). It writes nothing shared, so the result does
//! not depend on how the movers are split over threads. The apply phase then
//! runs in the planning-cursor rotation order of the sequential engine and
//! performs every shared write (unit store, vision, spatial buckets, output
//! lists). A proposal re-checks follower spacing at apply time. Movers that
//! search, fail, or cross two waypoints in one tick are not proposed (or are
//! rejected at apply); they run
//! the sequential path in the same order, so they consume the shared planning
//! budget exactly as before.
use super::parallel::par_map_into;
use super::{facing_for, interpolate};
use crate::game_path::{next_waypoint, segment_length};
use crate::{GameUnit, GameWorld, MovementOrder, UnitTask};
use aoe_core::{ChunkCoord, EntityId, WorldPosition};

mod avoidance;
pub(crate) use avoidance::{Blocked, MoverTurn};
pub(in crate::game_world) mod certificates;
mod collision;
mod contact;
mod fast_paths;
pub(crate) use fast_paths::Scratch;
use fast_paths::Tables;
mod group;
mod static_collision;
pub(crate) use collision::{CellHasher, CollisionIndex, Neighborhood, key as tile_key};
mod lookahead;
mod refinement;
pub(crate) mod settling;
pub(crate) mod slots;
pub(crate) use settling::Obstruction;
mod yielding;
pub(crate) use yielding::Yields;
#[cfg(test)]
pub(crate) use yielding::yield_candidate;

/// A proposed tick of one mover.
#[derive(Debug)]
#[cfg_attr(test, derive(Clone))]
pub(crate) struct FastStep {
    index: usize,
    state: GameUnit,
    order: Option<MovementOrder>,
    /// Route tiles consumed from the front of the unit's route.
    pops: usize,
    keeps_moving: bool,
    bucket: ChunkCoord,
    vision_stale: bool,
    member: Option<super::formation::Motion>,
    /// Set for a body whose step is blocked. A lone mover's proposal then holds
    /// nothing else, unless it waits.
    blocked: Option<Blocked>,
}

enum Next {
    Segment(WorldPosition),
    Waiting,
}

impl GameWorld {
    /// Proposals in rotation order: entry `turn` belongs to
    /// `movers[(start + turn) % movers.len()]`.
    pub(crate) fn propose_steps_into(
        &mut self,
        movers: &[EntityId],
        start: usize,
        scratch: &mut Scratch,
    ) {
        self.collisions.begin_proposals();
        self.propose_steps_on(movers, start, scratch);
    }

    fn propose_steps_on(&self, movers: &[EntityId], start: usize, scratch: &mut Scratch) {
        let count = movers.len();
        if count == 0 {
            scratch.proposals.clear();
            return;
        }
        let group_phase = scratch.group_phase;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Scratch {
                jobs,
                turns,
                tables,
                proposals,
                ..
            } = scratch;
            jobs.clear();
            turns.clear();
            turns.resize(count, usize::MAX);

            // Only ordered movers enter the immutable proposal batch.
            for turn in 0..count {
                let id = movers[(start + turn) % count];
                if let Some(&index) = self.lookup.get(&id)
                    && if group_phase {
                        self.units[index].formation.is_some()
                    } else {
                        self.units[index].order.is_some()
                            && (self.units[index].formation.is_none()
                                || self.is_detached_member(index))
                    }
                {
                    turns[turn] = jobs.len();
                    jobs.push(index);
                }
            }
            if jobs.is_empty() {
                proposals.clear();
                return;
            }
            tables.refresh(self, group_phase);
            if group_phase {
                tables.cache_group_cells(self, jobs.iter().copied());
            }
            par_map_into(jobs.len(), proposals, |slot| {
                let index = jobs[slot];
                if group_phase {
                    return self.propose_group_step(index, tables);
                }
                self.propose_step(index, tables)
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            scratch.tables.refresh(self, group_phase);
            if group_phase {
                scratch.tables.cache_group_cells(
                    self,
                    movers.iter().filter_map(|id| self.lookup.get(id).copied()),
                );
            }
            let Scratch {
                tables, proposals, ..
            } = scratch;
            par_map_into(count, proposals, |turn| {
                let index = *self.lookup.get(&movers[(start + turn) % count])?;
                if group_phase {
                    return self.propose_group_step(index, tables);
                }
                self.propose_step(index, tables)
            });
        }
    }

    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn propose_steps(&self, movers: &[EntityId], start: usize) -> Vec<Option<FastStep>> {
        let mut scratch = Scratch::default();
        self.propose_steps_on(movers, start, &mut scratch);
        (0..movers.len())
            .map(|turn| scratch.take_step(turn))
            .collect()
    }

    /// The single-position-update cases of the sequential waypoint loop. `None`
    /// hands the unit to the sequential path.
    fn propose_step(&self, index: usize, tables: &Tables) -> Option<FastStep> {
        let stored = &self.units[index];
        if stored.formation.is_some() && !self.is_detached_member(index) {
            return None;
        }
        let mut order = stored.order?;
        let mut state = stored.state;
        if self.arrival_slot_occupied(index) {
            return None;
        }
        let id = state.id;
        let economy = tables.economy(self, state.player);
        let (speed, denominator) = self.road_speed(
            state.kind,
            state.position,
            self.movement_speed_with(state.kind, economy),
        );
        let mut speed_budget = u128::from(order.speed_carry) + u128::from(speed);
        order.speed_carry = 0;
        let remaining = order.segment_length.saturating_sub(order.travelled);
        let step = u128::from(remaining).min(speed_budget / u128::from(denominator)) as u32;
        if step > 512 {
            return None;
        }
        order.travelled += step;
        speed_budget -= u128::from(step) * u128::from(denominator);
        let arrived = order.travelled >= order.segment_length;
        let position = if arrived {
            order.waypoint
        } else {
            interpolate(order, order.travelled)
        };
        let (previous_tile, tile) = (state.position.tile_floor(), position.tile_floor());
        if state.position != position {
            let refused = match self.known_blocker(index, state.position, position) {
                Some(id) => ([Some(id), None, None], false),
                None => self.sweep_refusers(index, state.position, position),
            };
            if !matches!(refused, ([None, ..], true))
                || !self.body_step_clear(state.kind, state.position, position)
            {
                let left = (order, (speed_budget % u128::from(denominator)) as u64);
                return Some(self.propose_blocked(index, left, position, refused, economy));
            }
        }
        if stored.obstruction.is_some_and(|o| o.blocked >= 16) {
            // The way is open again after a long block: the ordered path, which
            // ends the block, is told so.
            let opens = Blocked::stepping(self.plan_open_step(index, position));
            return Some(self.standing_step(index, opens));
        }
        if !matches!(
            self.unit_position_step_clear(state.kind, state.position, position),
            Ok(true)
        ) || !self.building_step_clear(previous_tile, tile)
        {
            return None;
        }
        state.previous_position = state.position;
        state.position = position;
        let mut pops = 0;
        let mut keeps_moving = true;
        let final_order;
        if !arrived {
            order.speed_carry = speed_budget as u64;
            state.moving = true;
            state.planning = false;
            final_order = Some(order);
        } else if order.waypoint == order.destination && stored.route.is_empty() {
            if stored.planner.is_some() {
                return None;
            }
            state.moving = false;
            state.planning = false;
            final_order = None;
            keeps_moving = false;
        } else {
            let next = match stored
                .route
                .front()
                .inspect(|_| pops = 1)
                .copied()
                .or_else(|| {
                    (order.waypoint != order.destination
                        && order.waypoint.tile_floor() == order.destination.tile_floor())
                    .then_some(order.destination)
                }) {
                Some(next) => Next::Segment(next),
                None => self.propose_map_segment(stored, order)?,
            };
            match next {
                Next::Waiting => {
                    order.speed_carry = (speed_budget % u128::from(denominator)) as u64;
                    state.moving = false;
                    state.planning = true;
                    final_order = Some(order);
                }
                Next::Segment(next) => {
                    let dx = i64::from(next.x) - i64::from(order.waypoint.x);
                    let dy = i64::from(next.y) - i64::from(order.waypoint.y);
                    let mut moved = MovementOrder {
                        origin: order.waypoint,
                        waypoint: next,
                        segment_length: segment_length(dx, dy),
                        travelled: 0,
                        speed_carry: 0,
                        ..order
                    };
                    state.facing = facing_for(dx, dy, state.facing);
                    if speed_budget >= u128::from(denominator) {
                        // A second waypoint in one tick moves the unit twice.
                        return None;
                    }
                    moved.speed_carry = speed_budget as u64;
                    state.moving = true;
                    state.planning = false;
                    final_order = Some(moved);
                }
            }
        }
        if !self.economy.gatherers.contains_key(&id)
            && !self.wildlife.has_hunt(id)
            && !self.combat.attackers.contains_key(&id)
            && !self.economy.builders.contains_key(&id)
        {
            state.task = if state.moving || state.planning {
                UnitTask::Moving
            } else if state.carried.is_some() {
                UnitTask::Carrying
            } else {
                UnitTask::Idle
            };
        }
        Some(FastStep {
            index,
            vision_stale: self.unit_vision_stale(&state, economy),
            bucket: ChunkCoord::from_position(position),
            state,
            order: final_order,
            pops,
            keeps_moving,
            member: None,
            blocked: None,
        })
    }

    /// The proposal of a body that has not moved yet.
    fn standing_step(&self, index: usize, blocked: Blocked) -> FastStep {
        let stored = &self.units[index];
        FastStep {
            index,
            vision_stale: false,
            bucket: stored.bucket,
            state: stored.state,
            order: None,
            pops: 0,
            keeps_moving: false,
            member: None,
            blocked: Some(blocked),
        }
    }

    /// `next_map_segment` for the cases that touch no shared state.
    fn propose_map_segment(
        &self,
        stored: &crate::game_world::StoredUnit,
        order: MovementOrder,
    ) -> Option<Next> {
        if !self.has_route_navigation() {
            return (order.waypoint != order.destination)
                .then(|| next_waypoint(order.waypoint, order.target_tile, order.destination))
                .map(Next::Segment);
        }
        let needs_search = stored
            .planner
            .as_deref()
            .is_none_or(|planner| !planner.has_route_continuation());
        if needs_search {
            // Only the fair per-player pass searches. A mover without a
            // continuation waits even when budget and slots remain available.
            return Some(Next::Waiting);
        }
        None
    }

    /// Commits a proposal: the shared writes of the sequential engine, in the
    /// same order (position, wildlife cells, vision, bucket). Returns `false`, writing nothing,
    /// when an assumption of the proposal no longer holds.
    pub(super) fn apply_step_full(
        &mut self,
        mut step: FastStep,
        still_moving: &mut Vec<EntityId>,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        let id = step.state.id;
        // Movement never inserts/removes unit slots. Keep a defensive check
        // for callers retaining a proposal across a separate world mutation.
        let index = step.index;
        if self.units.get(index).is_none_or(|unit| unit.state.id != id) {
            return false;
        }
        if let Some(motion) = step.member {
            self.adjust_group_step(&mut step, motion);
        } else if self.arrival_slot_occupied(index)
            // Terrain and buildings were proved by the proposal and cannot
            // change during the apply phase. Only earlier movers' new
            // positions can: re-sweep the bodies, not the static footprints.
            || !(self.sweep_still_clear(index, step.state.position)
                || self.proposed_sweep_holds(
                    index,
                    self.units[index].state.position,
                    step.state.position,
                ))
        {
            return false;
        }
        self.census_apply(index, step.state.position);
        if step.member.is_none() {
            self.observe_route_lookahead_step(index, step.state.position);
            if step.order.is_none() {
                self.discard_route_lookahead(index);
            }
        }
        // Reported only when its state changes: order and route are not seen.
        let stored = self.units.unreported(index);
        let from = stored.state.position;
        let state_changed = stored.state != step.state;
        let previous_motion = (
            stored.state.moving,
            stored.state.planning,
            stored.state.task,
        );
        let position_changed = stored.state.position != step.state.position;
        let previous_tile = stored.state.position.tile_floor();
        // A route wait counts from the body's last step (see `advance_movement`).
        if position_changed || (step.state.planning && !stored.state.planning) {
            stored.planning_since = self.tick.0;
        }
        if step.member.is_some() {
            // A group proposal changes only these motion fields. Its route
            // carrier and unrelated combat/economy state stay in place.
            stored.state.previous_position = step.state.previous_position;
            stored.state.position = step.state.position;
            stored.state.moving = step.state.moving;
            stored.state.task = step.state.task;
            stored.state.facing = step.state.facing;
        } else {
            stored.state = step.state;
            stored.order = step.order;
        }
        if step.pops > 0 {
            stored.route.pop_front();
        }
        if state_changed {
            self.units.report(id);
        }
        if let Some(motion) = step.member {
            self.finish_formation_member(id, motion, from, step.state.position);
        }
        self.observe_unit_progress(index);
        let state = self.units[index].state;
        if previous_motion != (state.moving, state.planning, state.task) {
            self.combat.quiet.wake(id);
            self.combat.healing.wake(id);
        }
        if step.member.is_none() && step.order.is_none() {
            self.economy.gatherers.wake_walking(id);
            self.combat.healing.wake(id);
        }
        // Wildlife's unit cells follow every step, before vision, as in the
        // sequential path.
        if position_changed {
            self.track_unit_step(id, previous_tile, &step.state);
        }
        if step.vision_stale {
            self.update_unit_vision(id);
        }
        if self.units[index].bucket != step.bucket {
            self.move_bucket(index, step.bucket);
        }
        if step.keeps_moving {
            still_moving.push(id);
        }
        if state_changed {
            changed.push(step.state.id);
        }
        true
    }
}

#[cfg(test)]
mod tests;
