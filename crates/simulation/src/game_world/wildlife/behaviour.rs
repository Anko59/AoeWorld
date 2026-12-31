use super::ranges::range_of;
use super::{AnimalTask, StoredAnimal, Wildlife, WildlifeStats, cell, distance, radius};
use crate::GameWorld;
use crate::game_world::IdTree;
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, WorldPosition};
use std::collections::BTreeSet;

/// Derived indexes, rebuilt by placement on restore. Unit cell entries also
/// wake sleepers. Once no live unit bucket remains, the next check drops the
/// subscription. The tick and ID determine all subsequent deadlines.
#[derive(Debug, Default)]
pub(super) struct Wakes {
    pending: IdTree,
    // One awareness check per second, staggered across nearby animals.
    watched: BTreeSet<(u32, EntityId)>,
}

impl Wildlife {
    pub(super) fn wake_cell(&mut self, (cx, cy): (i32, i32)) {
        for y in cy - 1..=cy + 1 {
            for x in cx - 1..=cx + 1 {
                if let Some(ids) = self.cells.get(&(x, y)) {
                    self.wakes.pending.extend(ids);
                }
            }
        }
    }

    pub(super) fn wake_animal(&mut self, id: EntityId) {
        self.wakes.pending.insert(id);
    }

    pub(super) fn forget_animal(&mut self, id: EntityId, hz: u32) {
        self.wakes.pending.remove(&id);
        self.wakes.watched.remove(&(id.0 % hz, id));
    }

    pub(super) fn due_animals(&mut self, phase: u32) -> Vec<EntityId> {
        let mut ids: Vec<_> = self.wakes.pending.iter().copied().collect();
        self.wakes.pending.clear();
        ids.extend(
            self.wakes
                .watched
                .range((phase, EntityId(0))..=(phase, EntityId(u32::MAX)))
                .map(|&(_, id)| id),
        );
        ids.extend(&self.engaged);
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    pub(super) fn watch(&mut self, id: EntityId, hz: u32, near: bool) {
        let key = (id.0 % hz, id);
        if near {
            self.wakes.watched.insert(key);
        } else {
            self.wakes.watched.remove(&key);
        }
    }

    fn local_animals(&self, at: WorldPosition) -> impl Iterator<Item = &StoredAnimal> {
        let (cx, cy) = cell(at);
        (cy - 1..=cy + 1)
            .flat_map(move |y| (cx - 1..=cx + 1).filter_map(move |x| self.cells.get(&(x, y))))
            .flatten()
            .filter_map(|id| self.animals.get(id))
            .filter(|a| a.state.hp > 0)
    }
}

impl GameWorld {
    pub fn wildlife_stats(&self) -> WildlifeStats {
        self.wildlife.stats
    }
    /// Successful starts of short grazing walks and wolf patrols.
    pub fn wildlife_graze_steps(&self) -> u64 {
        self.wildlife.graze_steps
    }

    pub(super) fn grazing_goal(&self, a: &StoredAnimal) -> Option<WorldPosition> {
        let hz = u64::from(self.config.tick_hz);
        let id = a.state.id;
        // One square's animals of a species graze as one herd.
        let (x, y) = range_of(a.home.tile_floor());
        let herd = u64::from(
            (x as u32).wrapping_mul(31) ^ (y as u32).wrapping_mul(131) ^ a.state.kind as u32,
        );
        let second = self.tick.0 / hz;
        if second == 0 || self.tick.0 % hz != u64::from(id.0) % hz || second % 6 != herd % 6 {
            return None;
        }
        // Mates follow the same changing offset from their individual homes.
        // Pull stragglers back toward it one short walk at a time.
        let mut seed = (second / 6).wrapping_add(herd.wrapping_mul(31));
        seed = seed.wrapping_mul(0x9e3779b97f4a7c15);
        seed ^= seed >> 32;
        let offset = |n: u64| ((n % 5) as i32 - 2) * FIXED_SUBUNITS_PER_TILE;
        let from = a.state.position;
        let dx = i64::from(a.home.x) + i64::from(offset(seed)) - i64::from(from.x);
        let dy = i64::from(a.home.y) + i64::from(offset(seed >> 8)) - i64::from(from.y);
        let length = i64::from(crate::game_path::segment_length(dx, dy)).max(1);
        let step = length.min(i64::from(FIXED_SUBUNITS_PER_TILE));
        Some(WorldPosition::new(
            from.x + (dx * step / length) as i32,
            from.y + (dy * step / length) as i32,
        ))
    }

    pub(super) fn graze(&mut self, a: &mut StoredAnimal, goal: Option<WorldPosition>) {
        let Some(to) = a.graze.or(goal) else { return };
        let from = a.state.position;
        if from != to {
            self.move_animal(a, i64::from(to.x - from.x), i64::from(to.y - from.y));
            if a.graze.is_none() && a.state.moving {
                self.wildlife.graze_steps += 1;
            }
        }
        a.graze = (a.state.moving && a.state.position != to).then_some(to);
    }

    pub(super) fn frighten_deer(&mut self, id: EntityId, threat: WorldPosition) {
        let Some(deer) = self.animal(id) else { return };
        if !deer.kind.is_prey() || deer.task == AnimalTask::Fleeing {
            return;
        }
        let at = deer.position;
        let mut dx = i64::from(at.x - threat.x);
        let dy = i64::from(at.y - threat.y);
        if dx == 0 && dy == 0 {
            dx = 1;
        }
        let length = i64::from(crate::game_path::segment_length(dx, dy));
        let stride = 2 * i64::from(FIXED_SUBUNITS_PER_TILE);
        let home = range_of(self.wildlife.animals[&id].home.tile_floor());
        let mates: Vec<_> = self
            .wildlife
            .local_animals(at)
            .filter(|a| {
                a.state.kind.is_prey()
                    && a.state.task != AnimalTask::Fleeing
                    && range_of(a.home.tile_floor()) == home
                    && distance(at, a.state.position) <= radius(4)
            })
            .map(|a| a.state.id)
            .collect();
        for mate in mates {
            let from = self.wildlife.animals[&mate].state.position;
            // Do not inch to the edge of an impassable bank on every hit.
            let first = WorldPosition::new(
                from.x + (dx * stride / (2 * length)) as i32,
                from.y + (dy * stride / (2 * length)) as i32,
            );
            if !self.straight_walk_open(from, first) {
                continue;
            }
            let Some(a) = self.wildlife.animals.get_mut(&mate) else {
                continue;
            };
            a.graze = None;
            a.herd = Some(WorldPosition::new(
                from.x + (dx * stride / length) as i32,
                from.y + (dy * stride / length) as i32,
            ));
            a.state.task = AnimalTask::Fleeing;
            self.wildlife.engaged.insert(mate);
        }
    }
}

impl GameWorld {
    pub(super) fn wolf_target(
        &self,
        a: &StoredAnimal,
        villager: Option<EntityId>,
    ) -> Option<EntityId> {
        let range = radius(i64::from(a.state.kind.rules().sight_tiles));
        let prey = self
            .wildlife
            .local_animals(a.home)
            .filter(|p| {
                (p.state.kind.is_prey() || p.state.kind.is_herdable())
                    && p.state.food_remaining > 0
                    && distance(p.state.position, a.home) <= range
            })
            .map(|p| (distance(p.state.position, a.state.position), p.state.id))
            .min();
        match (villager.and_then(|id| self.unit(id)), prey) {
            (Some(unit), Some((gap, id))) if gap < distance(unit.position, a.state.position) => {
                Some(id)
            }
            (Some(unit), _) => Some(unit.id),
            (_, p) => p.map(|(_, id)| id),
        }
    }

    pub(super) fn wolf_step(
        &mut self,
        a: &mut StoredAnimal,
        target: Option<EntityId>,
        goal: Option<WorldPosition>,
        changed: &mut Vec<EntityId>,
    ) -> Option<EntityId> {
        let target = target.filter(|id| {
            self.unit(*id)
                .is_some_and(|u| u.hp > 0 && !self.embarked(*id) && !self.is_deserter(*id))
                || self.animal(*id).is_some_and(|p| p.hp > 0)
        });
        if a.state.target != target {
            a.herd = None;
            a.returning = target.is_none();
            a.state.target = target;
        }
        if target.is_some() || a.returning {
            a.graze = None;
        }
        if let Some(prey) = target.and_then(|id| self.animal(id)).copied() {
            a.cooldown = a.cooldown.saturating_sub(1);
            if self.close_for_attack(a, prey.position) {
                self.frighten_deer(prey.id, a.state.position);
                self.strike_animal(prey.id, a.state.id, a.state.kind.rules().attack);
                a.cooldown =
                    self.attack_period_ticks(a.state.kind.rules().attack_period_centiseconds);
            }
            return None;
        }
        let bitten = self.animal_attack(a, changed);
        if target.is_some() {
            return bitten;
        }
        if a.returning {
            if a.state.position != a.home {
                self.move_predator(a, a.home);
            }
            if a.state.position == a.home || (!a.state.moving && a.herd.is_none()) {
                a.returning = false;
                a.herd = None;
                a.state.moving = false;
            }
        } else {
            self.graze(a, goal);
        }
        bitten
    }
}

impl GameWorld {
    /// Every living wolf after a unit, with that unit, from the engaged set.
    pub(crate) fn wolves_hunting(&self) -> Vec<(EntityId, EntityId)> {
        self.wildlife
            .engaged
            .iter()
            .filter_map(|id| self.animal(*id))
            .filter(|a| a.kind.is_predator() && a.hp > 0)
            .filter_map(|a| a.target.map(|victim| (a.id, victim)))
            .collect()
    }
}

impl Wakes {
    pub(super) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::set;
        self.pending.storage_bytes() + set(&self.watched)
    }
}
