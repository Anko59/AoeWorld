use super::{AnimalKind, AnimalTask, GameAnimal, HuntJob, HuntStage, distance, radius};
use crate::game_world::IdList;
use crate::game_world::combat::{HUNTER_WINDUP_MILLIS, swing};
use crate::{
    EconomyError, GameWorld, GameWorldError, ProjectileKind, UnitKind, UnitTask, unit_combat,
};
use aoe_core::{EntityId, PlayerId, TileCoord};

impl GameWorld {
    /// Validates the whole group before replacing any jobs. Reissuing the
    /// same hunt retains its cooldown, including while walking to the animal.
    pub fn issue_hunt(
        &mut self,
        player: PlayerId,
        ids: &[EntityId],
        animal: EntityId,
    ) -> Result<(), EconomyError> {
        let a = self.huntable(player, animal)?;
        let mut group = ids.to_vec();
        group.sort_unstable();
        group.dedup();
        if group.is_empty() || group.len() != ids.len() || group.len() > crate::MAX_BUILD_GROUP {
            return Err(EconomyError::OrderTooLarge);
        }
        let rehunting = group
            .iter()
            .filter(|id| self.wildlife.hunts.contains_key(id))
            .count();
        if self.wildlife.hunts.len() - rehunting + group.len() > self.economy.limits.hunters {
            return Err(EconomyError::Capacity);
        }
        for id in &group {
            let u = self
                .unit(*id)
                .filter(|u| u.hp > 0 && !self.embarked(u.id))
                .ok_or(EconomyError::UnknownEntity)?;
            if u.player != player {
                return Err(EconomyError::NotOwner);
            }
            if u.kind != UnitKind::Villager {
                return Err(EconomyError::WrongUnitKind);
            }
        }
        if group.iter().all(|&id| self.hunt_cut_off(id, &a)) {
            return Err(EconomyError::Movement(GameWorldError::Unreachable));
        }
        for id in group {
            if self
                .wildlife
                .hunts
                .get(&id)
                .is_some_and(|job| job.animal == animal)
            {
                continue;
            }
            if self
                .economy
                .gatherers
                .get(&id)
                .is_some_and(|job| job.animal == Some(animal))
            {
                continue;
            }
            self.stop_gathering(id);
            self.cancel_attack(id);
            self.economy.builders.remove(&id);
            let index = self.lookup[&id];
            self.stop_movement(index);
            // A new hunt plans its own route; an earlier failure must not end it.
            self.set_movement_error(index, None);
            if self.units[index]
                .state
                .carried
                .is_some_and(|c| c.kind != aoe_map::ResourceKind::Food)
            {
                self.units[index].state.carried = None;
            }
            // A villager walks to a living sheep; herding starts once it leads.
            self.units[index].state.task = if a.kind == AnimalKind::Wolf {
                UnitTask::Attacking
            } else if a.kind != AnimalKind::Sheep {
                UnitTask::Hunting
            } else if a.hp > 0 {
                UnitTask::Moving
            } else {
                UnitTask::Shepherding
            };
            self.wildlife.hunts.insert(
                id,
                HuntJob {
                    animal,
                    repath_tick: self.tick.0,
                    queue_retry_tick: 0,
                    stage: if a.kind == AnimalKind::Sheep {
                        HuntStage::Approach
                    } else {
                        HuntStage::Kill
                    },
                    swing_started: 0,
                },
            );
        }
        Ok(())
    }

    /// A villager bitten at its work or standing about turns on the animal,
    /// as in DE. One on an order to walk goes on walking, and one luring a
    /// boar goes on with that.
    pub(super) fn villager_defends(&mut self, victim: EntityId, animal: EntityId) {
        let Some(u) = self
            .unit(victim)
            .filter(|u| u.hp > 0 && u.kind == UnitKind::Villager)
        else {
            return;
        };
        if self.combat.attackers.contains_key(&victim) {
            return;
        }
        let free = match self.wildlife.hunts.get(&victim) {
            Some(job) => {
                job.animal != animal
                    && self
                        .animal(job.animal)
                        .is_none_or(|prey| prey.kind != AnimalKind::Boar)
            }
            None => {
                self.economy.gatherers.contains_key(&victim)
                    || self.economy.builders.contains_key(&victim)
                    || matches!(u.task, UnitTask::Idle | UnitTask::Carrying)
            }
        };
        if free {
            // Refused when the hunters are too many: it stays as it was.
            let _ = self.issue_hunt(u.player, &[victim], animal);
        }
    }

    /// Whether `id` has no way to stand within reach of the animal; a way not
    /// worked out yet counts as one.
    fn hunt_cut_off(&self, id: EntityId, a: &GameAnimal) -> bool {
        let at = a.position.tile_floor();
        if !self.walking_resource_refused(id, at) {
            return false;
        }
        // A bow reaches over a stream.
        let reach = hunt_reach(a.kind) as i32 - 1;
        let Some(u) = self.unit(id) else {
            return false;
        };
        let Some(bucket) = aoe_map::LandBucket::for_radius(u.kind.collision_radius()) else {
            return true;
        };
        let from = u.position.tile_floor();
        !(-reach..=reach)
            .flat_map(|dy| (-reach..=reach).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| dx * dx + dy * dy <= reach * reach && (dx, dy) != (0, 0))
            .map(|(dx, dy)| TileCoord::new(at.x + dx, at.y + dy))
            .filter(|&tile| self.tile_passable(tile))
            .any(|tile| {
                !matches!(
                    self.land_reachable_bounded(u.player, bucket, from, tile),
                    Ok(aoe_map::RegionReachability::Unreachable)
                )
            })
    }

    /// Animals under an active hunt can still flee or charge, but do not
    /// start another grazing walk while their shepherd or hunter approaches.
    pub(super) fn advance_hunters(&mut self, changed: &mut Vec<EntityId>) -> IdList {
        let mut hunted = IdList::new();
        let ids = self.wildlife.hunts.keys().copied().collect::<Vec<_>>();
        for id in ids {
            let Some(mut job) = self.wildlife.hunts.remove(&id) else {
                continue;
            };
            self.wildlife.stats.hunters += 1;
            let Some(before) = self.unit(id).filter(|u| u.hp > 0) else {
                continue;
            };
            let swing = job.swing_started;
            let keep = self.hunter_step(id, &mut job);
            if keep {
                hunted.insert(job.animal);
                self.wildlife.hunts.insert(id, job);
            } else if !self.economy.gatherers.contains_key(&id)
                && !self.wildlife.hunts.contains_key(&id)
            {
                let index = self.lookup[&id];
                self.stop_movement(index);
                self.units[index].state.task = if self.units[index].state.carried.is_some() {
                    UnitTask::Carrying
                } else {
                    UnitTask::Idle
                };
            }
            if let Some(after) = self.unit(id)
                && (after != before || job.swing_started != swing)
            {
                changed.push(after.id);
            }
        }
        hunted
    }

    fn hunter_step(&mut self, id: EntityId, job: &mut HuntJob) -> bool {
        let Some(u) = self.unit(id) else {
            return false;
        };
        let a = match self.huntable(u.player, job.animal) {
            Ok(a) => a,
            Err(EconomyError::InvalidResource | EconomyError::InvalidTarget) => {
                // A wolf is no food: whoever fought one off goes on to nothing.
                if let Some(patch) = self
                    .prey_patch(job.animal)
                    .filter(|p| p.kind != AnimalKind::Wolf)
                    && let Some(next) =
                        self.next_food_animal(u.player, patch.tile, patch.kind, job.animal, id)
                {
                    let _ = self.issue_hunt(u.player, &[id], next.id);
                }
                return false;
            }
            Err(_) => return false,
        };
        if a.hp == 0 {
            if a.task != AnimalTask::Carcass {
                return true;
            }
            // A carcass with every work slot taken stays full for a long time.
            // Hunters queueing at one retried on every tick: with 150 villagers
            // a seat, about 1,800 searches a tick and 400 ms ticks by minute 4.
            if self.tick.0 < job.queue_retry_tick {
                return true;
            }
            let waiting = match self.begin_carcass_gather(id, job.animal) {
                Ok(()) => false,
                Err(EconomyError::Movement(GameWorldError::Unreachable)) => return false,
                Err(_) => true,
            };
            if waiting {
                job.queue_retry_tick = self.tick.0.saturating_add(u64::from(self.config.tick_hz));
            }
            return waiting;
        }
        if a.kind == AnimalKind::Sheep && job.stage != HuntStage::Kill {
            let keep = self.shepherd_step(id, job, u, a);
            // A sheep that needs no leading is struck on the tick its shepherd decides.
            if !keep || job.stage != HuntStage::Kill {
                return keep;
            }
        }
        let index = self.lookup[&id];
        let reach = hunt_reach(a.kind);
        let bow = matches!(a.kind, AnimalKind::Deer | AnimalKind::Boar);
        if distance(u.position, a.position) > radius(reach)
            || (bow && !self.target_visible_to(u.player, job.animal))
        {
            job.swing_started = 0;
            // Walking into reach is a walk, never the attack pose.
            self.units[index].state.task = if a.kind == AnimalKind::Wolf {
                UnitTask::Attacking
            } else if a.kind == AnimalKind::Sheep {
                UnitTask::Moving
            } else {
                UnitTask::Hunting
            };
            return self.chase(id, job, a.position);
        }
        if a.kind == AnimalKind::Sheep {
            self.follow(job.animal, None);
        }
        self.stop_movement(index);
        self.units[index].state.face_towards(a.position);
        self.units[index].state.task = if a.kind == AnimalKind::Wolf {
            UnitTask::Attacking
        } else if a.kind == AnimalKind::Sheep {
            UnitTask::Shepherding
        } else {
            UnitTask::Hunting
        };
        let ready = self.units[index].next_hit_tick;
        let attack = unit_combat(u.kind).attack;
        let period = self.attack_period_ticks(self.unit_state_stats(&u).attack_period_centiseconds);
        let next = self.tick.0.saturating_add(u64::from(period));
        if bow {
            // The arrow leaves when the drawn bow is loosed and hurts when it lands, as an archer's.
            let delay = (HUNTER_WINDUP_MILLIS * u64::from(self.config.tick_hz)).div_ceil(1_000);
            if swing(&mut job.swing_started, self.tick.0, delay, ready) {
                self.units[index].next_hit_tick = next;
                self.launch_projectile(id, job.animal, (attack, 0), ProjectileKind::Arrow, false);
            }
            return true;
        }
        if self.tick.0 < ready {
            return true;
        }
        let Some(target) = self.wildlife.animals.get_mut(&job.animal) else {
            return false;
        };
        target.state.hp = target.state.hp.saturating_sub(attack);
        if target.state.hp == 0 {
            self.kill_animal(job.animal);
        }
        self.units[index].next_hit_tick = next;
        true
    }

    /// When the hunter `id` drew its bow for the coming shot.
    pub(crate) fn hunting_swing(&self, id: EntityId) -> Option<u64> {
        self.wildlife.hunts.get(&id).map(|job| job.swing_started)
    }

    /// Puts back a saved hunter's drawn bow.
    pub(crate) fn restore_hunting_swing(&mut self, id: EntityId, started: Option<u64>) {
        if let Some(job) = self.wildlife.hunts.get_mut(&id) {
            job.swing_started = started.unwrap_or(0).min(self.tick.0);
        }
    }

    /// Walks toward `to`, repathing at the shared interval; a failed route ends the job.
    pub(super) fn chase(
        &mut self,
        id: EntityId,
        job: &mut HuntJob,
        to: aoe_core::WorldPosition,
    ) -> bool {
        if self.movement_order(id).is_none() && self.movement_failure(id).is_some() {
            return false;
        }
        // A route still being searched is not restarted (see `waiting_for_route`).
        let waiting = self
            .lookup
            .get(&id)
            .is_some_and(|&index| self.waiting_for_route(index));
        if self.tick.0 >= job.repath_tick && !waiting {
            job.repath_tick = self.tick.0.saturating_add(self.repath_ticks());
            let reach = self.animal(job.animal).map_or(1, |a| hunt_reach(a.kind));
            // The prey's new tile is not a new trip while the admitted
            // endpoint still reaches it. Keep that route and its allowance.
            if self
                .movement_order(id)
                .is_none_or(|order| distance(order.destination, to) > radius(reach))
                && self
                    .issue_task_move(id, self.config.snap_ground_position(to))
                    .is_err()
            {
                return false;
            }
        }
        true
    }
}

fn hunt_reach(kind: AnimalKind) -> i64 {
    if matches!(kind, AnimalKind::Sheep | AnimalKind::Wolf) {
        1
    } else {
        4
    }
}
