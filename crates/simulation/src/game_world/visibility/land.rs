//! Visible land and armies on the strategic map. Holdings use sparse exploration words.
use super::{UnitKind, state};
use crate::{GameWorld, HoldingSpan};
use aoe_core::{PlayerId, TileCoord, TileRect};
impl GameWorld {
    /// After the enemy's last known building falls, intersect current sight
    /// with the target realm's occupied chunks. Minimum id is independent of
    /// the visibility table's hash order.
    pub(crate) fn visible_campaign_target(
        &self,
        viewer: PlayerId,
        target: PlayerId,
    ) -> Option<crate::GameUnit> {
        if self.fog_disabled() {
            return self
                .player_units(target)
                .find(|u| u.hp > 0 && self.unit_visible_to(viewer, u.id));
        }
        let vision = self.vision.players.get(&viewer)?;
        vision
            .visible
            .keys()
            .map(|&(x, y)| aoe_core::ChunkCoord { x, y })
            .filter(|&key| self.chunks.presence.players(key).any(|p| p == target))
            .filter_map(|key| self.chunks.get(&key))
            .flatten()
            .filter(|&&id| {
                self.lookup.bucket_owner(id) == target && self.unit_visible_to(viewer, id)
            })
            .filter_map(|&id| self.unit(id).filter(|u| u.hp > 0))
            .min_by_key(|u| u.id)
    }

    /// Last sightings only; no live-world scan or visibility probes per viewer.
    pub(crate) fn remembered_land_buildings(
        &self,
        player: PlayerId,
    ) -> impl Iterator<Item = &crate::GameBuilding> {
        self.vision
            .players
            .get(&player)
            .into_iter()
            .flat_map(|v| v.remembered.values().map(std::sync::Arc::as_ref))
            .filter(move |b| b.player != player)
    }
    pub(crate) fn clip_land_span(
        &self,
        player: PlayerId,
        span: HoldingSpan,
        out: &mut Vec<HoldingSpan>,
    ) {
        let Some(vision) = self.vision.players.get(&player) else {
            return;
        };
        let mut x = span.x0;
        while x < span.x1 {
            let end = span.x1.min((x.div_euclid(32) + 1) * 32);
            if let Some(words) = vision
                .explored
                .get(&(x.div_euclid(32), span.y.div_euclid(32)))
            {
                let index = (span.y.rem_euclid(32) * 32 + x.rem_euclid(32)) as usize;
                let mut bits =
                    ((words[index / 64] >> (index % 64)) & ((1u64 << (end - x)) - 1)) as u32;
                let mut offset = x;
                while bits != 0 {
                    let skip = bits.trailing_zeros();
                    bits >>= skip;
                    offset += skip as i32;
                    let count = bits.trailing_ones();
                    out.push(HoldingSpan {
                        x0: offset,
                        x1: offset + count as i32,
                        ..span
                    });
                    if count == 32 {
                        break;
                    }
                    bits >>= count;
                    offset += count as i32;
                }
            }
            x = end;
        }
    }
}

impl GameWorld {
    /// Whether any other player this one is hostile to has a living unit or a
    /// building tile anywhere: a read of the per-seat totals the chunk
    /// presence indexes keep, not of the world.
    pub(crate) fn enemy_exists(&self, player: PlayerId) -> bool {
        self.chunks
            .presence
            .present_players()
            .chain(self.vision.building_chunks.present_players())
            .any(|owner| owner != player && self.is_enemy(player, owner))
    }

    /// Whether `player` knows of an enemy: with fog off everything is in
    /// sight, so an enemy anywhere is known; otherwise a remembered building
    /// or an enemy unit in sight. Never scans the player's own forces.
    pub(crate) fn knows_enemy(&self, player: PlayerId) -> bool {
        if self.vision.disabled {
            return self.enemy_exists(player);
        }
        if self
            .remembered_land_buildings(player)
            .any(|b| self.is_enemy(player, b.player))
        {
            return true;
        }
        // Unit sightings have no memory. Read only the owner's current fog
        // chunks, skipping those with no foreign presence, and all of them
        // while no enemy lives.
        self.enemy_exists(player)
            && self.vision.players.get(&player).is_some_and(|fog| {
                fog.visible.iter().any(|(&(x, y), sight)| {
                    let chunk = aoe_core::ChunkCoord { x, y };
                    self.chunks.presence.others(chunk, player)
                        && self.chunks.get(&chunk).is_some_and(|ids| {
                            ids.iter().any(|&id| {
                                self.is_enemy(player, self.lookup.bucket_owner(id))
                                    && sight.counts[super::state::counter_index(
                                        self.units[self.lookup[&id]].state.position.tile_floor(),
                                    )
                                    .1] > 0
                                    && self.units[self.lookup[&id]].state.hp > 0
                                    && self.unit_visible_to(player, id)
                            })
                        })
                })
            })
    }
}

impl GameWorld {
    /// The strategic view counts all troops at their file's anchor. A
    /// contact never reveals an individual fogged file or hidden spy.
    /// `cell` places a tile on the map drawn. Chunks are read side by side, and
    /// each gives one row per cell, owner and kind, including the whole file.
    pub fn minimap_units(
        &self,
        player: PlayerId,
        everything: bool,
        cell: impl Fn(TileCoord) -> u16 + Sync + Send,
    ) -> Vec<(u16, PlayerId, UnitKind, u32)> {
        let vision = self.vision.players.get(&player);
        let disabled = everything || self.vision.disabled;
        let chunks: Vec<_> = self
            .chunks
            .presence
            .occupied()
            .filter_map(|(chunk, owners)| {
                let sight = vision.and_then(|v| v.visible.get(&(chunk.x, chunk.y)));
                if !disabled && sight.is_none() && !owners.iter().any(|&(p, _)| p == player) {
                    return None;
                }
                Some((&self.chunks.get(&chunk)?[..], sight))
            })
            .collect();
        let shown = |id: aoe_core::EntityId, sight: Option<&_>| {
            let u = &self.units[*self.lookup.get(&id)?].state;
            let tile = u.position.tile_floor();
            if u.hp == 0 {
                return None;
            }
            if u.player != player {
                let sight: Option<&state::VisibleChunk> = sight;
                if !disabled && sight?.counts[state::counter_index(tile).1] == 0 {
                    return None;
                }
                if !everything
                    && u.kind == UnitKind::Spy
                    && self.is_enemy(player, u.player)
                    && self.spy_hidden(id)
                {
                    return None;
                }
            }
            if self.embarked(id) {
                return None;
            }
            Some((cell(tile), u.player, u.kind, 1 + self.ranks.count(id)))
        };
        let rows = crate::game_world::parallel::par_map_each(&chunks, |&(ids, sight)| {
            let mut rows: Vec<(u16, PlayerId, UnitKind, u32)> = Vec::new();
            for &id in ids {
                let Some((cell, owner, kind, n)) = shown(id, sight) else {
                    continue;
                };
                match rows
                    .iter_mut()
                    .rev()
                    .find(|r| r.0 == cell && r.1 == owner && r.2 == kind)
                {
                    Some(row) => row.3 += n,
                    None => rows.push((cell, owner, kind, n)),
                }
            }
            rows
        });
        rows.concat()
    }

    /// Return global counts only for a viewer who has the entire map.
    /// Fogged players still read the exact journal and current sightings.
    pub fn minimap_building_counts(
        &self,
        player: PlayerId,
        everything: bool,
    ) -> Vec<(u16, PlayerId, u32)> {
        let size = (self.config.width_tiles, self.config.height_tiles);
        if (everything || self.vision.disabled) && self.economy.buildings.len() > 8192 {
            return self.economy.buildings.overview(size, player);
        }
        self.minimap_buildings(player, everything, |f| {
            let axis = |twice: i32, width: i32| {
                (i64::from(twice) * 128 / i64::from(width)).clamp(0, 255) as u16
            };
            axis(f.min.x + f.max.x, size.0) + 256 * axis(f.min.y + f.max.y, size.1)
        })
        .into_iter()
        .map(|(at, owner)| (at, owner, 1))
        .collect()
    }

    /// The memory journal already tracks own buildings, visible buildings
    /// and ghosts. Read footprints in place instead of probing every visible
    /// tile again and copying personnel, queues and garrisons for the map.
    /// `cell` places a footprint on the map drawn; blocks of buildings are
    /// read side by side.
    pub fn minimap_buildings<T: Send>(
        &self,
        player: PlayerId,
        everything: bool,
        cell: impl Fn(TileRect) -> T + Sync + Send,
    ) -> Vec<(T, PlayerId)> {
        let live = (everything || self.vision.disabled).then_some(&self.economy.buildings);
        let known = self.vision.players.get(&player).map(|p| &p.remembered);
        let dirty = &self.vision.dirty_buildings;
        let pending = live.is_none() && !dirty.is_empty();
        let latest = |id| {
            self.current_sighting(player, id)
                .map(|b| (cell(b.footprint), b.player))
        };
        let project = |id, b: &crate::GameBuilding| {
            if b.player != player && b.is_unstarted() {
                return None;
            }
            let newer = (pending && dirty.contains(&id)).then(|| latest(id));
            Some(
                newer
                    .flatten()
                    .unwrap_or_else(|| (cell(b.footprint), b.player)),
            )
        };
        let mut sites = if let Some(buildings) = live {
            buildings.par_filter_map(project)
        } else {
            known
                .into_iter()
                .flatten()
                .filter_map(|(&id, b)| project(id, b))
                .collect()
        };
        // A newly watched site may not yet have a row in memory.
        if pending {
            let unknown = dirty
                .iter()
                .filter(|&id| known.is_none_or(|sites| !sites.contains_key(id)));
            sites.extend(unknown.filter_map(|&id| latest(id)));
        }
        sites
    }
}
