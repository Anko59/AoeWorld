use super::*;

pub(in crate::game_world::economy::steward) struct PreparedView {
    id: EntityId,
    player: PlayerId,
    complete_units: bool,
}

pub(in crate::game_world::economy::steward) struct ReadView {
    snapshot: Snapshot,
    after: Option<(sites::Cell, EntityId)>,
    swept: bool,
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
            workers: IdList::new(),
            unemployed: Default::default(),
            worker_after: self.worker_after,
            members: IdList::new(),
            census_done: self.census_done,
            scan_chunk: self.scan_chunk,
            scan_offset: self.scan_offset,
            building_scan: BuildingScan::default(),
            site_after: self.site_after,
            farm_after: self.farm_after,
            farms_full: self.farms_full,
            gaps_after: self.gaps_after,
            repair_after: self.repair_after,
            rebalance_after: self.rebalance_after,
            visit_by: self.visit_by,
            council_at: self.council_at,
            labour: self.labour,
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
            realm_office: self.realm_office,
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
        #[cfg(test)]
        self.assert_steward_sites(player);
        let live = &self.economy.steward_homes[&id];
        let home = live.view();
        let mut scan = std::borrow::Cow::Borrowed(&live.building_scan);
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
        // The member list already visits ids in order.
        debug_assert!(units.is_sorted_by_key(|u| u.id));
        debug_assert!(boats.is_sorted_by_key(|u| u.id));
        let covers = |kind: BuildingKind, footprint: aoe_core::TileRect| {
            if coastal(kind) {
                home.covers_shore(footprint, 0)
            } else {
                home.covers(footprint, 0)
            }
        };
        drop(span);
        let span = self.steward_span("steward_building_sweep");
        // Every building this visit tested, with the answer: the copy below
        // does not ask the walking zone again for a building the sweep asked.
        let mut tested = Vec::new();
        if !scan.swept {
            let scan = scan.to_mut();
            // The cells under the domain's box, row-major from the cursor: a
            // covered footprint has its corner in the box (`covers`).
            let r = STEWARD_RULES.radius_tiles;
            let center = home.center.tile_floor();
            let (y0, x0) = sites::cell(aoe_core::TileCoord::new(center.x - r, center.y - r));
            let (y1, x1) = sites::cell(aoe_core::TileCoord::new(center.x + r, center.y + r));
            let cursor = scan
                .after
                .filter(|&((y, x), _)| (y0..=y1).contains(&y) && (x0..=x1).contains(&x));
            let index = &self.economy.stewards.sites;
            let (from_y, from_x) = cursor.map_or((y0, x0), |(cell, _)| cell);
            let mut candidates = (from_y..=y1)
                .flat_map(|y| index.row(player, y, if y == from_y { from_x } else { x0 }, x1))
                .flat_map(|(cell, sites)| {
                    let start = cursor
                        .filter(|(previous, _)| *previous == cell)
                        .map_or(0, |(_, id)| sites.partition_point(|s| s.id <= id));
                    sites[start..].iter().map(move |s| (cell, s))
                })
                .peekable();
            while building_visits < STEWARD_RULES.building_visits_per_domain
                && let Some((cell, site)) = candidates.next()
            {
                building_visits += 1;
                scan.after = Some((cell, site.id));
                let covered = covers(site.kind, site.footprint);
                tested.push((site.id, covered));
                if covered && scan.known.insert(site.id) {
                    added.push(site.id);
                }
            }
            if candidates.peek().is_none() {
                scan.after = None;
                scan.swept = true;
            }
        }
        tested.sort_unstable_by_key(|&(id, _)| id);
        // Read current state, not stale queue/garrison copies from prior slices.
        // Read ownership, place, garrison and queue lengths from the
        // stored building. Progress within a queue is irrelevant here.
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
        let mut buildings = Vec::with_capacity(scan.known.len());
        let mut garrisoned = 0;
        let mut queued = 0;
        for id in &scan.known {
            let Some(b) = stored.get(id).filter(|b| {
                b.player == player
                    && ((same_zone && !coastal(b.kind))
                        || tested
                            .binary_search_by_key(id, |&(id, _)| id)
                            .map_or_else(|_| covers(b.kind, b.footprint), |at| tested[at].1))
            }) else {
                dropped.push(*id);
                continue;
            };
            garrisoned += b
                .garrison
                .iter()
                .filter(|g| g.unit.kind == UnitKind::Villager && g.unit.hp > 0)
                .count();
            if steward_reads(b.kind) {
                let local = LocalBuilding::from(b);
                #[cfg(test)]
                assert_eq!(
                    Some(local),
                    self.building(*id).as_deref().map(LocalBuilding::from)
                );
                queued += b
                    .queued_units()
                    .filter(|&k| k == UnitKind::Villager)
                    .count();
                buildings.push(local);
            }
        }
        drop(span);
        let complete_buildings = scan.swept;
        let villagers = units.len() + garrisoned;
        debug_assert!(buildings.is_sorted_by_key(|b| b.id));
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
            prospects: Default::default(),
            attendance: None,
            helpers: None,
            starting_village: None,
            offer: None,
        };
        ReadView {
            snapshot,
            after: scan.after,
            swept: scan.swept,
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
            after,
            swept,
            added,
            dropped,
            gone,
            building_visits,
        } = view;
        let live = self.economy.steward_homes.get_mut(&snapshot.steward)?;
        // Earlier visits can have opened sites. Keep their live additions.
        if !added.is_empty() {
            live.building_scan.known.extend(added);
        }
        for id in dropped {
            live.building_scan.known.remove(&id);
        }
        live.building_scan.after = after;
        live.building_scan.swept = swept;
        live.building_scan.zone = snapshot.home.regions.clone();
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
