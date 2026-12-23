//! Sparse player knowledge. Sight spreads through full-disc updates when an
//! observer appears, dies or changes LOS, and through disc-edge diffs when it
//! merely moves. Building memory consumes the sight flips separately. No
//! allocation or iteration depends on map area.
use super::{GameUnit, GameWorld, IdList, IdMap, IdTree, UnitKind};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use std::collections::{BTreeMap, HashMap};

/// Multiply-rotate mix of the coordinate pair. Attack-target scans look up
/// hundreds of tiles per call: the keyed default hasher was 2% of a late tick.
#[derive(Default)]
pub(super) struct TileHasher(u64);

impl std::hash::Hasher for TileHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_i32(i32::from(*byte));
        }
    }
    fn write_i32(&mut self, value: i32) {
        self.0 =
            (self.0.rotate_left(5) ^ u64::from(value as u32)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

/// Point lookups and edits only; never iterated, so its order decides nothing.
pub(super) type TileBuildings =
    HashMap<TileCoord, EntityId, std::hash::BuildHasherDefault<TileHasher>>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TileVisibility {
    Unexplored,
    Explored,
    Visible,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Observer {
    player: PlayerId,
    center: TileCoord,
    los: u8,
}

#[derive(Default, Debug)]
pub(crate) struct Vision {
    /// Diagnostic only; batch invocation counts do not enter replay state.
    applications: u64,
    /// Diagnostic only, never hashed: times one player was asked whether it
    /// sees one building being indexed (`watchers.rs`).
    asked: u64,
    players: BTreeMap<PlayerId, PlayerVision>,
    observers: observers::Observers,
    /// Building footprint tiles, for sight-gain and sight-loss events.
    building_at_tile: TileBuildings,
    /// `building_at_tile` counted per chunk and owner (the sleep proof).
    pub(crate) building_chunks: crate::game_world::unit_index::ChunkPresence,
    /// The same building tiles per 8-tile cell, so a look can rule out the
    /// part of a chunk outside its sight.
    pub(crate) building_cells: crate::game_world::unit_index::ChunkPresence,
    /// Planned sites reserve placement only for their own player.
    private_foundations: BTreeMap<(TileCoord, PlayerId), EntityId>,
    building_watchers: IdMap<Watched>,
    /// Buildings changed or newly watched since the last memory refresh
    /// (`memory.rs`). Derived, never hashed.
    pub(crate) dirty_buildings: IdTree,
    /// Every building that changed, appeared or fell since the host last
    /// asked, for a viewer that sees everything; `None` while there is none.
    /// Never hashed, saved or read by the simulation.
    all_changed: Option<IdList>,
    disabled: bool,
    revision: u64,
    /// While a movement tick runs or fog returns, observer changes queue here
    /// and apply per player in parallel afterwards (see `batch.rs`).
    batch: Option<Vec<change::Change>>,
    /// Players a person plays: a mover none of them sees may step less often
    /// (`formation/steering/stride.rs`). Set by the host, never hashed.
    pub(crate) human_seats: Vec<PlayerId>,
    /// Full subscriptions, including fogged views, for the recording.
    human_views: Vec<views::HumanView>,
    /// Unit views that need detailed simulation this tick (see `views.rs`).
    watched_views: Vec<views::HumanView>,
    /// Unit views skipped for lack of sight, counted once per tick.
    pub(crate) hidden_cameras: u64,
    /// Per player, the region its view at unit zoom left last, watched until
    /// its tick (`views.rs`).
    pub(crate) recent_views: Vec<(PlayerId, TileRect, u64)>,
    /// The probe row a measurement asked for (`views.rs`). Set by the host,
    /// never hashed.
    pub(crate) unwatched: views::UnwatchedProbe,
}

mod batch;
mod explored;
mod views;
pub(crate) use explored::ExploredChunks;
pub(crate) use views::WATCH_MARGIN_TILES;
pub use views::{HumanView, UnwatchedProbe};
mod census;
pub use census::StateCensus;
mod change;
mod land;
mod observers;

#[path = "state.rs"]
mod state;
#[cfg(test)]
mod tests;
use state::PlayerVision;

mod memory;
#[path = "watchers.rs"]
mod watchers;
use watchers::Watched;

impl GameWorld {
    pub(crate) fn building_at_tile(&self, tile: TileCoord) -> Option<EntityId> {
        self.vision.building_at_tile.get(&tile).copied()
    }

    /// `building_chunks` counted again from the tile index.
    #[cfg(test)]
    pub(crate) fn building_chunks_recount(&self) -> crate::game_world::unit_index::ChunkPresence {
        let mut presence = crate::game_world::unit_index::ChunkPresence::default();
        for (&tile, id) in &self.vision.building_at_tile {
            if let Some(b) = self.economy.buildings.get(id) {
                presence.add_tile(tile, b.player);
            }
        }
        presence
    }

    /// Whether a building of another player has a tile in an 8-tile cell
    /// that `rect` touches; chunks are asked first, as most looks end there.
    pub(crate) fn enemy_buildings_near(&self, rect: TileRect, player: PlayerId) -> bool {
        self.vision.building_chunks.others_in_chunks(rect, player)
            && self.vision.building_cells.others_in_cells(rect, player)
    }

    /// Changes whenever `player` explores new ground in `rect`, and when fog
    /// is switched off, after which everything counts as explored.
    pub(crate) fn explored_revision(&self, player: PlayerId, rect: TileRect) -> u64 {
        if self.vision.disabled {
            return u64::MAX;
        }
        self.vision
            .players
            .get(&player)
            .map_or(0, |vision| vision.explored_stamp(rect))
    }

    pub fn visibility(&self, player: PlayerId, tile: TileCoord) -> TileVisibility {
        if self.vision.disabled {
            return TileVisibility::Visible;
        }
        self.vision
            .players
            .get(&player)
            .map_or(TileVisibility::Unexplored, |v| v.state(tile))
    }

    /// Scenario switch; clients cannot grant themselves knowledge with a URL.
    /// Names the players people play; an empty list (tests, benches, all-AI
    /// hosts) keeps every mover stepping every tick.
    pub fn set_human_seats(&mut self, players: &[PlayerId]) {
        if self.vision.human_seats != players {
            self.vision.human_seats = players.to_vec();
            self.combat.quiet.reset_patrols();
            self.refresh_scouts();
        }
        if players.is_empty() {
            self.wake_parked_formations(None);
            self.wake_all_spacing();
        }
    }

    pub fn set_fog_disabled(&mut self, disabled: bool) {
        self.switch_fog(disabled, batch::FOG_SLICE);
    }

    /// `set_fog_disabled`; returning fog applies its discs `slice` at a time.
    pub(super) fn switch_fog(&mut self, disabled: bool, slice: usize) {
        let was_disabled = self.vision.disabled;
        self.vision.disabled = disabled;
        self.vision.revision += 1;
        if disabled {
            // Every viewer now sees every building, from this moment on.
            self.track_all_buildings(true);
        }
        // Domains follow explored ground, which fog just redefined.
        self.management_fog_changed();
        if was_disabled && !disabled {
            self.vision.observers.clear();
            for vision in self.vision.players.values_mut() {
                vision.revision += 1;
                vision.reset_stamp = vision.revision;
                vision.scouts.clear();
                vision.visible.clear();
                vision.visible_tiles = 0;
                vision.overview.clear_counts();
            }
            self.rebuild_building_sight_index();
            self.observe_all(slice);
            self.remember_visible_buildings();
        }
    }
    pub fn fog_disabled(&self) -> bool {
        self.vision.disabled
    }
    pub fn vision_batch_applications(&self) -> u64 {
        self.vision.applications
    }

    pub fn vision_revision(&self) -> u64 {
        self.vision.revision
    }
    /// Changes with the player's own sight. Unrelated players can
    /// move without a rebuild. With fog disabled it follows the global revision.
    pub fn player_vision_revision(&self, player: PlayerId) -> u64 {
        if self.vision.disabled {
            return self.vision.revision;
        }
        self.vision.players.get(&player).map_or(0, |v| v.revision)
    }
    pub fn vision_overview(&self, player: PlayerId) -> Vec<(u16, u8)> {
        self.vision
            .players
            .get(&player)
            .map_or_else(Vec::new, |v| v.overview.states().collect())
    }

    /// Whether `player`'s fog view of `rect` (tiles and overview) may differ
    /// from the one built at that player's vision revision `since`. Never a
    /// false `false`: a fan-out skips rebuilding only views that are equal.
    pub fn fog_changed_since(&self, player: PlayerId, rect: TileRect, since: u64) -> bool {
        if self.vision.disabled {
            // Disabled fog has one view; switching mode is the caller's test.
            return false;
        }
        self.vision
            .players
            .get(&player)
            .is_none_or(|vision| vision.fog_changed_since(rect, since))
    }

    pub fn unit_visible_to(&self, player: PlayerId, id: EntityId) -> bool {
        !self.embarked(id)
            && self.unit(id).is_some_and(|u| {
                u.player == player
                    || (self.visibility(player, u.position.tile_floor()) == TileVisibility::Visible
                        && !(u.kind == UnitKind::Spy
                            && self.is_enemy(player, u.player)
                            && self.spy_hidden(id)))
            })
    }

    /// Local footprint lookup shared by visibility and area damage.
    pub(crate) fn building_at(&self, tile: TileCoord) -> Option<EntityId> {
        self.vision.building_at_tile.get(&tile).copied()
    }

    pub fn building_visible_to(&self, player: PlayerId, footprint: TileRect) -> bool {
        (footprint.min.y..footprint.max.y).any(|y| {
            (footprint.min.x..footprint.max.x)
                .any(|x| self.visibility(player, TileCoord::new(x, y)) == TileVisibility::Visible)
        })
    }

    pub fn building_entity_visible_to(&self, player: PlayerId, id: EntityId) -> bool {
        self.building(id).is_some_and(|b| {
            b.player == player
                || (!b.is_unstarted() && self.building_visible_to(player, b.footprint))
        })
    }

    /// Chunk count, current visible tile count and total tile touches, for
    /// bounded-cost regressions. Idle ticks perform no LOS tile work.
    pub fn vision_storage(&self, player: PlayerId) -> (usize, usize, u64) {
        self.vision.players.get(&player).map_or((0, 0, 0), |v| {
            (v.explored.len(), v.visible_tiles, v.tile_work)
        })
    }

    pub(crate) fn update_observer(
        &mut self,
        id: EntityId,
        observer: Option<(PlayerId, TileCoord, u8)>,
    ) -> bool {
        if self.vision.disabled {
            return false;
        }
        let observer = observer.map(|(player, center, los)| Observer {
            player,
            center,
            los,
        });
        if self.vision.observers.get(&id) == observer {
            return false;
        }
        self.vision.revision += 1;
        let old = self.vision.observers.remove(&id);
        let changes = match (old, observer) {
            (Some(old), Some(new)) if old.player == new.player && old.los == new.los => {
                vec![change::Change::Edge { old, new }]
            }
            (old, new) => old
                .map(|observer| change::Change::Disc {
                    observer,
                    add: false,
                })
                .into_iter()
                .chain(new.map(|observer| change::Change::Disc {
                    observer,
                    add: true,
                }))
                .collect(),
        };
        if let Some(new) = observer {
            self.vision.observers.insert(id, new);
        }
        self.submit_vision_changes(changes);
        true
    }

    /// What a unit currently observes: owner, tile and line of sight. Pure, so
    /// the parallel movement proposal can compute it from a snapshot.
    pub(crate) fn unit_observer(&self, u: &GameUnit) -> Option<(PlayerId, TileCoord, u8)> {
        if self.embarked(u.id) {
            return None;
        }
        self.unit_observer_with(u, self.player_economy(u.player))
    }

    /// `unit_observer` for an already fetched owner economy.
    pub(crate) fn unit_observer_with(
        &self,
        u: &GameUnit,
        economy: Option<super::PlayerEconomy>,
    ) -> Option<(PlayerId, TileCoord, u8)> {
        if u.hp == 0 {
            return None;
        }
        let researched = economy.map_or(0, |p| p.researched);
        let los = match u.kind {
            kind if kind.is_imported() => self.imported_unit_sight(u.player, kind, researched),
            UnitKind::Scout if self.civilisation_rules(u.player).is_none() => {
                if researched & super::Tech::CastleAge.bit() != 0 {
                    8
                } else if researched & super::Tech::FeudalAge.bit() != 0 {
                    6
                } else {
                    4
                }
            }
            kind => {
                let base = super::combat::military::researched_los(
                    kind,
                    self.base_unit_stats(u.player, kind).los,
                    economy.is_some_and(|p| p.age >= super::Age::Feudal),
                    researched,
                );
                self.stock_unit_sight(u.player, kind, researched, base)
            }
        };
        Some((
            u.player,
            u.position.tile_floor(),
            self.team_sight(u.player, u.kind, los)
                .saturating_sub(2 * u8::from(u.holds_relic)),
        ))
    }

    /// True when `update_unit_vision` would change the vision state for
    /// a unit in this state; false means it is a no-op and may be skipped.
    pub(crate) fn unit_vision_stale(
        &self,
        u: &GameUnit,
        economy: Option<super::PlayerEconomy>,
    ) -> bool {
        self.observer_stale(u.id, || self.unit_observer_with(u, economy))
    }

    pub(super) fn observer_stale(
        &self,
        id: EntityId,
        expected: impl FnOnce() -> Option<(PlayerId, TileCoord, u8)>,
    ) -> bool {
        if self.vision.disabled {
            return false;
        }
        let observer = expected().map(|(player, center, los)| Observer {
            player,
            center,
            los,
        });
        self.vision.observers.get(&id) != observer
    }

    #[inline(never)] // a symbol of its own for the Callgrind stage counters
    pub(crate) fn update_unit_vision(&mut self, id: EntityId) {
        // A step or a new sight ends an exact sleep, and a new sight a roaming
        // one; whether the soldier is active is for the events that change
        // what it does (a move, an order, a target).
        let observer = self.unit(id).and_then(|u| self.unit_observer(&u));
        self.combat
            .quiet
            .sighted(id, observer.map(|(_, _, los)| los));
        self.combat.healing.wake(id);
        self.update_observer(id, observer);
    }

    pub(crate) fn update_building_vision(&mut self, id: EntityId) {
        let observer = self
            .building(id)
            .filter(|b| b.work_done > 0 || b.is_complete())
            .map(|b| {
                // Untouched foundations have no observer at all (even radius zero
                // would reveal their centre). Worked buildings grow their radius
                // with construction, rounded up to the next whole sight tile.
                let full_sight = self.team_building_sight(b.player, b.kind, b.los);
                let los = if b.is_complete() {
                    full_sight
                } else {
                    (u64::from(full_sight) * b.work_done).div_ceil(b.work_total.max(1)) as u8
                };
                (
                    b.player,
                    TileCoord::new(
                        (b.footprint.min.x + b.footprint.max.x) / 2,
                        (b.footprint.min.y + b.footprint.max.y) / 2,
                    ),
                    los,
                )
            });
        self.update_observer(id, observer);
    }

    /// `player`'s knowledge of every tile in `rect`, row-major: 0 unexplored,
    /// 1 explored, 2 visible; the same answers as `visibility` per tile
    /// without a map lookup per tile. A world with fog disabled sees all.
    pub fn visibility_tiles(&self, player: PlayerId, rect: TileRect) -> Vec<u8> {
        let width = rect.width().max(0) as usize;
        let mut tiles = vec![0; width * rect.height().max(0) as usize];
        let Some(vision) = self
            .vision
            .players
            .get(&player)
            .filter(|_| !tiles.is_empty())
        else {
            return tiles;
        };
        let (first, last) = (
            (rect.min.x.div_euclid(32), rect.min.y.div_euclid(32)),
            (
                (rect.max.x - 1).div_euclid(32),
                (rect.max.y - 1).div_euclid(32),
            ),
        );
        for chunk_y in first.1..=last.1 {
            for chunk_x in first.0..=last.0 {
                let Some(bits) = vision.explored.get(&(chunk_x, chunk_y)) else {
                    continue;
                };
                for y in rect.min.y.max(chunk_y * 32)..rect.max.y.min(chunk_y * 32 + 32) {
                    for x in rect.min.x.max(chunk_x * 32)..rect.max.x.min(chunk_x * 32 + 32) {
                        let bit = ((y - chunk_y * 32) * 32 + (x - chunk_x * 32)) as usize;
                        if bits[bit / 64] & (1 << (bit % 64)) != 0 {
                            tiles[(y - rect.min.y) as usize * width + (x - rect.min.x) as usize] =
                                1;
                        }
                    }
                }
            }
        }
        for chunk_y in first.1..=last.1 {
            for chunk_x in first.0..=last.0 {
                let Some(counters) = vision.visible.get(&(chunk_x, chunk_y)) else {
                    continue;
                };
                for y in rect.min.y.max(chunk_y * 32)..rect.max.y.min(chunk_y * 32 + 32) {
                    for x in rect.min.x.max(chunk_x * 32)..rect.max.x.min(chunk_x * 32 + 32) {
                        if counters.counts[((y - chunk_y * 32) * 32 + (x - chunk_x * 32)) as usize]
                            > 0
                        {
                            tiles[(y - rect.min.y) as usize * width + (x - rect.min.x) as usize] =
                                2;
                        }
                    }
                }
            }
        }
        tiles
    }
}

#[path = "hash.rs"]
mod hash;
mod resources;
