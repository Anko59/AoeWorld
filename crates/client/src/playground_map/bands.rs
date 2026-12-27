//! Horizontal sprite bounds do not depend on terrain elevation. In the
//! isometric projection an entire diagonal strip of the world shares the
//! same interval of screen x. Keep the ordinary height, fog, animation,
//! picking and native-art checks for every candidate in those strips.
use super::state::Sample;
use aoe_core::{Camera, EntityId, ISO_TILE_WIDTH};
use aoe_protocol::{BuildingKind, GameplayBuildingState};
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};

const WIDTH: f64 = 16.0;

fn diagonal(p: [f64; 2]) -> f64 {
    p[0] - p[1]
}

fn band(x: f64) -> i32 {
    (x / WIDTH).floor() as i32
}

/// Include the prefetch camera and the double-width stationary survey.
/// One extra pixel on both sides covers roundoff at viewport edges.
pub(super) fn window(
    camera: Camera,
    lead: Option<[f64; 2]>,
    extent: [f64; 2],
) -> Option<(i32, i32)> {
    if !(camera.zoom.is_finite()
        && camera.zoom > 0.0
        && camera.viewport.iter().all(|v| v.is_finite() && *v > 0.0)
        && extent.iter().all(|v| v.is_finite() && *v >= 0.0))
    {
        return None;
    }
    let mid = diagonal(camera.center);
    let side = diagonal(lead.unwrap_or(camera.center));
    if !mid.is_finite() || !side.is_finite() {
        return None;
    }
    let half = camera.viewport[0] * 0.5;
    let padding = (half + 1.0) / camera.zoom;
    let radius = (padding + extent[0]).max(if lead.is_some() { padding * 2.0 } else { 0.0 })
        / (ISO_TILE_WIDTH * 0.5);
    Some((band(mid.min(side) - radius), band(mid.max(side) + radius)))
}

/// The projected elevation at either end of a history bounds every
/// interpolated pose once the full range of mesh heights is allowed for.
pub(super) type Region = (i32, i32, i32, i32);

fn row(sum: f64) -> i32 {
    (sum / 8.0).floor() as i32
}

pub(super) fn screen(
    camera: Camera,
    lead: Option<[f64; 2]>,
    extent: [f64; 2],
    shifts: Option<(f64, f64)>,
) -> Option<Region> {
    let (a, b) = window(camera, lead, extent)?;
    // Extremely wide views use the original sequential walk.
    if b.saturating_sub(a) > 160 {
        return None;
    }
    let Some((down, up)) = shifts else {
        return Some((a, b, i32::MIN, i32::MAX));
    };
    let mid = camera.center[0] + camera.center[1];
    let pixels = camera.zoom * (aoe_core::ISO_TILE_HEIGHT * 0.5);
    let half = camera.viewport[1] * 0.5 + 2.0;
    let pad = half + extent[1] * camera.zoom;
    let mut lo = mid - (pad + down) / pixels;
    let mut hi = mid + (pad - up) / pixels;
    // The survey beyond the screen uses focus height, and extends a
    // further half-height both ways when the second camera is stationary.
    if let Some([x, y]) = lead {
        let span = half * 2. / pixels;
        lo = lo.min(mid.min(x + y) - span);
        hi = hi.max(mid.max(x + y) + span);
    }
    (lo.is_finite() && hi.is_finite() && lo <= hi).then(|| (a, b, row(lo), row(hi)))
}

pub(super) fn span(history: &VecDeque<Sample>) -> Option<Region> {
    let mut samples = history.iter().map(|s| {
        let p = s.position.as_tiles();
        (band(diagonal(p)), row(p[0] + p[1]))
    });
    let (x, y) = samples.next()?;
    Some(samples.fold((x, x, y, y), |(a, b, c, d), (i, j)| {
        (a.min(i), b.max(i), c.min(j), d.max(j))
    }))
}

#[derive(Default)]
pub(super) struct Motion {
    members: BTreeSet<(i32, i32, EntityId)>,
    recent: std::cell::RefCell<Vec<(Region, Vec<EntityId>)>>,
}

impl Motion {
    pub(super) fn resident_bytes(&self) -> usize {
        let recent = self.recent.borrow();
        self.members.len() * size_of::<(i32, i32, EntityId)>()
            + recent.capacity() * size_of::<(Region, Vec<EntityId>)>()
            + recent
                .iter()
                .map(|(_, ids)| ids.capacity() * size_of::<EntityId>())
                .sum::<usize>()
    }

    pub(super) fn replace(&mut self, id: EntityId, before: Option<Region>, after: Option<Region>) {
        if before == after {
            return;
        }
        self.recent.get_mut().retain(|&((x0, x1, y0, y1), _)| {
            let apart = |(a, b, c, d)| b < x0 || a > x1 || d < y0 || c > y1;
            before.is_none_or(apart) && after.is_none_or(apart)
        });
        if let Some((a, b, c, d)) = before {
            for x in a..=b {
                for y in c..=d {
                    self.members.remove(&(x, y, id));
                }
            }
        }
        if let Some((a, b, c, d)) = after {
            for x in a..=b {
                for y in c..=d {
                    self.members.insert((x, y, id));
                }
            }
        }
    }

    pub(super) fn candidates(&self, region: Region) -> Vec<EntityId> {
        let mut recent = self.recent.borrow_mut();
        if let Some((_, ids)) = recent.iter().find(|(window, _)| *window == region) {
            return ids.clone();
        }
        let (a, b, c, d) = region;
        let mut ids = Vec::new();
        for x in a..=b {
            ids.extend(
                self.members
                    .range((x, c, EntityId(0))..=(x, d, EntityId(u32::MAX)))
                    .map(|&(_, _, id)| id),
            );
        }
        ids.sort_unstable();
        ids.dedup();
        if recent.len() >= 3 {
            recent.remove(0);
        }
        recent.push((region, ids.clone()));
        ids
    }
}

#[derive(Default)]
pub(super) struct Sites {
    tail: Option<(usize, EntityId)>,
    rows: BTreeMap<i32, Vec<usize>>,
    // Roads have HUD records but no sprite. Keep them out of the frame walk.
    roads: BTreeMap<i32, Vec<usize>>,
    bridges: Vec<usize>,
    by_id: Vec<usize>,
    pub(super) walls: HashSet<(i32, i32, u8)>,
}

impl Sites {
    pub(super) fn resident_bytes(&self) -> usize {
        (self.rows.len() + self.roads.len()) * size_of::<(i32, Vec<usize>)>()
            + self
                .rows
                .values()
                .chain(self.roads.values())
                .map(|ids| ids.capacity() * size_of::<usize>())
                .sum::<usize>()
            + (self.bridges.capacity() + self.by_id.capacity()) * size_of::<usize>()
            + self.walls.capacity() * size_of::<(i32, i32, u8)>()
    }

    pub(super) fn build(buildings: &[GameplayBuildingState]) -> Self {
        let mut sites = Self::default();
        // Full snapshots normally arrive in ID order. Keep the scene in
        // delivery order even when a batch inserts an older ID at the end.
        if !buildings.is_sorted_by_key(|b| b.id) {
            sites.by_id.extend(0..buildings.len());
            aoe_core::sort_by_u64(&mut sites.by_id, |&i| u64::from(buildings[i].id.0));
        }
        sites.extend(0, buildings);
        sites
    }

    // Higher IDs go at the end of the sorted building list. Inserting a
    // previously unseen older ID can move every row and needs a new index.
    pub(super) fn append(&mut self, added: &[GameplayBuildingState]) -> bool {
        let Some((offset, last)) = self.tail else {
            return false;
        };
        if !self.by_id.is_empty()
            || added.first().is_none_or(|b| b.id <= last)
            || !added.is_sorted_by_key(|b| b.id)
        {
            return false;
        }
        self.extend(offset, added);
        true
    }

    fn extend(&mut self, offset: usize, buildings: &[GameplayBuildingState]) {
        self.tail = buildings.last().map(|b| (offset + buildings.len(), b.id));
        for (i, b) in (offset..).zip(buildings) {
            if b.kind == BuildingKind::Road {
                let center = super::super::village::building_center(b);
                self.roads
                    .entry(band(diagonal(center)))
                    .or_default()
                    .push(i);
                continue;
            }
            if b.kind == BuildingKind::Bridge {
                // Bridges have their own culler using both endpoints.
                self.bridges.push(i);
                continue;
            }
            if b.kind.is_wall() {
                self.walls
                    .insert((b.footprint.min.x, b.footprint.min.y, b.kind as u8));
            }
            if b.kind.is_gate() {
                // Walls run on into a gate: only their free ends get a post.
                for y in b.footprint.min.y..b.footprint.max.y {
                    for x in b.footprint.min.x..b.footprint.max.x {
                        for wall in [BuildingKind::PalisadeWall, BuildingKind::StoneWall] {
                            self.walls.insert((x, y, wall as u8));
                        }
                    }
                }
            }
            let center = super::super::village::building_center(b);
            self.rows.entry(band(diagonal(center))).or_default().push(i);
        }
    }

    pub(super) fn index(&self, buildings: &[GameplayBuildingState], id: EntityId) -> Option<usize> {
        if self.by_id.is_empty() {
            return buildings.binary_search_by_key(&id, |b| b.id).ok();
        }
        let pos = self
            .by_id
            .binary_search_by_key(&id, |&i| buildings[i].id)
            .ok()?;
        Some(self.by_id[pos])
    }

    pub(super) fn candidates(&self, (lo, hi): (i32, i32)) -> Vec<usize> {
        let mut indices = self.in_bands(lo, hi);
        indices.sort_unstable();
        indices
    }

    fn in_bands(&self, lo: i32, hi: i32) -> Vec<usize> {
        let mut indices = self.bridges.clone();
        for (_, row) in self.rows.range(lo..=hi) {
            indices.extend_from_slice(row);
        }
        indices
    }

    pub(super) fn hud(
        &self,
        buildings: &[GameplayBuildingState],
        (lo, hi, _, _): Region,
        selected: impl Iterator<Item = EntityId>,
    ) -> Vec<usize> {
        let mut indices = self.in_bands(lo, hi);
        for (_, row) in self.roads.range(lo..=hi) {
            indices.extend_from_slice(row);
        }
        indices.extend(selected.filter_map(|id| self.index(buildings, id)));
        indices.sort_unstable();
        indices.dedup();
        indices
    }
}

#[path = "bands/tests.rs"]
#[cfg(test)]
mod tests;
