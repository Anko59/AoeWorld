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
        if cells.zones.is_empty() {
            self.economy.vassals.cells = Some(cells);
            return;
        }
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

impl GameWorld {
    pub(in crate::game_world) fn tracks_castle_steps(&self) -> bool {
        let v = &self.economy.vassals;
        !v.domains.is_empty() && v.cells.as_ref().is_none_or(|c| !c.zones.is_empty())
    }

    /// Once the traditional register is active, keep it current. A new
    /// distant AI castle instead calls its roll directly at each visit.
    pub(in super::super) fn on_demand_garrison(&self, id: EntityId) -> bool {
        let d = &self.economy.vassals.domains[&id];
        !d.census
            && d.walking.is_none()
            && d.members.is_empty()
            && !self.vision.human_seats.is_empty()
            && !self.vision.human_seats.contains(&d.player)
    }

    pub(super) fn peaceful_opening(&self, id: EntityId) -> bool {
        if !self
            .economy
            .walking
            .opens_later(self.tick.0, self.config.tick_hz, id)
            || !self.on_demand_garrison(id)
        {
            return false;
        }
        let d = &self.economy.vassals.domains[&id];
        let r = VASSAL_RADIUS;
        let area =
            aoe_core::TileRect::from_xywh(d.center.x - r, d.center.y - r, 2 * r + 1, 2 * r + 1)
                .clamp(self.config.width_tiles, self.config.height_tiles);
        d.inspection == 0
            && !d.status.alert
            && !self.watched_rect(area)
            && self.quiet_region(d.player, area)
    }

    /// During peace, a regular alarm checks for intruders by whole
    /// chunks. Any threat, viewing player, live project or changed order
    /// restores the complete defence and planning turn without delay.
    pub(super) fn castle_at_rest(&self, id: EntityId) -> bool {
        if !self.on_demand_garrison(id) {
            return false;
        }
        let d = &self.economy.vassals.domains[&id];
        if self.tick.0 >= d.inspection
            || d.status.alert
            || d.status.current.count != 0
            || d.replan_at.is_some_and(|at| at <= self.tick.0)
            || d.network_dirty
        {
            return false;
        }
        let r = VASSAL_RADIUS;
        let area =
            aoe_core::TileRect::from_xywh(d.center.x - r, d.center.y - r, 2 * r + 1, 2 * r + 1)
                .clamp(self.config.width_tiles, self.config.height_tiles);
        !self.watched_rect(area) && self.quiet_region(d.player, area)
    }
}

impl GameWorld {
    /// An uncontested castle can take local roll without flooding the
    /// entire player's territory. Never drop a field once it is published.
    /// Activate a player's map together on alarm, a view, or a human seat.
    pub(in super::super) fn castle_zone_requests(
        &self,
        mut due: Vec<(u32, aoe_core::PlayerId)>,
    ) -> Vec<(u32, aoe_core::PlayerId)> {
        let humans = &self.vision.human_seats;
        if humans.is_empty() || due.is_empty() {
            return due;
        }
        let groups = &self.economy.walking.vassals;
        let mut waiting = due
            .iter()
            .map(|key| key.1)
            .filter(|&p| !humans.contains(&p) && groups.awaiting_first_look(p))
            .collect::<std::collections::BTreeSet<_>>();
        if waiting.is_empty() {
            return due;
        }
        for d in self.economy.vassals.domains.values() {
            if !waiting.contains(&d.player) {
                continue;
            }
            let r = VASSAL_RADIUS;
            let area =
                aoe_core::TileRect::from_xywh(d.center.x - r, d.center.y - r, 2 * r + 1, 2 * r + 1)
                    .clamp(self.config.width_tiles, self.config.height_tiles);
            // The broad alarm still rouses defenders on their normal
            // turn. Build ownership for the entire realm on a real
            // alert, a nearby incursion or a view. Enemy static objects
            // in a border chunk no longer trigger remote floods inland.
            let r = 18;
            let nearby =
                aoe_core::TileRect::from_xywh(d.center.x - r, d.center.y - r, 2 * r + 1, 2 * r + 1)
                    .clamp(self.config.width_tiles, self.config.height_tiles);
            if d.status.alert || self.watched_rect(area) || !self.quiet_region(d.player, nearby) {
                waiting.remove(&d.player);
                if waiting.is_empty() {
                    break;
                }
            }
        }
        due.retain(|key| !waiting.contains(&key.1));
        due
    }
}
