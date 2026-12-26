//! A camera pan only uncovers a few strips. Find workers in the unit
//! buckets and their work sites here, even when the two are far apart.
use super::*;
use crate::game_world::IdList;
use aoe_core::{SPATIAL_CHUNK_TILES, TileRect};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

type Cell = (i32, i32);

fn cell(tile: TileCoord) -> Cell {
    let n = SPATIAL_CHUNK_TILES;
    (tile.y.div_euclid(n), tile.x.div_euclid(n))
}

#[derive(Debug, Default)]
pub(in crate::game_world::economy::gathering) struct WorkSites(BTreeMap<Cell, IdList>);

impl WorkSites {
    pub(in crate::game_world::economy::gathering) fn replace(
        &mut self,
        id: EntityId,
        from: Option<TileCoord>,
        to: Option<TileCoord>,
    ) {
        if from == to {
            return;
        }
        let (old, new) = (from.map(cell), to.map(cell));
        if old == new {
            return;
        }
        if let Some(key) = old
            && let Some(ids) = self.0.get_mut(&key)
        {
            ids.remove(&id);
            if ids.is_empty() {
                self.0.remove(&key);
            }
        }
        if let Some(key) = new {
            self.0.entry(key).or_default().insert(id);
        }
    }

    fn near(&self, area: TileRect) -> impl Iterator<Item = EntityId> + '_ {
        let (y0, x0) = cell(area.min);
        let (y1, x1) = cell(TileCoord::new(area.max.x - 1, area.max.y - 1));
        (y0..=y1)
            .flat_map(move |y| self.0.range((y, x0)..=(y, x1)))
            .flat_map(|(_, ids)| ids.iter().copied())
    }
}

impl GameWorld {
    /// Wake every newly watched trip before the next gathering step.
    pub(crate) fn wake_trips_in_view(&mut self, areas: &[TileRect]) {
        let jobs = &self.economy.gatherers;
        if areas.is_empty() || jobs.sites.0.is_empty() {
            return;
        }
        let mut woken = Vec::new();
        for &area in areas {
            self.visit_units_in_rect(area, |unit| {
                if matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip)
                    && jobs.get(&unit.id).is_some_and(|job| job.remote.is_some())
                {
                    woken.push(unit.id);
                }
            });
            woken.extend(jobs.sites.near(area).filter(|id| {
                jobs.get(id)
                    .is_some_and(|job| job.remote.is_some() && area.contains(job.tile))
            }));
        }
        woken.sort_unstable();
        woken.dedup();
        #[cfg(test)]
        {
            let inside = |tile| areas.iter().any(|area| area.contains(tile));
            let expected: Vec<_> = jobs
                .iter()
                .filter(|(id, job)| {
                    job.remote.is_some()
                        && (inside(job.tile)
                            || self
                                .unit(**id)
                                .is_some_and(|u| inside(u.position.tile_floor())))
                })
                .map(|(&id, _)| id)
                .collect();
            assert_eq!(woken, expected, "missed a trip at a view boundary");
        }
        for id in woken {
            self.economy.gatherers.wake(id);
        }
    }
}
