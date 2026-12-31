//! Find opponents in the path of a marching formation.
use super::*;
use crate::game_world::combat::targeting::refusals::Refusals;

impl GameWorld {
    /// After a breach keep advancing toward visible defenders on the
    /// march, but resume raiding as soon as the way ahead is clear.
    pub(super) fn defenders_ahead(
        &self,
        player: PlayerId,
        from: WorldPosition,
        destination: WorldPosition,
        units: &Sightings,
    ) -> bool {
        let tile = from.tile_floor();
        let r = LOOK_MARGIN_TILES;
        let area = TileRect::from_xywh(tile.x - r, tile.y - r, 2 * r + 1, 2 * r + 1)
            .clamp(self.config.width_tiles, self.config.height_tiles);
        let remaining = Goal::Unit(from, 0).distance_squared(destination);
        look_chunks(area, SPATIAL_CHUNK_TILES).any(|chunk| {
            let Some((cells, contacts)) = self.sighting(units, player, chunk) else {
                return false;
            };
            *cells & cell_mask(chunk, area) != 0
                && contacts.iter().any(|&(_, goal)| {
                    goal.distance_squared(from)
                        <= (i64::from(r) * i64::from(FIXED_SUBUNITS_PER_TILE)).pow(2)
                        && goal.distance_squared(destination) < remaining
                })
        })
    }

    pub(super) fn reachable_group_contact(
        &self,
        refusals: &mut Refusals,
        id: EntityId,
        contacts: &mut Vec<(bool, i64, EntityId)>,
    ) -> Option<EntityId> {
        let &(_, _, first) = contacts.iter().min()?;
        if self.attack_spot_among(refusals, id, first) {
            return Some(first);
        }
        contacts.sort_unstable();
        contacts.dedup();
        contacts
            .iter()
            .map(|&(_, _, enemy)| enemy)
            .find(|&enemy| enemy != first && self.attack_spot_among(refusals, id, enemy))
            .or_else(|| {
                contacts
                    .iter()
                    .map(|&(_, _, target)| target)
                    .find(|target| self.lookup.contains_key(target))
                    .and_then(|target| self.blocked_contact_target(id, target))
            })
    }

    /// Whether any other player's unit or building stands in a chunk within
    /// `LOOK_MARGIN_TILES` of a member: with none, the look would find
    /// nothing, so a group far from everyone skips it (#1524 W1 slice 3).
    pub(super) fn group_enemy_within_look(&self, group: &Group, player: PlayerId) -> bool {
        let tiles = group
            .members
            .iter()
            .filter_map(|m| self.lookup.get(&m.id))
            .map(|&index| self.units[index].state.position.tile_floor());
        let (mut lo, mut hi) = (
            TileCoord::new(i32::MAX, i32::MAX),
            TileCoord::new(i32::MIN, i32::MIN),
        );
        for tile in tiles {
            (lo.x, lo.y) = (lo.x.min(tile.x), lo.y.min(tile.y));
            (hi.x, hi.y) = (hi.x.max(tile.x), hi.y.max(tile.y));
        }
        if lo.x > hi.x {
            return false;
        }
        let size = aoe_core::SPATIAL_CHUNK_TILES;
        let chunk = |v: i32| v.div_euclid(size);
        let (x0, x1) = (
            chunk(lo.x - LOOK_MARGIN_TILES),
            chunk(hi.x + LOOK_MARGIN_TILES),
        );
        let (y0, y1) = (
            chunk(lo.y - LOOK_MARGIN_TILES),
            chunk(hi.y + LOOK_MARGIN_TILES),
        );
        (y0..=y1).any(|y| {
            (x0..=x1).any(|x| {
                let chunk = ChunkCoord { x, y };
                self.enemies_present(&self.chunks.presence, chunk, player)
                    || self.vision.building_chunks.others(chunk, player)
            })
        })
    }

    /// The enemies `player` sees in `chunk`, one of those `releases` laid out.
    pub(super) fn sighting<'a>(
        &self,
        units: &'a Sightings,
        player: PlayerId,
        chunk: ChunkCoord,
    ) -> Option<&'a Sighting> {
        let seen = units.get(&(player, chunk))?;
        Some(seen.get_or_init(|| self.formation_unit_contacts(player, chunk)))
    }

    /// Every visible living enemy unit in `chunk`; none at all is read where
    /// the presence summary shows no other player.
    fn formation_unit_contacts(&self, player: PlayerId, chunk: ChunkCoord) -> Sighting {
        let mut out = (0, Vec::new());
        if !self.enemies_present(&self.chunks.presence, chunk, player) {
            return out;
        }
        let Some(ids) = self.chunks.get(&chunk) else {
            return out;
        };
        for &id in ids {
            if self.lookup.bucket_owner(id) == player {
                continue;
            }
            let unit = self.units[self.lookup[&id]].state;
            if unit.hp > 0
                && !self.is_deserter(id)
                && self.is_enemy(player, unit.player)
                && !self.embarked(id)
                && !self.spy_hidden(id)
                && self.unit_visible_to(player, id)
            {
                out.0 |= cell_bit(chunk, unit.position.tile_floor());
                out.1
                    .push((id, Goal::Unit(unit.position, unit.kind.collision_radius())));
            }
        }
        out
    }

    /// Visible enemy buildings with a tile in the 8-tile cell.
    pub(super) fn formation_building_contacts(
        &self,
        player: PlayerId,
        cell: ChunkCoord,
    ) -> Vec<(bool, EntityId, Goal)> {
        let size = PRESENCE_CELL_TILES;
        let coarse =
            !self.vision.human_seats.is_empty() && !self.vision.human_seats.contains(&player);
        let rect = TileRect::from_xywh(cell.x * size, cell.y * size, size, size);
        if !self.enemy_buildings_near(rect, player) {
            return Vec::new();
        }
        let mut out = BTreeMap::new();
        for y in rect.min.y..rect.max.y {
            for x in rect.min.x..rect.max.x {
                let tile = TileCoord::new(x, y);
                let Some(id) = self.building_at_tile(tile) else {
                    continue;
                };
                if out.contains_key(&id) {
                    continue;
                }
                // A distant AI seat's sight is projected onto reports of
                // five-tile squares (`Scouts`), a disc that misses a house
                // beside the road its soldiers can plainly see; a soldier's
                // own sight (`sees`) judges its buildings instead.
                if let Some(b) = self
                    .building(id)
                    .filter(|b| self.is_enemy(player, b.player) && b.hp > 0)
                    && (coarse || self.visibility(player, tile) == TileVisibility::Visible)
                {
                    out.insert(
                        id,
                        (b.kind.is_obstacle_target(), Goal::Building(b.footprint)),
                    );
                }
            }
        }
        out.into_iter()
            .map(|(id, (obstacle, goal))| (obstacle, id, goal))
            .collect()
    }
}
