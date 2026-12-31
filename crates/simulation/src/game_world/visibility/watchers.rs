//! Building memory driven by sight events. A building's remembered snapshot
//! refreshes only for players currently seeing it. A destroyed building leaves
//! memory at once for its owner and its watchers; for everyone else it stays as
//! a ghost until a tile of its site is seen again.
use super::{PlayerVision, Vision};
use crate::GameWorld;
use crate::game_world::IdMap;
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};

/// The players currently seeing a live building. The owner is always one of
/// them, so owned destruction is known immediately.
#[derive(Debug)]
pub(super) struct Watched {
    pub(super) owner: PlayerId,
    pub(super) footprint: TileRect,
    pub(super) watchers: Watchers,
}

/// The owner always watches. Keep the usual single viewer in the record,
/// and allocate a sorted slice only when another player sees the building.
#[derive(Debug)]
pub(super) enum Watchers {
    One([PlayerId; 1]),
    Several(Vec<PlayerId>),
}

impl Watchers {
    pub(super) fn iter(&self) -> std::slice::Iter<'_, PlayerId> {
        self.players().iter()
    }

    fn players(&self) -> &[PlayerId] {
        match self {
            Self::One(one) => one,
            Self::Several(players) => players,
        }
    }

    pub(super) fn contains(&self, player: &PlayerId) -> bool {
        self.players().binary_search(player).is_ok()
    }

    pub(super) fn insert(&mut self, player: PlayerId) -> bool {
        let Err(at) = self.players().binary_search(&player) else {
            return false;
        };
        match self {
            Self::One([owner]) => {
                let mut pair = vec![*owner, *owner];
                pair[at] = player;
                *self = Self::Several(pair);
            }
            Self::Several(players) => players.insert(at, player),
        }
        true
    }

    pub(super) fn remove(&mut self, player: &PlayerId) {
        if let Self::Several(players) = self
            && let Ok(at) = players.binary_search(player)
        {
            players.remove(at);
            if players.len() == 1 {
                *self = Self::One([players[0]]);
            }
        }
    }

    pub(super) fn storage_bytes(&self) -> usize {
        match self {
            Self::One(_) => 0,
            Self::Several(players) => crate::game_world::changes::memory::vector(players),
        }
    }
}

/// One building-watch event of a sight change. Applied to the shared index
/// after the player's own tile work, in the order the events were produced.
#[derive(Clone, Copy, Debug)]
pub(super) enum Watch {
    /// The player now sees a tile of the building.
    Gain(EntityId),
    /// The player lost sight of a tile of a building they do not own. The
    /// watch ends when `hidden`: no tile of the footprint is visible any more.
    Loss { building: EntityId, hidden: bool },
}

/// Read-only building lookups used while the players are processed.
pub(super) struct WatchIndex<'a> {
    pub(super) building_at_tile: &'a super::TileBuildings,
    pub(super) watched: &'a IdMap<Watched>,
}

impl PlayerVision {
    /// The player-local half of a sight change, judged on the sight at its
    /// end: ends the ghost memories of tiles seen again and collects the watch
    /// events of the flips, in flip order.
    pub(super) fn sight_events(
        &mut self,
        player: PlayerId,
        flips: &[(TileCoord, bool)],
        index: &WatchIndex,
        out: &mut Vec<Watch>,
    ) {
        for (tile, seen) in flips {
            if *seen && let Some(ids) = self.ghost_tiles.get(tile).cloned() {
                for id in ids {
                    self.exorcise(id);
                }
            }
            let Some(&building) = index.building_at_tile.get(tile) else {
                continue;
            };
            if *seen {
                out.push(Watch::Gain(building));
            } else if let Some(watched) = index.watched.get(&building)
                && watched.owner != player
            {
                let hidden = !self.any_visible(watched.footprint);
                if hidden {
                    self.building_loss_revision = self.revision;
                }
                out.push(Watch::Loss { building, hidden });
            }
        }
    }

    /// Look up the counters once per chunk. An explored tile with no
    /// visible counter cannot reveal a building.
    pub(super) fn any_visible(&self, footprint: TileRect) -> bool {
        use super::state::counter_index;
        const SIDE: usize = aoe_core::SPATIAL_CHUNK_TILES as usize;
        let TileRect { min, max } = footprint;
        if min.x >= max.x || min.y >= max.y {
            return false;
        }
        let ((west, north), first) = counter_index(min);
        let ((east, south), last) = counter_index(TileCoord::new(max.x - 1, max.y - 1));
        (north..=south).any(|y| {
            let top = if y == north { first / SIDE } else { 0 };
            let bottom = if y == south { last / SIDE + 1 } else { SIDE };
            (west..=east).any(|x| {
                let Some(chunk) = self.visible.get(&(x, y)) else {
                    return false;
                };
                let left = if x == west { first % SIDE } else { 0 };
                let right = if x == east { last % SIDE + 1 } else { SIDE };
                (top..bottom).any(|row| {
                    let start = row * SIDE;
                    chunk.counts[start + left..start + right]
                        .iter()
                        .any(|&count| count > 0)
                })
            })
        })
    }
}

impl Vision {
    /// Applies one watch event of `player` to the shared index.
    pub(super) fn apply_watch(&mut self, player: PlayerId, watch: Watch) {
        match watch {
            Watch::Gain(building) => {
                if let Some(watched) = self.building_watchers.get_mut(&building)
                    && watched.watchers.insert(player)
                {
                    self.dirty_buildings.insert(building);
                }
            }
            Watch::Loss { building, hidden } => {
                if hidden && let Some(watched) = self.building_watchers.get_mut(&building) {
                    watched.watchers.remove(&player);
                }
            }
        }
    }
}

impl GameWorld {
    /// Has a foreign building left sight since this viewer received fog?
    pub fn lost_building_since(&self, player: PlayerId, revision: u64) -> bool {
        self.vision
            .players
            .get(&player)
            .is_some_and(|v| v.building_loss_revision > revision)
    }

    pub(crate) fn building_at_for(&self, player: PlayerId, tile: TileCoord) -> Option<EntityId> {
        self.building_at(tile)
            .or_else(|| self.planned_at(player, tile))
    }

    /// The player's own site on `tile` that no builder has started yet.
    pub(crate) fn planned_at(&self, player: PlayerId, tile: TileCoord) -> Option<EntityId> {
        let sites = self.vision.private_foundations.get(&tile)?;
        let index = sites
            .binary_search_by_key(&player, |&(owner, _)| owner)
            .ok()?;
        Some(sites[index].1)
    }

    fn foundations_at(&self, tile: TileCoord) -> impl Iterator<Item = EntityId> + '_ {
        self.vision
            .private_foundations
            .get(&tile)
            .into_iter()
            .flatten()
            .map(|&(_, id)| id)
    }

    pub(crate) fn tile_has_building_or_foundation(&self, tile: TileCoord) -> bool {
        self.building_at(tile).is_some() || self.foundations_at(tile).next().is_some()
    }

    /// Recovery leaves both footprints and the one-tile exit rings for
    /// training and ungarrisoning clear. Neighboring footprint tiles locate
    /// those buildings, including private foundations, in the existing indexes.
    pub(crate) fn tile_reserved_by_building(&self, tile: TileCoord) -> bool {
        if self.tile_has_building_or_foundation(tile) {
            return true;
        }
        let has_exit = |id| {
            self.economy.buildings.get(&id).is_some_and(|building| {
                self.building_garrison_capacity(building) > 0
                    || !self
                        .training_queue(building.player, building.kind)
                        .is_empty()
            })
        };
        (-1..=1).any(|dy| {
            (-1..=1).any(|dx| {
                if dx == 0 && dy == 0 {
                    return false;
                }
                let neighbor = TileCoord::new(tile.x + dx, tile.y + dy);
                self.building_at(neighbor).is_some_and(has_exit)
                    || self.foundations_at(neighbor).any(has_exit)
            })
        })
    }

    pub(crate) fn site_has_building(
        &self,
        footprint: TileRect,
        span: Option<aoe_core::BridgeSpan>,
        player: Option<PlayerId>,
    ) -> bool {
        footprint_tiles(footprint, span).any(|tile| {
            if let Some(player) = player {
                self.building_at_for(player, tile).is_some()
            } else {
                self.building_at(tile).is_some()
            }
        })
    }

    pub(crate) fn remove_foundation_reservation(
        &mut self,
        id: EntityId,
        player: PlayerId,
        footprint: TileRect,
        span: Option<aoe_core::BridgeSpan>,
    ) {
        for tile in footprint_tiles(footprint, span) {
            if let Some(sites) = self.vision.private_foundations.get_mut(&tile) {
                sites.retain(|&site| site != (player, id));
                if sites.is_empty() {
                    self.vision.private_foundations.remove(&tile);
                }
            }
        }
    }

    /// Tile index and watcher seeding for a new building footprint.
    pub(crate) fn index_new_building(
        &mut self,
        id: EntityId,
        player: PlayerId,
        footprint: TileRect,
    ) {
        let Some(building) = self.building(id) else {
            return;
        };
        let (private, span) = (building.is_unstarted(), building.bridge_span);
        self.land_building_changed(id);
        if private {
            for tile in footprint_tiles(footprint, span) {
                // Several players can plan on the same tile in fog.
                let sites = self
                    .vision
                    .private_foundations
                    .entry(tile)
                    .or_insert_with(|| Vec::with_capacity(1));
                match sites.binary_search_by_key(&player, |&(owner, _)| owner) {
                    Ok(i) => sites[i].1 = id,
                    Err(i) => sites.insert(i, (player, id)),
                }
            }
        } else {
            self.combat.quiet.wake_area(footprint);
            self.wake_formations_by_building(footprint, player);
            for tile in footprint_tiles(footprint, span) {
                if let Some(old) = self.vision.building_at_tile.insert(tile, id)
                    && let Some(owner) = self.economy.buildings.get(&old).map(|b| b.player)
                {
                    self.vision.building_chunks.remove_tile(tile, owner);
                    self.vision.building_cells.remove_cell_tile(tile, owner);
                }
                self.vision.building_chunks.add_tile(tile, player);
                self.vision.building_cells.add_cell_tile(tile, player);
            }
        }
        self.vision.dirty_buildings.insert(id);
        if self.vision.disabled {
            return;
        }
        self.vision.players.entry(player).or_default();
        let mut watchers = Watchers::One([player]);
        let mut asked = 0;
        if !private {
            for (&seen, vision) in &self.vision.players {
                // Without a visible tile nobody sees this building.
                if vision.visible_tiles == 0 {
                    continue;
                }
                asked += 1;
                if vision.any_visible(footprint) {
                    watchers.insert(seen);
                }
            }
        }
        for &viewer in watchers.iter() {
            self.diplomacy.meetings.record(player, viewer);
        }
        self.vision.asked += asked;
        self.vision.building_watchers.insert(
            id,
            Watched {
                owner: player,
                footprint,
                watchers,
            },
        );
    }

    /// Full rebuild after fog returns: sight while disabled made no events.
    /// Buildings destroyed while fog was off stay queued for the flush.
    pub(crate) fn rebuild_building_sight_index(&mut self) {
        self.vision.building_at_tile.clear();
        self.vision.building_chunks.clear();
        self.vision.building_cells.clear();
        self.vision.private_foundations.clear();
        self.vision.building_watchers.clear();
        let buildings = self
            .buildings()
            .map(|b| (b.id, b.player, b.footprint))
            .collect::<Vec<_>>();
        for (id, player, footprint) in buildings {
            self.index_new_building(id, player, footprint);
        }
    }

    /// Queues a removed building for the next flush.
    pub(crate) fn forget_building(&mut self, id: EntityId, player: PlayerId, footprint: TileRect) {
        self.land_building_changed(id);
        self.combat.quiet.wake_area(footprint);
        self.vision.dirty_buildings.remove(&id);
        if let Some(all) = &mut self.vision.all_changed {
            all.insert(id);
        }
        for y in footprint.min.y..footprint.max.y {
            for x in footprint.min.x..footprint.max.x {
                let tile = TileCoord::new(x, y);
                if self.vision.building_at_tile.get(&tile) == Some(&id) {
                    self.vision.building_at_tile.remove(&tile);
                    self.vision.building_chunks.remove_tile(tile, player);
                    self.vision.building_cells.remove_cell_tile(tile, player);
                }
            }
        }
        let watched = self.vision.building_watchers.remove(&id);
        for (player, vision) in &mut self.vision.players {
            let Some(owner) = vision.remembered.get(&id).map(|b| b.player) else {
                continue;
            };
            let sees = watched
                .as_ref()
                .is_some_and(|w| w.watchers.contains(player));
            if sees || owner == *player {
                vision.remembered.remove(&id);
                vision.changed.insert(id);
            } else {
                vision.haunt(id, footprint);
            }
        }
    }
}

fn footprint_tiles(
    footprint: TileRect,
    span: Option<aoe_core::BridgeSpan>,
) -> impl Iterator<Item = TileCoord> {
    let rectangular = (footprint.min.y..footprint.max.y)
        .flat_map(move |y| (footprint.min.x..footprint.max.x).map(move |x| TileCoord::new(x, y)));
    let raster = span.into_iter().flat_map(|bridge| bridge.tiles());
    rectangular
        .take(if span.is_some() { 0 } else { usize::MAX })
        .chain(raster)
}
