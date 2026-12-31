use super::{
    AnimalTask, CELL_TILES, CellUnit, GameAnimal, StoredAnimal, Wildlife, cell, distance, radius,
    unit_key,
};
use crate::{DamageKind, GameWorld, HitRecord, UnitKind, damage_dealt};
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId, TileCoord, WorldPosition};

/// A led sheep follows its shepherd round an obstacle within this many tiles
/// of local search; only a sheep whose straight walk is blocked searches.
const LED_SHEEP_EXPANSIONS: usize = 1024;

/// Herd mates often occupy the same cell in consecutive ID order. Share
/// their nine broad-phase lookups, keeping only buckets with live units.
/// These borrows last just for target selection, before any unit can die.
#[derive(Default)]
struct Neighbours<'a> {
    center: Option<(i32, i32)>,
    buckets: [((i32, i32), &'a [CellUnit]); 9],
    len: usize,
    live: usize,
}

impl<'a> Neighbours<'a> {
    fn load(&mut self, wildlife: &'a Wildlife, center: (i32, i32)) {
        if self.center == Some(center) {
            return;
        }
        self.center = Some(center);
        self.len = 0;
        self.live = 0;
        let (cx, cy) = center;
        for y in cy - 1..=cy + 1 {
            for x in cx - 1..=cx + 1 {
                if let Some(bucket) = wildlife.unit_cells.get(&unit_key((x, y)))
                    && bucket.units.len() > bucket.dead
                {
                    self.live += bucket.units.len() - bucket.dead;
                    self.buckets[self.len] = ((x, y), &bucket.units);
                    self.len += 1;
                }
            }
        }
    }

    fn watched(&self, at: WorldPosition) -> bool {
        self.buckets[..self.len].iter().any(|(_, units)| {
            units
                .iter()
                .any(|u| u.alive && distance(u.position, at) <= radius(i64::from(CELL_TILES)))
        })
    }

    fn nearest(&self, animal: &StoredAnimal) -> Option<EntityId> {
        let a = &animal.state;
        let tiles = match a.kind.role() {
            aoe_core::AnimalRole::Quarry => return None,
            aoe_core::AnimalRole::Herdable if a.owner.is_some() => return None,
            // Close pressure starts a run. Once running, deer continue
            // while any unit stays within the full sight radius.
            aoe_core::AnimalRole::Prey if animal.herd.is_none() => FLEE_TILES,
            _ => a.kind.rules().sight_tiles,
        };
        let reach = i32::from(tiles) * FIXED_SUBUNITS_PER_TILE;
        let sight = i64::from(reach).pow(2);
        const WIDTH: i32 = CELL_TILES * FIXED_SUBUNITS_PER_TILE;
        let span = |p: i32| {
            p.saturating_sub(reach).div_euclid(WIDTH)..=p.saturating_add(reach).div_euclid(WIDTH)
        };
        let center = if a.kind.is_predator() {
            animal.home
        } else {
            a.position
        };
        let x_cells = span(center.x);
        let y_cells = span(center.y);
        let mut closest = None;
        for &((x, y), units) in &self.buckets[..self.len] {
            if !x_cells.contains(&x) || !y_cells.contains(&y) {
                continue;
            }
            for unit in units {
                if !unit.alive || (a.kind.is_predator() && unit.kind != UnitKind::Villager) {
                    continue;
                }
                let gap = distance(unit.position, a.position);
                let score = (gap, unit.player, unit.id);
                if distance(unit.position, center) <= sight && closest.is_none_or(|old| score < old)
                {
                    closest = Some(score);
                }
            }
        }
        closest.map(|(_, _, id)| id)
    }
}

const FLEE_TILES: u8 = 2;

pub(super) fn observer(a: &GameAnimal) -> Option<(PlayerId, TileCoord, u8)> {
    a.owner
        .filter(|_| a.hp > 0)
        .map(|p| (p, a.position.tile_floor(), a.kind.rules().los_tiles))
}

impl GameWorld {
    pub(crate) fn advance_wildlife(&mut self, changed: &mut Vec<EntityId>) {
        self.wildlife.stats = Default::default();
        let hunted = self.advance_hunters(changed);
        let hz = self.config.tick_hz;
        let ids = self
            .wildlife
            .due_animals((self.tick.0 % u64::from(hz)) as u32);
        self.passes
            .record(crate::game_world::Pass::WildlifeIds, ids.len());
        let mut nearby = Vec::new();
        let mut watches = Vec::new();
        let mut alarms = Vec::new();
        let mut stats = self.wildlife.stats;
        let mut neighbours = Neighbours::default();
        for id in ids {
            let Some(animal) = self.wildlife.animals.get(&id) else {
                continue;
            };
            let a = &animal.state;
            if a.hp == 0 {
                continue;
            }
            let active = self.wildlife.engaged.contains(&id);
            let center = if a.kind.is_predator() {
                animal.home
            } else {
                a.position
            };
            neighbours.load(&self.wildlife, cell(center));
            let live = neighbours.live > 0;
            watches.push((id, live && a.owner.is_none() && !a.kind.is_quarry()));
            if !live && !active {
                continue;
            }
            stats.candidate_pairs += neighbours.live as u32;
            stats.cells += 9;
            let mut nearest = neighbours.nearest(animal);
            if a.kind.is_predator() && (a.target.is_some() || neighbours.watched(center)) {
                nearest = self.wolf_target(animal, nearest);
            }
            if a.kind.is_prey()
                && a.task != AnimalTask::Fleeing
                && let Some(unit) = nearest.and_then(|id| self.unit(id))
            {
                alarms.push((id, unit.position));
            }
            let goal = if live
                && a.owner.is_none()
                && !a.kind.is_quarry()
                && !active
                && !hunted.contains(&id)
                && nearest.is_none()
            {
                self.grazing_goal(animal)
                    .filter(|_| neighbours.watched(center))
            } else {
                None
            };
            if active
                || nearest.is_some()
                || goal.is_some()
                || animal.cooldown > 0
                || (a.owner.is_some() && self.observer_stale(id, || observer(a)))
            {
                nearby.push((id, nearest, goal, live));
            }
        }
        for (id, near) in watches {
            self.wildlife.watch(id, hz, near);
        }
        for (id, threat) in alarms {
            self.frighten_deer(id, threat);
        }
        self.wildlife.stats = stats;
        for (id, target, goal, live) in nearby {
            let Some(mut a) = self
                .wildlife
                .animals
                .get(&id)
                .copied()
                .filter(|a| a.state.hp > 0)
            else {
                continue;
            };
            self.wildlife.stats.animal_steps += 1;
            a.state.moving = false;
            if hunted.contains(&id) {
                a.graze = None;
            }
            let old_cell = cell(a.state.position);
            let nearest = target.and_then(|u| self.unit(u)).filter(|u| u.hp > 0);
            let mut bitten = None;
            match a.state.kind.role() {
                aoe_core::AnimalRole::Herdable => {
                    if a.state.owner.is_none() {
                        a.state.owner = nearest.map(|u| u.player);
                    }
                    if a.state.owner.is_none() && a.herd.is_none() {
                        self.graze(&mut a, goal);
                    } else {
                        a.graze = None;
                    }
                    if let Some(destination) = a.herd {
                        let from = a.state.position;
                        if from != destination {
                            // A sheep led past a tree line or a building walks
                            // round it instead of stalling against it.
                            let tile = from.tile_floor();
                            let goal = destination.tile_floor();
                            let waypoint = if tile == goal
                                || self.straight_walk_open(from, destination)
                            {
                                destination
                            } else {
                                self.detour_first_tile(tile, goal, LED_SHEEP_EXPANSIONS)
                                    .and_then(|first| WorldPosition::from_tile_center(first).ok())
                                    .unwrap_or(destination)
                            };
                            self.move_animal(
                                &mut a,
                                i64::from(waypoint.x) - i64::from(from.x),
                                i64::from(waypoint.y) - i64::from(from.y),
                            );
                        }
                        if a.state.position == destination || !a.state.moving {
                            a.herd = None;
                            a.state.moving = false;
                        }
                    }
                }
                aoe_core::AnimalRole::Prey => {
                    a.state.task = AnimalTask::Idle;
                    if !live {
                        a.herd = None;
                    }
                    if let Some(to) = a.herd.take() {
                        let from = a.state.position;
                        if from != to {
                            self.move_animal(
                                &mut a,
                                i64::from(to.x - from.x),
                                i64::from(to.y - from.y),
                            );
                            a.state.task = AnimalTask::Fleeing;
                            if a.state.moving && a.state.position != to {
                                a.herd = Some(to);
                            }
                        }
                    } else {
                        self.graze(&mut a, goal);
                    }
                }
                aoe_core::AnimalRole::Predator => {
                    bitten = self.wolf_step(&mut a, target, goal, changed);
                }
                aoe_core::AnimalRole::Quarry => bitten = self.animal_attack(&mut a, changed),
            }
            let new_cell = cell(a.state.position);
            if a.graze.is_some()
                || a.returning
                || a.cooldown > 0
                || a.state.moving
                || a.state.target.is_some()
                || a.state.task == AnimalTask::Fleeing
                || a.herd.is_some()
            {
                self.wildlife.engaged.insert(id);
            } else {
                self.wildlife.engaged.remove(&id);
            }
            if old_cell != new_cell {
                self.unindex_animal(id, old_cell);
                self.wildlife.cells.entry(new_cell).or_default().insert(id);
            }
            self.wildlife.animals.insert(id, a);
            self.update_observer(id, observer(&a.state));
            if let Some(victim) = bitten {
                self.villager_strikes_back(victim, id);
            }
        }
        self.advance_carcasses();
    }

    pub(super) fn close_for_attack(&self, a: &mut StoredAnimal, position: WorldPosition) -> bool {
        a.state.task = AnimalTask::Attacking;
        a.state.facing = crate::game_world::facing_for(
            i64::from(position.x) - i64::from(a.state.position.x),
            i64::from(position.y) - i64::from(a.state.position.y),
            a.state.facing,
        );
        if distance(a.state.position, position) > radius(1) {
            a.state.task = AnimalTask::Idle;
            self.move_predator(a, position);
            return false;
        }
        a.herd = None;
        if a.cooldown > 0 {
            return false;
        }
        true
    }
    /// Bites or gores the animal's target; the unit that was hurt.
    pub(super) fn animal_attack(
        &mut self,
        a: &mut StoredAnimal,
        changed: &mut Vec<EntityId>,
    ) -> Option<EntityId> {
        let rules = a.state.kind.rules();
        a.cooldown = a.cooldown.saturating_sub(1);
        let target = a.state.target.and_then(|id| self.unit(id)).filter(|u| {
            u.hp > 0
                && !self.embarked(u.id)
                && !self.is_deserter(u.id)
                && (rules.chase_tiles == 0
                    || distance(u.position, a.home) <= radius(i64::from(rules.chase_tiles)))
        });
        let Some(target) = target else {
            a.state.target = None;
            a.state.task = AnimalTask::Idle;
            return None;
        };
        if !self.close_for_attack(a, target.position) {
            return None;
        }
        let &index = self.lookup.get(&target.id)?;
        let (melee, pierce) = self.unit_armour(target.id).unwrap_or_default();
        let unit = &mut self.units[index].state;
        unit.hp =
            unit.hp
                .saturating_sub(damage_dealt(rules.attack, DamageKind::Melee, melee, pierce));
        unit.last_hit = Some(HitRecord {
            attacker: a.state.id,
            tick: self.tick,
        });
        let (victim, killed, at) = (unit.player, unit.hp == 0, unit.position.tile_floor());
        self.combat.healing.notify(at);
        self.record_combat_hit(None, victim, false, killed);
        if killed {
            self.kill_unit_with_cause(
                index,
                crate::game_world::match_statistics::Death::UncreditedCombat,
            );
        }
        changed.push(self.units[index].state.id);
        a.cooldown = (self.config.tick_hz * rules.attack_period_centiseconds / 100).max(1);
        (!killed).then_some(target.id)
    }

    pub(super) fn move_animal(&self, a: &mut StoredAnimal, dx: i64, dy: i64) {
        a.state.facing = crate::game_world::facing_for(dx, dy, a.state.facing);
        let numerator =
            u64::from(a.state.kind.rules().speed_hundredths) * FIXED_SUBUNITS_PER_TILE as u64;
        let denominator = 100 * u64::from(self.config.tick_hz);
        a.speed_carry += numerator;
        let step = (a.speed_carry / denominator) as i64;
        a.speed_carry %= denominator;
        let length = i64::from(crate::game_path::segment_length(dx, dy));
        let step = step.min(length);
        let from = a.state.position;
        let to = WorldPosition::new(
            (i64::from(from.x) + dx * step / length) as i32,
            (i64::from(from.y) + dy * step / length) as i32,
        );
        // Small, bounded substeps also handle tick_hz == 1 without tunnelling.
        let count = (step / (i64::from(FIXED_SUBUNITS_PER_TILE) / 4) + 1).max(1);
        for n in 1..=count {
            let next = WorldPosition::new(
                from.x + ((i64::from(to.x - from.x) * n) / count) as i32,
                from.y + ((i64::from(to.y - from.y) * n) / count) as i32,
            );
            let old = a.state.position.tile_floor();
            let tile = next.tile_floor();
            if !self.config.valid_ground_position(next)
                || !self.tile_passable(tile)
                || !self.building_step_clear(old, tile)
                // A map's edge rule blocks a tile against itself: a step
                // inside one tile has no edge to cross.
                || (old != tile && !self.terrain.crossable(old, tile, self.config))
                || (old.x != tile.x
                    && old.y != tile.y
                    && (!self.tile_passable(aoe_core::TileCoord::new(old.x, tile.y))
                        || !self.tile_passable(aoe_core::TileCoord::new(tile.x, old.y))))
            {
                break;
            }
            a.state.position = next;
        }
        a.state.moving = a.state.position != from;
    }

    pub(super) fn unindex_animal(&mut self, id: EntityId, key: (i32, i32)) {
        if let Some(ids) = self.wildlife.cells.get_mut(&key) {
            ids.remove(&id);
            if ids.is_empty() {
                self.wildlife.cells.remove(&key);
            }
        }
    }
}

#[cfg(test)]
mod tests;
