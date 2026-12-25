use super::*;
use crate::Stockpile;
use aoe_core::BridgeSpan;
use std::collections::BinaryHeap;

#[derive(Debug)]
pub(super) enum FoundationProgress {
    Watching { done: u64, since: u64 },
    Disconnected,
}

impl GameWorld {
    /// No builder can get to the site, so it takes no place in the works.
    fn without_way(&self, d: &Domain, site: EntityId) -> bool {
        self.construction_parked(site)
            || matches!(
                d.progress.get(&site),
                Some(FoundationProgress::Disconnected)
            )
    }

    /// A builder found a way to a site given up as cut off.
    pub(in crate::game_world) fn vassal_site_has_way(&mut self, vassal: EntityId, site: EntityId) {
        let Some(tile) = self.economy.buildings.get(&site).map(|b| b.footprint.min) else {
            return;
        };
        if let Some(d) = self.economy.vassals.domains.get_mut(&vassal)
            && matches!(
                d.progress.get(&site),
                Some(FoundationProgress::Disconnected)
            )
        {
            d.progress.remove(&site);
            d.refused.remove(&tile);
        }
    }

    /// Is this planned gate still to be finished, and can it be? A standing
    /// gate under an upgrade serves until the work starts.
    fn gate_due(&self, d: &Domain, site: &plan::Site) -> bool {
        let gate = |id: Option<EntityId>| {
            id.and_then(|id| self.economy.buildings.get(&id))
                .filter(|b| b.player == d.player && b.kind.is_gate())
        };
        let standing = self.building_at(site.tile);
        if gate(standing).is_some_and(|b| b.is_complete()) || d.refused.contains_key(&site.tile) {
            return false;
        }
        match gate(self.planned_at(d.player, site.tile)).or_else(|| gate(standing)) {
            Some(founded) => !self.without_way(d, founded.id),
            None => standing.is_none() || self.replaces_own(d.player, site),
        }
    }

    /// Own pieces stand on the site's first tile and `site` replaces them.
    fn replaces_own(&self, player: PlayerId, site: &plan::Site) -> bool {
        self.replaces_at(player, site.kind, roads::footprint_of(site), site.tile)
    }

    /// Idle domain soldiers crowding a foundation's edge kept its builders
    /// from reaching it (a tower by the castle stalled at zero work behind
    /// twenty militia): they walk to the muster point beside the castle.
    fn clear_vassal_soldiers(&mut self, id: EntityId, footprint: TileRect) {
        let Some(d) = self.economy.vassals.domains.get(&id) else {
            return;
        };
        let muster = TileCoord::new(d.center.x, d.center.y + 4);
        let near = TileRect::new(
            TileCoord::new(footprint.min.x - 2, footprint.min.y - 2),
            TileCoord::new(footprint.max.x + 2, footprint.max.y + 2),
        );
        if near.contains(muster) {
            return;
        }
        let crowd: Vec<_> = d
            .soldiers
            .iter()
            .copied()
            .filter(|s| {
                self.unit(*s).is_some_and(|u| {
                    u.task == UnitTask::Idle && !u.moving && near.contains(u.position.tile_floor())
                })
            })
            .collect();
        for s in crowd {
            if let Ok(to) = WorldPosition::from_tile_center(muster) {
                self.record_vassal_decision();
                let _ = self.issue_move(s, to);
            }
        }
    }

    pub(super) fn vassal_can_spend(
        &self,
        player: PlayerId,
        reserve: Stockpile,
        cost: Stockpile,
        n: u32,
    ) -> bool {
        self.player_economy(player).is_some_and(|p| {
            let available = p.stockpile;
            let covers = |stock: u32, keep: u32, price: u32| {
                u64::from(stock) >= u64::from(keep) + u64::from(price) * u64::from(n)
            };
            covers(available.food, reserve.food, cost.food)
                && covers(available.wood, reserve.wood, cost.wood)
                && covers(available.gold, reserve.gold, cost.gold)
                && covers(available.stone, reserve.stone, cost.stone)
        })
    }

    pub(super) fn vassal_develop(
        &mut self,
        id: EntityId,
        march_goals: Option<&BTreeSet<TileCoord>>,
    ) {
        let Some(d) = self.economy.vassals.domains.get_mut(&id) else {
            return;
        };
        d.refused.retain(|_, until| *until > self.tick.0);
        let (enabled, player, center) = (d.status.settings.speed > 0, d.player, d.center);
        if enabled {
            self.choose_works_repair(id, player, center);
        }
        let sites = self.vassal_plan(id);
        let d = &self.economy.vassals.domains[&id];
        let mut work = self.vassal_workload(d, &sites);
        work.repairs = self
            .active_works_repairs(id)
            .filter_map(|site| self.building(site).map(|b| (site, super::work::job(&b))))
            .collect();
        let waiting_work = work.open.is_empty() && work.repairs.is_empty();
        let developed = work.deficits.is_empty()
            && waiting_work
            && d.pending.is_none()
            && !self.works_paused(d);
        let has_soldiers = !d.soldiers.is_empty();
        work.deficits
            .sort_unstable_by_key(|(index, site)| (site.after_bridge(), site.tier, *index));
        let Some(d) = self.economy.vassals.domains.get_mut(&id) else {
            return;
        };
        d.status.developed = developed;
        d.status.next = work.deficits.first().map(|(_, site)| site.kind);
        d.status.wait = if !enabled {
            VassalWait::Paused
        } else if developed {
            VassalWait::Developed
        } else if waiting_work {
            VassalWait::Blocked
        } else {
            VassalWait::Building
        };
        if enabled && !developed {
            if has_soldiers {
                for &(building, _) in &work.open {
                    if let Some(footprint) = self.building(building).map(|b| b.footprint) {
                        self.clear_vassal_soldiers(id, footprint);
                    }
                }
            }
            self.observe_vassal_progress(id, &work);
            self.vassal_build(id, &sites, &work, march_goals);
        }
        self.publish_vassal_work(id, work);
    }

    /// Drops a running road survey and asks for one that reads the world
    /// as it is now.
    fn resurvey_vassal_roads(&mut self, id: EntityId) {
        let tick = self.tick.0;
        let Some(d) = self.economy.vassals.domains.get_mut(&id) else {
            return;
        };
        d.network_dirty = true;
        d.request_replan(tick);
        d.pending = None;
        self.economy.vassals.planning.remove(&id);
    }

    /// Starts a new road survey at once.
    #[cfg(test)]
    pub(crate) fn start_vassal_survey(&mut self, id: EntityId) {
        self.resurvey_vassal_roads(id);
        self.vassal_plan(id);
    }

    fn observe_vassal_progress(&mut self, id: EntityId, work: &super::work::Workload) {
        let tick = self.tick.0;
        let timeout = u64::from(self.config.tick_hz) * 60;
        let buildings = &self.economy.buildings;
        let Some(domain) = self.economy.vassals.domains.get_mut(&id) else {
            return;
        };
        domain.progress.retain(|site, _| {
            buildings
                .get(site)
                .is_some_and(|b| b.hp > 0 && !b.is_complete())
        });
        let scan = domain.reach_scan;
        let in_sweep =
            |site: EntityId| scan.is_some_and(|(last, end)| last < site && u64::from(site.0) < end);
        let probe_key = |site| (!in_sweep(site), site);
        let mut probe = None;
        for &(site, job) in &work.open {
            if matches!(
                domain.progress.get(&site),
                Some(FoundationProgress::Disconnected)
            ) {
                continue;
            }
            if self.economy.builders.assigned_count(site) > 0 {
                domain.watch_foundation(&buildings[&site], tick, timeout);
            } else if !domain.refused.contains_key(&job.tile)
                && probe.is_none_or(|next| probe_key(site) < probe_key(next))
            {
                probe = Some(site);
            }
        }
        // Bound the proof to one unstaffed site per visit. Building IDs give a
        // stable order across replans. New IDs wait for the next sweep, so
        // continuous construction cannot postpone the wrap to older sites.
        let Some(site) = probe else {
            return;
        };
        let b = &self.economy.buildings[&site];
        let unreachable = self.validate_foundation_reach(b.player, &[], b.footprint)
            == Err(EconomyError::Movement(crate::GameWorldError::Unreachable));
        let occupied = !unreachable && self.foreign_foundation_blocker(site);
        let Some(domain) = self.economy.vassals.domains.get_mut(&id) else {
            return;
        };
        let end = scan
            .filter(|_| in_sweep(site))
            .map_or(self.next_entity_id, |(_, end)| end);
        domain.reach_scan = Some((site, end));
        if unreachable {
            // Remember the proof for this paid foundation even when the
            // tile's temporary placement refusal expires.
            domain
                .progress
                .insert(site, FoundationProgress::Disconnected);
            domain.refuse_foundation(b.footprint.min, tick);
        } else if occupied || domain.progress.contains_key(&site) {
            domain.watch_foundation(b, tick, timeout);
        }
    }

    fn vassal_build(
        &mut self,
        id: EntityId,
        sites: &[plan::Site],
        work: &super::work::Workload,
        march_goals: Option<&BTreeSet<TileCoord>>,
    ) {
        let d = &self.economy.vassals.domains[&id];
        let (player, cursor, anchor) = (d.player, d.cursor, d.center);
        let settings = d.status.settings;
        let limit = settings.foundation_limit();
        let income = if settings.speed == 50 {
            [0; 4]
        } else {
            self.economy
                .office_income
                .sites
                .get(&id)
                .map_or([0; 4], |income| {
                    income.recent(self.tick.0, self.config.tick_hz)
                })
        };
        let reserve = settings.reserve(income);
        let threatened = d.hot.is_some();
        // Start near the castle while the road survey runs. Filling the entire
        // queue with distant walls first makes builders repeatedly cross the
        // domain before its local roads and production sites are available.
        let survey_pending = d.pending.is_some() && !threatened && d.paid.is_empty();
        let mut open = work
            .open
            .iter()
            .filter(|(site, _)| !self.without_way(d, *site))
            .count();
        let mut wait = d.status.wait;
        if open >= limit {
            return;
        }
        // A side's gates come before its walls, and before those of the less
        // exposed sides: walls closed round a village before its gate stands
        // shut the villagers in or out (#1063).
        let ring = settings.ring_radius();
        let on_ring = |t: TileCoord| (t.x - anchor.x).abs().max((t.y - anchor.y).abs()) == ring;
        let gate_due = sites
            .iter()
            .filter(|site| site.kind.is_gate() && on_ring(site.tile) && self.gate_due(d, site))
            .map(|site| site.tier)
            .min();
        let held = |site: &plan::Site| {
            site.kind.is_wall()
                && on_ring(site.tile)
                && gate_due.is_some_and(|tier| tier <= site.tier)
        };
        // Leave work beside crews already building a line. On completion
        // they can take the next segment without crossing the domain again.
        let extensions: BTreeSet<_> = work
            .open
            .iter()
            .filter(|(building, job)| {
                (job.kind.is_wall() || job.kind == BuildingKind::Road)
                    && self.economy.builders.assigned_count(*building) > 0
            })
            .flat_map(|(_, job)| {
                [(0, -1), (-1, 0), (1, 0), (0, 1)]
                    .map(|(dx, dy)| (job.kind, TileCoord::new(job.tile.x + dx, job.tile.y + dy)))
            })
            .collect();
        // Heapify the domain's current deficits once. Only pop as much work
        // as this pipeline can use, including successors to refused sites.
        #[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
        struct Priority {
            after_bridge: bool,
            threatened_tier: u8,
            new: bool,
            separate_run: bool,
            cost_distance: u64,
            tier: u8,
            before_cursor: bool,
            index: usize,
        }
        let mut candidates: BinaryHeap<_> = work
            .deficits
            .iter()
            .copied()
            .filter_map(|(index, site)| {
                if d.refused.contains_key(&site.tile)
                    || super::office::blocks_march(site, march_goals)
                {
                    return None;
                }
                let occupied = self.building_at_for(player, site.tile).is_some();
                let replacement = occupied && self.replaces_own(player, &site);
                // Upgrading a standing piece opens no line and is not held.
                if !replacement && held(&site) {
                    return None;
                }
                let distance = super::super::placement::distance_squared(anchor, site.tile);
                let near = distance <= (VASSAL_RADIUS as u64 / 2).pow(2);
                ((!occupied || replacement) && (!survey_pending || near || replacement)).then(
                    || {
                        std::cmp::Reverse(Priority {
                            after_bridge: site.after_bridge(),
                            threatened_tier: if threatened { site.tier } else { 0 },
                            new: !replacement,
                            separate_run: !extensions.contains(&(site.kind, site.tile)),
                            cost_distance: distance
                                + u64::from(site.kind.rules().build_seconds) * 4,
                            tier: site.tier,
                            before_cursor: index < cursor,
                            index,
                        })
                    },
                )
            })
            .collect();
        let mut placed = BTreeSet::new();
        let mut resurvey = false;
        while open < limit {
            let Some(std::cmp::Reverse(Priority { index: i, .. })) = candidates.pop() else {
                break;
            };
            let site = sites[i];
            let plan::Site {
                kind,
                tile,
                vertical,
                ..
            } = site;
            let network = matches!(kind, BuildingKind::Road | BuildingKind::Bridge);
            if placed.contains(&tile) || (network && resurvey) {
                continue;
            }
            // A neighbour may have gone up since the plan was drawn, and a
            // site without any room nearby stays in the plan.
            if self.closes_street(player, kind, super::roads::footprint_of(&site)) {
                if let Some(d) = self.economy.vassals.domains.get_mut(&id) {
                    d.refuse(tile, self.tick.0);
                }
                continue;
            }
            // A bridge can have gone up beside this one since the survey
            // looked. Survey again, so the roads join the standing one; those
            // of the old survey may lead to the crossing given up here.
            if let Some(span) = site.end.and_then(|end| BridgeSpan::new(tile, end))
                && self.bridge_crowded(player, span, sites)
            {
                if let Some(d) = self.economy.vassals.domains.get_mut(&id) {
                    d.plan
                        .retain(|s| !matches!(s.kind, BuildingKind::Road | BuildingKind::Bridge));
                }
                resurvey = true;
                self.route_metrics.bridges_reused += 1;
                self.resurvey_vassal_roads(id);
                continue;
            }
            // A wall extends along its side over the following deficits, as
            // far as the line runs straight and the paid sites in flight allow.
            let mut run = vec![tile];
            if kind.is_wall() || kind == BuildingKind::Road {
                for next in sites.iter().skip(i + 1) {
                    let (k, t) = (&next.kind, &next.tile);
                    let last = run[run.len() - 1];
                    if open + run.len() >= limit
                        || *k != kind
                        || (t.x - last.x).abs() + (t.y - last.y).abs() != 1
                        || (run.len() > 1
                            && (t.x - last.x, t.y - last.y)
                                != (last.x - run[run.len() - 2].x, last.y - run[run.len() - 2].y))
                        || (self.building_at_for(player, *t).is_some()
                            && !self.replaces_own(player, next))
                        || self.economy.vassals.domains[&id].refused.contains_key(t)
                        || (held(next) && self.building_at_for(player, *t).is_none())
                        || super::office::blocks_march(*next, march_goals)
                    {
                        break;
                    }
                    run.push(*t);
                }
            }
            if let Some(d) = self.economy.vassals.domains.get_mut(&id) {
                d.cursor = (i + run.len()) % sites.len();
            }
            let n = run.len() as u32;
            let cost = kind.rules().cost;
            if !self.vassal_can_spend(player, reserve, cost, n) {
                wait = VassalWait::Reserve;
                break;
            }
            self.record_vassal_decision();
            let result = if kind.is_wall() || kind == BuildingKind::Road {
                self.issue_build_wall(player, &[], kind, tile, run[run.len() - 1], false)
            } else if let Some(end) = site.end {
                self.issue_build_bridge(player, &[], tile, end, false)
                    .map(|id| vec![id])
            } else {
                self.issue_build_gate(player, &[], kind, tile, vertical, false)
                    .map(|id| vec![id])
            };
            match result {
                Ok(ids) => {
                    self.queue_foundations(&ids, Some(id));
                    wait = VassalWait::Building;
                    open += ids.len();
                    // Tiles of a run where no segment fits wait for the next plan.
                    let mut skipped = run.clone();
                    skipped.retain(|&t| self.planned_at(player, t).is_none());
                    if !skipped.is_empty()
                        && let Some(d) = self.economy.vassals.domains.get_mut(&id)
                    {
                        let until = self.tick.0 + 600;
                        d.refused.extend(skipped.into_iter().map(|t| (t, until)));
                        d.request_replan(self.tick.0 + plan::REFUSED_REPLAN_TICKS);
                    }
                    placed.extend(run);
                }
                Err(error) => {
                    if matches!(
                        error,
                        EconomyError::RequiresFeudalAge
                            | EconomyError::RequiresCastleAge
                            | EconomyError::RequiresImperialAge
                    ) {
                        wait = VassalWait::Age;
                    } else if let Some(d) = self.economy.vassals.domains.get_mut(&id) {
                        d.refuse(tile, self.tick.0);
                    }
                }
            }
        }
        if let Some(d) = self.economy.vassals.domains.get_mut(&id) {
            d.status.wait = wait;
        }
    }
}

impl Domain {
    /// Leaves the site alone for a while and asks for another place.
    fn refuse(&mut self, tile: TileCoord, tick: u64) {
        self.refused.insert(tile, tick + 600);
        self.request_replan(tick + plan::REFUSED_REPLAN_TICKS);
    }

    fn watch_foundation(&mut self, building: &crate::GameBuilding, tick: u64, timeout: u64) {
        let progress = self
            .progress
            .entry(building.id)
            .or_insert(FoundationProgress::Watching {
                done: building.work_done,
                since: tick,
            });
        let FoundationProgress::Watching { done, since } = progress else {
            return;
        };
        if *done != building.work_done {
            *done = building.work_done;
            *since = tick;
        }
        if tick.saturating_sub(*since) >= timeout {
            self.refuse_foundation(building.footprint.min, tick);
        }
    }

    fn refuse_foundation(&mut self, tile: TileCoord, tick: u64) {
        if let std::collections::btree_map::Entry::Vacant(entry) = self.refused.entry(tile) {
            entry.insert(tick + 600);
            self.request_replan(tick + plan::REFUSED_REPLAN_TICKS);
        }
    }
}
