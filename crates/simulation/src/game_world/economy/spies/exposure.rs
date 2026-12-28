//! What reveals a Spy: an enemy Town Center or tower whose sight covers it, or an enemy scout
//! that sees it. Each check reads only the tiles and chunks around the one Spy.
use crate::{BuildingKind, GameWorld, UnitKind};
use aoe_core::{ChunkCoord, EntityId, PlayerId, SPATIAL_CHUNK_TILES, TileCoord, TileRect};

/// Beyond the widest sight of a Town Center, tower or scout (in tiles).
const REACH: i32 = 14;

fn scout_line(kind: UnitKind) -> bool {
    matches!(
        kind,
        UnitKind::Scout | UnitKind::LightCavalry | UnitKind::Hussar
    )
}

impl GameWorld {
    /// The Spies due this tick are checked, twice a second each, in id order.
    pub(in crate::game_world) fn advance_spies(&mut self) {
        self.follow_kings();
        if self.economy.spies.records.is_empty() {
            return;
        }
        let period = u64::from(self.config.tick_hz / 2).max(1);
        let now = self.tick.0;
        let exposed: Vec<EntityId> = self
            .economy
            .spies
            .records
            .iter()
            .filter(|(id, _)| (now + u64::from(id.0)).is_multiple_of(period))
            .filter(|&(&id, spy)| self.spy_exposed(id, spy.player))
            .map(|(&id, _)| id)
            .collect();
        for id in exposed {
            self.reveal_spy(id);
        }
    }

    fn spy_exposed(&self, id: EntityId, player: PlayerId) -> bool {
        let Some(unit) = self.unit(id).filter(|u| u.hp > 0 && !self.embarked(id)) else {
            return false;
        };
        let at = unit.position.tile_floor();
        let bounds = TileRect::from_xywh(at.x - REACH, at.y - REACH, 2 * REACH + 1, 2 * REACH + 1)
            .clamp(self.config.width_tiles, self.config.height_tiles);
        self.watched_by_building(at, bounds, player) || self.seen_by_scout(at, bounds, player)
    }

    fn watched_by_building(&self, at: TileCoord, bounds: TileRect, player: PlayerId) -> bool {
        if !self.enemy_buildings_near(bounds, player) {
            return false;
        }
        let mut seen = Vec::new();
        for y in bounds.min.y..bounds.max.y {
            for x in bounds.min.x..bounds.max.x {
                let Some(id) = self.building_at_tile(TileCoord::new(x, y)) else {
                    continue;
                };
                if seen.contains(&id) {
                    continue;
                }
                seen.push(id);
                let Some(b) = self.building(id).filter(|b| {
                    b.hp > 0
                        && !b.is_unstarted()
                        && (b.kind == BuildingKind::TownCenter || b.kind.is_tower())
                        && self.is_enemy(player, b.player)
                }) else {
                    continue;
                };
                let f = b.footprint;
                let dx = (f.min.x - at.x).max(at.x - (f.max.x - 1)).max(0);
                let dy = (f.min.y - at.y).max(at.y - (f.max.y - 1)).max(0);
                if dx.max(dy) <= i32::from(b.kind.rules().los) {
                    return true;
                }
            }
        }
        false
    }

    fn seen_by_scout(&self, at: TileCoord, bounds: TileRect, player: PlayerId) -> bool {
        let size = SPATIAL_CHUNK_TILES;
        for cy in bounds.min.y.div_euclid(size)..=(bounds.max.y - 1).div_euclid(size) {
            for cx in bounds.min.x.div_euclid(size)..=(bounds.max.x - 1).div_euclid(size) {
                let chunk = ChunkCoord { x: cx, y: cy };
                if !self.enemies_present(&self.chunks.presence, chunk, player) {
                    continue;
                }
                for &id in self.chunks.get(&chunk).into_iter().flatten() {
                    let Some(u) = self.unit(id) else {
                        continue;
                    };
                    if u.hp == 0 || !scout_line(u.kind) || !self.is_enemy(player, u.player) {
                        continue;
                    }
                    let tile = u.position.tile_floor();
                    let los = i32::from(crate::unit_combat(u.kind).los);
                    if (tile.x - at.x).abs().max((tile.y - at.y).abs()) <= los && !self.embarked(id)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }
}
