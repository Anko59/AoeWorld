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

/// The body and its target's footprint, as the footprint's two corners.
type Key = (u16, TileCoord, TileCoord);
type Entries = BTreeMap<Key, Arc<Positions>>;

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
        if let Some(points) = self.current.get(key) {
            return Some(Arc::clone(points));
        }
        let points = self.previous.remove(key)?;
        self.insert(*key, Arc::clone(&points));
        Some(points)
    }

    fn insert(&mut self, key: Key, points: Arc<Positions>) {
        // Bounds derived memory, as the single generation did; answers are
        // the same whatever the bound.
        if self.current.len() == 4096 {
            self.previous = std::mem::take(&mut self.current);
        }
        self.current.insert(key, points);
    }

    fn retain(&mut self, keep: impl Fn(&Key) -> bool) {
        self.current.retain(|key, _| keep(key));
        self.previous.retain(|key, _| keep(key));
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

    /// Drops what depends on ground inside `areas`, in one scan.
    pub(crate) fn invalidate_all(&mut self, areas: &[aoe_core::TileRect]) {
        for &area in areas {
            self.steps
                .get_mut()
                .unwrap_or_else(|e| e.into_inner())
                .invalidate(area);
        }
        // Perimeter bodies can touch the resource's neighbouring ground.
        self.entries
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|&(_, min, max)| {
                areas.iter().all(|area| {
                    max.x + 1 < area.min.x
                        || max.y + 1 < area.min.y
                        || min.x - 2 >= area.max.x
                        || min.y - 2 >= area.max.y
                })
            });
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
        let key = (kind as u16, rect.min, rect.max);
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

#[cfg(test)]
mod tests {
    use super::*;

    const GENERATION: usize = 4096;

    fn points() -> Arc<Positions> {
        Arc::new(Positions {
            inner: Vec::new(),
            outer: Vec::new(),
            contact_tiles: Vec::new(),
            constrained: false,
        })
    }

    fn key(i: usize) -> Key {
        (
            0,
            TileCoord::new(i as i32, 0),
            TileCoord::new(i as i32 + 1, 1),
        )
    }

    #[test]
    fn perimeters_in_use_survive_a_full_generation() {
        let mut cache = Generations::default();
        for i in 0..GENERATION {
            cache.insert(key(i), points());
        }
        // The rollover keeps the full generation as the previous one.
        cache.insert(key(GENERATION), points());
        assert_eq!(cache.current.len(), 1);
        assert!(cache.get(&key(7)).is_some(), "a used perimeter moves back");
        for i in GENERATION + 1..2 * GENERATION {
            cache.insert(key(i), points());
        }
        // A second rollover drops only what nobody asked for since.
        assert!(cache.get(&key(7)).is_some());
        assert!(cache.get(&key(8)).is_none());
        assert!(cache.current.len() + cache.previous.len() <= 2 * GENERATION);
        cache.retain(|&(_, tile, _)| tile.x != 7);
        assert!(cache.get(&key(7)).is_none(), "ground edits reach both");
    }
}
