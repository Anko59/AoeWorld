//! Static work places round a resource or a building, derived once per footprint, kind and
//! ground change. Gatherers and builders share them.
//! Dynamic reservations and body clearance are still checked for each worker.
use crate::game_world::movement_step::slots::{squared, within_work_reach, work_ring};
use crate::{GameWorld, UnitKind, game_world::NoWay};
use aoe_core::{EntityId, TileCoord, TileRect, WorldPosition};
use aoe_map::LandBucket;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

#[derive(Debug)]
pub(in super::super) struct Positions {
    pub inner: Vec<WorldPosition>,
    pub outer: Vec<WorldPosition>,
    pub contact_tiles: Vec<TileCoord>,
    pub constrained: bool,
}

#[cfg(test)]
mod tests;

/// The low corner comes first so a local edit can skip distant columns.
type Key = (TileCoord, TileCoord, u16);

#[derive(Debug, Default)]
struct Entries {
    sites: BTreeMap<Key, Arc<Positions>>,
    widest: i32,
}

impl Entries {
    fn invalidate(&mut self, area: TileRect) {
        // A body on the perimeter also depends on neighbouring ground.
        // If max.x + 1 reaches the edit, min.x is at least this far east.
        let west = area.min.x.saturating_sub(self.widest).saturating_sub(1);
        let east = area.max.x.saturating_add(1);
        if west > east || self.sites.is_empty() {
            return;
        }
        let first = TileCoord::new(i32::MIN, i32::MIN);
        let last = TileCoord::new(i32::MAX, i32::MAX);
        let start = (TileCoord::new(west, i32::MIN), first, 0);
        let end = (TileCoord::new(east, i32::MAX), last, u16::MAX);
        self.sites
            .extract_if(start..=end, |&(min, max, _), _| {
                max.x.saturating_add(1) >= area.min.x
                    && max.y.saturating_add(1) >= area.min.y
                    && min.y.saturating_sub(2) < area.max.y
            })
            .for_each(drop);
    }
}

/// Perimeters in use, in two generations of at most 4,096 entries each:
/// a full current generation becomes the previous one, and a perimeter
/// found there moves back to the current one. Perimeters still in use
/// survive a rollover; clearing the whole cache when it filled rebuilt
/// every busy resource's perimeter again on a late-game map.
#[derive(Debug, Default)]
struct Generations {
    current: Entries,
    previous: Entries,
}

impl Generations {
    fn get(&mut self, key: &Key) -> Option<Arc<Positions>> {
        if let Some(points) = self.current.sites.get(key) {
            return Some(Arc::clone(points));
        }
        let points = self.previous.sites.remove(key)?;
        self.insert(*key, Arc::clone(&points));
        Some(points)
    }

    fn insert(&mut self, key: Key, points: Arc<Positions>) {
        // Bounds derived memory, as the single generation did; answers are
        // the same whatever the bound.
        if self.current.sites.len() == 4096 {
            self.previous = std::mem::take(&mut self.current);
        }
        let (min, max, _) = key;
        self.current.widest = self.current.widest.max(max.x.saturating_sub(min.x));
        self.current.sites.insert(key, points);
    }
}

#[derive(Debug, Default)]
pub(crate) struct WorkPositions {
    entries: Mutex<Generations>,
    steps: Mutex<super::steps::Steps>,
}

impl WorkPositions {
    pub(crate) fn steps(&self) -> std::sync::MutexGuard<'_, super::steps::Steps> {
        self.steps.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn clear(&mut self) {
        self.steps
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        *self.entries.get_mut().unwrap_or_else(|e| e.into_inner()) = Generations::default();
    }

    /// Drops only perimeters and steps that can depend on the edits.
    pub(crate) fn invalidate_all(&mut self, areas: &[TileRect]) {
        let steps = self.steps.get_mut().unwrap_or_else(|e| e.into_inner());
        let entries = self.entries.get_mut().unwrap_or_else(|e| e.into_inner());
        for &area in areas {
            steps.invalidate(area);
            entries.current.invalidate(area);
            entries.previous.invalidate(area);
        }
    }
}

impl GameWorld {
    /// A timed approach has already reached the resource, but another body
    /// took its point. Accept the nearest free contact on this side of the
    /// same node, as a walker would. No route search or new job.
    pub(in crate::game_world) fn other_gather_contact(
        &self,
        index: usize,
        to: WorldPosition,
    ) -> Option<WorldPosition> {
        let unit = self.units[index].state;
        let task = self.economy.gatherers.get(&unit.id)?;
        if task.phase != super::GatherPhase::Approaching
            || task.work_position != Some(to)
            || task.farm.is_some()
            || task.animal.is_some()
            || !self.task_remaining(task).is_some_and(|left| left > 0)
        {
            return None;
        }
        let rect = TileRect::from_xywh(task.tile.x, task.tile.y, 1, 1);
        let points = self.work_places(unit.kind, rect);
        points
            .inner
            .iter()
            .chain(&points.outer)
            .copied()
            .filter(|&at| {
                at != to
                    && within_work_reach(unit.kind, at, rect)
                    && !self.watched_tile(at.tile_floor())
                    && !self.destination_point_reserved(at, unit.id)
                    && !self.position_occupied(index, at, false)
                    && self.work_point_clear(index, at)
                    && self.interaction_line_clear(unit.kind, to, at)
            })
            .min_by_key(|&at| squared(to, at))
    }

    /// `walking_resource_refused` for a caller that asks for many workers and
    /// sites: two pieces of ground without a way between them are noted in
    /// `none` and asked about once.
    pub(crate) fn walking_resource_refused_noted(
        &self,
        id: EntityId,
        target: TileCoord,
        none: &mut NoWay,
    ) -> bool {
        let Some(unit) = self.unit(id) else {
            return true;
        };
        if unit.kind.is_naval() {
            return false;
        }
        let Some(bucket) = LandBucket::for_radius(unit.kind.collision_radius()) else {
            return true;
        };
        let from = self.route_origin(unit.kind, unit.position).tile_floor();
        let beside = &self.static_work_positions(unit.kind, target).contact_tiles;
        self.land_closed_noted(unit.player, bucket, from, beside, none)
            && !(self.at_work_position(id, target)
                && self.interaction_static_clear(unit.kind, unit.position))
    }

    pub(super) fn static_work_positions(
        &self,
        kind: UnitKind,
        target: TileCoord,
    ) -> Arc<Positions> {
        self.work_places(kind, TileRect::from_xywh(target.x, target.y, 1, 1))
    }

    /// Where a body of `kind` can stand to work on `rect`, whoever stands there now.
    pub(in super::super) fn work_places(&self, kind: UnitKind, rect: TileRect) -> Arc<Positions> {
        let key = (rect.min, rect.max, kind as u16);
        let mut entries = self
            .economy
            .work_positions
            .entries
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(points) = entries.get(&key) {
            return points;
        }
        let mut inner = work_candidates(kind, rect);
        let count = inner.len();
        inner.retain(|&at| self.interaction_static_clear(kind, at));
        let constrained = inner.len() != count;
        // Only a crowd round one tile squeezes between the ring's places.
        let mut outer = if kind.is_naval() || rect.width() > 1 || rect.height() > 1 {
            Vec::new()
        } else {
            outer_work_candidates(kind, rect)
        };
        outer.retain(|&at| self.interaction_static_clear(kind, at));
        let mut contact_tiles: Vec<_> = inner
            .iter()
            .chain(&outer)
            .map(|at| at.tile_floor())
            .collect();
        contact_tiles.sort_unstable();
        contact_tiles.dedup();
        let points = Arc::new(Positions {
            inner,
            outer,
            contact_tiles,
            constrained,
        });
        // Page failures can recover without a ground edit. Do not retain a
        // negative geometry answer if any tile used by its bodies is unknown.
        let known = (rect.min.y - 2..rect.max.y + 2).all(|y| {
            (rect.min.x - 2..rect.max.x + 2).all(|x| {
                self.unit_tile_passable(kind, TileCoord::new(x, y), &|| false)
                    .is_ok()
            })
        });
        if known {
            entries.insert(key, Arc::clone(&points));
        }
        points
    }
}

fn work_candidates(kind: UnitKind, rect: TileRect) -> Vec<aoe_core::WorldPosition> {
    if kind.is_naval() {
        // Half-tile hull separation with quarter-tile shore clearance:
        // sample both legal lanes, instead of two outer hull corners.
        let mut points = Vec::new();
        for ty in rect.min.y - 1..=rect.max.y {
            for tx in rect.min.x - 1..=rect.max.x {
                for y in [256, 768] {
                    for x in [256, 768] {
                        let at = WorldPosition::new(tx * 1024 + x, ty * 1024 + y);
                        if within_work_reach(kind, at, rect) {
                            points.push(at);
                        }
                    }
                }
            }
        }
        points
    } else {
        work_ring(rect, kind)
    }
}

fn outer_work_candidates(kind: UnitKind, rect: TileRect) -> Vec<aoe_core::WorldPosition> {
    let mut points = Vec::new();
    let reach = kind.collision_radius() + 104;
    let lo = aoe_core::WorldPosition::new(rect.min.x * 1024 - reach, rect.min.y * 1024 - reach);
    let hi = aoe_core::WorldPosition::new(rect.max.x * 1024 + reach, rect.max.y * 1024 + reach);
    for n in 0..16 {
        let along = (hi.x - lo.x) * n / 16;
        for at in [
            aoe_core::WorldPosition::new(lo.x + along, lo.y),
            aoe_core::WorldPosition::new(lo.x + along, hi.y),
            aoe_core::WorldPosition::new(lo.x, lo.y + along),
            aoe_core::WorldPosition::new(hi.x, lo.y + along),
        ] {
            if within_work_reach(kind, at, rect) {
                points.push(at);
            }
        }
    }
    points
}
