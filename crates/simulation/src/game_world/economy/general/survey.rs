use super::*;
use aoe_core::{ChunkCoord, SPATIAL_CHUNK_TILES, TileCoord};
const SOLDIER_SIGHT_CANDIDATES: usize = 64;
// A commanded soldier can stand at the edge of influence and see eight
// tiles farther. Enemy discovery and the 24-tile adoption census differ.
const SURVEY_TILES: i32 = GENERAL_INFLUENCE_TILES as i32 + 8;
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

    pub(super) fn general_survey(&self, id: EntityId) -> Option<(Survey, (usize, usize), usize)> {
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
        let start = self.economy.generals.armies.get(&id)?.scan;
        let (mut chunk, mut offset) = start;
        let mut visits = 0;
        let mut units = Vec::new();
        while chunk < count && visits < 1024 {
            let key = ChunkCoord {
                x: first.x + (chunk % width) as i32,
                y: first.y + (chunk / width) as i32,
            };
            let bucket = self.chunks.get(&key).map_or(&[][..], Vec::as_slice);
            while offset < bucket.len() && visits < 1024 {
                if let Some(v) = self.unit(bucket[offset]).filter(|v| {
                    v.hp > 0
                        && !self.embarked(v.id)
                        && distance(u.position, v.position)
                            <= (i64::from(SURVEY_TILES) * 1024).pow(2)
                }) {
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
        let soldiers: Vec<WorldPosition> = self
            .economy
            .generals
            .armies
            .get(&id)?
            .members
            .iter()
            .filter_map(|&m| self.unit(m))
            .filter(|m| m.hp > 0 && !self.embarked(m.id))
            .map(|m| m.position)
            .collect();
        // A player who made war on the General's owner is fought back, whatever the owner declared.
        let hostile = |other| {
            self.is_enemy(u.player, other)
                || (self.at_war(u.player, other) && !self.allied_seats(u.player, other))
        };
        let mut wide = 0;
        let enemies = units
            .into_iter()
            .filter(|v| hostile(v.player) && self.unit_visible_to(u.player, v.id))
            .filter(|v| {
                if distance(u.position, v.position) <= (12 * 1024_i64).pow(2) {
                    return true;
                }
                // At most `SOLDIER_SIGHT_CANDIDATES` far enemies are compared
                // with every soldier, so the work stays bounded.
                wide += 1;
                wide <= SOLDIER_SIGHT_CANDIDATES
                    && soldiers
                        .iter()
                        .any(|&p| distance(p, v.position) <= (8 * 1024_i64).pow(2))
            })
            .collect();
        // Fixed 25x25 tile census through the building occupancy index. Never
        // inspect the world's building table or hidden enemy structures.
        let mut buildings = BTreeSet::new();
        for y in center.y - 12..=center.y + 12 {
            for x in center.x - 12..=center.x + 12 {
                if let Some(b) = self
                    .building_at_tile(TileCoord::new(x, y))
                    .and_then(|id| self.building(id))
                    && hostile(b.player)
                    && b.hp > 0
                    && self.building_visible_to(u.player, b.footprint)
                {
                    buildings.insert(b.id);
                }
            }
        }
        Some((
            Survey {
                enemies,
                buildings: buildings.into_iter().collect(),
            },
            scan,
            visits,
        ))
    }
}
