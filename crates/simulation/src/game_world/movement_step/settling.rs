//! Hysteresis counts obstruction until real progress, never sidestep distance.
use crate::{GameWorld, GameWorldError, UnitKind, UnitTask};
use aoe_core::WorldPosition;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Obstruction {
    pub(crate) goal: WorldPosition,
    pub(crate) remaining: u32,
    pub(crate) blocked: u16,
    pub(crate) side: i8,
    pub(crate) last_tick: u64,
    pub(crate) search_tick: u64,
    /// What the last fruitless local search saw (`local_scene`), 0 when it
    /// found a detour or none ran. The same scene gives the same answer, so
    /// it is not searched again until a body, a wall or the unit itself moves.
    pub(crate) fruitless: u64,
    /// Until this tick the mover may overlap other bodies down to their hard
    /// distance (`collision::hard_distance`).
    pub(crate) pass_until: u64,
}

/// Obstructed ticks without progress before a mover may overlap other bodies
/// down to their hard distance, as AoE2 units shuffle past each other instead
/// of waiting in a gridlock (design 4.3). 32 ticks is 1.6 s: briefly blocked
/// traffic still waits for the gap, a head-on pair separates at once.
pub(crate) const PASS_AFTER_TICKS: u16 = 32;
/// How long one squeeze lasts once granted, so the mover clears the crowd
/// rather than colliding again after its first half tile of progress.
const PASS_TICKS: u64 = 40;
/// Obstructed ticks without progress after which a mover that cannot reach
/// its goal gives up (12 s at 20 Hz), so a permanently boxed-in unit does not
/// stay an active mover forever. The 160-tick
/// waits in the congestion tests and a normal queue all end well before it.
pub(crate) const GIVE_UP_AFTER_TICKS: u16 = 240;

fn distance(a: WorldPosition, b: WorldPosition) -> u32 {
    crate::game_path::segment_length(
        i64::from(a.x) - i64::from(b.x),
        i64::from(a.y) - i64::from(b.y),
    )
}

impl GameWorld {
    /// Read-only congestion census; the profiler never changes retry state.
    pub fn movement_obstruction_ticks(&self, id: aoe_core::EntityId) -> Option<u16> {
        self.units
            .get(*self.lookup.get(&id)?)?
            .obstruction
            .map(|o| o.blocked)
    }

    /// The end point a work approach squeezes towards: the live order's, as a
    /// redirect to another work spot keeps the obstruction's memory and goal.
    pub(super) fn work_approach_goal(
        &self,
        index: usize,
        obstruction: &Obstruction,
    ) -> WorldPosition {
        self.units[index]
            .order
            .map_or(obstruction.goal, |order| order.destination)
    }

    /// A work approach still obstructed twice the wait for its friendly
    /// squeeze: settled friends, working or idle, then keep only the idle
    /// friend's hard distance from it (`contact::stalled_work_distance`).
    pub(super) fn stalled_work_approach(&self, index: usize) -> bool {
        let unit = &self.units[index];
        !unit.state.kind.is_naval()
            && unit
                .obstruction
                .is_some_and(|o| o.blocked >= 2 * PASS_AFTER_TICKS)
            && self.has_work_task(unit.state.id)
    }

    /// Work traffic may leave a narrow pocket near its goal, but never
    /// compress into a work endpoint a body physically holds: a working
    /// friend's hard circle, not its full separation, as at work contact; an
    /// idle friend on it is asked to step off and holds only its idle circle.
    pub(super) fn free_work_approach(&self, index: usize, goal: WorldPosition) -> bool {
        let id = self.units[index].state.id;
        match self.work_approach_clearance {
            Some((cached, at, clear)) if cached == id && at == goal => clear,
            _ => self.has_work_task(id) && self.work_goal_clear(index, goal),
        }
    }

    /// No other body moves during this unit's sequential turn. Clear the
    /// derived answer before the next mover and before formation/spacing work.
    pub(crate) fn cache_work_approach(&mut self, index: usize) {
        let unit = self.units[index].state;
        self.melee_traffic_clearance = unit
            .attack_target
            .and_then(|target| self.attack_goal(target, unit.player))
            .map(|goal| {
                (
                    unit.id,
                    unit.position,
                    self.melee_contact_traffic(unit.id, &goal),
                )
            });
        self.work_approach_clearance = self.units[index]
            .obstruction
            .filter(|o| o.pass_until > self.tick.0)
            .map(|o| (o, self.work_approach_goal(index, &o)))
            .filter(|&(_, goal)| distance(unit.position, goal) <= 2048)
            .map(|(_, goal)| {
                (
                    unit.id,
                    goal,
                    self.has_work_task(unit.id) && self.work_goal_clear(index, goal),
                )
            });
    }

    pub(crate) fn record_unit_obstruction(&mut self, index: usize) {
        let Some(order) = self.units[index].order else {
            return;
        };
        self.record_obstruction_towards(index, order.destination);
    }

    pub(crate) fn record_obstruction_towards(&mut self, index: usize, goal: WorldPosition) {
        // Obstruction bookkeeping is never sent to a client.
        let unit = self.units.unreported(index);
        let obstruction = unit.obstruction.get_or_insert(Obstruction {
            goal,
            remaining: distance(unit.state.position, goal),
            blocked: 0,
            side: 1,
            last_tick: u64::MAX,
            search_tick: u64::MAX,
            fruitless: 0,
            pass_until: 0,
        });
        if obstruction.last_tick != self.tick.0 {
            // Formation avoidance remembers the side actually taken and
            // already tries the other side when blocked. A timer flip alone
            // sends queued bodies back across their still-open passing lane.
            // `blocked` counts reference ticks, so its limits are times: the
            // side flips each time the count reaches a multiple of 48.
            let step = self.config.reference_ticks_per_tick();
            let next = obstruction.blocked.saturating_add(step);
            if unit.formation.is_none()
                && obstruction.blocked > 0
                && obstruction.blocked.saturating_sub(step) / 48 != obstruction.blocked / 48
            {
                obstruction.side = -obstruction.side;
            }
            obstruction.blocked = next;
            obstruction.last_tick = self.tick.0;
            if obstruction.blocked >= PASS_AFTER_TICKS {
                obstruction.pass_until = self.tick.0 + self.config.ticks(PASS_TICKS);
            }
            let blocked = obstruction.blocked;
            self.note_blocked_for_yield(index, blocked);
        }
    }

    /// Whether a plain mover blocked for 16 or more ticks tries its sidesteps
    /// this tick. A long block retries every 2, 4, 8, then 16 ticks, staggered by
    /// id, instead of sweeping every candidate every tick; its own straight
    /// step is still tried every tick, so a gap that opens is taken at once.
    pub(crate) fn sidestep_due(&self, index: usize) -> bool {
        let unit = &self.units[index];
        let blocked = unit.obstruction.map_or(0, |o| o.blocked);
        // Work approaches, group members and attacks need the full local fan-out.
        if blocked < 16
            || unit.formation.is_some()
            || unit.state.attack_target.is_some()
            || (matches!(unit.state.kind, UnitKind::Villager | UnitKind::FishingShip)
                && self.has_work_task(unit.state.id))
        {
            return true;
        }
        let period = 1u64 << (u32::from(blocked / 16).ilog2() + 1).min(4);
        self.tick
            .0
            .wrapping_add(u64::from(self.units[index].state.id.0))
            .is_multiple_of(period)
    }

    /// Everything a local detour search reads, folded to one number: the unit,
    /// its heading, the bodies within the search window and the walls. A search
    /// is a pure function of this scene, so a fruitless one need not be
    /// repeated while the scene is the same. Never 0.
    pub(crate) fn local_scene(&self, index: usize) -> u64 {
        let stored = &self.units[index];
        let unit = stored.state;
        let mix = |value: u64| value.wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29);
        let point = |at: WorldPosition| mix(at.x as u32 as u64 ^ (u64::from(at.y as u32) << 32));
        let mut scene = point(unit.position);
        if let Some(order) = stored.order {
            scene ^= mix(point(order.waypoint) ^ mix(point(order.destination)));
        }
        let obstruction = stored.obstruction;
        let passing = obstruction.is_some_and(|o| o.pass_until > self.tick.0);
        scene ^= mix(u64::from(obstruction.is_some_and(|o| o.blocked >= 48)) + 7);
        scene ^= mix(u64::from(passing) + 17);
        scene ^= mix(obstruction.map_or(0, |o| o.side as u64).wrapping_add(11));
        scene ^= mix((stored.route.len() as u64) << 20 | self.economy.blocked_tiles.len() as u64);
        scene ^= mix(self.economy.buildings.len() as u64 + 13);
        let reach = unit.kind.collision_radius() + self.collisions.maximum_radii()[0] + 2560;
        let mut bodies = 0_u64;
        self.collisions.blocked(
            (unit.position, reach),
            unit.kind.is_naval(),
            0,
            &self.group_work,
            |id| {
                let other = self.units[self.collisions.unit_index(id)].state;
                bodies = bodies.wrapping_add(mix(point(other.position) ^ u64::from(id.0)));
                false
            },
            |_| false,
        );
        (scene ^ bodies) | 1
    }

    pub(crate) fn take_local_retry(&mut self, index: usize) -> bool {
        let unit = self.units[index].state;
        // A mover can alternate a clear step and a blocked sidestep. An
        // absolute eight-tick phase can then miss every blocked step forever.
        // Seed the first retry by id, then measure elapsed time between tries.
        let due = self.units[index].obstruction.is_some_and(|o| {
            if o.search_tick == u64::MAX {
                self.local_retry(unit.id) || o.blocked >= 8
            } else {
                self.tick.0.saturating_sub(o.search_tick) >= 8
            }
        });
        // A worker standing inside another body asks sooner, but still on a
        // cadence of its own (every fourth tick), never every tick.
        let overlapped = self.units[index].obstruction.is_some_and(|o| {
            o.search_tick == u64::MAX || self.tick.0.saturating_sub(o.search_tick) >= 4
        }) && self.has_work_task(unit.id)
            && self.local_position_occupied(index, unit.position);
        if !due && !overlapped {
            return false;
        }
        let Some(obstruction) = &mut self.units.unreported(index).obstruction else {
            return false;
        };
        if obstruction.search_tick == self.tick.0 {
            return false;
        }
        obstruction.search_tick = self.tick.0;
        true
    }

    pub(crate) fn observe_unit_progress(&mut self, index: usize) {
        // Obstruction bookkeeping only: not reported (`Units::unreported`).
        let unit = self.units.unreported(index);
        if unit.order.is_none() && unit.formation.is_none() {
            unit.obstruction = None;
        } else if let Some(obstruction) = &mut unit.obstruction {
            let remaining = distance(unit.state.position, obstruction.goal);
            // A sideways oscillation cannot replenish the avoidance budget.
            if remaining.saturating_add(512) <= obstruction.remaining {
                obstruction.remaining = remaining;
                obstruction.blocked = 0;
                obstruction.fruitless = 0;
            }
        }
    }

    pub(crate) fn settle_obstructed_unit(&mut self, index: usize) -> bool {
        let _span = self.fine_span("settling");
        let Some(obstruction) = self.units[index].obstruction else {
            return false;
        };
        if self.units[index].order.is_none() {
            return false;
        }
        // A group leader's order is the whole group's route. Its own body
        // being blocked while it steers to its slot must not end that route;
        // the group's per-member stall wait covers a boxed-in unit.
        if self.units[index].formation.is_some() {
            return false;
        }
        if obstruction.blocked < 16 {
            return false;
        }
        let unit = self.units[index].state;
        let plain_move = self.can_adjust_arrival(index);
        // A builder at a legal fractional contact must hand back a taken
        // tile so construction can retry a different perimeter work spot.
        let build_arrival = self
            .economy
            .builders
            .get(&unit.id)
            .and_then(|task| self.building(task.building))
            .is_some_and(|building| {
                super::super::economy::placement::adjacent(
                    building.footprint,
                    unit.position.tile_floor(),
                )
            });
        let nearby = ((plain_move || build_arrival)
            && distance(unit.position, obstruction.goal) <= 768
            && self.position_occupied(index, obstruction.goal, true)
            || self.at_gather_arrival(index))
            && self.arrival_position_free(index);
        if !nearby && obstruction.blocked < GIVE_UP_AFTER_TICKS {
            let unavailable = if self.local_retry(unit.id) && obstruction.blocked >= 16 {
                let land_work = self.land_resource_approach(index);
                self.redirect_gather_arrival(index) == Some(false) && land_work
            } else {
                false
            };
            // End a proved unavailable work approach. Other obstructions keep
            // yielding/re-pathing until the ordinary bounded give-up below.
            if !unavailable {
                return false;
            }
        }
        self.clear_planner(index);
        // Physical traffic can clear. Land gatherers keep their job and wait
        // before asking for a fresh approach.
        let error = (!nearby).then(|| {
            if self.land_resource_approach(index) {
                GameWorldError::PathBudgetExceeded
            } else {
                GameWorldError::Unreachable
            }
        });
        self.set_movement_error(index, error);
        let stored = &mut self.units[index];
        stored.order = None;
        stored.route.clear();
        stored.obstruction = None;
        stored.state.previous_position = unit.position;
        stored.state.moving = false;
        stored.state.planning = false;
        if plain_move && stored.state.task == UnitTask::Moving {
            stored.state.task = if unit.carried.is_some() {
                UnitTask::Carrying
            } else {
                UnitTask::Idle
            };
        }
        self.index_destination(unit.id);
        self.economy.gatherers.wake_walking(unit.id);
        self.combat.healing.wake(unit.id);
        true
    }
}

/// Rings of tiles searched around a stranded body for walkable ground. A body
/// is only ever a fraction of a tile off it; older saves and foundations can
/// leave it a few tiles deep.
const GROUND_RINGS: i32 = 8;

impl GameWorld {
    /// A land body whose centre stands on a tile it may not walk: pushed there
    /// by an older build, or left there by a save. Every ordinary step from
    /// such a tile is refused, so it would freeze.
    pub(crate) fn stranded_off_ground(&self, index: usize) -> bool {
        let unit = self.units[index].state;
        if unit.kind.is_naval() || unit.hp == 0 || self.near_deck(unit.position) {
            return false;
        }
        let tile = unit.position.tile_floor();
        self.economy.blocked_tiles.contains(&tile)
            || !self
                .unit_tile_passable(unit.kind, tile, &|| false)
                .unwrap_or(false)
    }

    /// The centre of the walkable tile nearest to `at`, searched ring by ring.
    pub(crate) fn nearest_ground(
        &self,
        kind: crate::UnitKind,
        at: WorldPosition,
    ) -> Option<WorldPosition> {
        let here = at.tile_floor();
        for ring in 1..=GROUND_RINGS {
            let mut best = None;
            for dy in -ring..=ring {
                for dx in -ring..=ring {
                    if dx.abs() != ring && dy.abs() != ring {
                        continue;
                    }
                    let tile = aoe_core::TileCoord::new(here.x + dx, here.y + dy);
                    let Ok(centre) = WorldPosition::from_tile_center(tile) else {
                        continue;
                    };
                    if !self.config.valid_ground_position(centre)
                        || self.economy.blocked_tiles.contains(&tile)
                        || !self
                            .unit_tile_passable(kind, tile, &|| false)
                            .unwrap_or(false)
                    {
                        continue;
                    }
                    let (x, y) = (
                        i64::from(centre.x) - i64::from(at.x),
                        i64::from(centre.y) - i64::from(at.y),
                    );
                    let key = (x * x + y * y, tile.y, tile.x);
                    if best.is_none_or(|(old, _)| key < old) {
                        best = Some((key, centre));
                    }
                }
            }
            if let Some((_, centre)) = best {
                return Some(centre);
            }
        }
        None
    }

    /// One walking step of a stranded body towards the nearest walkable tile,
    /// at its own speed: it walks off, it is never placed. Its order stays.
    /// False when it is not stranded or no ground is near.
    pub(crate) fn step_onto_ground(&mut self, index: usize) -> bool {
        if !self.stranded_off_ground(index) {
            return false;
        }
        let unit = self.units[index].state;
        let Some(goal) = self.nearest_ground(unit.kind, unit.position) else {
            return false;
        };
        let (speed, denominator) = self.movement_speed(unit.kind, unit.player);
        let budget = (speed / denominator).clamp(1, 512) as i32;
        let next = crate::game_world::formation::group_step(unit.position, goal, budget);
        if next == unit.position {
            return false;
        }
        let stored = &mut self.units[index].state;
        stored.previous_position = unit.position;
        stored.position = next;
        stored.facing = super::facing_for(
            i64::from(next.x - unit.position.x),
            i64::from(next.y - unit.position.y),
            unit.facing,
        );
        let after = *stored;
        self.track_unit_step(unit.id, unit.position.tile_floor(), &after);
        let bucket = aoe_core::ChunkCoord::from_position(next);
        if self.units[index].bucket != bucket {
            self.move_bucket(index, bucket);
        }
        if unit.position.tile_floor() != next.tile_floor() {
            self.update_unit_vision(unit.id);
        }
        // Its own leg now starts where it stands; a member's leg is its group's.
        if self.units[index].formation.is_none()
            && let Some(order) = self.units[index].order
        {
            self.units[index].order = Some(crate::MovementOrder {
                origin: next,
                segment_length: crate::game_path::segment_length(
                    i64::from(order.waypoint.x - next.x),
                    i64::from(order.waypoint.y - next.y),
                )
                .max(1),
                travelled: 0,
                speed_carry: 0,
                ..order
            });
        }
        true
    }
}
