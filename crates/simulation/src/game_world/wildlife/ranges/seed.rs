//! The wild numbers of a square of land, read once from its geography.
use super::{RANGE_TILES, RangeId};
use crate::game_world::wildlife::spawning::habitat::Habitat;
use crate::{GameWorld, Terrain};
use aoe_core::{AnimalKind, AnimalRole, TileCoord};
use aoe_map::Biome;

/// Tiles tried at random for the place of a herd.
const TRIES: u64 = 6;
/// Spots along one side of a square searched when those fail: a coast.
const GRID: u64 = 8;
/// Predators start this much farther from a building than they see.
const PREDATOR_MARGIN_TILES: i32 = 10;

/// Grazing animals one square of each land carries.
fn grazers(biome: Biome) -> u32 {
    use Biome::*;
    match biome {
        Savanna => 6,
        Steppe | Woodland => 5,
        Temperate => 4,
        Tropical | Boreal => 3,
        Tundra | Alpine | Desert | Polar => 2,
    }
}

impl GameWorld {
    pub(super) fn has_wild_land(&self) -> bool {
        matches!(&self.terrain, Terrain::Map { generator, .. } if generator.has_biome_field())
    }

    /// A tile of the range for one herd, or None where it is all water or
    /// town. Only the ground is read: the spawn checks the rest.
    fn herd_site(&self, id: RangeId, domain: u64) -> Option<TileCoord> {
        let origin = TileCoord::new(id.0 * RANGE_TILES, id.1 * RANGE_TILES);
        let span = RANGE_TILES as u64;
        let step = span / GRID;
        let start = self.start_roll(origin, domain + TRIES);
        (0..TRIES)
            .map(|n| {
                let roll = self.start_roll(origin, domain + n);
                (roll % span, (roll >> 32) % span)
            })
            .chain((0..GRID * GRID).map(|n| {
                let at = (start.wrapping_add(n)) % (GRID * GRID);
                (at % GRID * step + step / 2, at / GRID * step + step / 2)
            }))
            .map(|(x, y)| TileCoord::new(origin.x + x as i32, origin.y + y as i32))
            .find(|&tile| self.tile_passable(tile))
    }

    /// No building within what a predator sees, and a margin.
    fn far_from_villages(&self, tile: TileCoord, kind: AnimalKind) -> bool {
        let reach = i32::from(kind.rules().sight_tiles) + PREDATOR_MARGIN_TILES;
        self.economy.buildings.values().all(|b| {
            let ground = b.footprint;
            let dx = (ground.min.x - tile.x).max(tile.x - ground.max.x + 1);
            let dy = (ground.min.y - tile.y).max(tile.y - ground.max.y + 1);
            dx.max(dy) > reach
        })
    }

    /// Adds what the land of `id` carries beside what already lives there.
    pub(super) fn seed_range(&mut self, id: RangeId) {
        let living = self.wildlife.ranges.get(id);
        let present: u32 = living.map_or(0, |range| {
            range
                .stocks
                .iter()
                .filter(|(kind, _)| kind.role() == AnimalRole::Prey)
                .map(|(_, stock)| stock.first)
                .sum()
        });
        let empty = living.is_none_or(|range| range.stocks.is_empty());
        self.wildlife.ranges.set_seeded(id);
        let Some(first) = self.herd_site(id, 3000) else {
            return;
        };
        let Terrain::Map { generator, .. } = &self.terrain else {
            return;
        };
        let Some(land) = Habitat::at(generator, first) else {
            return;
        };
        let roll = self.start_roll(TileCoord::new(id.0, id.1), 3100);
        let number = grazers(land.biome);
        let mut herds: Vec<(AnimalKind, u32)> = Vec::new();
        if present < number {
            herds.push((land.game(roll), number - present));
        }
        if empty && number >= 4 && roll.rotate_right(8).is_multiple_of(3) {
            herds.push((land.small_game(roll.rotate_right(16)), 2));
        }
        if empty && number >= 3 && roll.rotate_right(24) % 4 == 1 {
            herds.push((land.quarry(), 2));
        }
        if empty && number >= 4 && roll.rotate_right(40) % 8 == 2 {
            herds.push((land.predator(roll.rotate_right(48)), 2));
        }
        for (n, (kind, count)) in herds.into_iter().enumerate() {
            let site = if n == 0 {
                Some(first)
            } else {
                self.herd_site(id, 3200 + 100 * n as u64)
            };
            let site = site.filter(|&at| {
                kind.role() != AnimalRole::Predator || self.far_from_villages(at, kind)
            });
            if let Some(site) = site {
                self.wildlife.ranges.settle(kind, count, site);
            }
        }
    }
}
