//! Which building or office holds which land, kept between two paintings.
//! Ownership changes only where a source of influence came or went. Each
//! source is listed in every 32-tile block its disc touches, so the changed
//! stretches are painted again from the sources around them alone.
use super::{Cache, ConstructionState, GameWorld, PlayerId, Sources, TileCoord, radius, raster};
use aoe_core::EntityId;
use std::collections::{BTreeMap, BTreeSet};

type Source = (PlayerId, TileCoord, i32);
type Block = (i32, i32);

#[derive(Clone, Default, Debug)]
pub(super) struct Index {
    buildings: BTreeMap<EntityId, Source>,
    changed: BTreeSet<EntityId>,
    offices: Sources,
    blocks: BTreeMap<Block, Sources>,
}

impl GameWorld {
    /// The building may hold land now, or no longer, or for somebody else.
    /// Its state is read when the next report is asked for.
    pub(crate) fn land_building_changed(&mut self, id: EntityId) {
        let cache = self
            .economy
            .land
            .get_mut()
            .unwrap_or_else(|e| e.into_inner());
        if cache.epoch.is_some() {
            cache.index.changed.insert(id);
        }
    }
}

fn source(b: &crate::GameBuilding) -> Option<Source> {
    if b.hp == 0 || b.state != ConstructionState::Complete {
        return None;
    }
    let r = radius(b.kind);
    if r == 0 {
        return None;
    }
    let center = TileCoord::new(
        (b.footprint.min.x + b.footprint.max.x) / 2,
        (b.footprint.min.y + b.footprint.max.y) / 2,
    );
    Some((b.player, center, r))
}

fn blocks((_, center, r): Source) -> impl Iterator<Item = Block> {
    let edge = move |coord: i32| (coord - r).max(0) / 32..=(coord + r) / 32;
    edge(center.y).flat_map(move |y| edge(center.x).map(move |x| (x, y)))
}

impl Cache {
    fn insert_source(&mut self, source: Source) {
        self.own_sources.entry(source.0).or_default().push(source);
        for b in blocks(source) {
            self.index.blocks.entry(b).or_default().push(source);
        }
    }

    fn remove_source(&mut self, source: Source) {
        let remove = |list: Option<&mut Sources>| {
            if let Some(list) = list
                && let Some(at) = list.iter().position(|&s| s == source)
            {
                list.swap_remove(at);
            }
        };
        remove(self.own_sources.get_mut(&source.0));
        for b in blocks(source) {
            remove(self.index.blocks.get_mut(&b));
        }
    }

    pub(super) fn revise(&mut self, world: &GameWorld) {
        let width = world.config.width_tiles;
        let height = world.config.height_tiles;
        let mut offices = world.steward_land_sources();
        offices.extend(world.vassal_land_sources());
        offices.sort_unstable();
        let initial = self.epoch.is_none();
        let mut added = Vec::new();
        let mut removed = Vec::new();
        if initial {
            self.index.buildings = world
                .economy
                .buildings
                .values()
                .filter_map(|b| Some((b.id, source(b)?)))
                .collect();
            added.extend(self.index.buildings.values().copied());
        } else {
            for id in std::mem::take(&mut self.index.changed) {
                let new = world.economy.buildings.get(&id).and_then(source);
                let old = self.index.buildings.get(&id).copied();
                if old == new {
                    continue;
                }
                removed.extend(self.index.buildings.remove(&id));
                if let Some(s) = new {
                    self.index.buildings.insert(id, s);
                    added.push(s);
                }
            }
        }
        diff(
            &self.index.offices,
            &offices,
            |s| s,
            &mut removed,
            &mut added,
        );
        self.index.offices = offices;
        if !initial && removed.is_empty() && added.is_empty() {
            return;
        }
        for &s in &removed {
            self.remove_source(s);
        }
        for &s in &added {
            self.insert_source(s);
        }
        self.rebuilds += 1;
        if initial {
            self.rows = raster(&added, width, height);
            for s in self.rows.values().flatten() {
                *self.totals.entry(s.player).or_default() += (s.x1 - s.x0) as u64;
            }
        } else {
            let dirty: BTreeSet<Block> = removed
                .iter()
                .chain(&added)
                .copied()
                .flat_map(blocks)
                .collect();
            let mut candidates: Sources = dirty
                .iter()
                .flat_map(|b| self.index.blocks.get(b))
                .flatten()
                .copied()
                .collect();
            candidates.sort_unstable();
            candidates.dedup();
            raster::raster_changed(
                &mut self.rows,
                &mut self.totals,
                removed.iter().chain(&added),
                &candidates,
                width,
                height,
            );
        }
    }
}

pub(super) fn diff<T: Ord + Copy>(
    a: &[T],
    b: &[T],
    source: impl Fn(T) -> Source,
    removed: &mut Sources,
    added: &mut Sources,
) {
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Equal => {
                i += 1;
                j += 1;
            }
            std::cmp::Ordering::Less => {
                removed.push(source(a[i]));
                i += 1;
            }
            std::cmp::Ordering::Greater => {
                added.push(source(b[j]));
                j += 1;
            }
        }
    }
    removed.extend(a[i..].iter().copied().map(&source));
    added.extend(b[j..].iter().copied().map(source));
}
