//! Each home is in just one cell, even when a realm has no seated Steward.
//! With a cell one radius wide, a containing centre lies in the same or
//! an adjacent cell. The home still decides exact, inclusive membership.
use super::super::STEWARD_RULES;
use crate::GameWorld;
use aoe_core::{EntityId, PlayerId, TileRect, WorldPosition};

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

    /// The homes whose centre lies in the cell of `at` or next to it.
    fn near(&self, at: WorldPosition) -> impl Iterator<Item = EntityId> + '_ {
        let (x, y) = cell(at);
        (y - 1..=y + 1)
            .flat_map(move |row| (x - 1..=x + 1).map(move |column| (column, row)))
            .filter_map(|key| self.0.get(&key))
            .flatten()
            .copied()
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
        self.index_domains();
        let homes = &self.economy.steward_homes;
        self.economy
            .stewards
            .domains
            .as_ref()
            .is_some_and(|domains| {
                domains
                    .near(at)
                    .any(|id| homes.get(&id).is_some_and(|h| h.contains(at)))
            })
    }

    /// The seated Stewards of `player` whose domain holds all of `rect`, the
    /// nearest one first.
    pub(in crate::game_world) fn stewards_over(
        &mut self,
        player: PlayerId,
        rect: TileRect,
    ) -> Vec<EntityId> {
        self.index_domains();
        let at = WorldPosition::new(
            (rect.min.x + rect.max.x) * aoe_core::FIXED_SUBUNITS_PER_TILE / 2,
            (rect.min.y + rect.max.y) * aoe_core::FIXED_SUBUNITS_PER_TILE / 2,
        );
        let Some(domains) = &self.economy.stewards.domains else {
            return Vec::new();
        };
        let mut found: Vec<_> = domains
            .near(at)
            .filter_map(|id| {
                let home = self.economy.steward_homes.get(&id)?;
                // By distance, not walking ground: a wall or a tower stands on
                // a tile nobody walks, so nobody's walking ground holds it.
                (home.player == player && home.town_center.is_some() && home.covers_shore(rect, 1))
                    .then(|| {
                        let dx = i64::from(at.x - home.center.x);
                        let dy = i64::from(at.y - home.center.y);
                        (dx * dx + dy * dy, id)
                    })
            })
            .collect();
        found.sort_unstable();
        found.into_iter().map(|(_, id)| id).collect()
    }

    fn index_domains(&mut self) {
        let homes = &self.economy.steward_homes;
        self.economy.stewards.domains.get_or_insert_with(|| {
            self.route_metrics.town_maps += 1;
            let mut cells = Domains::default();
            for (&id, home) in homes {
                cells.insert(id, home.center);
            }
            cells
        });
    }
}

#[cfg(test)]
mod tests;
