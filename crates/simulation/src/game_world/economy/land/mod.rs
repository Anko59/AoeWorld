//! Derived tile ownership: the influence of completed buildings. A Steward's or
//! Vassal's walking zone is not part of it: the zone reaches its viewer apart.
//! Integer discs, clipped to the map; nearest source wins (ID breaks ties).
//! Row sweeps avoid work proportional to the map area or the unit population.
use crate::{BuildingKind, ConstructionState, GameWorld};
use aoe_core::{PlayerId, TileCoord};
use std::collections::BTreeMap;
use std::sync::Arc;
mod index;
mod raster;
pub(crate) mod walking;
use raster::{coalesce, raster};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HoldingSpan {
    pub player: PlayerId,
    pub y: i32,
    pub x0: i32,
    pub x1: i32,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct LandControl {
    pub tiles: u64,
    pub share_ppm: u32,
    pub shapes: Vec<HoldingSpan>,
}
#[derive(Debug, Default)]
pub(crate) struct Cache {
    epoch: Option<u64>,
    rows: BTreeMap<i32, Vec<HoldingSpan>>,
    totals: BTreeMap<PlayerId, u64>,
    viewers: BTreeMap<(PlayerId, bool), Arc<LandControl>>,
    rebuilds: u64,
    index: index::Index,
    own_sources: BTreeMap<PlayerId, Vec<(PlayerId, TileCoord, i32)>>,
    /// Each viewer's drawn influence and the sources it was drawn from, kept
    /// across seconds: drawing was 94% of a report, and 83% of reports on the
    /// owner's Anatolia 4 had the same sources as the viewer's previous one.
    known: BTreeMap<PlayerId, Known>,
}

type Sources = Vec<(PlayerId, TileCoord, i32)>;
#[derive(Clone, Debug)]
struct Known {
    sources: Sources,
    rows: Arc<BTreeMap<i32, Vec<HoldingSpan>>>,
    totals: BTreeMap<PlayerId, u64>,
}

fn radius(kind: BuildingKind) -> i32 {
    match kind {
        BuildingKind::TownCenter => 12,
        BuildingKind::Castle => 16,
        BuildingKind::WatchTower | BuildingKind::GuardTower | BuildingKind::Keep => 8,
        BuildingKind::Outpost => 6,
        BuildingKind::Bridge => 0,
        BuildingKind::PalisadeWall
        | BuildingKind::StoneWall
        | BuildingKind::PalisadeGate
        | BuildingKind::StoneGate => 1,
        BuildingKind::Farm => 2,
        _ => 4,
    }
}
impl GameWorld {
    /// At most one shared repainting and one clipped report per viewer per second.
    /// New exploration is included next second. Fog mode changes clip immediately.
    /// Derived caches are deliberately excluded from the canonical replay hash.
    fn refresh_land(&self, cache: &mut Cache) {
        let epoch = self.tick.0 / 20;
        if cache.epoch != Some(epoch) {
            cache.revise(self);
            cache.viewers.clear();
            cache.epoch = Some(epoch);
        }
    }
    /// Scalar reports share one global source scan, without building geometry.
    pub fn held_land(&self, viewer: PlayerId) -> (u64, u32) {
        let mut cache = self.economy.land.lock().unwrap_or_else(|e| e.into_inner());
        self.refresh_land(&mut cache);
        let tiles = cache.totals.get(&viewer).copied().unwrap_or(0);
        (
            tiles,
            (tiles * 1_000_000 / (self.config.width_tiles as u64 * self.config.height_tiles as u64))
                as u32,
        )
    }
    /// The cache lock covers only the shared refresh and the memo: viewers'
    /// clipped reports are built outside it, so a fan-out can build many in
    /// parallel. Two racing builds of one report are equal; the first stored
    /// is the one every caller shares.
    pub fn land_control(&self, viewer: PlayerId) -> Arc<LandControl> {
        self.land_control_seen(viewer, self.fog_disabled())
    }
    /// `land_control`, with the held land of every player when `everything`.
    pub fn land_control_seen(&self, viewer: PlayerId, everything: bool) -> Arc<LandControl> {
        let key = (viewer, everything);
        let (tiles, epoch, mut shapes, own) = {
            let mut cache = self.economy.land.lock().unwrap_or_else(|e| e.into_inner());
            self.refresh_land(&mut cache);
            if let Some(report) = cache.viewers.get(&key) {
                return report.clone();
            }
            let tiles = cache.totals.get(&viewer).copied().unwrap_or(0);
            let (shapes, own) = if everything {
                (cache.rows.values().flatten().copied().collect(), Vec::new())
            } else {
                let own = cache.own_sources.get(&viewer).cloned().unwrap_or_default();
                (Vec::new(), own)
            };
            (tiles, cache.epoch, shapes, own)
        };
        if !everything {
            // Intersect sparse explored runs with held rows, never extrapolating
            // an entire influence disc from a single explored building.
            let mut sources = self
                .remembered_land_buildings(viewer)
                .filter(|b| b.hp > 0 && b.state == ConstructionState::Complete)
                .filter_map(|b| {
                    let r = radius(b.kind);
                    (r > 0).then_some((
                        b.player,
                        TileCoord::new(
                            (b.footprint.min.x + b.footprint.max.x) / 2,
                            (b.footprint.min.y + b.footprint.max.y) / 2,
                        ),
                        r,
                    ))
                })
                .collect::<Vec<_>>();
            // Enemy administrators/garrisons are private: never infer their
            // domains from live state. Building influence uses last sightings.
            sources.extend(own);
            let known = self.known_land(viewer, sources);
            // Rows are in order and apart from each other: clipped and joined
            // side by side.
            let rows: Vec<&Vec<HoldingSpan>> = known.values().collect();
            let clipped = crate::game_world::parallel::par_map_each(&rows, |row| {
                let mut shapes = Vec::new();
                for span in *row {
                    self.clip_land_span(viewer, *span, &mut shapes);
                }
                coalesce(&mut shapes);
                shapes
            });
            shapes = clipped.concat();
        }
        let report = Arc::new(LandControl {
            tiles,
            share_ppm: (tiles * 1_000_000
                / (self.config.width_tiles as u64 * self.config.height_tiles as u64))
                as u32,
            shapes,
        });
        let mut cache = self.economy.land.lock().unwrap_or_else(|e| e.into_inner());
        if cache.epoch != epoch {
            // A refresh ran meanwhile (only possible outside a read-only
            // fan-out): this report belongs to the old epoch, so do not keep it.
            return report;
        }
        cache.viewers.entry(key).or_insert(report).clone()
    }
    /// The viewer's drawn influence from `sources`, reused while they repeat.
    fn known_land(
        &self,
        viewer: PlayerId,
        mut sources: Sources,
    ) -> Arc<BTreeMap<i32, Vec<HoldingSpan>>> {
        let lock = || self.economy.land.lock().unwrap_or_else(|e| e.into_inner());
        let width = self.config.width_tiles;
        let height = self.config.height_tiles;
        // From the viewer's own last sightings, never from the painting of the
        // whole map: an enemy building lost out of sight changes nothing.
        sources.sort_unstable();
        sources.dedup();
        let previous = lock().known.remove(&viewer);
        let mut known = if let Some(mut old) = previous {
            if old.sources == sources {
                let rows = old.rows.clone();
                lock().known.insert(viewer, old);
                return rows;
            }
            let mut lost = Vec::new();
            let mut gained = Vec::new();
            index::diff(&old.sources, &sources, |s| s, &mut lost, &mut gained);
            raster::raster_changed(
                Arc::make_mut(&mut old.rows),
                &mut old.totals,
                lost.iter().chain(&gained),
                &sources,
                width,
                height,
            );
            old
        } else {
            let rows = raster(&sources, width, height);
            let mut totals = BTreeMap::new();
            for span in rows.values().flatten() {
                *totals.entry(span.player).or_default() += (span.x1 - span.x0) as u64;
            }
            Known {
                sources: Vec::new(),
                rows: Arc::new(rows),
                totals,
            }
        };
        known.sources = sources;
        let rows = known.rows.clone();
        let mut cache = lock();
        cache.known.insert(viewer, known);
        rows
    }

    pub fn land_control_rebuilds(&self) -> u64 {
        self.economy
            .land
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .rebuilds
    }
}

#[cfg(test)]
mod tests;

impl Cache {
    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{tree, vector};
        let spans = |rows: &BTreeMap<i32, Vec<HoldingSpan>>| {
            tree(rows) + rows.values().map(vector).sum::<usize>()
        };
        let mut bytes = spans(&self.rows)
            + self.index.storage_bytes()
            + tree(&self.totals)
            + tree(&self.viewers)
            + tree(&self.own_sources)
            + tree(&self.known)
            + self.own_sources.values().map(vector).sum::<usize>();
        for report in self.viewers.values() {
            bytes += vector(&report.shapes);
        }
        for known in self.known.values() {
            bytes += vector(&known.sources) + spans(&known.rows) + tree(&known.totals);
        }
        bytes
    }
}
