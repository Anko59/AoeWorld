//! The buildings begun during a run, by kind: a building counts once, as soon as its foundation
//! stands. One that is gone again before the next sample is not seen.
use aoe_simulation::BuildingKind;
use std::collections::BTreeMap;

pub(in crate::game_score) struct Begun {
    /// The highest building id seen: ids only grow, so an id above it is a new building.
    highest: u32,
    kinds: BTreeMap<BuildingKind, u64>,
}

impl Begun {
    /// Counts from here on: the buildings that stand already are not new.
    pub fn after(standing: impl Iterator<Item = u32>) -> Self {
        Self {
            highest: standing.max().unwrap_or(0),
            // Every kind has a number from the start, so none is missing from a report.
            kinds: BuildingKind::ALL
                .into_iter()
                .map(|kind| (kind, 0))
                .collect(),
        }
    }

    /// Track every id, including other realms' buildings. A captured town
    /// center must not count as a new foundation for its next owner.
    pub fn see(&mut self, buildings: impl Iterator<Item = (u32, Option<BuildingKind>)>) {
        let before = self.highest;
        for (id, kind) in buildings.filter(|&(id, _)| id > before) {
            self.highest = self.highest.max(id);
            if let Some(kind) = kind {
                *self.kinds.entry(kind).or_default() += 1;
            }
        }
    }

    pub fn total(&self) -> u64 {
        self.kinds.values().sum()
    }

    /// The names under which a window reports the kinds, like the engine's own counters.
    pub fn counters(&self) -> impl Iterator<Item = (String, u64)> + '_ {
        self.kinds.iter().map(|(kind, &count)| {
            let kind = kind.to_string().to_lowercase();
            (format!("buildings_begun_{kind}"), count)
        })
    }
}
