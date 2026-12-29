//! Order villagers and replacement fields, and renew wood supplies.
use super::*;

impl GameWorld {
    pub(super) fn steward_train(
        &mut self,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> StewardWait {
        if !s.home.settings.training {
            return StewardWait::Paused;
        }
        if !s.complete {
            return StewardWait::Census;
        }
        // An AI realm's office has no limit: nothing to count.
        let mut places = if s.home.realm_office {
            0
        } else {
            self.steward_places(s.steward)
        };
        let mut wanted = None;
        if s.villagers + s.queued < s.home.cap() && places >= s.home.cap() {
            self.route_metrics.steward_places_kept += 1;
        }
        // Whoever looks for work in vain comes before a new villager.
        let pace = self
            .economy
            .steward_homes
            .get(&s.steward)
            .map_or(TOWN_CENTER_QUEUE, |home| self.steward_training_pace(home));
        if pace == 0 {
            return StewardWait::Paused;
        }
        let mut wait = StewardWait::NoTownCenter;
        for b in &s.buildings {
            if places >= s.home.cap() {
                return StewardWait::Full;
            }
            if b.kind != BuildingKind::TownCenter
                || !b.is_complete()
                || !s.home.covers(b.footprint, 1)
                || b.rally_point.is_some_and(|r| !s.home.owns(r.position))
            {
                continue;
            }
            wait = StewardWait::Growing;
            // Keep the Town Center busy: a villager in training and the next
            // one waiting, as far as food, housing and the cap allow.
            for _ in b.production_queue.len()..pace {
                if places >= s.home.cap() {
                    break;
                }
                let Some(p) = self.player_economy(s.player) else {
                    return wait;
                };
                if let Some(training) = self.player_unit_training(s.player, UnitKind::Villager)
                    && self
                        .check_manager_funds(s.player, training.cost.into())
                        .is_err()
                {
                    return StewardWait::Food;
                }
                if p.population_used as usize + s.global_queued >= p.population_cap as usize {
                    self.route_metrics.population_stalls += 1;
                    return StewardWait::Population;
                }
                if !budget.support_wanted() {
                    return wait;
                }
                if !s.home.realm_office
                    && *wanted.get_or_insert_with(|| self.steward_place_wanted(s.player, s.steward))
                {
                    self.route_metrics.steward_places_kept += 1;
                    return StewardWait::Paused;
                }
                let queued = self.issue_train(s.player, b.id, UnitKind::Villager);
                if !budget.order(work, Errand::Other, queued.is_ok()) {
                    break;
                }
                places += 1;
                s.queued += 1;
                s.global_queued += 1;
            }
        }
        if places >= s.home.cap() {
            return StewardWait::Full;
        }
        wait
    }
    /// Prepays a reseed for every field here in its last minute and for no
    /// other: wood waiting at the Mills builds no camp. A field without one is
    /// lost with its last load and its farmer looks for other work, which is
    /// wanted while the store holds far more food than wood. However busy the
    /// visit, it pays: the next one may come after the field's last load.
    pub(super) fn steward_reseeds(
        &mut self,
        s: &Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) {
        let ending = self.steward_ending_fields(s);
        if ending == 0 {
            return;
        }
        let mills: Vec<_> = s
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::Mill && b.is_complete())
            .collect();
        let prepaid: usize = mills.iter().map(|b| usize::from(b.farm_reseeds)).sum();
        let missing = ending.saturating_sub(prepaid);
        if missing == 0 || mills.is_empty() {
            return;
        }
        if self.steward_store_full_of_food(s.player, s.home.settings.weights) {
            self.route_metrics.fields_left += missing as u64;
            return;
        }
        for mill in mills.iter().cycle().take(missing) {
            let paid = self.issue_farm_reseed(s.player, mill.id, true);
            if !budget.order(work, Errand::Other, paid.is_ok()) {
                break;
            }
            self.route_metrics.fields_prepaid += 1;
        }
    }

    /// Fields of this domain's farmers that can give their last food within a minute.
    fn steward_ending_fields(&self, s: &Snapshot) -> usize {
        self.economy.steward_homes[&s.steward]
            .workers
            .iter()
            .filter_map(|worker| self.economy.gatherers.get(worker)?.farm)
            .filter(|&farm| self.farm_ends_within(farm, 60))
            .count()
    }

    pub(super) fn steward_refresh_wood(
        &mut self,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) {
        let targets: Vec<_> = s
            .units
            .iter()
            .filter_map(|u| {
                let task = self.economy.gatherers.get(&u.id)?;
                (self.steward_controller(u.id) == Some(s.steward)
                    && task.kind == aoe_map::ResourceKind::Wood
                    && u.carried.is_none())
                .then_some((u.id, task.tile))
            })
            .collect();
        for (worker, tile) in targets {
            if s.buildings.iter().any(|b| {
                b.kind.accepts(aoe_map::ResourceKind::Wood)
                    && crate::game_world::economy::dropoff::ring_distance(b.footprint, tile)
                        <= super::super::construction::CAMP_DISTANCE_SQUARED
            }) {
                continue;
            }
            // The next cutters without a camp may stand elsewhere.
            if !budget.support_wanted() {
                break;
            }
            self.steward_build_near(worker, BuildingKind::LumberCamp, tile, s, budget, work);
        }
    }
}
