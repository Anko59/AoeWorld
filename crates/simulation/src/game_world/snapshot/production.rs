use super::{BuildingRecord, WorldSnapshot};
use crate::{ConstructionState, ProductionKind, VILLAGE_RULES, trainable_units};
use std::collections::BTreeSet;

impl WorldSnapshot {
    pub(super) fn production_is_valid(&self) -> bool {
        let mut technologies = BTreeSet::new();
        self.buildings.iter().all(|building| {
            valid_queue(building)
                && building.production_queue.iter().all(|entry| {
                    entry
                        .kind
                        .technology()
                        .is_none_or(|tech| technologies.insert((building.player, tech as u8)))
                })
        }) && self
            .building_memory
            .iter()
            .flat_map(|memory| &memory.buildings)
            .all(valid_queue)
    }
}

fn valid_queue(building: &BuildingRecord) -> bool {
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
            ProductionKind::Unit(kind) => trainable_units(building.kind).contains(&kind),
            ProductionKind::Technology(tech) => {
                let unique = technologies & tech.bit() == 0;
                technologies |= tech.bit();
                unique && tech.rules().building == building.kind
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
