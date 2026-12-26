//! A land soldier's first retry, before any passing rights: with a fixed
//! rejoin point, only the circles in the search window can affect the path.
//! Search that window on a worker when its neighbours stand still.
use super::{GameWorld, MovementOrder, RADIUS, STEP, VecDeque, WorldPosition, grid};
use crate::UnitKind;

pub(super) struct Join {
    pub(super) goal: WorldPosition,
    pub(super) pops: usize,
    pub(super) short_join: bool,
    pub(super) bypass: bool,
}

#[derive(Debug)]
pub(in crate::game_world) struct Detour {
    from: WorldPosition,
    goal: WorldPosition,
    kind: UnitKind,
    side: i8,
    circles: Vec<(WorldPosition, i32)>,
    path: VecDeque<WorldPosition>,
}

impl GameWorld {
    /// Pick the join again at apply time. A different goal or the switch
    /// to finding a free arrival invalidates the search.
    pub(super) fn rejoin_goal(&self, index: usize, order: &MovementOrder) -> Join {
        let from = self.units[index].state.position;
        let start = from.tile_floor();
        let stationary_only = self.has_work_task(self.units[index].state.id);
        let mut goal = order.waypoint;
        let mut pops = 0;
        let bypass = order.waypoint != order.destination
            && self.position_occupied(index, order.waypoint, stationary_only);
        let short_join =
            goal.tile_floor().x.abs_diff(start.x) > 1 || goal.tile_floor().y.abs_diff(start.y) > 1;
        if let Some((point, skip)) = self.retained_join(index, start, stationary_only) {
            goal = point;
            pops = skip;
        }
        if self.units[index].route.is_empty() && !self.has_route_navigation() {
            for _ in 0..4 {
                if goal.tile_floor() == order.target_tile {
                    break;
                }
                let next =
                    crate::game_path::next_waypoint(goal, order.target_tile, order.destination);
                if next.tile_floor().x.abs_diff(start.x) > 1
                    || next.tile_floor().y.abs_diff(start.y) > 1
                {
                    break;
                }
                goal = next;
            }
        }
        Join {
            goal,
            pops,
            short_join,
            bypass,
        }
    }

    /// The actor has full-radius contact with every other land body.
    /// No file, work approach, reservation, pursuit or oncoming pass.
    fn plain_detour(&self, index: usize) -> Option<i8> {
        let stored = &self.units[index];
        let unit = &stored.state;
        let obstruction = stored.obstruction?;
        (obstruction.blocked < 16
            && obstruction.pass_until <= self.tick.0
            && !unit.kind.is_naval()
            && unit.kind != UnitKind::Villager
            && unit.attack_target.is_none()
            && stored.formation.is_none()
            && !self.has_work_task(unit.id))
        .then_some(obstruction.side)
    }

    pub(in crate::game_world::movement_step) fn propose_detour(
        &self,
        index: usize,
    ) -> Option<Box<Detour>> {
        let stored = &self.units[index];
        let side = self.plain_detour(index)?;
        if stored
            .obstruction?
            .blocked
            .saturating_add(self.config.reference_ticks_per_tick())
            >= 16
        {
            return None;
        }
        let join = self.rejoin_goal(index, stored.order.as_ref()?);
        if (join.short_join || join.bypass) && join.pops == 0 {
            return None;
        }
        let from = stored.state.position;
        let a = grid(from, STEP);
        let b = grid(join.goal, STEP);
        if a.x.abs_diff(b.x).max(a.y.abs_diff(b.y)) > RADIUS as u32 {
            return None;
        }
        let mut circles = Vec::new();
        if !self.detour_circles(index, |circle| {
            circles.push(circle);
            true
        }) {
            return None;
        }
        let path = self.local_search(index, join.goal, false, STEP, &mut false)?;
        Some(Box::new(Detour {
            from,
            goal: join.goal,
            kind: stored.state.kind,
            side,
            circles,
            path,
        }))
    }

    pub(in crate::game_world::movement_step) fn use_detour(
        &self,
        index: usize,
        goal: WorldPosition,
        plan: &Detour,
    ) -> Option<VecDeque<WorldPosition>> {
        let unit = &self.units[index].state;
        let mut expected = plan.circles.iter();
        if unit.position != plan.from
            || unit.kind != plan.kind
            || goal != plan.goal
            || self.plain_detour(index)? != plan.side
            || !self.detour_circles(index, |circle| expected.next() == Some(&circle))
            || expected.next().is_some()
        {
            return None;
        }
        #[cfg(test)]
        crate::game_world::route_scheduler::GroupWork::unmeasured(|| {
            assert_eq!(
                self.local_search(index, goal, false, STEP, &mut false)
                    .as_ref(),
                Some(&plan.path)
            );
        });
        Some(plan.path.clone())
    }
}
