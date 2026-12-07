use super::*;

pub(in crate::game_world::economy::steward) struct PreparedView {
    id: EntityId,
    player: PlayerId,
    complete_units: bool,
}

pub(in crate::game_world::economy::steward) struct ReadView {
    snapshot: Snapshot,
    scan: BuildingScan,
    added: Vec<EntityId>,
    dropped: Vec<EntityId>,
    gone: Vec<EntityId>,
    building_visits: usize,
}

impl Home {
    /// A decision reads the office's local parameters. Mutable job records
    /// stay with the authoritative office and are consulted on admission.
    fn view(&self) -> Self {
        Self {
            id: self.id,
            player: self.player,
            rivals: self.rivals.clone(),
            town_center: self.town_center,
            center: self.center,
            workers: BTreeSet::new(),
            unemployed: Default::default(),
            worker_after: self.worker_after,
            members: BTreeSet::new(),
            census_done: self.census_done,
            scan_chunk: self.scan_chunk,
            scan_offset: self.scan_offset,
            building_scan: BuildingScan::default(),
            site_after: self.site_after,
            farm_after: self.farm_after,
            farms_full: self.farms_full,
            repair_after: self.repair_after,
            rebalance_after: self.rebalance_after,
            rebalance_cursor: self.rebalance_cursor,
            assigned_at: Default::default(),
            repair_sites: self.repair_sites.clone(),
            held_jobs: Default::default(),
            resources: self.resources.clone(),
            regions: self.regions.clone(),
            walking: self.walking.clone(),
            owned: self.owned.clone(),
            walk_recheck: self.walk_recheck,
            navy: self.navy.view(),
            stalls: Default::default(),
            status: self.status,
            settings: self.settings,
        }
    }
}

impl GameWorld {
    /// Finish the retained census slice before publishing the read-only view.
    pub(in crate::game_world::economy::steward) fn steward_prepare_view(
        &mut self,
        id: EntityId,
        work: &mut StewardWork,
    ) -> Option<PreparedView> {
        self.steward_ensure_regions(id);
        let live = self.economy.steward_homes.get(&id)?;
        let player = self.economy.buildings.get(&live.town_center?)?.player;
        let span = self.steward_span("steward_census");
        let complete_units =
            live.census_done || self.steward_census(id, &live.view(), player, work);
        drop(span);
        Some(PreparedView {
            id,
            player,
            complete_units,
        })
    }

    pub(in crate::game_world::economy::steward) fn steward_read_view(
        &self,
        view: &PreparedView,
    ) -> ReadView {
        let PreparedView {
            id,
            player,
            complete_units,
        } = *view;
        let live = &self.economy.steward_homes[&id];
        let home = live.view();
        let mut scan = live.building_scan.clone();
        let mut added = Vec::new();
        let mut dropped = Vec::new();
        let mut building_visits = 0;
        let span = self.steward_span("steward_members_copy");
        let mut units = Vec::with_capacity(live.members.len());
        let mut boats = Vec::new();
        let mut gone = Vec::new();
        for &member in &live.members {
            match self.unit(member) {
                // Membership follows every tile change and zone change, so
                // a member stands on this domain's ground: no lookup again.
                Some(u) if u.player == player && u.hp > 0 && !self.embarked(u.id) => {
                    if u.kind == UnitKind::FishingShip {
                        boats.push(u);
                    } else {
                        units.push(u);
                    }
                }
                _ => gone.push(member),
            }
        }
        units.sort_unstable_by_key(|u| u.id);
        boats.sort_unstable_by_key(|u| u.id);
        let covers = |b: &crate::GameBuilding| {
            if coastal(b.kind) {
                home.covers_shore(b.footprint, 0)
            } else {
                home.covers(b.footprint, 0)
            }
        };
        drop(span);
        let span = self.steward_span("steward_building_sweep");
        if !scan.swept {
            let cursor = scan.after;
            let first_kind = cursor.map_or(BuildingKind::TownCenter, |(kind, _)| kind);
            let mut candidates = self
                .economy
                .dropoffs
                .range((player, first_kind)..=(player, BuildingKind::FishTrap))
                // Walls, roads, towers and military buildings are never read.
                .filter(|((_, kind), _)| steward_reads(*kind))
                .flat_map(|((_, kind), ids)| {
                    let start = cursor
                        .filter(|(previous, _)| previous == kind)
                        .map_or(0, |(_, id)| {
                            ids.partition_point(|candidate| *candidate <= id)
                        });
                    ids[start..].iter().map(move |id| (*kind, *id))
                })
                .peekable();
            let batch: Vec<_> = candidates
                .by_ref()
                .take(STEWARD_RULES.building_visits_per_domain)
                .collect();
            let finished = candidates.peek().is_none();
            for (kind, id) in batch {
                building_visits += 1;
                scan.after = Some((kind, id));
                if self.economy.buildings.get(&id).is_some_and(covers) && scan.known.insert(id) {
                    added.push(id);
                }
            }
            if finished {
                scan.after = None;
                scan.swept = true;
            }
        }
        // Read current state, not stale queue/garrison copies from prior slices.
        // Ownership, place, garrison and queue lengths are read from the
        // stored building, which is brought up to the phase clock and copied.
        // Only the kinds a pass reads are known: villagers garrisoned in a
        // tower or castle do not count towards the domain's villagers.
        drop(span);
        let span = self.steward_span("steward_building_copy");
        let stored = &self.economy.buildings;
        // Docks and traps are owned by distance to the rival centres, not by the zone,
        // so they are rechecked while the zone stays put (#978).
        let same_zone = scan
            .zone
            .as_ref()
            .zip(home.regions.as_ref())
            .is_some_and(|(seen, now)| std::sync::Arc::ptr_eq(seen, now));
        // One lookup per known building: keep or drop it, count its
        // garrisoned villagers and copy it brought up to the phase clock.
        let economy = &self.economy;
        let mut buildings = Vec::with_capacity(scan.known.len());
        let mut garrisoned = 0;
        scan.known.retain(|id| {
            let Some(b) = stored
                .get(id)
                .filter(|b| b.player == player && ((same_zone && !coastal(b.kind)) || covers(b)))
            else {
                dropped.push(*id);
                return false;
            };
            garrisoned += b
                .garrison
                .iter()
                .filter(|g| g.unit.kind == UnitKind::Villager && g.unit.hp > 0)
                .count();
            if steward_reads(b.kind) {
                let projected = economy.construction.project(b);
                buildings.push(economy.queues.project(projected).into_owned());
            }
            true
        });
        scan.zone = home.regions.clone();
        drop(span);
        let complete_buildings = scan.swept;
        let queued = buildings
            .iter()
            .flat_map(|b| b.queued_units())
            .filter(|&kind| kind == UnitKind::Villager)
            .count();
        let villagers = units.len() + garrisoned;
        buildings.sort_unstable_by_key(|b| b.id);
        let snapshot = Snapshot {
            steward: id,
            home,
            player,
            units,
            boats,
            buildings,
            complete: complete_units && complete_buildings,
            villagers,
            queued,
            global_queued: 0,
            avoid: None,
            farm_first: false,
            offers: Default::default(),
            attendance: None,
            helpers: None,
            starting_village: None,
            offer: None,
        };
        ReadView {
            snapshot,
            scan,
            added,
            dropped,
            gone,
            building_visits,
        }
    }

    pub(in crate::game_world::economy::steward) fn steward_apply_view(
        &mut self,
        view: ReadView,
        work: &mut StewardWork,
    ) -> Option<Snapshot> {
        let ReadView {
            snapshot,
            scan,
            added,
            dropped,
            gone,
            building_visits,
        } = view;
        let live = self.economy.steward_homes.get_mut(&snapshot.steward)?;
        // Earlier visits can have opened sites. Keep their live additions.
        live.building_scan.known.extend(added);
        for id in dropped {
            live.building_scan.known.remove(&id);
        }
        live.building_scan.after = scan.after;
        live.building_scan.swept = scan.swept;
        live.building_scan.zone = scan.zone;
        work.building_visits += building_visits;
        for id in gone {
            if self
                .unit(id)
                .is_none_or(|u| u.hp == 0 || u.player != snapshot.player || self.embarked(id))
            {
                self.steward_set_member(id, None, None);
            }
        }
        Some(snapshot)
    }
}
