use super::{BuildingRecord, GameWorld, WorldSnapshot};
use crate::game_world::parallel::par_map_each;
use crate::{BuildingKind, ConstructionState, ProductionEntry, ProductionKind, VILLAGE_RULES};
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

    /// The first queue a game could not have left behind: its building, entry and broken rule.
    pub(super) fn production_fault(&self) -> Option<String> {
        let mut technologies = BTreeMap::new();
        let standing = self.buildings.iter().find_map(|building| {
            self.queue_fault(building).or_else(|| {
                let queued = technologies.entry(building.player).or_insert(0_u128);
                building.production_queue.iter().find_map(|entry| {
                    let tech = entry.kind.technology()?;
                    let twice = *queued & tech.bit() != 0;
                    *queued |= tech.bit();
                    twice.then(|| fault(building, Some(entry), "the realm researches it twice"))
                })
            })
        });
        standing.or_else(|| {
            self.building_memory
                .iter()
                .flat_map(|memory| &memory.buildings)
                .find_map(|building| self.queue_fault(building))
                .map(|fault| format!("remembered {fault}"))
        })
    }

    fn queue_fault(&self, building: &BuildingRecord) -> Option<String> {
        let profile = self
            .civilisations
            .iter()
            .find_map(|(player, rules)| (*player == building.player).then_some(rules));
        let queue = &building.production_queue;
        if queue.is_empty() {
            return None;
        }
        if building.state != ConstructionState::Complete {
            return Some(fault(building, None, "the building is not complete"));
        }
        if queue.len() > VILLAGE_RULES.production_queue_limit {
            return Some(fault(building, None, "the queue is too long"));
        }
        let catalogue = crate::civilisation::Catalogue(profile);
        let mut previous = 0;
        queue.iter().enumerate().find_map(|(index, entry)| {
            let made_here = match entry.kind {
                ProductionKind::Unit(kind) => catalogue
                    .unit(kind)
                    .and_then(|row| row.site(building.kind))
                    .is_some(),
                ProductionKind::Technology(tech) => catalogue
                    .technology(tech)
                    .is_some_and(|row| row.building == building.kind),
            };
            let ordered = entry.id > previous && entry.id <= building.last_production_id;
            previous = entry.id;
            let rule = if !made_here {
                "this building does not offer it"
            } else if !ordered {
                "its number is out of order"
            } else if entry.total_ticks == 0 {
                "it takes no time"
            } else if entry.progress_ticks > entry.total_ticks {
                "it is past its end"
            } else if index > 0 && entry.progress_ticks > 0 {
                "it began before its turn"
            } else {
                return None;
            };
            Some(fault(building, Some(entry), rule))
        })
    }
}

fn fault(building: &BuildingRecord, entry: Option<&ProductionEntry>, rule: &str) -> String {
    let (kind, id, player) = (building.kind, building.id.0, building.player.0);
    let entry = entry.map_or_else(String::new, |entry| {
        let (done, total) = (entry.progress_ticks, entry.total_ticks);
        format!(", entry {} {:?} at {done} of {total}", entry.id, entry.kind)
    });
    format!("{kind:?} {id} of player {player}{entry}: {rule}")
}
