//! The Governor surveys the atlas on its five-second visit. A survey
//! works on chunk representatives, then checks the exact tiles of a site.
use super::expansion::{SPACING, separation};
use super::*;
use aoe_core::TileRect;
use aoe_map::CHUNK_TILES;
use std::cmp::Reverse;

/// The same rays as the King's order, then a different part of a four-tile
/// grid on every sweep. A clearing between the rays gets its turn too.
pub(super) fn around(near: TileCoord, sweep: usize) -> impl Iterator<Item = TileCoord> {
    let offsets = [
        (1, 0),
        (0, 1),
        (-1, 0),
        (0, -1),
        (1, 1),
        (-1, 1),
        (1, -1),
        (-1, -1),
    ];
    let rays = [4, 8, 12, 16, 24].into_iter().flat_map(move |d| {
        offsets
            .into_iter()
            .map(move |(x, y)| TileCoord::new(near.x + d * x, near.y + d * y))
    });
    let x = near.x - CHUNK_TILES / 2 + (sweep % 4) as i32;
    let y = near.y - CHUNK_TILES / 2 + (sweep / 4 % 4) as i32;
    let grid = (0..CHUNK_TILES).step_by(4).flat_map(move |dy| {
        (0..CHUNK_TILES)
            .step_by(4)
            .map(move |dx| TileCoord::new(x + dx, y + dy))
    });
    std::iter::once(near).chain(rays).chain(grid)
}

impl GameWorld {
    pub(super) fn governor_site(
        &self,
        player: PlayerId,
        province: u64,
        kind: BuildingKind,
        at: TileCoord,
    ) -> Option<TileRect> {
        let [width, height] = self.building_footprint(player, kind);
        let area = TileRect::from_xywh(at.x, at.y, width, height);
        let valid = area.valid(self.config.width_tiles, self.config.height_tiles)
            && !self.office_danger_at(player, at)
            && (area.min.y..area.max.y).all(|y| {
                (area.min.x..area.max.x).all(|x| {
                    let tile = TileCoord::new(x, y);
                    self.economy.provinces.at(tile) == Some(province)
                        && self.visibility(player, tile) != TileVisibility::Unexplored
                        && self.building_at_for(player, tile).is_none()
                })
            })
            && !self.rect_has_unit(area)
            && self.validate_building_placement(player, kind, at).is_ok();
        valid.then_some(area)
    }

    /// The land most in need of a new town. Prefer a site whose Steward can
    /// take in many uncovered chunks to one right in the corner of the map.
    fn town_anchors(
        &self,
        player: PlayerId,
        province: u64,
        towns: &[TileCoord],
        work: &mut u64,
    ) -> (Vec<TileCoord>, usize) {
        let Some(land) = self.economy.provinces.settlement(province) else {
            return (Vec::new(), 0);
        };
        let radius = crate::STEWARD_RULES.radius_tiles;
        let mut holes = Vec::new();
        let mut known = Vec::new();
        for &at in &land.centres {
            *work += 1;
            let gap = separation(at, towns);
            if gap >= radius * radius {
                holes.push(at);
            }
            if gap >= (SPACING - CHUNK_TILES).pow(2) && self.explored_chunk_at(player, at) {
                known.push((at, gap));
            }
        }
        // Spread the detailed survey over visits for large or blocked
        // provinces. No part of the province falls out of the rotation.
        let waves = known.len().div_ceil(CHUNK_TILES as usize).max(1);
        let turn = self.governor_turn();
        let mut ranked = Vec::new();
        for &(at, gap) in known.iter().skip(turn % waves).step_by(waves) {
            *work += holes.len() as u64;
            let cover = holes
                .iter()
                .filter(|&&tile| distance(at, tile) <= radius * radius)
                .count();
            ranked.push((Reverse(cover), Reverse(gap), at.y, at.x));
        }
        ranked.sort_unstable();
        let anchors = ranked
            .into_iter()
            .map(|(_, _, y, x)| TileCoord::new(x, y))
            .collect();
        (anchors, turn / waves)
    }

    pub(super) fn town_site(
        &self,
        office: &Office,
        province: u64,
        sites: &Sites,
        order: Option<TileCoord>,
        work: &mut u64,
    ) -> Option<Action> {
        let player = office.player;
        let kind = BuildingKind::TownCenter;
        let towns: Vec<_> = sites.towns.iter().map(|t| t.at).collect();
        let (mut anchors, sweep) = match order {
            Some(at) => (vec![at], self.governor_turn()),
            None => self.town_anchors(player, province, &towns, work),
        };
        if towns.is_empty() && order.is_none() {
            anchors.insert(
                0,
                self.economy
                    .provinces
                    .seat(province)
                    .unwrap_or(office.territory.seat),
            );
        }
        let mut crew = self.governor_crew(player, sites, *anchors.first()?, work);
        if crew.is_empty() && order.is_none() {
            return None;
        }
        for near in anchors {
            let Some(area) = around(near, sweep).find_map(|at| {
                *work += 1;
                if order.is_none() && separation(at, &towns) < SPACING * SPACING {
                    return None;
                }
                self.governor_site(player, province, kind, at)
            }) else {
                continue;
            };
            // Only a direct order may fall back on ordinary local dispatch.
            if crew.is_empty() {
                return Some(Action::Build(kind, area.min, None, true));
            }
            if let Some(id) = crew.builder(self, player, area, work) {
                return Some(Action::Build(kind, area.min, Some(id), order.is_some()));
            }
        }
        None
    }
}
