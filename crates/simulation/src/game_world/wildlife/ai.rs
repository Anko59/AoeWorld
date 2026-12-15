use super::{
    AnimalKind, AnimalTask, CELL_TILES, CellUnit, GameAnimal, StoredAnimal, Wildlife, cell,
    distance, radius, unit_key,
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

    fn nearest(&self, animal: &StoredAnimal) -> Option<EntityId> {
        let a = &animal.state;
        let tiles = match a.kind {
            AnimalKind::Boar => return None,
            AnimalKind::Sheep if a.owner.is_some() => return None,
            // Close pressure starts a run. Once running, deer continue
            // while any unit stays within the full sight radius.
            AnimalKind::Deer if animal.herd.is_none() => FLEE_TILES,
            _ => a.kind.rules().sight_tiles,
        };
        let reach = i32::from(tiles) * FIXED_SUBUNITS_PER_TILE;
        let sight = i64::from(reach).pow(2);
        const WIDTH: i32 = CELL_TILES * FIXED_SUBUNITS_PER_TILE;
        let span = |p: i32| {
            p.saturating_sub(reach).div_euclid(WIDTH)..=p.saturating_add(reach).div_euclid(WIDTH)
        };
        let x_cells = span(a.position.x);
        let y_cells = span(a.position.y);
        let mut closest = None;
        for &((x, y), units) in &self.buckets[..self.len] {
            if !x_cells.contains(&x) || !y_cells.contains(&y) {
                continue;
            }
            for unit in units {
                if !unit.alive || (a.kind == AnimalKind::Wolf && unit.kind != UnitKind::Villager) {
                    continue;
                }
                let gap = distance(unit.position, a.position);
                let score = (gap, unit.player, unit.id);
                if gap <= sight && closest.is_none_or(|old| score < old) {
                    closest = Some(score);
                }
            }
        }
        closest.map(|(_, _, id)| id)
    }
}

const FLEE_TILES: u8 = 2;

fn observer(a: &GameAnimal) -> Option<(PlayerId, TileCoord, u8)> {
    a.owner
        .filter(|_| a.hp > 0)
        .map(|p| (p, a.position.tile_floor(), a.kind.rules().los_tiles))
}

impl GameWorld {
    pub(crate) fn advance_wildlife(&mut self, changed: &mut Vec<EntityId>) {
        self.wildlife.stats = Default::default();
        self.advance_hunters(changed);
        self.passes.record(
            crate::game_world::Pass::WildlifeIds,
            self.wildlife.animals.len(),
        );
        // Both indexes are ordered by ID. Merge ongoing actions into the
        // new reactions without building a second tree of idle neighbours.
        let mut engaged = self.wildlife.engaged.iter().copied().peekable();
        let mut nearby = Vec::new();
        let mut stats = self.wildlife.stats;
        let mut neighbours = Neighbours::default();
        for animal in self.wildlife.animals.values() {
            let a = &animal.state;
            let active = engaged.next_if_eq(&a.id).is_some();
            if a.hp == 0 {
                continue;
            }
            neighbours.load(&self.wildlife, cell(a.position));
            if neighbours.live == 0 {
                if active {
                    nearby.push((a.id, None));
                }
                continue;
            }
            stats.candidate_pairs += neighbours.live as u32;
            stats.cells += 9;
            let nearest = neighbours.nearest(animal);
            // A predator can still be cooling down after losing its target.
            // Conquest can change an idle sheep's observer without moving it.
            if active
                || nearest.is_some()
                || animal.cooldown > 0
                || (a.owner.is_some() && self.observer_stale(a.id, || observer(a)))
            {
                nearby.push((a.id, nearest));
            }
        }
        self.wildlife.stats = stats;
        for (id, nearest) in nearby {
            let Some(mut a) = self.wildlife.animals.get(&id).copied() else {
                continue;
            };
            self.wildlife.stats.animal_steps += 1;
            a.state.moving = false;
            let old_cell = cell(a.state.position);
            let nearest = nearest.and_then(|u| self.unit(u)).filter(|u| u.hp > 0);
            match a.state.kind {
                AnimalKind::Sheep => {
                    if a.state.owner.is_none() {
                        a.state.owner = nearest.map(|u| u.player);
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
                AnimalKind::Deer => {
                    a.state.task = AnimalTask::Idle;
                    if nearest.is_none() {
                        a.herd = None;
                    }
                    // Close pressure starts one short run. A bow-range hunter
                    // does not continually push prey beyond its own range.
                    if a.herd.is_none()
                        && let Some(unit) = nearest
                    {
                        let mut dx = i64::from(a.state.position.x) - i64::from(unit.position.x);
                        let dy = i64::from(a.state.position.y) - i64::from(unit.position.y);
                        if dx == 0 && dy == 0 {
                            dx = 1;
                        }
                        let length = i64::from(crate::game_path::segment_length(dx, dy));
                        let stride = 2 * i64::from(FIXED_SUBUNITS_PER_TILE);
                        a.herd = Some(WorldPosition::new(
                            (i64::from(a.state.position.x) + dx * stride / length) as i32,
                            (i64::from(a.state.position.y) + dy * stride / length) as i32,
                        ));
                    }
                    if let Some(to) = a.herd {
                        let from = a.state.position;
                        self.move_animal(
                            &mut a,
                            i64::from(to.x) - i64::from(from.x),
                            i64::from(to.y) - i64::from(from.y),
                        );
                        a.state.task = AnimalTask::Fleeing;
                        if a.state.position == to || !a.state.moving {
                            a.herd = None;
                        }
                    }
                }
                AnimalKind::Wolf => {
                    if a.state
                        .target
                        .and_then(|id| self.unit(id))
                        .is_none_or(|u| u.hp == 0 || self.embarked(u.id))
                    {
                        a.state.target = nearest.map(|u| u.id);
                    }
                    self.animal_attack(&mut a, changed);
                }
                AnimalKind::Boar => self.animal_attack(&mut a, changed),
            }
            let new_cell = cell(a.state.position);
            if a.state.target.is_some() || a.state.task == AnimalTask::Fleeing || a.herd.is_some() {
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
        }
        self.advance_carcasses();
    }

    fn animal_attack(&mut self, a: &mut StoredAnimal, changed: &mut Vec<EntityId>) {
        let rules = a.state.kind.rules();
        a.cooldown = a.cooldown.saturating_sub(1);
        let target = a.state.target.and_then(|id| self.unit(id)).filter(|u| {
            u.hp > 0
                && !self.embarked(u.id)
                && (rules.chase_tiles == 0
                    || distance(u.position, a.home) <= radius(i64::from(rules.chase_tiles)))
        });
        let Some(target) = target else {
            a.state.target = None;
            a.state.task = AnimalTask::Idle;
            return;
        };
        a.state.task = AnimalTask::Attacking;
        a.state.facing = crate::game_world::facing_for(
            i64::from(target.position.x) - i64::from(a.state.position.x),
            i64::from(target.position.y) - i64::from(a.state.position.y),
            a.state.facing,
        );
        if distance(a.state.position, target.position) > radius(1) {
            a.state.task = AnimalTask::Idle;
            self.move_predator(a, target.position);
            return;
        }
        a.herd = None;
        if a.cooldown > 0 {
            return;
        }
        let Some(&index) = self.lookup.get(&target.id) else {
            return;
        };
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
            self.kill_unit(index);
        }
        changed.push(self.units[index].state.id);
        a.cooldown = (self.config.tick_hz * rules.attack_period_centiseconds / 100).max(1);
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
