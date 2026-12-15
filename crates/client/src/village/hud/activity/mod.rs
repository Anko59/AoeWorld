//! Kingdom-wide production summary from the client's existing owned buildings.
use aoe_core::{EntityId, PlayerId};
use aoe_protocol::{GameplayBuildingState, Tech};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Entry {
    pub research: bool,
    pub kind: u8,
    pub count: u32,
    pub progress: u16,
    pub building: EntityId,
    active: bool,
}

/// Fixed type-indexed storage, independent of the number of buildings. Queued
/// units count, but only a queue's head advances its type's progress bar.
/// Show the furthest advanced producer; ties choose the lowest entity id.
pub(crate) fn summarize(buildings: &[GameplayBuildingState], owner: PlayerId) -> Vec<Entry> {
    // Every unit code, imported civilisation units included, then every technology.
    const UNIT_SLOTS: usize = u8::MAX as usize + 1;
    let mut groups: [Option<Entry>; UNIT_SLOTS + Tech::ALL.len()] =
        [None; UNIT_SLOTS + Tech::ALL.len()];
    let mut add =
        |research: bool, kind: u8, progress: u64, total: u64, building: EntityId, active: bool| {
            let slot = usize::from(kind) + if research { UNIT_SLOTS } else { 0 };
            let progress =
                (u128::from(progress.min(total)) * 1000 / u128::from(total.max(1))) as u16;
            let entry = groups[slot].get_or_insert(Entry {
                research,
                kind,
                count: 0,
                progress,
                building,
                active,
            });
            entry.count += 1;
            if (active, progress) > (entry.active, entry.progress)
                || (active, progress) == (entry.active, entry.progress) && building < entry.building
            {
                entry.progress = progress;
                entry.building = building;
                entry.active = active;
            }
        };
    for b in buildings.iter().filter(|b| {
        b.player == owner && b.hp > 0 && b.construction == aoe_protocol::ConstructionState::Complete
    }) {
        for (i, entry) in b.production_queue.iter().enumerate() {
            let (research, kind) = match entry.kind {
                aoe_protocol::ProductionKind::Unit(unit) => (false, unit as u8),
                aoe_protocol::ProductionKind::Technology(tech) => (true, tech as u8),
            };
            add(
                research,
                kind,
                if i == 0 { entry.progress_ticks } else { 0 },
                entry.total_ticks,
                b.id,
                i == 0,
            );
        }
    }
    groups.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests;
