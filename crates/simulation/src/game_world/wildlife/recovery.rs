//! A birth is due only while an original herd has both a vacancy and a survivor.
//! A mixed patch is one herd: a birth brings back the species that was lost.
use super::{AnimalKind, GameAnimal, cell_of};
use crate::GameWorld;
use crate::game_world::snapshot::HerdRecord;
use crate::game_world::{IdList, IdMap};
use aoe_core::{EntityId, TileCoord, WorldPosition};
use std::collections::BTreeSet;

/// A birth takes time in proportion to its food, so a patch regrows the same
/// food per hour whichever species its region or its losses call for.
fn birth_seconds(kind: AnimalKind) -> Option<u64> {
    let (seconds, meat) = match kind.role() {
        aoe_core::AnimalRole::Herdable => (300, 100),
        aoe_core::AnimalRole::Prey => (240, 140),
        aoe_core::AnimalRole::Quarry => (360, 340),
        aoe_core::AnimalRole::Predator => return None,
    };
    let food = u64::from(kind.rules().food);
    (food > 0).then(|| seconds * food / meat)
}

#[derive(Debug, Default)]
pub(super) struct HerdRecovery {
    /// Dirty marker for map-only checkpoints, separate from gameplay state.
    pub(super) revision: u64,
    herds: IdMap<Herd>,
    pub(super) membership: IdMap<EntityId>,
    due: BTreeSet<(u64, EntityId)>,
}

#[derive(Debug)]
struct Herd {
    /// The species the herd started with, sorted. Its length is the capacity.
    roster: Vec<AnimalKind>,
    members: IdList,
    due: Option<u64>,
}

impl HerdRecovery {
    pub(super) fn has_pending_births(&self) -> bool {
        !self.due.is_empty()
    }

    fn insert(&mut self, id: EntityId, herd: Herd) {
        self.membership
            .extend(herd.members.iter().map(|&member| (member, id)));
        if let Some(due) = herd.due {
            self.due.insert((due, id));
        }
        self.herds.insert(id, herd);
    }

    fn schedule(&mut self, id: EntityId, due: u64) {
        if let Some(herd) = self.herds.get_mut(&id)
            && herd.due.is_none()
        {
            herd.due = Some(due);
            self.due.insert((due, id));
        }
    }

    fn reschedule(&mut self, id: EntityId, to: u64) {
        if let Some(herd) = self.herds.get_mut(&id)
            && let Some(due) = herd.due.replace(to)
        {
            self.due.remove(&(due, id));
            self.due.insert((to, id));
        }
    }

    pub(super) fn update_hash(&self, hash: &mut blake3::Hasher) {
        if !self.herds.is_empty() {
            hash.update(b"herd recovery\0");
            hash.update(&(self.herds.len() as u64).to_le_bytes());
            for (&id, herd) in &self.herds {
                hash.update(&id.0.to_le_bytes());
                hash.update(&(herd.roster.len() as u16).to_le_bytes());
                for &kind in &herd.roster {
                    hash.update(&[kind as u8]);
                }
                hash.update(&herd.due.unwrap_or(u64::MAX).to_le_bytes());
                hash.update(&(herd.members.len() as u16).to_le_bytes());
                for member in &herd.members {
                    hash.update(&member.0.to_le_bytes());
                }
            }
        }
    }
}

impl GameWorld {
    /// Grazers that give no meat stay out: one that outlives every hunt
    /// must not keep bringing the game back.
    pub(crate) fn register_herd(&mut self, members: &[EntityId]) {
        let (members, mut roster): (Vec<_>, Vec<_>) = members
            .iter()
            .filter_map(|&id| self.animal(id).map(|animal| (id, animal.kind)))
            .filter(|&(_, kind)| kind.rules().food != 0)
            .unzip();
        if roster.len() < 2 || roster.iter().any(|&kind| birth_seconds(kind).is_none()) {
            return;
        }
        roster.sort_unstable();
        let members = IdList::from_iter(members);
        let Some(&id) = members.first() else {
            return;
        };
        self.wildlife.recovery.insert(
            id,
            Herd {
                roster,
                members,
                due: None,
            },
        );
        self.wildlife.recovery.revision += 1;
    }

    /// The first species of the roster that no living member stands for.
    fn missing_kind(&self, id: EntityId) -> Option<AnimalKind> {
        let herd = self.wildlife.recovery.herds.get(&id)?;
        let mut missing = herd.roster.clone();
        for &member in &herd.members {
            if let Some(animal) = self.animal(member)
                && let Some(at) = missing.iter().position(|&kind| kind == animal.kind)
            {
                missing.remove(at);
            }
        }
        missing.first().copied()
    }

    /// The pending birth is always of the first missing species. A loss that
    /// changes which one that is keeps the time already waited, so each birth
    /// still takes its own food's time.
    pub(super) fn herd_lost_member(&mut self, member: EntityId) {
        // Asked before the member leaves, so it still counts as present.
        let awaited = self
            .wildlife
            .recovery
            .membership
            .get(&member)
            .and_then(|&id| self.missing_kind(id))
            .and_then(birth_seconds);
        let recovery = &mut self.wildlife.recovery;
        let Some(id) = recovery.membership.remove(&member) else {
            return;
        };
        let Some(herd) = recovery.herds.get_mut(&id) else {
            return;
        };
        herd.members.remove(&member);
        if herd.members.is_empty() {
            if let Some(due) = herd.due {
                recovery.due.remove(&(due, id));
            }
            recovery.herds.remove(&id);
        } else if let Some(seconds) = self.missing_kind(id).and_then(birth_seconds) {
            let due = self.wildlife.recovery.herds[&id].due;
            let hz = u64::from(self.config.tick_hz);
            match (due, awaited) {
                (Some(due), Some(awaited)) => {
                    let to = due
                        .saturating_add(seconds * hz)
                        .saturating_sub(awaited * hz);
                    self.wildlife.recovery.reschedule(id, to.max(self.tick.0));
                }
                _ => self
                    .wildlife
                    .recovery
                    .schedule(id, self.tick.0.saturating_add(seconds * hz)),
            }
        }
    }

    pub(crate) fn advance_herd_recovery(&mut self) {
        while let Some(&(due, id)) = self
            .wildlife
            .recovery
            .due
            .first()
            .filter(|(due, _)| *due <= self.tick.0)
        {
            let recovery = &mut self.wildlife.recovery;
            recovery.due.remove(&(due, id));
            recovery.revision += 1;
            let Some(herd) = recovery.herds.get_mut(&id) else {
                continue;
            };
            herd.due = None;
            let Some(kind) = self.missing_kind(id) else {
                continue;
            };
            let Some(seconds) = birth_seconds(kind) else {
                continue;
            };
            let site = self.wildlife.recovery.herds[&id]
                .members
                .iter()
                .filter_map(|&member| self.animal(member))
                .find_map(|parent| self.birth_site(parent));
            if let Some((at, parent)) = site
                && let Ok(born) = self.spawn_herd_recruit(kind, at)
                && let Some(animal) = self.wildlife.animals.get_mut(&born)
            {
                animal.home = parent.home;
                animal.state.owner = parent.state.owner;
                if let Some(owner) = parent.state.owner {
                    self.update_observer(
                        born,
                        Some((owner, at.tile_floor(), kind.rules().los_tiles)),
                    );
                }
                let recovery = &mut self.wildlife.recovery;
                if let Some(herd) = recovery.herds.get_mut(&id) {
                    herd.members.insert(born);
                    recovery.membership.insert(born, id);
                }
            }
            if let Some(next) = self.missing_kind(id) {
                let delay = birth_seconds(next).unwrap_or(seconds) * u64::from(self.config.tick_hz);
                self.wildlife
                    .recovery
                    .schedule(id, self.tick.0.saturating_add(delay));
            }
        }
    }

    fn birth_site(&self, parent: &GameAnimal) -> Option<(WorldPosition, super::StoredAnimal)> {
        let tile = parent.position.tile_floor();
        for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
            let next = TileCoord::new(tile.x + dx, tile.y + dy);
            if self.animal_edge_open(tile, next)
                && self.recovery_site_free(next)
                && let Ok(at) = WorldPosition::from_tile_center(next)
            {
                return Some((at, self.wildlife.animals[&parent.id]));
            }
        }
        None
    }

    pub(crate) fn living_animal_at(&self, tile: TileCoord) -> bool {
        self.wildlife.cells.get(&cell_of(tile)).is_some_and(|ids| {
            ids.iter()
                .filter_map(|&id| self.animal(id))
                .any(|a| a.hp > 0 && a.position.tile_floor() == tile)
        })
    }

    pub(crate) fn herd_records(&self) -> Vec<HerdRecord> {
        self.wildlife
            .recovery
            .herds
            .iter()
            .map(|(&id, herd)| {
                let kind = herd.roster[0];
                HerdRecord {
                    id,
                    kind,
                    capacity: herd.roster.len() as u16,
                    members: herd.members.iter().copied().collect(),
                    due: herd.due,
                    others: herd.roster.iter().copied().filter(|&k| k != kind).collect(),
                }
            })
            .collect()
    }

    pub(crate) fn restore_herds(&mut self, records: &[HerdRecord]) -> bool {
        self.wildlife.recovery = HerdRecovery::default();
        for record in records {
            // All species of one patch share a role, so one delay serves it.
            let Some(seconds) = birth_seconds(record.kind) else {
                return false;
            };
            let recovery = &self.wildlife.recovery;
            let capacity = usize::from(record.capacity);
            let Some(own @ 1..) = capacity.checked_sub(record.others.len()) else {
                return false;
            };
            let mut roster = vec![record.kind; own];
            roster.extend_from_slice(&record.others);
            roster.sort_unstable();
            let mut unclaimed = roster.clone();
            if capacity < 2
                || record
                    .others
                    .iter()
                    .any(|&kind| birth_seconds(kind).is_none())
                || record.members.is_empty()
                || record.members.len() > capacity
                || (record.members.len() < capacity) != record.due.is_some()
                || recovery.herds.contains_key(&record.id)
                || record.members.windows(2).any(|ids| ids[0] >= ids[1])
                || record.members.iter().any(|id| {
                    *id < record.id
                        || recovery.membership.contains_key(id)
                        || self.animal(*id).is_some_and(|a| {
                            let claim = unclaimed.iter().position(|&kind| kind == a.kind);
                            a.hp == 0 || claim.map(|at| unclaimed.remove(at)).is_none()
                        })
                })
            {
                return false;
            }
            // An animal that could not be placed while restoring the map does
            // not seed recovery. Surviving herd mates can fill its place.
            let members = record
                .members
                .iter()
                .copied()
                .filter(|&id| self.animal(id).is_some())
                .collect::<IdList>();
            if members.is_empty() {
                continue;
            }
            let due = (members.len() < capacity).then(|| {
                record.due.unwrap_or_else(|| {
                    self.tick
                        .0
                        .saturating_add(seconds * u64::from(self.config.tick_hz))
                })
            });
            self.wildlife.recovery.insert(
                record.id,
                Herd {
                    roster,
                    members,
                    due,
                },
            );
        }
        true
    }
}

impl HerdRecovery {
    pub(super) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::set;
        self.herds.storage_bytes()
            + self
                .herds
                .values()
                .map(|herd| herd.members.storage_bytes() + herd.roster.capacity())
                .sum::<usize>()
            + self.membership.storage_bytes()
            + set(&self.due)
    }
}
