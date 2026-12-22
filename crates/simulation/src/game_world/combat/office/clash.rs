//! The clash entry of a refused attack-moving group (`hold_group_clash`), and
//! the memory of a clash search that found nothing (scale rule 3: a "no" is
//! not asked twice).
use super::{CLASH_TICKS, CLASH_TILES, union};
use crate::GameWorld;
use aoe_core::{ChunkCoord, EntityId, PlayerId, SPATIAL_CHUNK_TILES, TileCoord, TileRect};

/// Reference ticks a remembered "no clash" stands without the census around
/// the group changing: an enemy that walks closer inside one chunk is met by
/// then.
const NO_CLASH_TICKS: u64 = 4 * CLASH_TICKS;

/// A group's failed clash search and what it read.
#[derive(Clone, Copy, Debug)]
pub(super) struct NoClash {
    /// The chunks the group's box and `CLASH_TILES` around it cover, and who
    /// but the group's player stands there.
    signature: u64,
    until: u64,
}

/// What a group's clash search read and found, decided on a worker.
pub(crate) struct ClashLook {
    pub(crate) leader: EntityId,
    signature: u64,
    members: Vec<EntityId>,
    enemies: Vec<EntityId>,
}

impl GameWorld {
    /// An unwatched attack-moving group that has met an enemy: its members
    /// and the hostile units within `CLASH_TILES` of them fight as a held
    /// battle (called where a group's ride is refused for an enemy). False,
    /// changing nothing, when no enemy is that close or the clash cannot be
    /// held; the group then steers and fights unit by unit.
    #[cfg(test)]
    pub(crate) fn hold_group_clash(&mut self, members: &[EntityId]) -> bool {
        let enemies = self.search_clash(members.to_vec(), None).map(|l| l.enemies);
        self.combat.held.clash_searches += 1;
        self.hold_found_clash(members, &enemies.unwrap_or_default())
    }

    /// Whether `leader`'s group tries a clash this tick: one tick in
    /// `CLASH_TICKS` reference ticks, phased by leader. A refused ride is
    /// re-decided every tick; the clash need not be.
    pub(crate) fn clash_turn(&self, leader: EntityId) -> bool {
        (self.tick.0 + u64::from(leader.0)).is_multiple_of(self.config.ticks(CLASH_TICKS))
    }

    fn hold_found_clash(&mut self, members: &[EntityId], enemies: &[EntityId]) -> bool {
        // A scout at the front can see an enemy while the tail is still
        // inside a walled town. In that case the front can fight individually
        // and the tail keeps its route. Do this before issuing any attack.
        let together = !enemies.is_empty()
            && members.iter().all(|&id| {
                let Some(unit) = self.unit(id) else {
                    return false;
                };
                let target = self
                    .combat
                    .attackers
                    .get(&id)
                    .map(|a| a.target)
                    .or_else(|| {
                        self.nearest_enemy(unit.player, unit.position, enemies, unit.kind.is_ram())
                    });
                target.is_some_and(|target| self.held_goal(&unit, target).is_some())
            });
        let held = together && self.hold_clash(members, enemies);
        self.combat.held.group_clashes += u64::from(held);
        held
    }

    fn clash_chunks(near: TileRect) -> (ChunkCoord, ChunkCoord) {
        let size = SPATIAL_CHUNK_TILES;
        (
            ChunkCoord {
                x: near.min.x.div_euclid(size),
                y: near.min.y.div_euclid(size),
            },
            ChunkCoord {
                x: (near.max.x - 1).div_euclid(size),
                y: (near.max.y - 1).div_euclid(size),
            },
        )
    }

    fn clash_signature(&self, chunks: (ChunkCoord, ChunkCoord), player: PlayerId) -> u64 {
        let range = (u64::from(chunks.0.x as u32) << 48)
            ^ (u64::from(chunks.0.y as u32) << 32)
            ^ (u64::from(chunks.1.x as u32) << 16)
            ^ u64::from(chunks.1.y as u32);
        range.wrapping_mul(31) ^ self.chunks.presence.others_signature(chunks, player)
    }

    /// Scan only buckets with living enemies. Each unit is in one bucket.
    /// Restore the query's id order after filtering, before forming a battle.
    fn clash_search(
        &self,
        tiles: &[TileCoord],
        near: TileRect,
        (first, last): (ChunkCoord, ChunkCoord),
        player: PlayerId,
    ) -> Vec<EntityId> {
        let mut enemies = Vec::new();
        for y in first.y..=last.y {
            for x in first.x..=last.x {
                let chunk = ChunkCoord { x, y };
                if !self.enemies_present(&self.chunks.presence, chunk, player) {
                    continue;
                }
                for &id in self.chunks.get(&chunk).into_iter().flatten() {
                    let Some(&index) = self.lookup.get(&id) else {
                        continue;
                    };
                    let unit = &self.units[index].state;
                    let e = unit.position.tile_floor();
                    if unit.hp > 0
                        && near.contains(e)
                        && self.is_enemy(player, unit.player)
                        && tiles.iter().any(|m| {
                            (e.x - m.x).abs() <= CLASH_TILES && (e.y - m.y).abs() <= CLASH_TILES
                        })
                        && !self.embarked(id)
                        && !self.spy_hidden(id)
                    {
                        enemies.push(id);
                    }
                }
            }
        }
        enemies.sort_unstable();
        enemies
    }

    /// Read-only look of `leader`'s group for a clash: None while a remembered
    /// "no" still stands over an unchanged neighbourhood.
    pub(crate) fn look_for_clash(&self, leader: EntityId) -> Option<ClashLook> {
        self.search_clash(self.attached_members(leader), Some(leader))
    }

    pub(super) fn search_clash(
        &self,
        members: Vec<EntityId>,
        leader: Option<EntityId>,
    ) -> Option<ClashLook> {
        let mut units = members
            .iter()
            .filter_map(|id| self.lookup.get(id).map(|&i| &self.units[i].state));
        let first = units.next()?;
        let player = first.player;
        let at = first.position.tile_floor();
        let mut tiles = Vec::with_capacity(members.len());
        tiles.push(at);
        let mut bounds = TileRect::from_xywh(at.x, at.y, 1, 1);
        for unit in units {
            let tile = unit.position.tile_floor();
            tiles.push(tile);
            bounds = union(bounds, TileRect::from_xywh(tile.x, tile.y, 1, 1));
        }
        let near = self.clash_box(bounds);
        let chunks = Self::clash_chunks(near);
        let signature = self.clash_signature(chunks, player);
        if let Some(no) = leader.and_then(|l| self.combat.held.no_clash.get(&l))
            && no.signature == signature
            && self.tick.0 < no.until
        {
            return None;
        }
        let enemies = self.clash_search(&tiles, near, chunks, player);
        Some(ClashLook {
            leader: leader.unwrap_or(members[0]),
            signature,
            members,
            enemies,
        })
    }

    fn clash_box(&self, bounds: TileRect) -> TileRect {
        let (width, height) = (self.config.width_tiles, self.config.height_tiles);
        TileRect::new(
            TileCoord::new(
                (bounds.min.x - CLASH_TILES).max(0),
                (bounds.min.y - CLASH_TILES).max(0),
            ),
            TileCoord::new(
                (bounds.max.x + CLASH_TILES).min(width),
                (bounds.max.y + CLASH_TILES).min(height),
            ),
        )
    }

    /// Each refused group looks on workers; a group whose neighbourhood is as
    /// its last failed look found it is not asked again. Holds apply in order.
    pub(crate) fn hold_group_clashes(&mut self, leaders: &[EntityId]) {
        let looks = crate::game_world::parallel::par_map_each(leaders, |&l| self.look_for_clash(l));
        self.apply_clash_looks(looks.into_iter().flatten().collect());
        self.prune_no_clash();
    }

    /// Applies the looks in leader order: a group that is held fights; one
    /// that is not remembers what its look read.
    pub(crate) fn apply_clash_looks(&mut self, looks: Vec<ClashLook>) {
        let until = self.tick.0 + self.config.ticks(NO_CLASH_TICKS);
        for look in looks {
            self.combat.held.clash_searches += 1;
            if self.hold_found_clash(&look.members, &look.enemies) {
                self.combat.held.no_clash.remove(&look.leader);
            } else {
                let no = NoClash {
                    signature: look.signature,
                    until,
                };
                self.combat.held.no_clash.insert(look.leader, no);
            }
        }
    }

    /// Forgets the memories of groups that no longer exist.
    pub(crate) fn prune_no_clash(&mut self) {
        if !self
            .tick
            .0
            .is_multiple_of(self.config.ticks(super::ROUND_TICKS))
        {
            return;
        }
        let live = &self.formations;
        self.combat
            .held
            .no_clash
            .retain(|leader, _| live.get(leader).is_some());
    }
}
