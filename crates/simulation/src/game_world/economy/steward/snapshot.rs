use super::{Home, STEWARD_RULES, StewardWork};
use crate::game_world::IdList;
use crate::{BuildingKind, GameBuilding, GameUnit, GameWorld, UnitKind};
use aoe_core::{ChunkCoord, EntityId, PlayerId, SPATIAL_CHUNK_TILES};

pub(super) mod sites;
mod view;

/// The domain's buildings: one sweep of the player's buildings when the
/// domain starts or its zone changes, then kept by events (a new building is
/// added when placed, a removed one drops out when read), never re-swept on
/// every visit. A work budget splits the sweep; it is never a size limit.
#[derive(Clone, Debug, Default)]
pub(super) struct BuildingScan {
    /// The cell and id the sweep last visited (`sites::Sites`, row-major).
    pub after: Option<(sites::Cell, EntityId)>,
    pub known: IdList,
    pub swept: bool,
    /// The region labels `known` was last checked against: labels are
    /// replaced whenever the zone moves, so while they stay the same no
    /// building's coverage has moved.
    pub zone: Option<std::sync::Arc<super::territory::Regions>>,
}

/// What the visit needs from a site. Projecting the clocks would change
/// work, hit points and training progress, none of which enter this list.
/// Queue length, completion and the number of prepaid fields are live.
#[derive(Clone, Copy)]
pub(super) struct Site {
    pub id: EntityId,
    pub kind: BuildingKind,
    pub footprint: aoe_core::TileRect,
    pub queue_len: usize,
    pub rally: Option<aoe_core::WorldPosition>,
    pub food_remaining: Option<u16>,
    pub farm_reseeds: u8,
    complete: bool,
}

impl From<&GameBuilding> for Site {
    fn from(b: &GameBuilding) -> Self {
        Self {
            id: b.id,
            kind: b.kind,
            footprint: b.footprint,
            queue_len: b.production_queue.len(),
            rally: b.rally_point.map(|r| r.position),
            food_remaining: b.food_remaining,
            farm_reseeds: b.farm_reseeds,
            complete: b.is_complete(),
        }
    }
}

impl Site {
    pub fn is_complete(&self) -> bool {
        self.complete
    }
}

pub(super) struct Snapshot {
    pub steward: EntityId,
    pub home: Home,
    pub player: PlayerId,
    pub units: Vec<GameUnit>,
    pub boats: Vec<GameUnit>,
    pub buildings: Vec<Site>,
    pub complete: bool,
    pub villagers: usize,
    pub queued: usize,
    pub global_queued: usize,
    /// The stalled node/kind the worker now being tasked must not choose again.
    pub avoid: Option<super::watchdog::Stall>,
    /// A dry-Food retask wants a Farm, not another wild forager.
    pub farm_first: bool,
    /// This worker could not walk to an otherwise legal field or mill.
    pub plot_out_of_reach: bool,
    /// Only reused within this authoritative pass; accepted jobs retain state.
    pub offers: [Vec<aoe_map::ResourceNode>; 4],
    /// Local requests answered during this visit. A miss can be retried on
    /// the next visit, with that worker's own starting tile.
    pub prospects: std::collections::BTreeMap<(u8, i32, i32), Option<aoe_map::ResourceNode>>,
    /// Per-visit memos of the job search, dropped whenever a job is given
    /// (`forget_jobs`): idle unloaded villagers with their tiles and the
    /// starting-village rule.
    pub helpers: Option<Vec<(EntityId, aoe_core::TileCoord)>>,
    pub starting_village: Option<bool>,
    /// Grounds this visit found no way between (`steward_can_walk`).
    pub no_way: crate::game_world::NoWay,
    /// Where villagers set out from the Town Center (`steward_doors`).
    pub doors: Option<Vec<aoe_core::TileCoord>>,
    /// This visit's domain offer, once the job pass has computed it.
    pub offer: Option<u64>,
}
/// The kinds a Steward pass reads: drop-offs (Town Centers, camps, Mills,
/// Docks), Houses and Farms. Villager training happens at Town Centers.
fn steward_reads(kind: BuildingKind) -> bool {
    matches!(
        kind,
        BuildingKind::House | BuildingKind::Farm | BuildingKind::Dock | BuildingKind::FishTrap
    ) || kind.rules().accepts.iter().any(|&accepts| accepts)
}

fn coastal(kind: BuildingKind) -> bool {
    matches!(kind, BuildingKind::Dock | BuildingKind::FishTrap)
}

impl Snapshot {
    pub fn add_site(&mut self, world: &GameWorld, id: EntityId) {
        if let Some(b) = world.economy.buildings.get(&id) {
            self.buildings.push(Site::from(b));
        }
    }

    /// After a job, read idle helpers and housing again.
    pub fn forget_jobs(&mut self) {
        (self.helpers, self.starting_village) = (None, None);
    }
}

impl GameWorld {
    /// A new building of a kind the passes read joins every domain covering
    /// it, sweep or not.
    pub(crate) fn steward_building_added(
        &mut self,
        id: EntityId,
        player: PlayerId,
        kind: BuildingKind,
        footprint: aoe_core::TileRect,
    ) {
        if !steward_reads(kind) {
            return;
        }
        self.steward_site_added(id, player, kind, footprint);
        let Some(own) = self.economy.stewards.homes.get(&player) else {
            return;
        };
        let read = own.len();
        for steward in own {
            let Some(home) = self.economy.steward_homes.get_mut(steward) else {
                continue;
            };
            let covered = if coastal(kind) {
                home.covers_shore(footprint, 0)
            } else {
                home.covers(footprint, 0)
            };
            if covered
                && home.building_scan.known.insert(id)
                && let Some((when, _)) = &mut home.labour
                && *when > self.tick.0
            {
                *when = self.tick.0;
                self.route_metrics.labour_wakes += 1;
            }
        }
        self.economy.note_steward_homes_read(read);
    }

    /// The sweep index alone learns a building (conquered or upgraded):
    /// domains find it when they sweep, as before.
    pub(crate) fn steward_site_added(
        &mut self,
        id: EntityId,
        player: PlayerId,
        kind: BuildingKind,
        footprint: aoe_core::TileRect,
    ) {
        let site = sites::Site {
            id,
            kind,
            footprint,
        };
        self.economy.stewards.sites.insert(player, site);
    }

    /// A building left `player` (removed, conquered or changing kind).
    pub(crate) fn steward_building_removed(
        &mut self,
        id: EntityId,
        player: PlayerId,
        footprint: aoe_core::TileRect,
    ) {
        self.economy.stewards.sites.remove(player, id, footprint);
    }

    /// Continues this domain's census sweep of its box (bounded per visit);
    /// every owned villager and boat it meets becomes a member. True when the
    /// sweep has finished.
    fn steward_census(
        &mut self,
        id: EntityId,
        home: &Home,
        player: PlayerId,
        work: &mut StewardWork,
    ) -> bool {
        let center = home.center.tile_floor();
        let r = STEWARD_RULES.radius_tiles;
        let first = ChunkCoord {
            x: (center.x - r).div_euclid(SPATIAL_CHUNK_TILES),
            y: (center.y - r).div_euclid(SPATIAL_CHUNK_TILES),
        };
        let last = ChunkCoord {
            x: (center.x + r).div_euclid(SPATIAL_CHUNK_TILES),
            y: (center.y + r).div_euclid(SPATIAL_CHUNK_TILES),
        };
        let width = (last.x - first.x + 1) as usize;
        let count = width * (last.y - first.y + 1) as usize;
        let mut chunk = home.scan_chunk.min(count);
        let mut offset = home.scan_offset;
        if (chunk, offset) == (0, 0) {
            // A new sweep (activation or zone change): members off the
            // domain's ground now leave before it starts adding.
            let stale: Vec<_> = self.economy.steward_homes[&id]
                .members
                .iter()
                .copied()
                .filter(|m| {
                    self.unit(*m)
                        .is_none_or(|u| !home.owns_resident(u.kind, u.position))
                })
                .collect();
            for unit in stale {
                self.steward_set_member(unit, None, None);
            }
        }
        let mut visits = 0;
        let mut found = Vec::new();
        while chunk < count && visits < STEWARD_RULES.unit_visits_per_domain {
            let key = ChunkCoord {
                x: first.x + (chunk % width) as i32,
                y: first.y + (chunk / width) as i32,
            };
            let bucket = self.chunks.get(&key).map_or(&[][..], Vec::as_slice);
            while offset < bucket.len() && visits < STEWARD_RULES.unit_visits_per_domain {
                visits += 1;
                // Most of a crowded chunk is somebody else's army: its owner
                // is read without touching the unit.
                if self.lookup.bucket_owner(bucket[offset]) == player
                    && let Some(u) = self.unit(bucket[offset])
                    && u.player == player
                    && u.hp > 0
                    && matches!(u.kind, UnitKind::Villager | UnitKind::FishingShip)
                    && home.owns_resident(u.kind, u.position)
                {
                    found.push((u.id, u.position.tile_floor()));
                }
                offset += 1;
            }
            if offset >= bucket.len() {
                chunk += 1;
                offset = 0;
            }
        }
        work.unit_visits += visits;
        for (unit, tile) in found {
            self.steward_set_member(unit, Some(id), Some(tile));
        }
        let done = chunk == count;
        if let Some(h) = self.economy.steward_homes.get_mut(&id) {
            (h.scan_chunk, h.scan_offset) = if done { (0, 0) } else { (chunk, offset) };
            h.census_done = done;
        }
        done
    }

    /// Records `unit` as a member of `domain` (or of none), placed from `tile`.
    pub(super) fn steward_set_member(
        &mut self,
        unit: EntityId,
        domain: Option<EntityId>,
        tile: Option<aoe_core::TileCoord>,
    ) {
        let m = &mut self.economy.stewards;
        let old = match tile {
            Some(tile) => m.member_of.insert(unit, (domain, tile)),
            None => m.member_of.remove(&unit),
        };
        if let Some((Some(previous), _)) = old
            && Some(previous) != domain
            && let Some(home) = self.economy.steward_homes.get_mut(&previous)
        {
            home.members.remove(&unit);
        }
        if let Some(domain) = domain
            && let Some(home) = self.economy.steward_homes.get_mut(&domain)
            && home.members.insert(unit)
            && home.walking.is_none()
            && !self.vision.human_seats.is_empty()
            && !self.vision.human_seats.contains(&home.player)
            && home.visit_by > self.tick.0
            && !self.economy.gatherers.contains_key(&unit)
            && !self.economy.builders.contains_key(&unit)
        {
            self.route_metrics.town_recalls += 1;
            home.visit_by = self.tick.0;
        }
    }

    /// A domain that stops: its members look for their domain again.
    pub(super) fn steward_release_members(&mut self, id: EntityId) {
        let members = self
            .economy
            .steward_homes
            .get_mut(&id)
            .map(|h| std::mem::take(&mut h.members))
            .unwrap_or_default();
        for unit in members {
            self.economy.stewards.member_of.remove(&unit);
            self.economy.walking.moved.push(unit);
        }
    }

    /// This tick's events: units placed on the map, and villagers and boats
    /// that movement stepped onto a new tile, join the domain owning it. The
    /// cost follows tile changes, never a scan of every changed unit.
    pub(in crate::game_world) fn steward_track_members(&mut self) {
        let moved = std::mem::take(&mut self.economy.walking.moved);
        if self.economy.stewards.by_player.is_empty() {
            // Without a domain there is nothing to join; activation sweeps.
            return;
        }
        for &id in &moved {
            let Some(&index) = self.lookup.get(&id) else {
                continue;
            };
            let u = self.units[index].state;
            if u.hp == 0 || !matches!(u.kind, UnitKind::Villager | UnitKind::FishingShip) {
                continue;
            }
            let Some(domains) = self.economy.stewards.by_player.get(&u.player) else {
                continue;
            };
            // Applied during a census sweep too: a unit that steps past the
            // sweep's cursor is still placed by its own tile change.
            let tile = u.position.tile_floor();
            if self
                .economy
                .stewards
                .member_of
                .get(&id)
                .is_some_and(|&(_, at)| at == tile)
            {
                continue;
            }
            let owner = domains.keys().copied().find(|d| {
                self.economy
                    .steward_homes
                    .get(d)
                    .is_some_and(|h| h.owns_resident(u.kind, u.position))
            });
            self.steward_set_member(id, owner, Some(tile));
        }
    }
}

#[cfg(test)]
impl GameWorld {
    /// Whether the domain of `steward` has been shown the building `id`.
    pub(in crate::game_world) fn steward_knows(&self, steward: EntityId, id: EntityId) -> bool {
        self.economy.steward_homes[&steward]
            .building_scan
            .known
            .contains(&id)
    }

    /// The sweep index holds exactly the stored buildings of `player` the
    /// passes read, with their kinds and footprints, and the index of homes
    /// exactly the player's domains (checked every visit).
    pub(super) fn assert_steward_sites(&self, player: PlayerId) {
        let homes: IdList = self
            .economy
            .steward_homes
            .values()
            .filter(|home| home.player == player)
            .map(|home| home.id)
            .collect();
        let own = self.economy.stewards.homes.get(&player).cloned();
        assert_eq!(
            own.unwrap_or_default(),
            homes,
            "the index of the steward homes of {player:?}"
        );
        let indexed: Vec<_> = self
            .economy
            .stewards
            .sites
            .all()
            .into_iter()
            .filter(|(p, _)| *p == player)
            .map(|(_, s)| s)
            .collect();
        let stored: Vec<_> = self
            .economy
            .buildings
            .values()
            .filter(|b| b.player == player && steward_reads(b.kind))
            .map(|b| sites::Site {
                id: b.id,
                kind: b.kind,
                footprint: b.footprint,
            })
            .collect();
        assert_eq!(indexed, stored, "steward sites of {player:?}");
    }
}
