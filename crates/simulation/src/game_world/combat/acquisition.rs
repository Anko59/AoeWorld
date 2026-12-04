//! Idle acquisition and stance control; controller ownership is irrelevant.
use super::{
    MELEE_RANGE_SUBUNITS,
    targeting::{BuildingTargets, TargetArea},
    tick::Goal,
};
use crate::{EconomyError, GameWorld, UnitKind, UnitTask};
use aoe_core::{CombatStance, EntityId, PlayerId, WorldPosition};
mod aid;
pub(crate) mod awake;
mod share;
pub(crate) mod sleep;

/// Turns of four ticks between two looks of an idle soldier: once a
/// reference second, a reaction well under the time an enemy needs to walk
/// across its sight.
const IDLE_TURNS: u64 = awake::IDLE_TICKS / awake::ACTIVE_TICKS;

pub(crate) fn within_autonomous_pursuit(
    stance: CombatStance,
    distance_squared: i64,
    range: i64,
) -> bool {
    match stance {
        CombatStance::Aggressive => true,
        CombatStance::Defensive => distance_squared <= (5 * MELEE_RANGE_SUBUNITS + range).pow(2),
        CombatStance::StandGround => distance_squared <= range.pow(2),
        CombatStance::NoAttack => false,
    }
}

pub(crate) fn autonomous_kind(kind: UnitKind) -> bool {
    super::unit_combat(kind).attack > 0 && kind != UnitKind::Villager
}

impl GameWorld {
    /// Autonomous melee fights the enemy already in reach before pursuing a
    /// stale choice through the front. Explicit attack orders keep their target.
    pub(super) fn refresh_contact_target(
        &mut self,
        index: usize,
        mut attacker: super::Attacker,
        goal: Option<super::tick::Goal>,
        stats: &super::UnitCombat,
        changed: &mut Vec<EntityId>,
    ) -> super::Attacker {
        let u = self.units[index].state;
        let id = u.id;
        let ready = self.tick.0 >= self.weapon_ready_tick(index);
        if (attacker.origin.is_none() && attacker.resume.is_none())
            || !ready
            // First contact reacts immediately; repeat probes keep the bounded
            // four-tick acquisition cadence after a fighter has struck.
            || (self.units[index].next_hit_tick != 0
                && !(self.tick.0 + u64::from(id.0)).is_multiple_of(self.config.ticks(4)))
            || u.kind.is_naval()
            || !self.melee_attack_positions(&u)
        {
            return attacker;
        }
        let (min, range) = self.native_attack_ranges(u.player, stats);
        if goal.is_some_and(|g| {
            let distance = g.distance_squared(u.position);
            distance >= min * min && distance <= range * range
        }) {
            return attacker;
        }
        if self.unit_observer(&u).is_none() {
            return attacker;
        }
        let area = TargetArea {
            player: u.player,
            source: super::tick::Goal::Unit(u.position, u.kind.collision_radius()),
            min,
            max: range,
            sight: range,
            actor: id,
            ram: u.kind.is_ram(),
        };
        if let Some(target) = self.acquire_contact_target(&area) {
            attacker.target = target;
            attacker.repath_tick = self.tick.0;
            attacker.far = None;
            attacker.goal_tile = None;
            self.combat.attackers.insert(id, attacker);
            self.units[index].state.attack_target = Some(target);
            changed.push(id);
        }
        attacker
    }

    pub fn issue_stance(
        &mut self,
        player: PlayerId,
        ids: &[EntityId],
        stance: CombatStance,
    ) -> Result<(), EconomyError> {
        if ids.is_empty() || ids.len() > aoe_core::MAX_FORMATION_MEMBERS {
            return Err(EconomyError::OrderTooLarge);
        }
        let mut seen = std::collections::BTreeSet::new();
        for &id in ids {
            if !seen.insert(id) {
                return Err(EconomyError::OrderTooLarge);
            }
            let u = self
                .unit(id)
                .filter(|u| u.hp > 0 && !self.embarked(id))
                .ok_or(EconomyError::UnknownEntity)?;
            if u.player != player {
                return Err(EconomyError::NotOwner);
            }
            if !autonomous_kind(u.kind) {
                return Err(EconomyError::WrongUnitKind);
            }
        }
        for &id in ids {
            self.combat.quiet.wake(id);
            self.vassal_player_override(id);
            if self
                .combat
                .attackers
                .get(&id)
                .is_some_and(|a| a.origin.is_some())
            {
                self.end_attack(id, &mut Vec::new());
            }
            self.units[self.lookup[&id]].state.stance = stance;
        }
        Ok(())
    }

    pub(super) fn advance_acquisition(&mut self, changed: &mut Vec<EntityId>) {
        #[cfg(test)]
        self.assert_quiet_acquisition();
        self.combat.stats.acquisition_slept = self.resting_seekers();
        // Every awake seeker looks on its own turn, however many there are: one tick in four
        // while it marches, fights or is fought, one in twenty (a reference
        // second) while it stands idle, phased by id so a mass spawn does not
        // look all at once (`awake.rs` keeps each in buckets of its turn).
        // Asleep ones cost nothing until an enemy enters their chunks.
        let period = self.config.ticks(4);
        let tick = self.tick.0;
        let ids = self.combat.quiet.awake.turn(tick, period);
        let idle_period = period * IDLE_TURNS;
        for id in ids {
            let Some(&index) = self.lookup.get(&id) else {
                continue;
            };
            // Woken by an arrival or not, an idle soldier looks on its idle
            // turn: a mass spawn or a passing army does not make every
            // soldier near it look on the same tick.
            if self.stands_idle(&self.units[index].state) {
                self.combat.quiet.awake.idle(id);
                if !(tick + u64::from(id.0)).is_multiple_of(idle_period) {
                    continue;
                }
            } else {
                self.combat.quiet.awake.activate(id);
            }
            let u = self.units[index].state;
            self.combat.stats.acquisition_checks += 1;
            if (u.kind.is_naval() || u.kind == UnitKind::Villager)
                && self.units[self.lookup[&id]].order.is_none()
            {
                self.clear_scalar_march(id);
                if u.kind == UnitKind::Villager {
                    continue;
                }
            }
            if u.hp > 0 && (u.auto_scout || u.stance == CombatStance::NoAttack || self.embarked(id))
            {
                self.combat.quiet.park(id);
                continue;
            }
            // A unit on the move with no enemy unit or building in any chunk
            // its look can reach finds nothing: skip the look and the rest of
            // its setup (S3, 250k units: 20.7k marchers' empty looks a tick).
            if (u.moving || u.planning)
                && !self.combat.attackers.contains_key(&id)
                && !self.enemy_within_look(&u)
            {
                continue;
            }
            let building_attack = self
                .combat
                .attackers
                .get(&id)
                .copied()
                .filter(|a| a.origin.is_some())
                .and_then(|a| {
                    self.building(a.target)
                        .map(|b| (a, b.kind.is_obstacle_target()))
                });
            // Offensive movement is ordinary movement plus aggression: a
            // marching attack-move member — a lone unit, a formation member or
            // a General's soldier — strikes what is already in its weapon's
            // reach instead of walking past it. The group's engage
            // look still decides who leaves the march to chase.
            let marching = (u.moving || u.planning || matches!(u.task, UnitTask::Moving))
                && self.offensive_continuation(id).is_some();
            if u.hp == 0
                || ((u.moving || u.planning) && building_attack.is_none() && !marching)
                || (!matches!(u.task, UnitTask::Idle) && building_attack.is_none() && !marching)
            {
                continue;
            }
            // A unit busy on a wall, gate or road looks for a better target
            // once every few ticks, spread over units like the march scans.
            if matches!(building_attack, Some((_, true)))
                && !(self.tick.0 + u64::from(id.0)).is_multiple_of(self.config.ticks(4))
            {
                continue;
            }
            let Some(mut area) = self.acquisition_area(&u) else {
                continue;
            };
            if marching {
                // Marching members stop for an enemy in attack range only.
                let range = self
                    .native_attack_ranges(u.player, &self.unit_state_stats(&u))
                    .1;
                area.max = area.max.min(range);
            }
            let buildings = match building_attack {
                Some((_, true)) => BuildingTargets::RecheckObstacle,
                Some((_, false)) => BuildingTargets::None,
                // A marcher can leave to pursue an isolated obstacle. Spread
                // those wider looks out like the formation's periodic scans.
                // A grouped soldier leaves wall work to its group's breach: its
                // own look would pull it out of the formation and lose the
                // order the wall stands in the way of.
                None if self.in_breaching_group(id)
                    || (!u.kind.is_naval()
                        && u.kind != UnitKind::Villager
                        && self.combat.resuming.contains_key(&id)) =>
                {
                    BuildingTargets::Ordinary
                }
                None if marching
                    && u.stance != CombatStance::StandGround
                    && (self.tick.0 + u64::from(id.0)).is_multiple_of(self.config.ticks(4)) =>
                {
                    BuildingTargets::Marching
                }
                None => BuildingTargets::Unit,
            };
            // A melee unit does not take on an enemy whose every spot is
            // taken: it would only stand and wait out of reach.
            let probe = self.acquire_target(&area, buildings);
            // Among enemy soldiers no autonomous soldier, marching, resuming
            // or standing, picks houses and other harmless buildings: hacking
            // at them left armies razing a town while its defenders stood
            // unfought in the next alley (roadmap 12-03 item 15). Shooting
            // buildings and obstacles are still fought; a blocking building is
            // the group's breach, and the march's end fights whatever stands
            // there.
            // Siege cannot hit units: its only fight is the buildings.
            let fights_units = !u.kind.is_siege();
            let target = probe.target.filter(|&t| {
                !(fights_units
                    && self.harmless_building(t)
                    && self.enemy_units_near(u.player, u.position.tile_floor()))
            });
            if target.is_none()
                && !probe.sampled_hostile
                && matches!(u.task, UnitTask::Idle)
                && !u.moving
                && !u.planning
            {
                self.sleep_quiet_acquisition(&u, &area);
            }
            if buildings == BuildingTargets::RecheckObstacle && probe.preferred_in_sight {
                self.end_attack(id, changed);
            }
            // A house razed with enemy soldiers about: leave it, back to the
            // march if there is one; its end and contacts fight them.
            if target.is_none()
                && fights_units
                && let Some((a, false)) = building_attack
                && self.harmless_building(a.target)
                && self.enemy_units_near(u.player, u.position.tile_floor())
            {
                self.end_attack(id, changed);
                continue;
            }
            // A recheck that finds the obstacle already under attack keeps that
            // attack: beginning it again would drop the way back to the march.
            let target = target.filter(|&t| building_attack.is_none_or(|(a, _)| a.target != t));
            if let Some(target) = target {
                if matches!(building_attack, Some((_, false))) {
                    self.stop_movement(self.lookup[&id]);
                }
                let mates = self.units[index]
                    .formation
                    .filter(|_| !marching && building_attack.is_none())
                    .map(|leader| self.attached_members(leader));
                self.begin_autonomous_attack(
                    id,
                    target,
                    building_attack
                        .and_then(|(attacker, _)| attacker.origin)
                        .unwrap_or(u.position),
                );
                changed.push(id);
                if let Some(mates) = mates {
                    self.alert_idle_group(mates, u.position, changed);
                }
            }
        }
    }

    /// Whether a chunk the unit's widest look reads (its sight, which bounds
    /// both its unit and building looks) holds an enemy unit or building.
    fn enemy_within_look(&self, u: &crate::GameUnit) -> bool {
        let Some(area) = self.acquisition_area(u) else {
            return true;
        };
        let bounds = TargetArea {
            max: area.sight,
            ..area
        }
        .bounds(self);
        let size = aoe_core::SPATIAL_CHUNK_TILES;
        (bounds.min.y.div_euclid(size)..=(bounds.max.y - 1).div_euclid(size)).any(|y| {
            (bounds.min.x.div_euclid(size)..=(bounds.max.x - 1).div_euclid(size)).any(|x| {
                let chunk = aoe_core::ChunkCoord { x, y };
                self.enemies_present(&self.chunks.presence, chunk, u.player)
                    || self.enemies_present(&self.vision.building_chunks, chunk, u.player)
            })
        })
    }

    /// Standing idle: no order, no target, not attacking, not attack-moving.
    fn stands_idle(&self, u: &crate::GameUnit) -> bool {
        matches!(u.task, UnitTask::Idle)
            && !u.moving
            && !u.planning
            // An attacker always has its target set (`begin_attack`).
            && u.attack_target.is_none()
            && !self.combat.resuming.contains_key(&u.id)
    }

    /// A fighter whose target is gone looks for the next enemy at once
    /// instead of waiting for its acquisition turn.
    pub(super) fn next_target_after_kill(
        &mut self,
        id: EntityId,
        origin: WorldPosition,
        changed: &mut Vec<EntityId>,
    ) {
        if !autonomous_kind(self.unit(id).map_or(UnitKind::Villager, |u| u.kind)) {
            return;
        }
        let Some(u) = self.unit(id).filter(|u| {
            u.hp > 0
                && !u.auto_scout
                && u.stance != CombatStance::NoAttack
                && matches!(u.task, UnitTask::Idle)
                && !self.embarked(u.id)
        }) else {
            return;
        };
        let Some(area) = self.acquisition_area(&u) else {
            return;
        };
        if let Some(target) = self.acquire_target(&area, BuildingTargets::None).target {
            self.begin_autonomous_attack(id, target, origin);
            changed.push(id);
        }
    }

    /// The sight and range window within which an idle unit looks for enemies.
    pub(super) fn acquisition_area(&self, u: &crate::GameUnit) -> Option<TargetArea> {
        let (_, _, los) = self.unit_observer(u)?;
        let sight = i64::from(los) * MELEE_RANGE_SUBUNITS;
        let (min, max) = if u.stance == CombatStance::StandGround {
            let (min, range) = self.native_attack_ranges(u.player, &self.unit_state_stats(u));
            (min, range.min(sight))
        } else {
            // Ordinary looks use sight and the profile's unmodified minimum range.
            let min = if u.kind.is_imported()
                && let Some(native) = self.imported_unit_stats(u.player, u.kind)
            {
                i64::from(native.range_hundredths[0]) * MELEE_RANGE_SUBUNITS / 100
            } else {
                i64::from(self.base_unit_stats(u.player, u.kind).min_range) * MELEE_RANGE_SUBUNITS
            };
            (min, sight)
        };
        Some(TargetArea {
            player: u.player,
            source: Goal::Unit(u.position, u.kind.collision_radius()),
            min,
            max,
            sight,
            actor: u.id,
            ram: u.kind.is_ram(),
        })
    }

    /// A soldier about to resume a march leaves obstacle selection to the
    /// march itself, so it can walk through the gap it just opened.
    pub(crate) fn probe_for_resume_target(&mut self, id: EntityId) -> Option<EntityId> {
        let u = self.unit(id)?;
        if u.stance == CombatStance::NoAttack || u.auto_scout {
            return None;
        }
        let area = self.acquisition_area(&u)?;
        let buildings = if u.kind.is_naval() || u.kind == crate::UnitKind::Villager {
            BuildingTargets::Unit
        } else {
            BuildingTargets::Ordinary
        };
        let at = u.position.tile_floor();
        let fights_units = !u.kind.is_siege();
        self.acquire_target(&area, buildings).target.filter(|&t| {
            !(fights_units && self.harmless_building(t) && self.enemy_units_near(u.player, at))
        })
    }

    pub(crate) fn begin_autonomous_attack(
        &mut self,
        id: EntityId,
        target: EntityId,
        origin: WorldPosition,
    ) {
        // An attack-move member between fights keeps its way back to its slot.
        let continuation = self.offensive_continuation(id);
        let queue = continuation.map(|_| self.detached_waypoints(id));
        let resume = self.combat.resuming.remove(&id).or(continuation);
        self.leave_group(id);
        self.arm_autonomous_attack(id, target, origin, resume);
        if let Some(queue) = queue.filter(|queue| !queue.pending.is_empty()) {
            self.move_queues.insert(id, queue);
        }
    }

    pub(crate) fn arm_autonomous_attack(
        &mut self,
        id: EntityId,
        target: EntityId,
        origin: WorldPosition,
        resume: Option<crate::game_world::formation::Resume>,
    ) {
        self.begin_attack(id, target);
        if let Some(a) = self.combat.attackers.get_mut(&id) {
            a.origin = Some(origin);
            a.repath_tick = self.tick.0;
            a.resume = resume;
        }
    }

    pub(super) fn pursuit_allowed(
        &mut self,
        id: EntityId,
        goal: Goal,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        let Some(origin) = self.combat.attackers.get(&id).and_then(|a| a.origin) else {
            return true;
        };
        let Some(u) = self.unit(id) else {
            return false;
        };
        let allowed = match u.stance {
            CombatStance::Aggressive => true,
            CombatStance::NoAttack => false,
            CombatStance::StandGround | CombatStance::Defensive => {
                self.unit_stats(id).is_some_and(|s| {
                    let (min, range) = self.native_attack_ranges(u.player, &s);
                    let from = if u.stance == CombatStance::StandGround {
                        u.position
                    } else {
                        origin
                    };
                    let distance = goal.distance_squared(from);
                    (u.stance != CombatStance::StandGround || distance >= min.pow(2))
                        && within_autonomous_pursuit(u.stance, distance, range)
                })
            }
        };
        if !allowed {
            self.end_attack(id, changed);
            if u.stance == CombatStance::Defensive
                && u.position != origin
                && !self.combat.resuming.contains_key(&id)
            {
                let _ = self.issue_task_move(id, origin);
            }
        }
        allowed
    }
}
