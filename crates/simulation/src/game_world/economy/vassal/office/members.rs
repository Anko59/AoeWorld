//! Domain membership: every unit on a domain's ground, kept by movement's
//! tile changes.
use super::super::{Cells, Domain, VASSAL_RADIUS, Zone, within};
use crate::GameWorld;
use aoe_core::{EntityId, TileCoord, WorldPosition};
use std::collections::BTreeMap;

impl Cells {
    /// Keep a memo for no longer than the walking field it reads. A field
    /// replacement that forces a census already discards the entire index.
    pub(in super::super) fn forget(&mut self, id: EntityId) {
        if let Ok(i) = self.zones.binary_search_by_key(&id, |zone| zone.id) {
            self.zones[i].answers = Box::default();
        }
    }

    fn at(
        &mut self,
        domains: &BTreeMap<EntityId, Domain>,
        position: WorldPosition,
        inside: &mut Vec<EntityId>,
    ) {
        inside.clear();
        let tile = position.tile_floor();
        if let Some(indices) = self.by_cell.get(&cell(tile.x, tile.y)) {
            for &i in indices {
                let zone = &mut self.zones[i];
                if zone.contains(domains, tile, position) {
                    inside.push(zone.id);
                }
            }
        }
    }
}

impl Zone {
    fn contains(
        &mut self,
        domains: &BTreeMap<EntityId, Domain>,
        tile: TileCoord,
        position: WorldPosition,
    ) -> bool {
        const SIDE: usize = (2 * VASSAL_RADIUS + 1) as usize;
        let x = (tile.x - self.center.x + VASSAL_RADIUS) as usize;
        let y = (tile.y - self.center.y + VASSAL_RADIUS) as usize;
        if x >= SIDE || y >= SIDE {
            return false;
        }
        let slot = y * SIDE + x;
        let (word, shift) = (slot / 32, (slot % 32) * 2);
        if !self.answers.is_empty() {
            let code = (self.answers[word] >> shift) & 3;
            if code != 0 {
                return code == 2;
            }
        }
        let Some(walking) = &domains[&self.id].walking else {
            // Until the field exists the circle test depends on sub-tile position.
            return within(self.center, position, VASSAL_RADIUS);
        };
        let owns = walking.owns(self.id, tile);
        if self.answers.is_empty() {
            self.answers = vec![0; (SIDE * SIDE).div_ceil(32)].into_boxed_slice();
        }
        self.answers[word] |= (1 + u64::from(owns)) << shift;
        owns
    }
}

impl GameWorld {
    pub(in crate::game_world::economy::vassal) fn vassal_set_member(
        &mut self,
        unit: EntityId,
        domain: EntityId,
        member: bool,
    ) {
        let m = &mut self.economy.vassals;
        let Some(d) = m.domains.get_mut(&domain) else {
            return;
        };
        let list = m.member_of.entry(unit).or_default();
        if member {
            d.members.insert(unit);
            if !list.contains(&domain) {
                list.push(domain);
            }
        } else {
            d.members.remove(&unit);
            list.retain(|&other| other != domain);
        }
        if list.is_empty() {
            m.member_of.remove(&unit);
        }
    }

    /// Units movement stepped onto a new tile (or placed on the map) join or
    /// leave the domains whose ground that tile is; a box test first, so the
    /// ownership lookup runs only near a domain.
    pub(in crate::game_world::economy::vassal) fn vassal_track_members(&mut self) {
        if self.economy.vassals.domains.is_empty() {
            return;
        }
        // Keep all foreign visitors too. Different realms' domains can
        // overlap, and each eligible one gets the unit.
        let mut cells = match self.economy.vassals.cells.take() {
            Some(cells) => cells,
            None => self.vassal_cells(),
        };
        let moved = std::mem::take(&mut self.economy.walking.moved);
        let mut inside = Vec::new();
        for &id in &moved {
            let Some(&index) = self.lookup.get(&id) else {
                continue;
            };
            cells.at(
                &self.economy.vassals.domains,
                self.units[index].state.position,
                &mut inside,
            );
            let before = self
                .economy
                .vassals
                .member_of
                .get(&id)
                .map_or(&[][..], Vec::as_slice);
            // A step inside the same domains changes no membership.
            if before.len() == inside.len() && inside.iter().all(|d| before.contains(d)) {
                continue;
            }
            let before = before.to_vec();
            for domain in before.iter().filter(|d| !inside.contains(d)) {
                self.vassal_set_member(id, *domain, false);
            }
            for &domain in inside.iter().filter(|d| !before.contains(d)) {
                self.vassal_set_member(id, domain, true);
            }
        }
        self.economy.walking.moved = moved;
        self.economy.vassals.cells.get_or_insert(cells);
    }

    fn vassal_cells(&self) -> Cells {
        let mut cells = Cells::default();
        for (&domain, d) in &self.economy.vassals.domains {
            if !d.census {
                continue;
            }
            let index = cells.zones.len();
            cells.zones.push(Zone {
                id: domain,
                center: d.center,
                answers: Box::default(),
            });
            let (low, high) = (
                cell(d.center.x - VASSAL_RADIUS, d.center.y - VASSAL_RADIUS),
                cell(d.center.x + VASSAL_RADIUS, d.center.y + VASSAL_RADIUS),
            );
            for x in low.0..=high.0 {
                for y in low.1..=high.1 {
                    cells.by_cell.entry((x, y)).or_default().push(index);
                }
            }
        }
        cells
    }
}

/// A spatial chunk keeps the number of nearby candidate domains close to
/// the actual overlaps of their boxes.
fn cell(x: i32, y: i32) -> (i32, i32) {
    const SIDE: i32 = aoe_core::SPATIAL_CHUNK_TILES;
    (x.div_euclid(SIDE), y.div_euclid(SIDE))
}

#[cfg(test)]
#[path = "../../../tests/economy/vassal/members.rs"]
mod tests;
