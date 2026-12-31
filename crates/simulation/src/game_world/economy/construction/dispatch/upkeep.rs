//! Stewards repair what is damaged in their domains, with their own
//! villagers. The pass reads only the damaged buildings, listed by the blow
//! that hit them (`works.rs`), and the Stewards around each one. A Vassal's
//! works take up damaged buildings in their own pass; what they have taken up
//! stays open to a Steward's villagers.
use super::*;

/// Villagers on one repair.
const REPAIR_CREW: usize = 3;
/// A Steward lends at most one villager in this many to repairs.
const WORKERS_PER_REPAIRER: usize = 4;
/// Seconds between two tries at a site nobody found a way to.
const CUT_OFF_SECONDS: u64 = 30;

impl GameWorld {
    /// The villagers on the repair of `site` that an office put there.
    fn repair_crew(&self, site: EntityId) -> Vec<EntityId> {
        let builders = &self.economy.builders;
        let crew = builders.members.get(&site).into_iter().flatten();
        crew.copied()
            .filter(|id| builders.get(id).is_some_and(|task| task.works_repair))
            .collect()
    }

    /// Each realm once a second, on its own tick.
    pub(super) fn steward_repairs(&mut self, changed: &mut Vec<EntityId>) {
        let repairs = &self.economy.dispatch.repairs;
        if repairs.pending.is_empty() && repairs.queued.is_empty() {
            return;
        }
        let mut realms = BTreeMap::<PlayerId, Vec<(u8, EntityId)>>::new();
        let stewarded = &self.economy.stewards.homes;
        for (&(player, _), sites) in &self.economy.dispatch.repairs.pending {
            if stewarded.contains_key(&player) && self.safety_turn(player) {
                realms.entry(player).or_default().extend(sites);
            }
        }
        for &(rank, site) in &self.economy.dispatch.repairs.queued {
            if let Some(b) = self.economy.buildings.get(&site)
                && stewarded.contains_key(&b.player)
                && self.safety_turn(b.player)
            {
                realms.entry(b.player).or_default().push((rank, site));
            }
        }
        let automatic = std::mem::replace(&mut self.economy.stewards.automatic, true);
        for (player, mut sites) in realms {
            // Seats first, then defences, then the rest.
            sites.sort_unstable();
            // One hit again while a works repairs it is listed twice.
            sites.dedup();
            // Each repair counts against every Steward over it, whoever lent
            // its villagers: overlapping Stewards send fewer, never more.
            let mut lent = BTreeMap::<EntityId, usize>::new();
            for &(_, site) in &sites {
                let crew = self.repair_crew(site).len();
                if crew > 0
                    && let Some(footprint) = self.building(site).map(|b| b.footprint)
                {
                    for steward in self.stewards_over(player, footprint) {
                        *lent.entry(steward).or_default() += crew;
                    }
                }
            }
            // Each Steward's free villagers are read once a pass, however
            // many of its buildings are damaged.
            let mut free = BTreeMap::new();
            for (_, site) in sites {
                self.repair_site(player, site, &mut lent, &mut free, changed);
            }
        }
        self.economy.stewards.automatic = automatic;
    }

    fn repair_site(
        &mut self,
        player: PlayerId,
        site: EntityId,
        lent: &mut BTreeMap<EntityId, usize>,
        hands_of: &mut BTreeMap<EntityId, Vec<(Tier, EntityId)>>,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(b) = self
            .building(site)
            .filter(|b| b.player == player && b.is_complete() && b.hp > 0 && b.hp < b.max_hp)
        else {
            return;
        };
        let (kind, footprint) = (b.kind, b.footprint);
        let price = self.building_cost(player, kind).amounts();
        let funds = self
            .player_economy(player)
            .map_or([0; 4], |p| p.manager_funds());
        // Works the owner ordered himself may spend what managers may not.
        let personal = self
            .office(crate::OfficeId::master_builder(site))
            .is_some_and(|o| o.personal_works(o.works_order(self.tick.0)));
        if !personal && (0..4).any(|i| price[i] > 0 && funds[i] == 0) {
            // No Steward's villager stands idle at a repair the realm will not pay for.
            // A Vassal's works would hire a stopped one again at once: their
            // crews are theirs to run.
            if self.economy.dispatch.sites.contains_key(&site) {
                return;
            }
            let crew = self.repair_crew(site);
            for worker in crew {
                let lent_from = self.economy.dispatch.lent.get(&worker).copied();
                if self.issue_stop(player, worker).is_ok() {
                    if let Some((_, job)) = lent_from {
                        self.return_to_job(player, worker, job);
                    }
                    changed.push(worker);
                }
            }
            return;
        }
        let assigned = self.economy.builders.assigned_count(site);
        let mut wanted = REPAIR_CREW.saturating_sub(assigned);
        let second = self.tick.0 / u64::from(self.config.tick_hz).max(1);
        if wanted == 0
            || self.office_danger_at(player, footprint.min)
            || self.construction_parked(site)
                && !(second + u64::from(site.0)).is_multiple_of(CUT_OFF_SECONDS)
        {
            return;
        }
        let mut stewards = self.stewards_over(player, footprint);
        stewards.retain(|id| !self.economy.steward_homes[id].workers.is_empty());
        // One farmer at most leaves its field for a site.
        let mut farmers = self
            .economy
            .builders
            .members
            .get(&site)
            .into_iter()
            .flatten()
            .filter(|&id| {
                matches!(
                    self.economy.dispatch.lent.get(id),
                    Some((_, WorkTarget::Farm(_)))
                )
            })
            .count();
        let mut charged = 0;
        // Some Steward's free villagers were asked and none had a way.
        let mut stuck = false;
        for &steward in &stewards {
            let home = &self.economy.steward_homes[&steward];
            let allowed = (home.workers.len() / WORKERS_PER_REPAIRER).max(1);
            let free = allowed.saturating_sub(lent.get(&steward).copied().unwrap_or(0));
            let take = wanted.min(free);
            if take == 0 {
                continue;
            }
            let ready = hands_of.entry(steward).or_insert_with(|| {
                home.workers
                    .iter()
                    .filter_map(|&id| self.repair_hand(player, steward, id))
                    .collect()
            });
            ready.retain(|(_, id)| !self.economy.builders.contains_key(id));
            if ready.is_empty() {
                continue;
            }
            let hands: Vec<_> = ready
                .iter()
                .filter_map(|&(tier, id)| {
                    let tile = self.unit(id)?.position.tile_floor();
                    Some((tier, foundations::footprint_gap(tile, footprint), id))
                })
                .collect();
            // Those without a job first, farmers last.
            let mut sent = 0;
            // A few free villagers cannot speak for the domain: no mark yet.
            let ways = self.builders_with_a_way(site, hands, take + 2, false);
            stuck |= ways.is_empty();
            for (_, _, worker) in ways {
                if sent == take {
                    break;
                }
                let field = self.economy.gatherers.get(&worker).and_then(|g| g.farm);
                if field.is_some() && farmers > 0 {
                    continue;
                }
                if self.issue_construct(player, &[worker], site).is_err() {
                    continue;
                }
                if let Some(task) = self.economy.builders.get_mut(&worker) {
                    task.works_repair = true;
                }
                if let Some(farm) = field {
                    let job = (aoe_map::ResourceKind::Food, WorkTarget::Farm(farm));
                    self.economy.dispatch.lent.insert(worker, job);
                    farmers += 1;
                }
                sent += 1;
                changed.push(worker);
            }
            wanted -= sent;
            charged += sent;
        }
        // Cut off only when nobody of the domain could walk there, busy or not.
        if stuck && charged == 0 && assigned == 0 {
            let everyone = stewards
                .iter()
                .flat_map(|id| &self.economy.steward_homes[id].workers)
                .filter(|&&id| self.unit(id).is_some_and(|u| u.kind == UnitKind::Villager))
                .map(|&id| (Tier::Idle, 0, id))
                .collect();
            self.builders_with_a_way(site, everyone, 1, true);
        }
        for steward in stewards {
            *lent.entry(steward).or_default() += charged;
        }
    }

    /// A villager of `steward` free to repair, with what it would leave.
    fn repair_hand(
        &self,
        player: PlayerId,
        steward: EntityId,
        id: EntityId,
    ) -> Option<(Tier, EntityId)> {
        let unit = self
            .unit(id)
            .filter(|u| u.hp > 0 && u.player == player && u.kind == UnitKind::Villager)?;
        let tile = unit.position.tile_floor();
        // An office order leaves a loaded villager to deliver first: offering
        // one would use up a try that a free one further off needs.
        if unit.carried.is_some()
            || unit.attack_target.is_some()
            || self.economy.builders.contains_key(&id)
            || self.economy.stewards.transfers.contains_key(&id)
            || self.economy.garrison_orders.contains_key(&id)
            || self.office_danger_at(player, tile)
            || self.steward_controller(id) != Some(steward)
        {
            return None;
        }
        let tier = match self.economy.gatherers.get(&id) {
            None => Tier::Idle,
            Some(task) if task.farm.is_none() => Tier::Managed,
            Some(_) => Tier::Manual,
        };
        Some((tier, id))
    }
}
