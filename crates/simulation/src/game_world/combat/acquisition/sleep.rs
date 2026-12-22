//! Fighters with nothing to fight leave the acquisition rotation (#978 4.1,
//! slice 2e). A sleeper proved its look holds no unit or building of another
//! player; only one of those entering its chunks can end that proof, so a
//! crossing or a spawn wakes the sleepers of other players only, and those
//! look on the next acquisition pass, before the rotation goes on. A fighter
//! that cannot act (no-attack stance, scouting, embarked) waits parked for the
//! order or stance change that wakes it. After a restore nobody sleeps: every
//! fighter takes its turn once and those with nothing near sleep again.
//! A marching fighter sleeps on a wider proof (`roam`).
use super::super::targeting::TargetArea;
use crate::game_world::{IdMap, IdTree};
use crate::{GameUnit, GameWorld};
use aoe_core::{ChunkCoord, EntityId, PlayerId, TileRect};
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Debug)]
struct Sleep {
    /// The chunks of an exact proof; a roaming one is filed by its home.
    chunks: Vec<ChunkCoord>,
    player: PlayerId,
    roaming: Option<super::roam::Roam>,
    #[cfg(test)]
    source: GameUnit,
}

#[derive(Debug, Default)]
pub(crate) struct Quiet {
    jobs: IdMap<Sleep>,
    /// The exact sleepers of each chunk, ordered by owner so that an arrival
    /// of the only owner there reads two entries.
    chunks: BTreeMap<ChunkCoord, BTreeSet<(PlayerId, EntityId)>>,
    parked: IdTree,
    pub(super) roaming: super::roam::Roaming,
    /// Seekers neither asleep nor parked: the acquisition rotation.
    pub(super) awake: super::awake::Awake,
    /// Last report and volunteer for each player's unwatched outpost.
    pub(super) lookouts: std::collections::HashMap<(PlayerId, i32, i32), (u64, EntityId)>,
    /// Whose arrivals have woken the sleepers of which chunk since the last
    /// acquisition pass.
    pub(super) alarmed: HashSet<(ChunkCoord, PlayerId)>,
}

fn chunks(bounds: TileRect) -> impl Iterator<Item = ChunkCoord> {
    let size = aoe_core::SPATIAL_CHUNK_TILES;
    let first = ChunkCoord {
        x: bounds.min.x.div_euclid(size),
        y: bounds.min.y.div_euclid(size),
    };
    let last = ChunkCoord {
        x: (bounds.max.x - 1).div_euclid(size),
        y: (bounds.max.y - 1).div_euclid(size),
    };
    (first.y..=last.y).flat_map(move |y| (first.x..=last.x).map(move |x| ChunkCoord { x, y }))
}

impl Quiet {
    pub(crate) fn leave_patrol(&mut self, id: EntityId) {
        self.awake.delegated.remove(id);
    }

    pub(crate) fn reset_patrols(&mut self) {
        self.awake.delegated.clear();
    }

    /// Asleep or parked: out of the rotation.
    #[cfg(test)]
    pub(crate) fn resting(&self, id: EntityId) -> bool {
        self.jobs.contains_key(&id) || self.parked.contains(&id)
    }

    /// A seeker joins the rotation, unless it is resting already.
    pub(crate) fn join(&mut self, id: EntityId) {
        if !self.jobs.contains_key(&id) && !self.parked.contains(&id) {
            self.awake.insert(id);
        }
    }

    /// A seeker that died, left the map or stopped seeking leaves for good.
    pub(crate) fn leave(&mut self, id: EntityId) {
        self.wake_now(id);
        self.awake.remove(&id);
    }

    /// An event about the seeker itself (an order, a change of motion, a
    /// target, a blow). A roaming sleeper is checked at the next pass
    /// instead (`GameWorld::verify_roaming`): most such events leave it
    /// marching where it was.
    #[inline]
    pub(crate) fn wake(&mut self, id: EntityId) {
        // Active or no seeker: most of the units that step every tick.
        if !self.awake.stirred.contains(id) {
            return;
        }
        if let Some(roam) = self.roam_of(id) {
            self.roaming.verify.push((id, roam));
            return;
        }
        self.wake_now(id);
    }

    /// Marchers re-homed since the last call.
    pub(crate) fn take_rehomed(&mut self) -> (u32, [u32; 3]) {
        (
            std::mem::take(&mut self.roaming.rehomed),
            std::mem::take(&mut self.roaming.woken),
        )
    }

    pub(super) fn roam_of(&self, id: EntityId) -> Option<super::roam::Roam> {
        if self.jobs.is_empty() {
            return None;
        }
        self.jobs.get(&id).and_then(|job| job.roaming)
    }

    #[inline]
    pub(crate) fn wake_now(&mut self, id: EntityId) {
        if !self.awake.stirred.contains(id) {
            return;
        }
        // Every event that wakes a seeker also ends its idle cadence: back in
        // the rotation first (as idle), then active.
        if self.roam_of(id).is_some() {
            self.roaming.woken[2] += 1;
        }
        self.rouse(id);
        self.awake.activate(id);
        // Now active or no seeker at all: neither asleep, parked nor idle.
        self.awake.stirred.remove(id);
    }

    /// A declaration of war invalidates the quiet proof even if nobody moved.
    pub(crate) fn rouse_player(&mut self, player: PlayerId) {
        let ids: Vec<_> = self
            .jobs
            .iter()
            .filter_map(|(&id, job)| (job.player == player).then_some(id))
            .collect();
        for id in ids {
            // At once, roaming or not: the proof read the old stances.
            self.wake_now(id);
        }
    }

    /// Out of sleep or parking, still idle: an arrival near it changes
    /// nothing about the seeker itself.
    #[inline]
    pub(crate) fn rouse(&mut self, id: EntityId) {
        if self.jobs.is_empty() && self.parked.is_empty() {
            return;
        }
        if self.parked.remove(&id) {
            self.awake.insert(id);
        }
        let Some(job) = self.jobs.remove(&id) else {
            return;
        };
        self.awake.insert(id);
        if let Some(roam) = job.roaming {
            // It was marching, so active, when it fell asleep.
            self.awake.activate(id);
            self.roaming.leave(id, roam, job.player);
        }
        for chunk in job.chunks {
            if let Some(ids) = self.chunks.get_mut(&chunk) {
                ids.remove(&(job.player, id));
                if ids.is_empty() {
                    self.chunks.remove(&chunk);
                }
            }
        }
    }

    /// The seeker's sight was recomputed (it stepped, or its sight changed):
    /// an exact proof ends, a roaming one only with another sight.
    #[inline]
    pub(crate) fn sighted(&mut self, id: EntityId, los: Option<u8>) {
        // A step changes sight for active movers too. A clear mark rules
        // out both a parked fighter and a sleep job, as in wake_now.
        if !self.awake.stirred.contains(id) {
            return;
        }
        if let Some(roam) = self.roam_of(id) {
            if Some(roam.los) == los {
                return;
            }
            self.roaming.woken[1] += 1;
        }
        self.rouse(id);
    }

    /// Wakes a sleeper whose proof an arrival may have ended. A sleeper
    /// stands idle, so it looks on its next idle turn, within a second, like
    /// any idle soldier: a passing army does not make every sleeper near it
    /// look on the same tick.
    pub(super) fn alarm(&mut self, id: EntityId) {
        if self.jobs.contains_key(&id) {
            if self.roam_of(id).is_some() {
                self.roaming.woken[0] += 1;
            }
            self.rouse(id);
        }
    }

    pub(crate) fn wake_chunk(&mut self, chunk: ChunkCoord) {
        let mut near = Vec::new();
        self.roaming.near(chunk, None, &mut near);
        for (_, id) in near {
            self.alarm(id);
        }
        let Some(ids) = self.chunks.get(&chunk).cloned() else {
            return;
        };
        for (_, id) in ids {
            self.alarm(id);
        }
    }

    /// A roaming sleeper's proof moves to its new home chunk.
    pub(super) fn refile_roaming(
        &mut self,
        id: EntityId,
        old: super::roam::Roam,
        new: super::roam::Roam,
    ) {
        let Some(job) = self.jobs.get_mut(&id) else {
            return;
        };
        let player = job.player;
        job.roaming = Some(new);
        self.roaming.leave(id, old, player);
        self.roaming.join(id, new, player);
        self.roaming.rehomed += 1;
    }

    /// The sleepers of every other player near `chunk`: those `arrival`
    /// may be a threat to.
    pub(crate) fn sleepers_near(
        &self,
        chunk: ChunkCoord,
        arrival: PlayerId,
    ) -> Vec<(PlayerId, EntityId)> {
        let mut near = Vec::new();
        self.roaming.near(chunk, Some(arrival), &mut near);
        if let Some(ids) = self.chunks.get(&chunk) {
            near.extend(ids.iter().filter(|e| e.0 != arrival));
        }
        near
    }

    pub(crate) fn wake_area(&mut self, area: TileRect) {
        for chunk in chunks(area) {
            self.wake_chunk(chunk);
        }
    }

    /// Wakes everyone (sleep switched off, or a rule every proof read changed).
    pub(crate) fn clear(&mut self) {
        let asleep = self
            .jobs
            .keys()
            .chain(&self.parked)
            .copied()
            .collect::<Vec<_>>();
        let roaming = self
            .jobs
            .iter()
            .filter_map(|(&id, job)| job.roaming.map(|_| id))
            .collect::<Vec<_>>();
        self.awake.extend(asleep);
        for id in roaming {
            self.awake.activate(id);
        }
        self.jobs.clear();
        self.chunks.clear();
        self.parked.clear();
        self.roaming = Default::default();
    }

    pub(super) fn park(&mut self, id: EntityId) {
        self.wake_now(id);
        self.parked.insert(id);
        self.awake.stirred.insert(id);
        self.awake.remove(&id);
    }
}

impl GameWorld {
    /// Any unit or building of another player in a touched chunk, hidden or
    /// out of range, keeps this query awake; sampled dense buckets cannot hide
    /// a threat. Read from the chunk summaries, never the units or tiles.
    pub(crate) fn quiet_region(&self, player: PlayerId, bounds: TileRect) -> bool {
        chunks(bounds).all(|chunk| {
            !self.enemies_present(&self.chunks.presence, chunk, player)
                && !self.enemies_present(&self.vision.building_chunks, chunk, player)
        })
    }

    pub(in crate::game_world::combat) fn sleep_quiet_acquisition(
        &mut self,
        u: &GameUnit,
        area: &TargetArea,
    ) {
        let bounds = area.bounds(self);
        if !self.quiet_region(u.player, bounds) {
            return;
        }
        let chunks: Vec<_> = chunks(bounds).collect();
        for chunk in &chunks {
            self.combat
                .quiet
                .chunks
                .entry(*chunk)
                .or_default()
                .insert((u.player, u.id));
        }
        self.combat.quiet.jobs.insert(
            u.id,
            Sleep {
                chunks,
                player: u.player,
                roaming: None,
                #[cfg(test)]
                source: *u,
            },
        );
        self.combat.quiet.awake.stirred.insert(u.id);
        self.combat.quiet.awake.remove(&u.id);
    }

    /// Files `u` asleep on a roaming proof (`roam::sleep_roaming_acquisition`
    /// proved it).
    pub(super) fn sleep_roaming(&mut self, u: &GameUnit, roam: super::roam::Roam) {
        self.combat.quiet.roaming.join(u.id, roam, u.player);
        self.combat.quiet.jobs.insert(
            u.id,
            Sleep {
                chunks: Vec::new(),
                player: u.player,
                roaming: Some(roam),
                #[cfg(test)]
                source: *u,
            },
        );
        self.combat.quiet.awake.stirred.insert(u.id);
        self.combat.quiet.awake.remove(&u.id);
    }

    /// A fighter that enters the world (a spawn, a trained unit) with no other
    /// player anywhere near starts asleep: its first look could only prove
    /// that again. An arrival near it wakes it as it would any sleeper.
    pub(crate) fn sleep_new_seeker(&mut self, id: EntityId) {
        let Some(u) = self.unit(id) else {
            return;
        };
        if !super::autonomous_kind(u.kind)
            || u.hp == 0
            || u.auto_scout
            || u.stance == aoe_core::CombatStance::NoAttack
            || u.moving
            || u.planning
            || !matches!(u.task, crate::UnitTask::Idle)
            || self.embarked(id)
            || !self.combat.quiet.awake.contains(&id)
        {
            return;
        }
        if let Some(area) = self.acquisition_area(&u) {
            self.sleep_quiet_acquisition(&u, &area);
        }
    }

    /// Fighters asleep or parked, out of the rotation.
    pub(in crate::game_world::combat) fn resting_seekers(&self) -> u32 {
        (self.combat.quiet.jobs.len() + self.combat.quiet.parked.len()) as u32
    }

    #[cfg(test)]
    pub(in crate::game_world::combat) fn assert_quiet_acquisition(&self) {
        let quiet = &self.combat.quiet;
        let mut all = quiet.awake.set();
        for id in quiet.jobs.keys().chain(&quiet.parked) {
            assert!(all.insert(*id), "missed wake: {id:?} asleep and awake");
        }
        for id in quiet
            .jobs
            .keys()
            .chain(&quiet.parked)
            .chain(&quiet.awake.idle_set())
        {
            assert!(
                quiet.awake.stirred.contains(*id),
                "missed wake: {id:?} unmarked"
            );
        }
        assert_eq!(
            all, self.combat.seekers,
            "missed wake: rotation and seekers"
        );
        let mut units = crate::game_world::unit_index::ChunkPresence::default();
        for stored in self.units.iter() {
            if let Some(player) = stored.living_owner() {
                units.add(stored.bucket, player);
            }
        }
        assert_eq!(
            units.normalized(),
            self.chunks.presence.normalized(),
            "missed wake: unit chunk summary"
        );
        assert_eq!(
            self.building_chunks_recount().normalized(),
            self.vision.building_chunks.normalized(),
            "missed wake: building chunk summary"
        );
        for &id in &self.combat.quiet.parked {
            let u = self.unit(id).expect("missed wake: inactive seeker removed");
            assert!(
                self.combat.seekers.contains(&id)
                    && (u.hp == 0
                        || u.auto_scout
                        || u.stance == aoe_core::CombatStance::NoAttack
                        || self.embarked(id)),
                "missed wake: inactive seeker {id:?}"
            );
        }
        for (&id, job) in &self.combat.quiet.jobs {
            let u = self.unit(id).expect("missed wake: removed seeker");
            if let Some(roam) = job.roaming {
                self.assert_roaming(&u, roam);
                continue;
            }
            let old = job.source;
            assert!(
                u.position == old.position
                    && u.player == old.player
                    && u.kind == old.kind
                    && u.stance == old.stance
                    && u.task == old.task
                    && u.moving == old.moving
                    && u.planning == old.planning
                    && u.auto_scout == old.auto_scout
                    && u.hp > 0
                    && !self.embarked(id),
                "missed wake: seeker {id:?}"
            );
            let area = self
                .acquisition_area(&u)
                .expect("missed wake: seeker observer");
            assert!(
                self.quiet_region(u.player, area.bounds(self)),
                "missed wake: threat near {id:?}"
            );
            assert_eq!(job.player, u.player, "missed wake: seeker owner");
            assert_eq!(
                job.chunks,
                chunks(area.bounds(self)).collect::<Vec<_>>(),
                "missed wake: seeker range"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Quiet;
    use aoe_core::EntityId;

    #[test]
    fn a_parked_seeker_woken_by_an_event_looks_on_the_active_turn() {
        let mut quiet = Quiet::default();
        let id = EntityId(7);
        quiet.join(id);
        quiet.park(id);
        quiet.wake(id);
        assert!(quiet.awake.is_active(id));
        // A second wake of an active seeker changes nothing, and neither
        // does one of an id the rest never saw.
        quiet.wake(id);
        quiet.wake(EntityId(8));
        assert!(quiet.awake.is_active(id) && !quiet.awake.contains(&EntityId(8)));
    }

    #[test]
    fn an_idle_seeker_is_activated_by_a_step() {
        let mut quiet = Quiet::default();
        let id = EntityId(9);
        quiet.join(id);
        assert!(!quiet.awake.is_active(id));
        quiet.wake(id);
        assert!(quiet.awake.is_active(id));
        quiet.awake.idle(id);
        quiet.wake(id);
        assert!(quiet.awake.is_active(id));
    }
}
