use super::*;
use aoe_core::{ChunkCoord, SPATIAL_CHUNK_TILES, TileCoord};
const SOLDIER_SIGHT_CANDIDATES: usize = 64;
// A commanded soldier can stand at the edge of influence and see eight
// tiles farther. Enemy discovery and the 24-tile adoption census differ.
const SURVEY_TILES: i32 = GENERAL_INFLUENCE_TILES as i32 + 8;
#[derive(Default)]
pub(super) struct Visits {
    pub(super) units: usize,
    pub(super) tiles: usize,
}
pub(super) struct Survey {
    pub enemies: Vec<GameUnit>,
    pub buildings: Vec<EntityId>,
}
impl GameWorld {
    /// Only creation recruits nearby free soldiers. Later surveys observe
    /// enemies without taking over units the owner left outside this army.
    pub(super) fn recruit_general_army(&mut self, id: EntityId) {
        let Some(u) = self.unit(id) else { return };
        let center = u.position.tile_floor();
        let min = TileCoord::new((center.x - 24).max(0), (center.y - 24).max(0));
        let max = TileCoord::new(
            (center.x + 25).min(self.config.width_tiles),
            (center.y + 25).min(self.config.height_tiles),
        );
        // This one-time spatial query completes the census even when unrelated
        // units fill more than one enemy-survey slice. Query order is canonical.
        let (units, _) = self.query(aoe_core::TileRect { min, max });
        for v in units {
            if v.player == u.player
                && distance(u.position, v.position) <= (24 * 1024_i64).pow(2)
                && !self.economy.generals.manual.contains_key(&v.id)
                && !self.economy.builders.contains_key(&v.id)
                && !v.moving
                && !v.planning
                && v.attack_target.is_none()
                && !v.auto_scout
            {
                self.claim_general_unit(id, v);
                // A new commander can have room for only part of an idle
                // file. Deploy a recruit so every soldier gets a place or
                // remains free before another order or save can intervene.
                if self.ranks.count(v.id) > 0 && self.general_controller(v.id) == Some(id) {
                    self.deploy_file(v.id);
                }
            }
        }
    }

    pub(super) fn general_survey(&self, id: EntityId) -> Option<(Survey, (usize, usize), Visits)> {
        let u = self.unit(id)?;
        let center = u.position.tile_floor();
        let first = ChunkCoord {
            x: (center.x - SURVEY_TILES).div_euclid(SPATIAL_CHUNK_TILES),
            y: (center.y - SURVEY_TILES).div_euclid(SPATIAL_CHUNK_TILES),
        };
        let last = ChunkCoord {
            x: (center.x + SURVEY_TILES).div_euclid(SPATIAL_CHUNK_TILES),
            y: (center.y + SURVEY_TILES).div_euclid(SPATIAL_CHUNK_TILES),
        };
        let width = (last.x - first.x + 1) as usize;
        let count = width * (last.y - first.y + 1) as usize;
        let army = self.economy.generals.armies.get(&id)?;
        let (mut chunk, mut offset) = army.scan;
        let mut reads = Visits::default();
        let mut visits = 0;
        let mut units = Vec::new();
        // A player who made war on the General's owner is fought back,
        // whatever the owner declared. Apply this same test to the indexes.
        let hostile = |other| {
            self.is_enemy(u.player, other)
                || (self.at_war(u.player, other) && !self.allied_seats(u.player, other))
        };
        while chunk < count && visits < 1024 {
            let key = ChunkCoord {
                x: first.x + (chunk % width) as i32,
                y: first.y + (chunk / width) as i32,
            };
            let bucket = self.chunks.get(&key).map_or(&[][..], Vec::as_slice);
            // Advance the same slice even when its owners rule it out.
            if offset < bucket.len()
                && (!self.chunks.presence.players(key).any(hostile)
                    || !self.vision.sees_chunk(u.player, key))
            {
                let skipped = (bucket.len() - offset).min(1024 - visits);
                visits += skipped;
                offset += skipped;
            }
            while offset < bucket.len() && visits < 1024 {
                let other = bucket[offset];
                reads.units += 1;
                if hostile(self.lookup.bucket_owner(other))
                    && let Some(v) = self.unit(other)
                    && v.hp > 0
                    && distance(u.position, v.position) <= (i64::from(SURVEY_TILES) * 1024).pow(2)
                    && self.unit_visible_to(u.player, other)
                {
                    units.push(v);
                }
                visits += 1;
                offset += 1;
            }
            if offset >= bucket.len() {
                chunk += 1;
                offset = 0;
            }
        }
        let scan = if chunk == count {
            (0, 0)
        } else {
            (chunk, offset)
        };
        units.sort_unstable_by_key(|v| v.id);
        // The army sees what its General sees (12 tiles) and what any soldier
        // sees (8 tiles); a camp wider than the General's sight is still found.
        let soldiers = std::cell::OnceCell::new();
        let mut wide = 0;
        let enemies = units
            .into_iter()
            .filter(|v| {
                if distance(u.position, v.position) <= (12 * 1024_i64).pow(2) {
                    return true;
                }
                // At most `SOLDIER_SIGHT_CANDIDATES` far enemies are compared
                // with every soldier, so the work stays bounded.
                wide += 1;
                wide <= SOLDIER_SIGHT_CANDIDATES
                    && soldiers
                        .get_or_init(|| {
                            army.members
                                .iter()
                                .filter_map(|&m| self.unit(m))
                                .filter(|m| m.hp > 0 && !self.embarked(m.id))
                                .map(|m| m.position)
                                .collect::<Vec<_>>()
                        })
                        .iter()
                        .any(|&p| distance(p, v.position) <= (8 * 1024_i64).pow(2))
            })
            .collect();
        let buildings = self.survey_buildings(u.player, center, hostile, &mut reads);
        Some((Survey { enemies, buildings }, scan, reads))
    }

    /// The same 25 by 25 square, clipped to cells with a hostile owner.
    /// Several tiles may name one building. Check its visibility once.
    fn survey_buildings(
        &self,
        player: PlayerId,
        center: TileCoord,
        hostile: impl Fn(PlayerId) -> bool,
        visits: &mut Visits,
    ) -> Vec<EntityId> {
        use crate::game_world::unit_index::presence::PRESENCE_CELL_TILES as CELL;

        let area = aoe_core::TileRect::from_xywh(center.x - 12, center.y - 12, 25, 25);
        if !self.vision.building_chunks.others_in_chunks(area, player) {
            return Vec::new();
        }
        let mut buildings = BTreeSet::new();
        for row in area.min.y.div_euclid(CELL)..=(area.max.y - 1).div_euclid(CELL) {
            for col in area.min.x.div_euclid(CELL)..=(area.max.x - 1).div_euclid(CELL) {
                let at = TileCoord::new(col * CELL, row * CELL);
                if !self.vision.building_cells.players_at_cell(at).any(&hostile) {
                    continue;
                }
                for y in at.y.max(area.min.y)..(at.y + CELL).min(area.max.y) {
                    for x in at.x.max(area.min.x)..(at.x + CELL).min(area.max.x) {
                        visits.tiles += 1;
                        if let Some(id) = self.building_at_tile(TileCoord::new(x, y)) {
                            buildings.insert(id);
                        }
                    }
                }
            }
        }
        buildings
            .into_iter()
            .filter(|&id| {
                self.building(id).is_some_and(|b| {
                    hostile(b.player) && b.hp > 0 && self.building_visible_to(player, b.footprint)
                })
            })
            .collect()
    }
}
