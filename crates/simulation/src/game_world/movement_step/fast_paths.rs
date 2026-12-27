//! Exact shortcuts; required bookkeeping stays ordered on the tick thread.
use super::collision::SweepContext;
use super::*;
use crate::UnitKind;
use aoe_core::TileCoord;

/// Who stopped a unit's last try at its step. A hint for the next try, which
/// asks that body first, where it stands by then: never an answer.
pub(super) type Stopper = std::cell::Cell<Option<EntityId>>;

/// A refused step is retried in order. Only reuse answers that still
/// follow from live positions, even for an actor about to redirect.
#[derive(Debug, Default)]
pub(crate) struct Blocked {
    pub(super) stopper: Option<EntityId>,
    pub(super) sidestep: Option<Box<avoidance::Sidestep>>,
    pub(super) boxed: Option<Box<collision::Boxed>>,
    pub(super) detour: Option<Box<refinement::Detour>>,
}

/// What a unit observes: owner, tile and line of sight.
pub(super) type Sight = Option<(PlayerId, TileCoord, u8)>;

impl GameWorld {
    /// One mover's proposal: its step, or else who stopped it.
    pub(super) fn propose(&self, index: usize, tables: &Tables, group_phase: bool) -> Proposal {
        if group_phase {
            let mut step = self
                .propose_group_step(index, tables)
                .ok_or_else(Blocked::default)?;
            let from = self.units[index].state.position;
            if let Some(motion) = step.member
                && !motion.done
                && !motion.unseen
                && step.state.position == from
                && from != motion.target
            {
                let target = if motion.obstructed {
                    motion.center
                } else {
                    motion.target
                };
                let proposed = super::super::formation::group_step(from, target, motion.budget);
                step.sidestep = self.propose_sidestep(index, proposed);
            }
            return Ok(step);
        }
        let mut blocked = Blocked {
            stopper: self.last_stopper(index),
            ..Blocked::default()
        };
        if let Some(step) = self.propose_step(index, tables, &mut blocked) {
            return Ok(step);
        }
        if self.units[index].obstruction.is_some_and(|o| {
            o.blocked
                .saturating_add(self.config.reference_ticks_per_tick())
                >= 8
                && (o.search_tick == u64::MAX || self.tick.0.saturating_sub(o.search_tick) >= 8)
        }) {
            blocked.boxed = self.try_boxed(index);
            if blocked.boxed.is_none() && blocked.sidestep.is_some() {
                blocked.detour = self.propose_detour(index);
            }
        }
        Err(blocked)
    }

    pub(super) fn last_stopper(&self, index: usize) -> Option<EntityId> {
        self.units[index].obstruction.and_then(|o| o.stopper)
    }

    /// Whether the unit may walk straight to `to`. One body still in the way
    /// refuses the step whoever else is near, so the last stopper is asked
    /// before the whole sweep.
    pub(super) fn straight_step_clear(
        &self,
        index: usize,
        to: WorldPosition,
        stopper: &Stopper,
    ) -> bool {
        let unit = &self.units[index].state;
        let from = unit.position;
        if from == to {
            return true;
        }
        let _span = self.fine_span("avoidance_query");
        let sweep = |only| {
            let _span = self.fine_span("body_sweep");
            let context = SweepContext {
                only,
                stopper: Some(stopper),
                ..SweepContext::default()
            };
            self.collision_sweep_impl::<true>(index, from, to, false, false, context)
        };
        let last = stopper
            .get()
            .filter(|&id| self.collisions.sampling_slot(id) != u64::MAX)
            .and_then(|id| self.units.get(self.collisions.unit_index(id)))
            .map(|unit| unit.state.position);
        if last.is_some() && !sweep(last) {
            if let Some(full) = self.sweep_oracle(index, from, to, false, false, None) {
                assert!(!full, "a step one body refuses passes its sweep");
            }
            return false;
        }
        // Crowded candidates need no terrain query once their sweep fails.
        sweep(None) && self.body_step_clear(unit.kind, from, to)
    }

    /// The unit's sight after a step, when `update_unit_vision` would find it new.
    pub(super) fn new_sight(
        &self,
        unit: &GameUnit,
        economy: Option<PlayerEconomy>,
    ) -> Option<Sight> {
        self.unit_vision_stale(unit, economy).then(|| {
            self.unit_observer_with(unit, economy)
                .filter(|_| !self.embarked(unit.id))
        })
    }

    /// `update_unit_vision` for a step whose proposal worked out the sight:
    /// nothing it is made of but the step itself changes while units move.
    pub(super) fn see_after_step(&mut self, id: EntityId, sight: Sight) {
        #[cfg(test)]
        assert_eq!(sight, self.unit(id).and_then(|u| self.unit_observer(&u)));
        self.combat.quiet.sighted(id, sight.map(|(_, _, los)| los));
        self.combat.healing.wake(id);
        self.update_observer(id, sight);
    }

    /// Whether a step whose body sweep passed when it was proposed passes it
    /// still. A plain lone mover (no group, attack or obstruction record, on
    /// land) reads only where the others stand, so of them only those written
    /// since can have changed the answer, and they alone are asked (#2434).
    /// The full sweep stays for everybody else: a comrade who only stops
    /// moving, or a friend who starts to work, changes theirs too.
    pub(super) fn proposed_sweep_holds(&self, index: usize, to: WorldPosition) -> bool {
        let stored = &self.units[index];
        let unit = &stored.state;
        let written = stored.formation.is_none()
            && stored.obstruction.is_none()
            && unit.attack_target.is_none()
            && !unit.kind.is_naval()
            && self.collisions.proposals_stand(unit.position, to);
        let _span = self.fine_span("body_sweep");
        let context = SweepContext {
            written,
            ..SweepContext::default()
        };
        self.collision_sweep_impl::<true>(index, unit.position, to, false, false, context)
    }

    /// Counts one ordered individual turn for the movement census.
    pub(crate) fn census_turn(&self) {
        if let Some(probe) = &self.planning_probe {
            probe.movement_count("individual_turns", 1);
        }
    }

    pub(crate) fn census_apply(&self, index: usize, to: WorldPosition) {
        let Some(probe) = &self.planning_probe else {
            return;
        };
        if !probe.movement_census_enabled() {
            return;
        }
        probe.movement_count("applied", 1);
        let unit = self.units[index].state;
        let from = unit.position;
        let (cell_clear, min, max) = self.sweep_cells_proof(index, from, to, 0);
        let body_free = cell_clear
            || !self
                .collisions
                .census_any(min, max, unit.kind.is_naval(), |id, at| {
                    if id == unit.id {
                        return false;
                    }
                    let other = self.units[self.collisions.unit_index(id)].state;
                    other.hp > 0
                        && swept_body_intersects(
                            from,
                            to,
                            at,
                            i64::from(unit.kind.collision_radius() + other.kind.collision_radius()),
                        )
                });
        let static_clear = body_free
            && self.body_step_clear(unit.kind, from, to)
            && self
                .unit_position_step_clear(unit.kind, from, to)
                .unwrap_or(false)
            && self.building_step_clear(from.tile_floor(), to.tile_floor());
        if static_clear {
            probe.movement_count("applied_no_body", 1);
        }
        if cell_clear && static_clear {
            probe.movement_count("applied_clear", 1);
        }
        if from == to {
            probe.movement_count("applied_stationary", 1);
        }
    }

    /// Conservative live-cell proof: includes every centre in the swept AABB,
    /// expanded by both hulls. Static footprints are proved separately.
    fn sweep_cells_proof(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
        padding: i32,
    ) -> (bool, TileCoord, TileCoord) {
        let unit = &self.units[index].state;
        let radius = unit.kind.collision_radius()
            + self.collisions.maximum_radii()[usize::from(unit.kind.is_naval())]
            + padding;
        let min = WorldPosition::new(
            from.x.min(to.x).saturating_sub(radius),
            from.y.min(to.y).saturating_sub(radius),
        )
        .tile_floor();
        let max = WorldPosition::new(
            from.x.max(to.x).saturating_add(radius),
            from.y.max(to.y).saturating_add(radius),
        )
        .tile_floor();
        (
            self.collisions
                .cells_empty_except(min, max, unit.kind.is_naval(), unit.id),
            min,
            max,
        )
    }

    /// No physical state changes, route consumption or side effects. An order
    /// (usually fractional credit while waiting) may still need committing.
    pub(super) fn apply_is_stationary(&self, step: &FastStep) -> bool {
        self.units.get(step.index).is_some_and(|stored| {
            step.member.is_none()
                && stored.state.position == step.state.position
                && stored.state == step.state
                && stored.obstruction.is_none()
                && step.pops == 0
                && step.sight.is_none()
                && stored.bucket == step.bucket
        })
    }

    pub(crate) fn apply_step(
        &mut self,
        step: FastStep,
        still_moving: &mut Vec<EntityId>,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        if self.apply_is_stationary(&step) && !self.arrival_slot_occupied(step.index) {
            let no_op = self.units[step.index].order == step.order;
            self.assert_stationary_oracle(&step);
            self.census_apply(step.index, step.state.position);
            if self.units[step.index].order != step.order {
                // A stationary step changes no state: the order is not seen.
                self.units.unreported(step.index).order = step.order;
                if step.order.is_none() {
                    self.economy.gatherers.wake_walking(step.state.id);
                    self.combat.healing.wake(step.state.id);
                }
            }
            if step.keeps_moving {
                still_moving.push(step.state.id);
            }
            if let Some(probe) = &self.planning_probe {
                probe.movement_count("stationary_apply_fast", 1);
                if no_op {
                    probe.movement_count("noop_apply_fast", 1);
                }
            }
            return true;
        }
        self.apply_step_full(step, still_moving, changed)
    }

    /// Whether the body is done for this tick: it gave its order up, or it
    /// booked a timed walk to another work spot. Nobody steps on such a walk:
    /// a step could cut its way to nothing, and the walk could not be ended.
    pub(crate) fn settle_movement_if_needed(
        &mut self,
        index: usize,
        still_moving: &mut Vec<EntityId>,
    ) -> bool {
        if self.units[index].obstruction.is_none() {
            self.assert_settling_oracle(index);
            if let Some(probe) = &self.planning_probe {
                probe.movement_count("settling_skipped", 1);
            }
            return false;
        }
        if self.settle_obstructed_unit(index) {
            return true;
        }
        let id = self.units[index].state.id;
        let booked = self.economy.commuting.contains_key(&id);
        if booked {
            still_moving.push(id);
        }
        booked
    }
}

impl Tables {
    pub(super) fn cache_group_cells(
        &mut self,
        world: &GameWorld,
        indices: impl IntoIterator<Item = usize>,
    ) {
        self.sealed_cells.clear();
        for index in indices {
            let unit = &world.units[index];
            if unit
                .formation
                .and_then(|id| world.formations.get(&id))
                .is_some_and(|group| group.static_covers(unit.state.position, unit.state.kind))
            {
                continue;
            }
            let tile = unit.state.position.tile_floor();
            self.sealed_cells
                .entry((tile, unit.state.kind as u16))
                .or_insert_with(|| world.uncached_group_cell_sealed(unit.state.kind, tile));
        }
        if let Some(probe) = &world.planning_probe {
            probe.movement_count("sealed_cells_cached", self.sealed_cells.len());
        }
    }

    pub(super) fn group_cell_sealed(
        &self,
        world: &GameWorld,
        kind: UnitKind,
        tile: TileCoord,
    ) -> bool {
        if let Some(&sealed) = self.sealed_cells.get(&(tile, kind as u16)) {
            self.assert_cell_oracle(world, kind, tile, sealed);
            if let Some(probe) = &world.planning_probe {
                probe.movement_count("sealed_cell_cache_hits", 1);
            }
            sealed
        } else {
            world.uncached_group_cell_sealed(kind, tile)
        }
    }
}

/// Pure capsule census, independent of contact policy and spawn escape.
fn swept_body_intersects(
    from: WorldPosition,
    to: WorldPosition,
    at: WorldPosition,
    radius: i64,
) -> bool {
    let (dx, dy) = (
        i64::from(to.x) - i64::from(from.x),
        i64::from(to.y) - i64::from(from.y),
    );
    let (x, y) = (
        i64::from(at.x) - i64::from(from.x),
        i64::from(at.y) - i64::from(from.y),
    );
    let dot = x * dx + y * dy;
    let length = dx * dx + dy * dy;
    if dot <= 0 {
        x * x + y * y < radius * radius
    } else if dot >= length {
        let (x, y) = (
            i64::from(at.x) - i64::from(to.x),
            i64::from(at.y) - i64::from(to.y),
        );
        x * x + y * y < radius * radius
    } else {
        let cross = i128::from(x) * i128::from(dy) - i128::from(y) * i128::from(dx);
        cross * cross < i128::from(radius * radius) * i128::from(length)
    }
}

#[cfg(not(test))]
impl GameWorld {
    #[inline(always)]
    fn assert_stationary_oracle(&mut self, _: &FastStep) {}
    #[inline(always)]
    fn assert_settling_oracle(&mut self, _: usize) {}
}
#[cfg(not(test))]
impl Tables {
    #[inline(always)]
    fn assert_cell_oracle(&self, _: &GameWorld, _: UnitKind, _: TileCoord, _: bool) {}
}

#[cfg(test)]
impl GameWorld {
    pub(super) fn sweep_cells_clear(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
        padding: i32,
    ) -> bool {
        self.sweep_cells_proof(index, from, to, padding).0
    }
    fn assert_stationary_oracle(&mut self, step: &FastStep) {
        crate::game_world::route_scheduler::GroupWork::unmeasured(|| {
            tests::assert_stationary_apply(self, step.clone())
        });
    }
    fn assert_settling_oracle(&mut self, index: usize) {
        crate::game_world::route_scheduler::GroupWork::unmeasured(|| {
            tests::assert_settling_skip(self, index)
        });
    }
}
#[cfg(test)]
impl Tables {
    fn assert_cell_oracle(&self, world: &GameWorld, kind: UnitKind, tile: TileCoord, sealed: bool) {
        let full = crate::game_world::route_scheduler::GroupWork::unmeasured(|| {
            world.uncached_group_cell_sealed(kind, tile)
        });
        assert_eq!(sealed, full);
    }
}

#[cfg(test)]
mod tests;
