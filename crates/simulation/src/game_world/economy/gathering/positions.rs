//! Static resource perimeters are derived once per node/kind and ground change.
//! Dynamic reservations and body clearance are still checked for each worker.
use crate::game_world::movement_step::slots::{perimeter_positions, within_work_reach};
use crate::{GameWorld, UnitKind};
use aoe_core::{TileCoord, WorldPosition};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

#[derive(Debug)]
pub(super) struct Positions {
    pub inner: Vec<WorldPosition>,
    pub outer: Vec<WorldPosition>,
    pub contact_tiles: Vec<TileCoord>,
    pub constrained: bool,
}

// Ground edits touch short row ranges, for every kind that works there.
type Key = (i32, i32, u16);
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

    fn invalidate(&mut self, area: aoe_core::TileRect) {
        // Perimeter bodies reach two tiles past the resource. Include
        // both sides of every boundary, even across a map chunk seam.
        let x0 = area.min.x.saturating_sub(2);
        let x1 = area.max.x.saturating_add(1);
        let y0 = area.min.y.saturating_sub(2);
        let y1 = area.max.y.saturating_add(1);
        for entries in [&mut self.current, &mut self.previous] {
            if entries.is_empty() {
                continue;
            }
            if i64::from(y1) - i64::from(y0) >= entries.len() as i64 {
                // A long wall can span more rows than there are cached sites.
                let band = (y0, i32::MIN, 0)..=(y1, i32::MAX, u16::MAX);
                entries
                    .extract_if(band, |&(_, x, _), _| (x0..=x1).contains(&x))
                    .for_each(drop);
            } else {
                for y in y0..=y1 {
                    let row = (y, x0, 0)..=(y, x1, u16::MAX);
                    entries.extract_if(row, |_, _| true).for_each(drop);
                }
            }
        }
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

    /// Drops steps and work sites in reach of each ground edit.
    pub(crate) fn invalidate_all(&mut self, areas: &[aoe_core::TileRect]) {
        let steps = self.steps.get_mut().unwrap_or_else(|e| e.into_inner());
        let entries = self.entries.get_mut().unwrap_or_else(|e| e.into_inner());
        for &area in areas {
            steps.invalidate(area);
            entries.invalidate(area);
        }
    }
}

impl GameWorld {
    pub(super) fn static_work_positions(
        &self,
        kind: UnitKind,
        target: TileCoord,
    ) -> Arc<Positions> {
        let key = (target.y, target.x, kind as u16);
        let mut entries = self
            .economy
            .work_positions
            .entries
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(points) = entries.get(&key) {
            return points;
        }
        let mut inner = work_candidates(kind, target);
        let count = inner.len();
        inner.retain(|&at| self.interaction_static_clear(kind, at));
        let constrained = inner.len() != count;
        let mut outer = if kind.is_naval() {
            Vec::new()
        } else {
            outer_work_candidates(kind, target)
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
        let known = (-2..=2).all(|dy| {
            (-2..=2).all(|dx| {
                self.unit_tile_passable(kind, TileCoord::new(target.x + dx, target.y + dy), &|| {
                    false
                })
                .is_ok()
            })
        });
        if known {
            entries.insert(key, Arc::clone(&points));
        }
        points
    }
}

fn work_candidates(kind: UnitKind, target: TileCoord) -> Vec<aoe_core::WorldPosition> {
    if kind.is_naval() {
        // Half-tile hull separation with quarter-tile shore clearance:
        // sample both legal lanes, instead of two outer hull corners.
        let mut points = Vec::new();
        for dy in -1..=1 {
            for dx in -1..=1 {
                for y in [256, 768] {
                    for x in [256, 768] {
                        let at = aoe_core::WorldPosition::new(
                            (target.x + dx) * 1024 + x,
                            (target.y + dy) * 1024 + y,
                        );
                        if within_work_reach(kind, at, target) {
                            points.push(at);
                        }
                    }
                }
            }
        }
        points
    } else {
        let rect = aoe_core::TileRect::from_xywh(target.x, target.y, 1, 1);
        perimeter_positions(rect, kind)
    }
}

fn outer_work_candidates(kind: UnitKind, target: TileCoord) -> Vec<aoe_core::WorldPosition> {
    let mut points = Vec::new();
    let reach = kind.collision_radius() + 104;
    let lo = aoe_core::WorldPosition::new(target.x * 1024 - reach, target.y * 1024 - reach);
    let hi =
        aoe_core::WorldPosition::new((target.x + 1) * 1024 + reach, (target.y + 1) * 1024 + reach);
    for n in 0..16 {
        let along = (hi.x - lo.x) * n / 16;
        for at in [
            aoe_core::WorldPosition::new(lo.x + along, lo.y),
            aoe_core::WorldPosition::new(lo.x + along, hi.y),
            aoe_core::WorldPosition::new(lo.x, lo.y + along),
            aoe_core::WorldPosition::new(hi.x, lo.y + along),
        ] {
            if within_work_reach(kind, at, target) {
                points.push(at);
            }
        }
    }
    points
}

#[cfg(test)]
mod tests;
