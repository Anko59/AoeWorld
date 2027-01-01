use super::{BuildingRecord, GameWorld, WorldSnapshot};
use crate::game_world::parallel::par_map_each;
use crate::{BuildingKind, ConstructionState, ProductionKind, VILLAGE_RULES};
use aoe_core::REFERENCE_HZ;
use std::collections::BTreeMap;

impl GameWorld {
    pub(super) fn snapshot_buildings(&self) -> Vec<BuildingRecord> {
        let buildings: Vec<_> = self.economy.buildings.values().collect();
        par_map_each(&buildings, |&building| {
            let economy = &self.economy;
            let building = economy
                .queues
                .project(economy.construction.project(building));
            let mut record = BuildingRecord::from(building.as_ref());
            record.captain_recruit = economy.captains.recruits.get(&building.id).copied();
            record
        })
    }
}

impl WorldSnapshot {
    pub(super) fn farm_progress_is_valid(&self) -> bool {
        let mut farms = self
            .buildings
            .iter()
            .filter(|building| building.kind == BuildingKind::Farm);
        self.farm_progress.len() == farms.clone().count()
            && farms.all(|farm| {
                self.farm_progress
                    .get(&farm.id)
                    .zip(farm.food_remaining)
                    .is_some_and(|(progress, remaining)| {
                        progress.valid_at(self.tick, REFERENCE_HZ, remaining)
                    })
            })
    }

    pub(super) fn production_is_valid(&self) -> bool {
        if self.civilisations.iter().any(|(owner, rules)| {
            self.players
                .iter()
                .any(|p| p.player == *owner && rules.conflicting_choices(p.researched))
        }) {
            return false;
        }
        let mut technologies = BTreeMap::new();
        self.buildings.iter().all(|building| {
            self.valid_queue(building)
                && building.production_queue.iter().all(|entry| {
                    entry.kind.technology().is_none_or(|tech| {
                        let owner = building.player;
                        let queued = technologies.entry(owner).or_insert(0_u128);
                        let completed = self
                            .players
                            .iter()
                            .find(|p| p.player == owner)
                            .map_or(0, |p| p.researched);
                        let conflicts = self
                            .civilisations
                            .iter()
                            .find(|(p, _)| *p == owner)
                            .map_or(0, |(_, rules)| rules.excludes(tech));
                        let valid =
                            *queued & tech.bit() == 0 && (*queued | completed) & conflicts == 0;
                        *queued |= tech.bit();
                        valid
                    })
                })
        }) && self
            .building_memory
            .iter()
            .flat_map(|memory| &memory.buildings)
            .all(|building| self.valid_queue(building))
    }

    fn valid_queue(&self, building: &BuildingRecord) -> bool {
        let profile = self
            .civilisations
            .iter()
            .find_map(|(player, rules)| (*player == building.player).then_some(rules));
        let queue = &building.production_queue;
        if queue.is_empty() {
            return true;
        }
        if building.state != ConstructionState::Complete
            || queue.len() > VILLAGE_RULES.production_queue_limit
        {
            return false;
        }
        let mut previous = 0;
        let mut technologies = 0;
        queue.iter().enumerate().all(|(index, entry)| {
            let valid_kind = match entry.kind {
                ProductionKind::Upgraded { origin, current } => {
                    let rules =
                        profile.unwrap_or_else(|| crate::civilisation::CivilisationRules::public());
                    let researched = self
                        .players
                        .iter()
                        .find(|row| row.player == building.player)
                        .map_or(0, |row| row.researched);
                    rules.has_fork(origin)
                        && rules.active_rank_path(origin, current, researched)
                        && crate::civilisation::Catalogue(profile)
                            .unit(current)
                            .and_then(|row| row.site(building.kind))
                            .is_some()
                }
                ProductionKind::Unit(kind) => crate::civilisation::Catalogue(profile)
                    .unit(kind)
                    .and_then(|row| row.site(building.kind))
                    .is_some(),
                ProductionKind::Technology(tech) => {
                    let unique = technologies & tech.bit() == 0;
                    technologies |= tech.bit();
                    unique
                        && crate::civilisation::Catalogue(profile)
                            .technology(tech)
                            .is_some_and(|row| row.building == building.kind)
                }
            };
            let ordered = entry.id > previous && entry.id <= building.last_production_id;
            previous = entry.id;
            valid_kind
                && ordered
                && entry.total_ticks > 0
                && entry.progress_ticks <= entry.total_ticks
                && (index == 0 || entry.progress_ticks == 0)
        })
    }
}
