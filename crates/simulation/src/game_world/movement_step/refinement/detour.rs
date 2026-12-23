//! The way round that a blocked mover will ask for this tick, searched on the
//! workers from where all stand before anybody moves. The ordered pass takes the
//! answer to the very question it asks; every step along the way is still checked
//! when it is made.
use super::*;

/// The questions a worker answered for one mover.
#[derive(Clone, Debug)]
pub(in crate::game_world::movement_step) struct Detour {
    index: usize,
    from: WorldPosition,
    found: Vec<Found>,
}

#[derive(Clone, Debug)]
struct Found {
    goal: WorldPosition,
    free_arrival: bool,
    path: Option<VecDeque<WorldPosition>>,
}

/// Where a blocked mover means to meet its route again.
pub(super) struct Rejoin {
    pub(super) goal: WorldPosition,
    /// Route points it leaves out.
    pub(super) pops: usize,
    pub(super) bypass: bool,
    pub(super) short_join: bool,
}

/// A place to the side of a boxed-in mover.
pub(super) struct Lateral {
    pub(super) goal: WorldPosition,
    towards: (i64, i64),
    /// The length of `towards`.
    length: i64,
}

impl Lateral {
    /// Whether a way leads at least half a tile to this side.
    pub(super) fn reached(
        &self,
        path: Option<&VecDeque<WorldPosition>>,
        from: WorldPosition,
    ) -> bool {
        path.and_then(|path| path.back()).is_some_and(|end| {
            let progress = (i64::from(end.x) - i64::from(from.x)) * self.towards.0
                + (i64::from(end.y) - i64::from(from.y)) * self.towards.1;
            progress >= self.length * 512
        })
    }
}

/// Whether a way ends no nearer to `goal` than it begins.
pub(super) fn no_nearer(
    path: Option<&VecDeque<WorldPosition>>,
    goal: WorldPosition,
    from: WorldPosition,
) -> bool {
    path.and_then(|path| path.back())
        .is_none_or(|&at| distance(at, goal).saturating_add(64) >= distance(from, goal))
}

impl GameWorld {
    /// The two places a boxed-in mover sidles to, the remembered side first.
    pub(super) fn lateral_goals(&self, index: usize, order: &MovementOrder) -> [Lateral; 2] {
        let from = self.units[index].state.position;
        let dx = i64::from(order.waypoint.x) - i64::from(from.x);
        let dy = i64::from(order.waypoint.y) - i64::from(from.y);
        let length = i64::from(distance(from, order.waypoint)).max(1);
        let side = i64::from(self.units[index].obstruction.map_or(1, |o| o.side));
        [side, -side].map(|side| {
            let towards = (-dy * side, dx * side);
            let goal = WorldPosition::new(
                from.x.saturating_add((towards.0 * 1536 / length) as i32),
                from.y.saturating_add((towards.1 * 1536 / length) as i32),
            );
            Lateral {
                goal,
                towards,
                length,
            }
        })
    }

    /// The searches `refine_unit_route` makes for this mover if it is still
    /// blocked when its turn comes.
    pub(in crate::game_world::movement_step) fn plan_detour(
        &self,
        index: usize,
        order: &MovementOrder,
    ) -> Option<Detour> {
        let unit = &self.units[index];
        let obstruction = unit.obstruction?;
        let blocked = obstruction.blocked + self.config.reference_ticks_per_tick();
        let due = obstruction.search_tick == u64::MAX
            || self.tick.0.saturating_sub(obstruction.search_tick) >= 8;
        if blocked < 8 || !due {
            return None;
        }
        let Rejoin {
            goal,
            pops,
            bypass,
            short_join,
        } = self.rejoin_goal(index, order);
        let from = unit.state.position;
        let free_arrival = (short_join || bypass) && pops == 0;
        let path = self.local_search(index, goal, free_arrival, STEP);
        let escapes = blocked >= 48
            && pops == 0
            && (short_join || (bypass && unit.formation.is_some()))
            && no_nearer(path.as_ref(), goal, from);
        let mut found = vec![Found {
            goal,
            free_arrival,
            path,
        }];
        if escapes {
            for lateral in self.lateral_goals(index, order) {
                let path = self.local_search(index, lateral.goal, true, STEP);
                let reached = lateral.reached(path.as_ref(), from);
                found.push(Found {
                    goal: lateral.goal,
                    free_arrival: true,
                    path,
                });
                if reached {
                    break;
                }
            }
        }
        Some(Detour { index, from, found })
    }

    pub(super) fn planned_or_search(
        &mut self,
        index: usize,
        goal: WorldPosition,
        free_arrival: bool,
    ) -> Option<VecDeque<WorldPosition>> {
        let from = self.units[index].state.position;
        if let Some(plan) = self.mover_turn.detour()
            && (plan.index, plan.from) == (index, from)
            && let Some(at) = plan
                .found
                .iter()
                .position(|found| found.goal == goal && found.free_arrival == free_arrival)
        {
            let path = plan.found.swap_remove(at).path;
            // A body that moved earlier in this tick may have taken the free
            // place this way ends at.
            let id = self.units[index].state.id;
            let taken = path
                .as_ref()
                .and_then(|path| path.back())
                .is_some_and(|&end| free_arrival && self.destination_point_reserved(end, id));
            if !taken {
                return path;
            }
        }
        self.local_search(index, goal, free_arrival, STEP)
    }
}
