//! Each home is in just one cell, even when a realm has no seated Steward.
//! With a cell one radius wide, a containing centre lies in the same or
//! an adjacent cell. The home still decides exact, inclusive membership.
use super::super::STEWARD_RULES;
use crate::GameWorld;
use aoe_core::{EntityId, WorldPosition};

#[derive(Debug, Default)]
pub(crate) struct Domains(aoe_map::FastMap<(i32, i32), Vec<EntityId>>);

fn cell(at: WorldPosition) -> (i32, i32) {
    let width = STEWARD_RULES.radius_tiles * aoe_core::FIXED_SUBUNITS_PER_TILE;
    (at.x.div_euclid(width), at.y.div_euclid(width))
}

impl Domains {
    pub(crate) fn insert(&mut self, id: EntityId, center: WorldPosition) {
        self.0.entry(cell(center)).or_default().push(id);
    }

    pub(crate) fn remove(&mut self, id: EntityId, center: WorldPosition) {
        let key = cell(center);
        if let Some(ids) = self.0.get_mut(&key) {
            ids.retain(|&other| other != id);
            if ids.is_empty() {
                self.0.remove(&key);
            }
        }
    }

    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{hash, vector};
        hash(&self.0) + self.0.values().map(vector).sum::<usize>()
    }
}

impl GameWorld {
    /// Built at the first idle or released worker, then maintained by the
    /// same three events that write the authoritative home centres.
    pub(super) fn inside_any_domain(&mut self, at: WorldPosition) -> bool {
        let homes = &self.economy.steward_homes;
        let domains = self.economy.stewards.domains.get_or_insert_with(|| {
            self.route_metrics.town_maps += 1;
            let mut cells = Domains::default();
            for (&id, home) in homes {
                cells.insert(id, home.center);
            }
            cells
        });
        let (x, y) = cell(at);
        (y - 1..=y + 1).any(|row| {
            (x - 1..=x + 1).any(|column| {
                domains.0.get(&(column, row)).is_some_and(|ids| {
                    ids.iter()
                        .any(|id| homes.get(id).is_some_and(|h| h.contains(at)))
                })
            })
        })
    }
}

#[cfg(test)]
mod tests;
