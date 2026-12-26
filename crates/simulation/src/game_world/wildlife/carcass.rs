use super::{AnimalTask, cell, continuation::PreyPatch};
use crate::GameWorld;
use crate::game_world::snapshot::CarcassRecord;
use aoe_core::EntityId;

impl GameWorld {
    pub(crate) fn strike_animal(&mut self, id: EntityId, attacker: EntityId, damage: u16) -> bool {
        if let Some(unit) = self.unit(attacker) {
            self.frighten_deer(id, unit.position);
        }
        let Some(a) = self.wildlife.animals.get_mut(&id) else {
            return true;
        };
        a.state.hp = a.state.hp.saturating_sub(damage.max(1));
        if a.state.hp == 0 {
            self.kill_animal(id);
            true
        } else {
            if matches!(
                a.state.kind,
                super::AnimalKind::Wolf | super::AnimalKind::Boar
            ) {
                a.state.target = Some(attacker);
                a.state.task = AnimalTask::Attacking;
                self.wildlife.engaged.insert(id);
            }
            false
        }
    }
    pub(super) fn kill_animal(&mut self, id: EntityId) {
        let Some(a) = self.wildlife.animals.get_mut(&id) else {
            return;
        };
        if a.state.death_tick.is_some() {
            return;
        }
        a.graze = None;
        a.returning = false;
        a.state.hp = 0;
        a.hp_quarters = 0;
        a.state.moving = false;
        a.state.death_tick = Some(self.tick);
        a.state.task = AnimalTask::Dead;
        a.state.target = None;
        if a.state.kind != super::AnimalKind::Wolf {
            self.wildlife.recovery.revision += 1;
        }
        if let Some(patch) = self
            .prey_patch(id)
            .filter(|p| p.kind != super::AnimalKind::Wolf)
        {
            self.wildlife.carcass_patches.insert(id, patch);
        }
        self.wildlife.forget_animal(id, self.config.tick_hz);
        self.herd_lost_member(id);
        self.wildlife.engaged.remove(&id);
        self.update_observer(id, None);
        self.wildlife.due.insert((
            self.tick.0.saturating_add(u64::from(self.config.tick_hz)),
            id,
        ));
    }

    pub(super) fn advance_carcasses(&mut self) {
        if self
            .wildlife
            .due
            .first()
            .is_none_or(|(due, _)| *due > self.tick.0)
        {
            return;
        }
        let hunted = self
            .wildlife
            .hunts
            .values()
            .map(|job| job.animal)
            .collect::<std::collections::BTreeSet<_>>();
        while let Some(&(due, id)) = self.wildlife.due.first() {
            if due > self.tick.0 {
                break;
            }
            self.wildlife.due.remove(&(due, id));
            let attended = self
                .economy
                .gatherers
                .count_target(crate::game_world::economy::WorkTarget::Animal(id))
                > 0
                || hunted.contains(&id);
            let next = due.saturating_add(u64::from(self.config.tick_hz));
            let Some(a) = self.wildlife.animals.get_mut(&id) else {
                if attended {
                    self.wildlife.due.insert((next, id));
                } else {
                    self.wildlife.carcass_patches.remove(&id);
                }
                continue;
            };
            self.wildlife.stats.carcasses += 1;
            a.state.task = AnimalTask::Carcass;
            if !attended {
                a.decay_carry += u64::from(a.state.kind.rules().decay_hundredths);
                let lost = (a.decay_carry / 100).min(u64::from(a.state.food_remaining)) as u16;
                a.decay_carry %= 100;
                a.state.food_remaining -= lost;
            }
            let expiry = a.state.death_tick.map_or(due, |tick| {
                tick.0.saturating_add(
                    u64::from(self.config.tick_hz)
                        * u64::from(crate::CORPSE_SECONDS + crate::DYING_SECONDS),
                )
            });
            if a.state.food_remaining > 0 || due < expiry {
                self.wildlife.due.insert((next, id));
            } else {
                let key = cell(a.state.position);
                if attended {
                    self.wildlife
                        .carcass_patches
                        .entry(id)
                        .or_insert(PreyPatch {
                            kind: a.state.kind,
                            tile: a.state.position.tile_floor(),
                        });
                    self.wildlife.due.insert((next, id));
                } else {
                    self.wildlife.carcass_patches.remove(&id);
                }
                self.wildlife.animals.remove(&id);
                self.unindex_animal(id, key);
            }
        }
    }

    /// Dead animals with meat left, as a save keeps them.
    pub(crate) fn carcass_records(&self) -> Vec<CarcassRecord> {
        let dead = self.wildlife.animals.values().filter_map(|a| {
            let died = a.state.death_tick?.0;
            (a.state.food_remaining > 0).then(|| CarcassRecord {
                animal: a.record(),
                died,
                decay_carry: a.decay_carry,
            })
        });
        dead.collect()
    }

    /// Puts the body back where it lay, rotting on the seconds of its death.
    pub(crate) fn restore_carcass(&mut self, record: &CarcassRecord) {
        let id = record.animal.id;
        if id.0 < super::HERD_RECRUIT_ID_START {
            self.next_entity_id = u64::from(id.0);
        }
        if self.place_saved_animal(&record.animal, None, true) != Some(id) {
            return;
        }
        let hz = u64::from(self.config.tick_hz);
        let died = record.died.min(self.tick.0);
        let Some(a) = self.wildlife.animals.get_mut(&id) else {
            return;
        };
        a.state.hp = 0;
        a.state.death_tick = Some(aoe_core::Tick(died));
        let seconds = (self.tick.0 - died) / hz;
        a.state.task = if seconds == 0 {
            AnimalTask::Dead
        } else {
            AnimalTask::Carcass
        };
        a.decay_carry = record.decay_carry % 100;
        if let Some(patch) = self
            .prey_patch(id)
            .filter(|p| p.kind != super::AnimalKind::Wolf)
        {
            self.wildlife.carcass_patches.insert(id, patch);
        }
        self.wildlife.forget_animal(id, self.config.tick_hz);
        self.wildlife.engaged.remove(&id);
        self.wildlife.due.insert((died + (seconds + 1) * hz, id));
    }

    pub(crate) fn deplete_carcass(&mut self, id: EntityId) -> Option<u16> {
        let a = self.wildlife.animals.get_mut(&id)?;
        if a.state.hp > 0 || a.state.task != AnimalTask::Carcass || a.state.food_remaining == 0 {
            return None;
        }
        a.state.food_remaining -= 1;
        let left = a.state.food_remaining;
        if left == 0 {
            self.economy
                .gatherers
                .wake_target(crate::game_world::economy::WorkTarget::Animal(id));
        }
        Some(left)
    }
}
