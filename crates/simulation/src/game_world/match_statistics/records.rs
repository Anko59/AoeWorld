//! Credit follows the launching entity and owner, including in-flight attacks.
use super::recent::Recent;
use crate::game_world::IdMap;
use crate::{GameWorld, Projectile, UnitKind};
use aoe_core::{EntityId, PlayerId};
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, collections::BTreeMap};

type Source = (EntityId, PlayerId);

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct CombatRecord {
    pub kills: u64,
    pub razes: u64,
    pub conversions: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
struct RecordedCredit {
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
    /// Living units of this kind in the selection.
    pub count: u64,
    /// Damage dealt and taken, in quarters of a hit point.
    pub dealt_quarters: u64,
    pub taken_quarters: u64,
    /// Ticks the units have lived since they were made or loaded.
    pub alive_ticks: u64,
    /// Kills by victim kind, keyed by the kind's name.
    pub kills_by: BTreeMap<String, u64>,
}

impl SelectedCombatRecord {
    /// Accumulate the victim rows of an individual unit or an army.
    pub fn add_kills(&mut self, victim: UnitKind, count: u32) {
        *self.kills_by.entry(victim.actor_key()).or_default() += u64::from(count);
    }

    pub fn new(kind: String) -> Self {
        Self {
            kind,
            kills: 0,
            razes: 0,
            conversions: 0,
            count: 0,
            dealt_quarters: 0,
            taken_quarters: 0,
            alive_ticks: 0,
            kills_by: BTreeMap::new(),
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

/// Records and source dispositions that can still earn credit after load.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct CombatCheckpoint {
    records: Vec<(EntityId, PlayerId, RecordedCredit)>,
    retired: Vec<(EntityId, PlayerId, bool)>,
    tallies: Vec<(EntityId, super::tally::UnitTally)>,
    born: Vec<u32>,
}

impl CombatCheckpoint {
    pub(crate) fn valid_ids(&self, valid: impl Fn(EntityId) -> bool) -> bool {
        self.records.iter().all(|&(id, _, _)| valid(id))
            && self.retired.iter().all(|&(id, _, _)| valid(id))
    }
}

#[derive(Debug, Default)]
pub(crate) struct CombatRecords {
    live: aoe_map::FastMap<Source, RecordedCredit>,
    pending: aoe_map::FastMap<Source, Pending>,
    summaries: aoe_map::FastMap<PlayerId, Recent<EntityId, CombatRecord>>,
    /// Per-unit tallies (see `tally.rs`); only units that fought are present.
    pub(super) tallies: IdMap<super::tally::UnitTally>,
    /// Tick each identity was made or loaded at, indexed by entity id.
    pub(crate) born: Vec<u32>,
}

impl CombatRecords {
    pub(crate) fn launch(&mut self, source: Source) {
        self.pending.entry(source).or_default().attacks += 1;
    }

    pub(crate) fn finish_attack(&mut self, source: Source, now: u64) {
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

    pub(crate) fn checkpoint<'a>(
        &self,
        projectiles: impl Iterator<Item = &'a Projectile>,
    ) -> CombatCheckpoint {
        let mut retired: Vec<_> = projectiles
            .filter_map(|shot| {
                let source = (shot.attacker, shot.player);
                let died = self.pending.get(&source)?.retired?;
                Some((source.0, source.1, died))
            })
            .collect();
        retired.sort_unstable();
        retired.dedup();
        let active: aoe_map::FastSet<_> =
            retired.iter().map(|&(id, owner, _)| (id, owner)).collect();
        let mut records: Vec<_> = self
            .live
            .iter()
            .filter(|(source, _)| {
                self.pending.get(source).is_none_or(|p| p.retired.is_none())
                    || active.contains(source)
            })
            .map(|(&(id, owner), record)| (id, owner, record.clone()))
            .collect();
        records.sort_unstable_by_key(|(id, owner, _)| (*id, *owner));
        let tallies = self
            .tallies
            .iter()
            .map(|(&id, tally)| (id, tally.clone()))
            .collect();
        CombatCheckpoint {
            records,
            retired,
            tallies,
            born: self.born.clone(),
        }
    }

    pub(crate) fn restore(&mut self, checkpoint: &CombatCheckpoint, projectiles: &[Projectile]) {
        self.live = checkpoint
            .records
            .iter()
            .map(|(id, owner, record)| ((*id, *owner), record.clone()))
            .collect();
        self.tallies = checkpoint.tallies.iter().cloned().collect();
        self.born.clone_from(&checkpoint.born);
        for shot in projectiles {
            self.launch((shot.attacker, shot.player));
        }
        for &(id, owner, died) in &checkpoint.retired {
            if let Some(pending) = self.pending.get_mut(&(id, owner)) {
                pending.retired = Some(died);
            }
        }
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

    /// A viewer reads the record of its own entities, and of an enemy unit or
    /// building only while the viewer can see it right now.
    fn record_visible(&self, viewer: PlayerId, id: EntityId, owner: PlayerId) -> bool {
        owner == viewer
            || self.unit_visible_to(viewer, id)
            || self.building_entity_visible_to(viewer, id)
    }

    /// Whether the viewer may read the record of this entity at all.
    pub fn entity_record_visible(&self, viewer: PlayerId, id: EntityId) -> bool {
        self.unit(id)
            .is_some_and(|u| self.record_visible(viewer, id, u.player))
            || self
                .building(id)
                .is_some_and(|b| self.record_visible(viewer, id, b.player))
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
            let (row, owner) = if let Some(unit) = self
                .unit(id)
                .filter(|u| u.hp > 0 && self.record_visible(viewer, id, u.player))
            {
                let row = kinds
                    .entry(unit.kind as u16)
                    .or_insert_with(|| SelectedCombatRecord::new(unit.kind.actor_key()));
                row.count += 1;
                row.alive_ticks += self.unit_alive_ticks(id);
                (row, unit.player)
            } else if let Some(building) = self.building(id).filter(|b| {
                b.hp > 0
                    && (b.player != viewer || self.building_attack(b.player, b.kind).is_some())
                    && self.record_visible(viewer, id, b.player)
            }) {
                let row = kinds
                    .entry(UnitKind::COUNT as u16 + building.kind as u16)
                    .or_insert_with(|| SelectedCombatRecord::new(building.kind.actor_key()));
                (row, building.player)
            } else {
                continue;
            };
            if let Some(record) = self.combat.records.live.get(&(id, owner)) {
                row.kills += record.observed.kills;
                row.razes += record.observed.razes;
                row.conversions += record.observed.conversions;
            }
            if let Some(tally) = self.combat.records.tallies.get(&id) {
                row.dealt_quarters += tally.dealt;
                row.taken_quarters += tally.taken;
                for (&kind, &kills) in &tally.kills {
                    row.add_kills(kind, kills);
                }
            }
        }
        let mut rows: Vec<_> = kinds.into_values().collect();
        rows.sort_unstable_by(|a, b| a.kind.cmp(&b.kind));
        rows
    }

    pub fn pending_combat_deaths(&self, viewer: PlayerId, selection: &[EntityId]) -> Vec<EntityId> {
        selection
            .iter()
            .copied()
            .filter(|&id| {
                self.combat
                    .records
                    .pending
                    .get(&(id, viewer))
                    .is_some_and(|p| p.retired == Some(true))
            })
            .collect()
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

impl CombatRecords {
    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{hash, vector};
        hash(&self.live)
            + hash(&self.pending)
            + hash(&self.summaries)
            + self.tallies.storage_bytes()
            + vector(&self.born)
    }
}
