//! Domain membership: every unit on a domain's ground, kept by movement's
//! tile changes.
use super::super::{Cells, VASSAL_RADIUS, owns};
use crate::GameWorld;
use aoe_core::EntityId;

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
        // Domains by the cell of a grid as wide as a domain's box: a box
        // touches at most four cells, so a moved unit tests only the
        // domains of its own cell, not every domain in the world. Each
        // cell lists its domains in ID order, as the full scan did.
        let cells = match self.economy.vassals.cells.take() {
            Some(cells) => cells,
            None => self.vassal_cells(),
        };
        let moved = std::mem::take(&mut self.economy.walking.moved);
        for &id in &moved {
            let Some(u) = self.unit(id) else {
                continue;
            };
            let tile = u.position.tile_floor();
            let domains = &self.economy.vassals.domains;
            let inside: Vec<_> = cells
                .get(&cell(tile.x, tile.y))
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .copied()
                .filter(|domain| {
                    let d = &domains[domain];
                    (tile.x - d.center.x).abs() <= VASSAL_RADIUS
                        && (tile.y - d.center.y).abs() <= VASSAL_RADIUS
                        && owns(d.walking.as_deref(), *domain, d.center, u.position)
                })
                .collect();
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
            for domain in inside {
                self.vassal_set_member(id, domain, true);
            }
        }
        self.economy.walking.moved = moved;
        self.economy.vassals.cells.get_or_insert(cells);
    }

    fn vassal_cells(&self) -> Cells {
        let mut cells = Cells::new();
        for (&domain, d) in &self.economy.vassals.domains {
            if !d.census {
                continue;
            }
            let (low, high) = (
                cell(d.center.x - VASSAL_RADIUS, d.center.y - VASSAL_RADIUS),
                cell(d.center.x + VASSAL_RADIUS, d.center.y + VASSAL_RADIUS),
            );
            for x in low.0..=high.0 {
                for y in low.1..=high.1 {
                    cells.entry((x, y)).or_default().push(domain);
                }
            }
        }
        cells
    }
}

/// The grid cell of a tile for `vassal_track_members`: one domain box wide.
fn cell(x: i32, y: i32) -> (i32, i32) {
    const SIDE: i32 = 2 * VASSAL_RADIUS + 1;
    (x.div_euclid(SIDE), y.div_euclid(SIDE))
}
