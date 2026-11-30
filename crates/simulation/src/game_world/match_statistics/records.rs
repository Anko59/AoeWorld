//! Credit follows the launching entity and owner, including in-flight attacks.
use super::recent::Recent;
use crate::{GameWorld, building_combat};
use aoe_core::{EntityId, PlayerId};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap},
};

type Source = (EntityId, PlayerId);

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct CombatRecord {
    pub kills: u64,
    pub razes: u64,
    pub conversions: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct RecordedCredit {
    exact: CombatRecord,
    observed: CombatRecord,
}

impl CombatRecord {
    fn record(&mut self, credit: Credit) {
        match credit {
            Credit::Kill => self.kills += 1,
            Credit::Raze => self.razes += 1,
            Credit::Conversion => self.conversions += 1,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct SelectedCombatRecord {
    pub kind: String,
    pub kills: u64,
    pub razes: u64,
    pub conversions: u64,
}

impl SelectedCombatRecord {
    fn new(kind: impl std::fmt::Debug) -> Self {
        Self {
            kind: format!("{kind:?}"),
            kills: 0,
            razes: 0,
            conversions: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Credit {
    Kill,
    Raze,
    Conversion,
}

#[derive(Debug, Default)]
struct Pending {
    attacks: usize,
    retired: Option<bool>,
}

#[derive(Debug, Default)]
pub(crate) struct CombatRecords {
    live: HashMap<Source, RecordedCredit>,
    pending: HashMap<Source, Pending>,
    summaries: HashMap<PlayerId, Recent<EntityId, CombatRecord>>,
}

impl CombatRecords {
    pub(crate) fn launch(&mut self, source: Source) {
        self.pending.entry(source).or_default().attacks += 1;
    }

    pub(crate) fn landed(&mut self, source: Source, now: u64) {
        let Some(pending) = self.pending.get_mut(&source) else {
            return;
        };
        pending.attacks -= 1;
        if pending.attacks == 0 {
            let retired = pending.retired;
            self.pending.remove(&source);
            if let Some(died) = retired {
                self.retire(source, died, now);
            }
        }
    }

    pub(crate) fn retire(&mut self, source: Source, died: bool, now: u64) {
        if let Some(pending) = self.pending.get_mut(&source) {
            pending.retired = Some(died || pending.retired == Some(true));
        } else if let Some(record) = self.live.remove(&source)
            && died
            && record.observed != CombatRecord::default()
        {
            self.summaries
                .entry(source.1)
                .or_default()
                .touch(source.0, now, || record.observed);
        }
    }

    pub(crate) fn checkpoint(&self) -> Vec<(EntityId, PlayerId, RecordedCredit)> {
        let mut rows: Vec<_> = self
            .live
            .iter()
            .filter(|(source, _)| self.pending.get(source).is_none_or(|p| p.retired.is_none()))
            .map(|(&(id, owner), record)| (id, owner, record.clone()))
            .collect();
        rows.sort_unstable_by_key(|(id, owner, _)| (*id, *owner));
        rows
    }

    pub(crate) fn restore(&mut self, records: &[(EntityId, PlayerId, RecordedCredit)]) {
        self.live = records
            .iter()
            .map(|(id, owner, record)| ((*id, *owner), record.clone()))
            .collect();
    }
}

impl GameWorld {
    /// Only observed outcomes enter the owner's report. The pending index
    /// vouches for departed sources and for units currently inside a shelter.
    pub(crate) fn credit_combat_record(&mut self, source: Source, credit: Credit, observed: bool) {
        if !self.combat.records.pending.contains_key(&source)
            && self
                .unit(source.0)
                .is_none_or(|u| u.player != source.1 || u.hp == 0)
            && self
                .building(source.0)
                .is_none_or(|b| b.player != source.1 || b.hp == 0)
        {
            return;
        }
        let row = self.combat.records.live.entry(source).or_default();
        row.exact.record(credit);
        if observed {
            row.observed.record(credit);
        }
    }

    pub fn selected_combat_records(
        &self,
        viewer: PlayerId,
        selection: &[EntityId],
    ) -> Vec<SelectedCombatRecord> {
        let ids = if selection.is_sorted_by(|left, right| left < right) {
            Cow::Borrowed(selection)
        } else {
            let mut ids = selection.to_vec();
            ids.sort_unstable();
            ids.dedup();
            Cow::Owned(ids)
        };
        let mut kinds = BTreeMap::<u16, SelectedCombatRecord>::new();
        for &id in ids.iter() {
            let row = if let Some(unit) = self.unit(id).filter(|u| u.player == viewer && u.hp > 0) {
                kinds
                    .entry(unit.kind as u16)
                    .or_insert_with(|| SelectedCombatRecord::new(unit.kind))
            } else if let Some(building) = self.building(id).filter(|b| {
                b.player == viewer && b.hp > 0 && building_combat(b.kind).attack.is_some()
            }) {
                kinds
                    .entry(256 + building.kind as u16)
                    .or_insert_with(|| SelectedCombatRecord::new(building.kind))
            } else {
                continue;
            };
            if let Some(record) = self.combat.records.live.get(&(id, viewer)) {
                row.kills += record.observed.kills;
                row.razes += record.observed.razes;
                row.conversions += record.observed.conversions;
            }
        }
        let mut rows: Vec<_> = kinds.into_values().collect();
        rows.sort_unstable_by(|a, b| a.kind.cmp(&b.kind));
        rows
    }

    pub fn death_combat_records(
        &self,
        viewer: PlayerId,
        selection: &[EntityId],
    ) -> Vec<(EntityId, CombatRecord)> {
        let now = self.statistics_tick();
        let Some(summaries) = self.combat.records.summaries.get(&viewer) else {
            return Vec::new();
        };
        selection
            .iter()
            .filter_map(|&id| summaries.get(id, now).map(|(row, _)| (id, row.clone())))
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn exact_combat_kills(&self, source: Source) -> u64 {
        self.combat
            .records
            .live
            .get(&source)
            .map_or(0, |row| row.exact.kills)
    }

    #[cfg(test)]
    pub(crate) fn has_live_combat_record(&self, id: EntityId, owner: PlayerId) -> bool {
        self.combat.records.live.contains_key(&(id, owner))
    }
}
