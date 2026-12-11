use crate::GameWorld;
use aoe_core::{TileCoord, WorldPosition};
use std::collections::VecDeque;

#[derive(Debug, Default)]
pub(crate) struct LookaheadWork {
    /// Work on the leg whose search is still in progress.
    pending: u64,
    /// A leg still owes its work until the mover reaches its endpoint.
    legs: VecDeque<Leg>,
}

#[derive(Debug)]
struct Leg {
    end: TileCoord,
    work: u64,
    emitted: bool,
}

impl LookaheadWork {
    pub(crate) fn spend(&mut self, work: u32) {
        self.pending += u64::from(work);
    }

    pub(crate) fn commit(&mut self, end: TileCoord) {
        if self.pending != 0 {
            self.legs.push_back(Leg {
                end,
                work: std::mem::take(&mut self.pending),
                emitted: false,
            });
        }
    }

    pub(crate) fn walk(&mut self, at: TileCoord) {
        while self
            .legs
            .front()
            .is_some_and(|leg| leg.emitted && leg.end == at)
        {
            self.legs.pop_front();
        }
    }

    /// A straightened formation edge can replace several original waypoints.
    /// Its endpoint consumes the legs that ended along those waypoints.
    pub(crate) fn reshape(
        &mut self,
        original: &[WorldPosition],
        points: &[(usize, WorldPosition)],
    ) {
        for leg in self.legs.iter_mut().filter(|leg| leg.emitted) {
            if let Some(at) = original
                .iter()
                .position(|point| point.tile_floor() == leg.end)
                && let Some(&(_, point)) = points.iter().find(|&&(end, _)| end >= at)
            {
                leg.end = point.tile_floor();
            }
        }
    }

    pub(crate) fn rejoin(
        &mut self,
        replaced: impl Iterator<Item = WorldPosition> + Clone,
        join: WorldPosition,
    ) {
        for leg in self.legs.iter_mut().filter(|leg| leg.emitted) {
            if replaced.clone().any(|point| point.tile_floor() == leg.end) {
                leg.end = join.tile_floor();
            }
        }
    }
}

impl GameWorld {
    pub(crate) fn emit_route_lookahead(&mut self, index: usize, route: &VecDeque<TileCoord>) {
        if let Some(ahead) = &mut self.units.unreported(index).lookahead_work {
            for leg in ahead.legs.iter_mut().filter(|leg| !leg.emitted) {
                leg.emitted = route.contains(&leg.end);
            }
        }
    }

    pub(crate) fn walk_route_lookahead(&mut self, index: usize, at: TileCoord) {
        if let Some(ahead) = &mut self.units.unreported(index).lookahead_work {
            ahead.walk(at);
        }
    }

    pub(crate) fn observe_route_lookahead_step(&mut self, index: usize, position: WorldPosition) {
        let unit = self.units.unreported(index);
        if let Some(ahead) = &mut unit.lookahead_work
            && unit.order.is_some_and(|order| order.waypoint == position)
        {
            ahead.walk(position.tile_floor());
        }
    }

    pub(crate) fn discard_route_lookahead(&mut self, index: usize) {
        if let Some(ahead) = self.units.unreported(index).lookahead_work.take() {
            self.route_metrics.route_work_lookahead_unwalked +=
                ahead.pending + ahead.legs.iter().map(|leg| leg.work).sum::<u64>();
        }
    }

    /// Invalidating a frontier keeps the already emitted movement waypoints.
    pub(crate) fn invalidate_route_planner(&mut self, index: usize) {
        let _ = self.take_planner(index);
        if let Some(ahead) = &mut self.units.unreported(index).lookahead_work {
            let mut lost = std::mem::take(&mut ahead.pending);
            ahead.legs.retain(|leg| {
                if !leg.emitted {
                    lost += leg.work;
                }
                leg.emitted
            });
            self.route_metrics.route_work_lookahead_unwalked += lost;
        }
    }
}
