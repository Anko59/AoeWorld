//! Steward transfers: villagers above a domain's cap, or with no work in it,
//! go to the nearest other domain with room. Office mode (#1370 B2b): when no
//! person sees the villager or where it goes, the walk is not walked. The
//! villager is held where it stands for the time the walk takes at this
//! game's measured pace (`WalkPace`), then set down beside the destination,
//! whose Steward adopts it on arrival and hands it work through the parked
//! path. A view over either end at any moment sends it walking from where it
//! stands; so does a set-down with no clear spot.
use super::*;
use crate::game_world::IdMap;
use crate::game_world::economy::placement::perimeter;
use aoe_core::ChunkCoord;
use aoe_map::{LandBucket, RegionReachability};

/// Rings of tiles around the arrival point searched for a clear spot.
const SET_DOWN_RINGS: i32 = 4;

/// What a search for a town met on its way.
#[derive(Debug, Default)]
pub(super) struct TownSearch {
    /// Tiles it tried to walk to.
    pub(super) tiles: u64,
    /// Some town had room.
    pub(super) room: bool,
    /// It stopped at a way not known yet; the next look goes on from there.
    pub(super) pending: bool,
    /// Grounds already proved cut off from every town with room this pass.
    lost: BTreeSet<(u32, u16)>,
}

impl GameWorld {
    /// Moves villagers to the nearest other active Steward of the same player
    /// that has room (including reservations for travelling arrivals). Under an
    /// owner's limit only a neighbour with work is taken. A worker that cannot be
    /// sent stays where it is.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn steward_send_away(
        &mut self,
        from: EntityId,
        workers: &[EntityId],
        budget: &mut Budget,
        work: &mut StewardWork,
        incoming: &mut IdMap<usize>,
        changed: &mut Vec<EntityId>,
        openings: Option<&IdMap<usize>>,
    ) -> Vec<EntityId> {
        let mut sent = Vec::new();
        let Some(player) = self.economy.steward_homes.get(&from).map(|h| h.player) else {
            return sent;
        };
        if workers.is_empty() {
            return sent;
        }
        // Transfers change reservations, never the set of neighbouring towns.
        let towns = self.transfer_towns(player, from, openings);
        for &worker in workers {
            let Some(at) = self.unit(worker).map(|u| u.position) else {
                continue;
            };
            let Some((dest, center)) =
                self.transfer_destination(player, from, at, incoming, &towns)
            else {
                if openings.is_some() {
                    self.route_metrics.awaiting_post += 1;
                }
                // A later worker may be on the other side of a barrier.
                continue;
            };
            let left = self.steward_start_transfer(worker, dest, center, incoming, changed);
            if !budget.order(work, Errand::Transfer, left) {
                continue;
            }
            if openings.is_some() {
                self.route_metrics.posted_transfers += 1;
            }
            sent.push(worker);
        }
        sent
    }
    /// Sets `worker` walking to `dest`, where a place is kept for it from now
    /// on. False when no walk started.
    pub(super) fn steward_start_transfer(
        &mut self,
        worker: EntityId,
        dest: EntityId,
        center: WorldPosition,
        incoming: &mut IdMap<usize>,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        if !self.walk_to_steward_domain(worker, center) {
            return false;
        }
        self.release_steward_worker(worker);
        // Manual: the source domain must not re-adopt it while it walks there.
        self.economy.stewards.manual.insert(worker);
        self.economy.stewards.transfers.insert(worker, dest);
        *incoming.entry(dest).or_default() += 1;
        changed.push(worker);
        true
    }
    /// Require a witness to the exact arrival tile. An unknown result
    /// leaves the worker eligible for a later management pass.
    pub(in crate::game_world::economy) fn steward_domain_walk_reachable(
        &self,
        player: PlayerId,
        kind: UnitKind,
        from: WorldPosition,
        to: WorldPosition,
    ) -> bool {
        self.steward_walk_reachability(player, kind, from, to)
            .is_reachable()
    }

    pub(super) fn steward_walk_reachability(
        &self,
        player: PlayerId,
        kind: UnitKind,
        from: WorldPosition,
        to: WorldPosition,
    ) -> RegionReachability {
        if kind.is_naval() {
            return RegionReachability::Connected;
        }
        let Some(bucket) = LandBucket::for_radius(kind.collision_radius()) else {
            return RegionReachability::Unreachable;
        };
        let origin = self.route_origin(kind, from).tile_floor();
        self.land_walk_reachability(player, bucket, origin, to.tile_floor())
    }

    /// Starts `worker` walking to `to`, only when that ground is reachable
    /// on foot. Office mode: no person sees either end, so the walk is
    /// timed, not walked (`advance_office_transfers`). False when no walk started.
    pub(super) fn walk_to_steward_domain(&mut self, worker: EntityId, to: WorldPosition) -> bool {
        let Some(unit) = self.unit(worker) else {
            return false;
        };
        if !self.steward_domain_walk_reachable(unit.player, unit.kind, unit.position, to) {
            return false;
        }
        if self.office_keeps_walker(worker, to.tile_floor()) {
            self.hold_office_transfer(worker, to);
            true
        } else {
            matches!(self.issue_move(worker, to), Ok(true))
        }
    }
    pub(in crate::game_world) fn transfer_towns(
        &self,
        player: PlayerId,
        from: EntityId,
        openings: Option<&IdMap<usize>>,
    ) -> Vec<(EntityId, WorldPosition, usize)> {
        let Some(towns) = self.economy.stewards.by_player.get(&player) else {
            return Vec::new();
        };
        let local = !self.economy.steward_homes[&from].realm_office;
        let eligible = |id| id != from && (!local || self.steward_neighbours(from, id));
        if let Some(offers) = openings {
            offers
                .iter()
                .filter(|&(&id, _)| eligible(id))
                .filter_map(|(&id, &n)| Some((id, *towns.get(&id)?, n)))
                .collect()
        } else {
            towns
                .iter()
                .filter(|&(&id, _)| eligible(id))
                .map(|(&id, &center)| (id, center, usize::MAX))
                .collect()
        }
    }

    pub(in crate::game_world) fn transfer_destination(
        &self,
        player: PlayerId,
        from: EntityId,
        at: WorldPosition,
        incoming: &IdMap<usize>,
        towns: &[(EntityId, WorldPosition, usize)],
    ) -> Option<(EntityId, WorldPosition)> {
        let reserved = |id: EntityId| incoming.get(&id).copied().unwrap_or(0);
        let local = !self.economy.steward_homes[&from].realm_office;
        let room = |id| {
            self.steward_can_receive(id, reserved(id)) && !(local && self.steward_lacks_work(id))
        };
        let available = towns
            .iter()
            .filter_map(|&(id, center, n)| (reserved(id) < n).then_some((id, center)));
        self.nearest_walkable_steward(player, at, available, room)
    }

    /// Probe in distance and identifier order. A pending search gets its
    /// next slice on a later visit before any farther town can claim the worker.
    /// `room` counts a town's places, so only the nearest ones are asked, up to
    /// the first that will do.
    pub(super) fn nearest_walkable_steward(
        &self,
        player: PlayerId,
        at: WorldPosition,
        candidates: impl Iterator<Item = (EntityId, WorldPosition)>,
        room: impl Fn(EntityId) -> bool,
    ) -> Option<(EntityId, WorldPosition)> {
        self.nearest_walkable_steward_counted(
            player,
            at,
            candidates,
            room,
            &mut TownSearch::default(),
        )
    }

    /// `nearest_walkable_steward`, noting in `search` what it met.
    pub(super) fn nearest_walkable_steward_counted(
        &self,
        player: PlayerId,
        at: WorldPosition,
        candidates: impl Iterator<Item = (EntityId, WorldPosition)>,
        room: impl Fn(EntityId) -> bool,
        search: &mut TownSearch,
    ) -> Option<(EntityId, WorldPosition)> {
        let ground = || {
            let kind = UnitKind::Villager;
            let bucket = LandBucket::for_radius(kind.collision_radius())?;
            self.land_ground(bucket, self.route_origin(kind, at).tile_floor())
        };
        let lost = !search.lost.is_empty() && ground().is_some_and(|g| search.lost.contains(&g));
        let mut ranked: Vec<_> = candidates.collect();
        ranked.sort_unstable_by_key(|&(id, center)| (dist2(center, at), id));
        for (id, center) in ranked {
            if !room(id) {
                continue;
            }
            search.room = true;
            let preferred = arrival_point(center, at);
            // A blocked corner does not rule out the town. The entry ring
            // is generated only if the preferred approach is unreachable.
            let home = &self.economy.steward_homes[&id];
            let alternatives = home
                .town_center
                .and_then(|town| self.economy.buildings.get(&town))
                .filter(|_| !lost)
                .into_iter()
                .flat_map(|b| perimeter(b.footprint))
                .filter(|&tile| tile != preferred.tile_floor())
                .filter_map(|tile| WorldPosition::from_tile_center(tile).ok())
                .filter(|&spot| home.owns(spot));
            for to in std::iter::once(preferred).chain(alternatives) {
                search.tiles += 1;
                match self.steward_walk_reachability(player, UnitKind::Villager, at, to) {
                    RegionReachability::Unknown => {
                        search.pending = true;
                        return None;
                    }
                    RegionReachability::Unreachable => continue,
                    RegionReachability::Connected | RegionReachability::Straight => {
                        return Some((id, to));
                    }
                }
            }
        }
        // A town with room was tried, and the refusal has labelled this ground.
        // A look round full towns must label nothing.
        if search.room {
            search.lost.extend(ground());
        }
        None
    }

    /// Whether `id` is on a transfer held by office mode.
    pub(in crate::game_world::economy::steward) fn office_transfer_held(
        &self,
        id: EntityId,
    ) -> bool {
        self.economy.stewards.office_transfers.contains_key(&id)
    }

    /// Stops `worker` where it stands and times its walk to `to`.
    fn hold_office_transfer(&mut self, worker: EntityId, to: WorldPosition) {
        let Some(&index) = self.lookup.get(&worker) else {
            return;
        };
        self.stop_unit_orders(index);
        let unit = self.units[index].state;
        let (from, at) = (unit.position.tile_floor(), to.tile_floor());
        let (dx, dy) = (
            u64::from(from.x.abs_diff(at.x)),
            u64::from(from.y.abs_diff(at.y)),
        );
        let due = self.tick.0 + self.office_journey_ticks(&unit, (dx * dx + dy * dy).isqrt());
        self.units[index].state.task = crate::UnitTask::Moving;
        self.economy
            .stewards
            .office_transfers
            .insert(worker, (due, to));
    }

    /// Held transfers whose time is up are set down beside their destination;
    /// one a person now sees, at either end, walks from where it stands. One
    /// that lost its transfer, its life or got an order is let go.
    pub(super) fn advance_office_transfers(&mut self, changed: &mut Vec<EntityId>) {
        if self.economy.stewards.office_transfers.is_empty() {
            return;
        }
        let now = self.tick.0;
        // A held walk is looked at when its time is up and once a game second
        // (staggered by id) for a person's view, an order or a death.
        let (hz, turn) = (
            u64::from(self.config.tick_hz),
            now % u64::from(self.config.tick_hz),
        );
        let held: Vec<_> = self
            .economy
            .stewards
            .office_transfers
            .iter()
            .filter(|&(&id, &(due, _))| now >= due || u64::from(id.0) % hz == turn)
            .map(|(&id, &(due, to))| (id, due, to))
            .collect();
        for (id, due, to) in held {
            let index = self.lookup.get(&id).copied();
            let gone = index
                .is_none_or(|i| self.units[i].state.hp == 0 || self.units[i].order.is_some())
                || !self.economy.stewards.transfers.contains_key(&id);
            let seen = !gone && !self.office_keeps_walker(id, to.tile_floor());
            if !gone && !seen && now < due {
                continue;
            }
            let Some(index) = index.filter(|_| !gone) else {
                self.economy.stewards.office_transfers.remove(&id);
                // Let go with no order and no transfer: it stands idle, not
                // walking (#1525 review).
                if let Some(i) = index
                    && self.units[i].state.hp > 0
                    && self.units[i].order.is_none()
                    && self.units[i].state.task == crate::UnitTask::Moving
                {
                    self.units[i].state.task = crate::UnitTask::Idle;
                    changed.push(id);
                }
                continue;
            };
            let unit = self.units[index].state;
            let route = self.steward_walk_reachability(unit.player, unit.kind, unit.position, to);
            // An edit can invalidate a witness without cutting the route.
            // Keep the original deadline and reservation while the search resumes.
            if route == RegionReachability::Unknown {
                continue;
            }
            self.economy.stewards.office_transfers.remove(&id);
            let arrived_or_walking = route.is_reachable()
                && ((!seen && self.office_set_down(index, to)) || self.issue_move(id, to).is_ok());
            if !arrived_or_walking && self.units[index].order.is_none() {
                // Construction can isolate the landing during a held trip.
                // Release the worker and the destination reservation together.
                self.economy.stewards.transfers.remove(&id);
                self.economy.stewards.manual.remove(&id);
                let u = &mut self.units[index].state;
                if u.task == crate::UnitTask::Moving {
                    u.task = if u.carried.is_some() {
                        crate::UnitTask::Carrying
                    } else {
                        crate::UnitTask::Idle
                    };
                    self.route_metrics.cancelled_relocations += 1;
                }
            }
            changed.push(id);
        }
    }

    /// Sets the unit at `index` down on the first clear spot at or around
    /// `at`, as a riding group's members are placed on arrival: its position,
    /// spatial index, chunk bucket and vision follow. False: no clear spot.
    pub(in crate::game_world::economy) fn office_set_down(
        &mut self,
        index: usize,
        at: WorldPosition,
    ) -> bool {
        let unit = self.units[index].state;
        let kind = unit.kind;
        let tile = FIXED_SUBUNITS_PER_TILE;
        let spot = (0..=SET_DOWN_RINGS)
            .flat_map(|r| {
                (-r..=r).flat_map(move |dy| {
                    (-r..=r)
                        .filter(move |dx| dx.abs().max(dy.abs()) == r)
                        .map(move |dx| WorldPosition::new(at.x + dx * tile, at.y + dy * tile))
                })
            })
            .find(|&p| {
                self.interaction_static_clear(kind, p)
                    && !self.position_occupied(index, p, true)
                    && (p == at || self.steward_domain_walk_reachable(unit.player, kind, at, p))
            });
        let Some(spot) = spot else {
            return false;
        };
        let previous = self.units[index].state.position.tile_floor();
        let stored = &mut self.units[index];
        stored.state.previous_position = spot;
        stored.state.position = spot;
        stored.state.task = crate::UnitTask::Idle;
        let after = stored.state;
        self.track_unit_step(after.id, previous, &after);
        let bucket = ChunkCoord::from_position(spot);
        if self.units[index].bucket != bucket {
            self.move_bucket(index, bucket);
        }
        if previous != spot.tile_floor() {
            self.update_unit_vision(after.id);
        }
        true
    }
}
