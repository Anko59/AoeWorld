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
        // Whoever looked for work twice in vain comes before a new villager.
        if !s.home.realm_office
            && self
                .economy
                .steward_homes
                .get(&s.steward)
                .is_some_and(|home| self.steward_looks_in_vain(home, 2))
        {
            self.route_metrics.steward_places_kept += 1;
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
            for _ in b.production_queue.len()..TOWN_CENTER_QUEUE {
                if places >= s.home.cap() {
                    break;
                }
                let Some(p) = self.player_economy(s.player) else {
                    return wait;
                };
                if p.stockpile.food < VILLAGE_RULES.villager_food_cost {
                    return StewardWait::Food;
                }
                if p.population_used as usize + s.global_queued >= p.population_cap as usize {
                    self.route_metrics.population_stalls += 1;
                    return StewardWait::Population;
                }
                if !budget.support_available() {
                    return wait;
                }
                if *wanted.get_or_insert_with(|| self.steward_place_wanted(s.player, s.steward)) {
                    self.route_metrics.steward_places_kept += 1;
                    return StewardWait::Paused;
                }
                budget.order(work);
                if self
                    .issue_train(s.player, b.id, UnitKind::Villager)
                    .is_err()
                {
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
    pub(super) fn steward_reseeds(
        &mut self,
        s: &Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) {
        if !s.units.iter().any(|u| {
            self.steward_controller(u.id).is_some()
                && self
                    .economy
                    .gatherers
                    .get(&u.id)
                    .is_some_and(|t| t.farm.is_some())
        }) {
            return;
        }
        for b in &s.buildings {
            if b.kind != BuildingKind::Mill || !b.is_complete() || b.farm_reseeds >= 2 {
                continue;
            }
            if self
                .player_economy(s.player)
                .is_none_or(|p| p.stockpile.wood < BuildingKind::Farm.rules().cost.wood)
            {
                break;
            }
            if !budget.support_available() {
                break;
            }
            budget.order(work);
            let _ = self.issue_farm_reseed(s.player, b.id, true);
        }
    }
    pub(super) fn steward_refresh_wood(
        &mut self,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) {
        if !budget.support_available() {
            return;
        }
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
            if !s.buildings.iter().any(|b| {
                b.kind.accepts(aoe_map::ResourceKind::Wood)
                    && crate::game_world::economy::dropoff::ring_distance(b.footprint, tile)
                        <= super::super::construction::CAMP_DISTANCE_SQUARED
            }) && self.steward_build_near(
                worker,
                BuildingKind::LumberCamp,
                tile,
                s,
                budget,
                work,
            ) {
                break;
            }
        }
    }
}
