//! Kingdom-wide production summary from the client's existing owned buildings.
use aoe_core::{EntityId, PlayerId};
use aoe_protocol::GameplayBuildingState;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Entry {
    pub research: bool,
    pub kind: u16,
    pub count: u32,
    pub progress: u16,
    pub building: EntityId,
    active: bool,
}

/// Fixed type-indexed storage, independent of the number of buildings. Queued
/// units count, but only a queue's head advances its type's progress bar.
/// Show the furthest advanced producer; ties choose the lowest entity id.
pub(crate) fn summarize<'a>(
    buildings: impl IntoIterator<Item = &'a GameplayBuildingState>,
    owner: PlayerId,
) -> Vec<Entry> {
    let mut groups: Vec<Entry> = Vec::new();
    let mut add =
        |research: bool, kind: u16, progress: u64, total: u64, building: EntityId, active: bool| {
            let progress =
                (u128::from(progress.min(total)) * 1000 / u128::from(total.max(1))) as u16;
            let index = groups
                .binary_search_by_key(&(research, kind), |e| (e.research, e.kind))
                .unwrap_or_else(|at| {
                    groups.insert(
                        at,
                        Entry {
                            research,
                            kind,
                            count: 0,
                            progress,
                            building,
                            active,
                        },
                    );
                    at
                });
            let entry = &mut groups[index];
            entry.count += 1;
            if (active, progress) > (entry.active, entry.progress)
                || (active, progress) == (entry.active, entry.progress) && building < entry.building
            {
                entry.progress = progress;
                entry.building = building;
                entry.active = active;
            }
        };
    for b in buildings.into_iter().filter(|b| {
        b.player == owner && b.hp > 0 && b.construction == aoe_protocol::ConstructionState::Complete
    }) {
        for (i, entry) in b.production_queue.iter().enumerate() {
            let (research, kind) = match entry.kind {
                aoe_protocol::ProductionKind::Unit(unit) => (false, unit as u16),
                aoe_protocol::ProductionKind::Technology(tech) => (true, tech as u16),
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
    groups
}

#[cfg(test)]
mod tests;
