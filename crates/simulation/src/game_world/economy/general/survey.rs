use super::*;
use aoe_core::{ChunkCoord, SPATIAL_CHUNK_TILES, TileCoord};
const SOLDIER_SIGHT_CANDIDATES: usize = 64;
#[derive(Default)]
pub(super) struct Visits {
    pub(super) next: (usize, usize),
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
    pub(super) fn recruit_captain_army(&mut self, id: EntityId) {
        let Some(u) = self.unit(id) else { return };
        let center = u.position.tile_floor();
        let min = TileCoord::new((center.x - 24).max(0), (center.y - 24).max(0));
        let max = TileCoord::new(
            (center.x + 25).min(self.config.width_tiles),
            (center.y + 25).min(self.config.height_tiles),
        );
        // This one-time spatial query completes the census even when unrelated
        // units fill more than one enemy-survey slice. Query order is canonical.
        let (units, _) = self.query_standing(aoe_core::TileRect { min, max });
        for v in units {
            if v.player == u.player
                && distance(u.position, v.position) <= (24 * 1024_i64).pow(2)
                && !self.economy.captains.manual.contains_key(&v.id)
                && !self.on_personal_guard(v.player, v.id)
                && !self.economy.builders.contains_key(&v.id)
                && !v.moving
                && !v.planning
                && v.attack_target.is_none()
                && !v.auto_scout
            {
                self.claim_captain_unit(id, v);
                // A new commander can have room for only part of an idle
                // file. Deploy a recruit so every soldier gets a place or
                // remains free before another order or save can intervene.
                if self.ranks.count(v.id) > 0 && self.captain_controller(v.id) == Some(id) {
                    self.deploy_file(v.id);
                }
            }
        }
    }

    /// Index the observers by the chunks in reach. A detached column sees
    /// enemies along its own route, however far the Captain is behind.
    pub(super) fn captain_survey(&self, id: EntityId) -> Option<(Survey, Visits)> {
        let u = self.unit(id)?;
        let hostile = |other| {
            self.is_enemy(u.player, other)
                || (self.at_war(u.player, other) && !self.allied_seats(u.player, other))
        };
        let mut reads = Visits::default();
        let mut watch = BTreeMap::<ChunkCoord, Vec<(WorldPosition, i64)>>::new();
        for observer in self.live_army(u) {
            let tile = observer.position.tile_floor();
            let reach = if observer.id == id { 12 } else { 8 };
            let chunks = |n: i32| {
                (n - reach).div_euclid(SPATIAL_CHUNK_TILES)
                    ..=(n + reach).div_euclid(SPATIAL_CHUNK_TILES)
            };
            for y in chunks(tile.y) {
                for x in chunks(tile.x) {
                    let key = ChunkCoord { x, y };
                    if !self.chunks.presence.players(key).any(hostile)
                        || !self.vision.sees_chunk(u.player, key)
                    {
                        continue;
                    }
                    watch
                        .entry(key)
                        .or_default()
                        .push((observer.position, (i64::from(reach) * 1024).pow(2)));
                }
            }
        }
        let mut enemies = Vec::new();
        // Scan only watched chunks. Resume at the next unread entry when
        // either the visit or the more expensive soldier sight budget runs out.
        let mut visits = 0;
        let mut wide = 0;
        let (mut chunk, mut offset) = self.economy.captains.armies.get(&id)?.scan;
        if chunk >= watch.len() {
            (chunk, offset) = (0, 0);
        }
        let mut chunks = watch.iter().skip(chunk);
        while chunk < watch.len() && visits < 1024 {
            let Some((key, observers)) = chunks.next() else {
                break;
            };
            let bucket = self.chunks.get(key).map_or(&[][..], Vec::as_slice);
            while offset < bucket.len() && visits < 1024 {
                let other = bucket[offset];
                visits += 1;
                offset += 1;
                reads.units += 1;
                if hostile(self.lookup.bucket_owner(other))
                    && let Some(v) = self.unit(other)
                    && v.hp > 0
                    && !self.is_deserter(other)
                    && self.unit_visible_to(u.player, other)
                {
                    if distance(u.position, v.position) <= (12 * 1024_i64).pow(2) {
                        enemies.push(v);
                    } else {
                        wide += 1;
                        if observers.iter().any(|&(p, r)| distance(p, v.position) <= r) {
                            enemies.push(v);
                        }
                        if wide == SOLDIER_SIGHT_CANDIDATES {
                            reads.next = (chunk, offset);
                            break;
                        }
                    }
                }
            }
            if reads.next != (0, 0) {
                break;
            }
            if offset >= bucket.len() {
                chunk += 1;
                offset = 0;
            }
        }
        if chunk < watch.len() {
            reads.next = (chunk, offset);
        }
        enemies.sort_unstable_by_key(|v| v.id);
        let buildings =
            self.survey_buildings(u.player, u.position.tile_floor(), hostile, &mut reads);
        Some((Survey { enemies, buildings }, reads))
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
