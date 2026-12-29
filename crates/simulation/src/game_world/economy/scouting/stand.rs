//! When a scout does not ride into the dark: it was hit, it waits, or nothing is
//! left.
use super::{AutoScout, DANGER_TICKS, REST_TICKS, goal::DANGER_ROUND, near};
use crate::{GameWorld, UnitTask};
use aoe_core::{EntityId, TileCoord, WorldPosition};

impl GameWorld {
    /// Dark ground is left, but all of it is left alone for now: the scout looks
    /// again when the first of that ends, and is not idle until then.
    pub(super) fn wait_scout(
        &mut self,
        id: EntityId,
        job: &mut AutoScout,
        changed: &mut Vec<EntityId>,
    ) {
        self.economy.scout_searches.remove(&id);
        let rest = self.tick.0 + self.config.ticks(REST_TICKS);
        let avoided = job.refused.iter().chain(&job.dangers);
        let again = avoided.map(|&(_, until)| until).min();
        job.rest_until = Some(again.map_or(rest, |again| again.min(rest)));
        job.rests = 0;
        let unit = &mut self.units[self.lookup[&id]];
        if unit.state.task == UnitTask::Idle {
            unit.state.task = UnitTask::Moving;
            changed.push(id);
        }
    }

    /// One step farther from everything that hit it lately; false when it is far
    /// enough or cannot.
    pub(super) fn leave_danger(&mut self, id: EntityId) -> bool {
        let (Some(unit), Some(job)) = (self.unit(id), self.economy.scouts.get(&id)) else {
            return false;
        };
        let (at, now) = (unit.position.tile_floor(), self.tick.0);
        let dangers: Vec<_> = job
            .dangers
            .iter()
            .filter(|&&(_, until)| until > now)
            .filter_map(|&(danger, _)| WorldPosition::from_tile_center(danger).ok())
            .collect();
        let close = dangers
            .iter()
            .any(|danger| near(danger.tile_floor(), at) <= DANGER_ROUND);
        let leaves = close
            && self.flee(id, |to| {
                let away = dangers.iter().map(|danger| {
                    let (x, y) = (i64::from(to.x - danger.x), i64::from(to.y - danger.y));
                    x * x + y * y
                });
                away.min().unwrap_or(0)
            });
        let leaves = leaves && self.units[self.lookup[&id]].order.is_some();
        if let Some(job) = self.economy.scouts.get_mut(&id) {
            job.leaving = leaves;
        }
        leaves
    }

    /// No dark ground left that it can reach: it rests, longer each time, for a
    /// gate or a bridge. A way may have opened behind the search, so it waits
    /// after the first one and is idle only after the second in a row.
    pub(super) fn rest_scout(
        &mut self,
        id: EntityId,
        job: &mut AutoScout,
        changed: &mut Vec<EntityId>,
    ) {
        self.economy.scout_searches.remove(&id);
        let now = self.tick.0;
        job.rest_until = Some(now + (self.config.ticks(REST_TICKS) << job.rests.min(2)));
        let unit = &mut self.units[self.lookup[&id]];
        if unit.order.is_some() || unit.state.planning {
            // It looks again where its ride ends, not twice from there.
            return;
        }
        job.rests += 1;
        if job.rests > 1 && unit.state.task == UnitTask::Moving {
            unit.state.task = UnitTask::Idle;
            changed.push(id);
        }
    }

    /// Something at `danger` hit a scout: it chooses another way at once and
    /// keeps off that place for a while. False when it stands without a ride.
    pub(crate) fn scout_hit(&mut self, id: EntityId, danger: TileCoord) -> bool {
        let until = self.tick.0 + self.config.ticks(DANGER_TICKS);
        let rides = self
            .lookup
            .get(&id)
            .is_some_and(|&index| self.units[index].order.is_some());
        let Some(job) = self.economy.scouts.get_mut(&id) else {
            return rides;
        };
        if let Some(known) = job
            .dangers
            .iter_mut()
            .find(|(at, _)| near(*at, danger) <= DANGER_ROUND / 2)
        {
            known.1 = until;
            return rides;
        }
        job.dangers.push((danger, until));
        job.goal = None;
        job.search = None;
        job.at_once = true;
        job.rest_until = None;
        job.rests = 0;
        job.leaving = false;
        self.route_metrics.scout_escapes += 1;
        if self.economy.scout_searches.insert(id) {
            job.asked = self.tick.0;
        }
        rides
    }
}
