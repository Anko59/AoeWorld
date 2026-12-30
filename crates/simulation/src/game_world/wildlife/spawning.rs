pub(super) mod habitat;
mod regions;
use super::{AnimalKind, AnimalTask, GameAnimal, HERD_RECRUIT_ID_START, StoredAnimal, cell};
use crate::game_world::snapshot::AnimalRecord;
use crate::{EconomyError, GameWorld};
use aoe_core::{EntityId, TileCoord, WorldPosition};

impl StoredAnimal {
    pub(super) fn record(&self) -> AnimalRecord {
        AnimalRecord {
            id: self.state.id,
            kind: self.state.kind,
            owner: self.state.owner,
            hp: self.state.hp,
            hp_quarters: self.hp_quarters,
            position: self.state.position,
            food_remaining: self.state.food_remaining,
            facing: self.state.facing,
            home: self.home,
            graze: self.graze,
            returning: self.returning,
            speed_carry: self.speed_carry,
        }
    }
}

impl GameWorld {
    pub(crate) fn transfer_conquered_herds(
        &mut self,
        from: aoe_core::PlayerId,
        to: aoe_core::PlayerId,
    ) {
        let mut eyes = Vec::new();
        for (&id, animal) in &mut self.wildlife.animals {
            if animal.state.owner == Some(from) {
                animal.state.owner = Some(to);
                animal.herd = None;
                animal.speed_carry = 0;
                animal.state.moving = false;
                self.wildlife.engaged.insert(id);
                eyes.push((id, super::ai::observer(&animal.state)));
            }
        }
        for (id, eye) in eyes {
            self.update_observer(id, eye);
        }
    }

    /// Living animals as a save keeps them (`carcass_records` has the dead).
    pub(crate) fn animal_records(&self) -> Vec<AnimalRecord> {
        self.animal_records_of(|_| true)
    }

    pub(super) fn animal_records_of(
        &self,
        include: impl Fn(AnimalKind) -> bool,
    ) -> Vec<AnimalRecord> {
        self.wildlife
            .animals
            .values()
            .filter(|a| a.state.hp > 0 && a.state.death_tick.is_none() && include(a.state.kind))
            .map(StoredAnimal::record)
            .collect()
    }

    /// Puts a saved animal back at its own identity (the next allocation).
    pub(crate) fn restore_animal(&mut self, record: &AnimalRecord) -> bool {
        self.place_saved_animal(record, None, true) == Some(record.id)
    }

    pub(super) fn restore_map_animal(&mut self, record: &AnimalRecord) -> Option<EntityId> {
        // The starting kit reserved its ordinary ids before being removed.
        // Reuse those slots. Allocate a compact id for later ordinary animals
        // or when the recreated village occupies the old slot.
        let reserved = (u64::from(record.id.0) < self.next_entity_id
            && !self.lookup.contains_key(&record.id)
            && self.building(record.id).is_none()
            && self.animal(record.id).is_none())
        .then_some(record.id);
        let id = self.place_saved_animal(record, reserved, false)?;
        if let Some(owner) = record.owner {
            let tile = self.animal(id)?.position.tile_floor();
            self.update_observer(id, Some((owner, tile, record.kind.rules().los_tiles)));
        }
        Some(id)
    }

    pub(super) fn place_saved_animal(
        &mut self,
        record: &AnimalRecord,
        reserved: Option<EntityId>,
        preserve_position: bool,
    ) -> Option<EntityId> {
        let recruit = record.id.0 >= HERD_RECRUIT_ID_START;
        if recruit {
            self.wildlife.next_herd_recruit = record.id.0 - HERD_RECRUIT_ID_START;
        }
        let home = record.position.tile_floor();
        // A building can go up over a living animal. Restoring the same game
        // keeps that contact and its sight. Imported map herds need a free site.
        let mut spawned = if preserve_position && self.saved_animal_can_stay(record.position) {
            self.insert_animal(record.kind, record.position, recruit, reserved)
        } else {
            self.spawn_animal_in(record.kind, record.position, recruit, reserved)
        };
        // Find the nearest open tile if the original pose cannot be used.
        for radius in 1..=12_i32 {
            if spawned.is_ok() {
                break;
            }
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    if spawned.is_ok() || (dx.abs() != radius && dy.abs() != radius) {
                        continue;
                    }
                    let tile = aoe_core::TileCoord::new(home.x + dx, home.y + dy);
                    if let Ok(at) = WorldPosition::from_tile_center(tile) {
                        spawned = self.spawn_animal_in(record.kind, at, recruit, reserved);
                    }
                }
            }
        }
        let id = spawned.ok()?;
        // Its saved home may lie in another range than where it stands.
        self.unlist_animal(id);
        if let Some(animal) = self.wildlife.animals.get_mut(&id) {
            animal.state.owner = record.owner;
            animal.state.hp = record.hp;
            animal.hp_quarters = record.hp_quarters;
            animal.state.food_remaining = record.food_remaining;
            animal.state.facing = record.facing;
            animal.home = record.home;
            if preserve_position {
                animal.speed_carry = record.speed_carry % (100 * u64::from(self.config.tick_hz));
                // A walk home may be long: away from a new building.
                animal.graze = record.graze.filter(|&to| {
                    self.config.valid_ground_position(to)
                        && (to == record.home
                            || super::distance(to, animal.state.position) <= super::radius(2))
                });
                animal.returning = record.returning && record.kind.is_predator();
                if animal.graze.is_some() || animal.returning {
                    self.wildlife.engaged.insert(id);
                }
            }
        }
        self.list_animal(id);
        Some(id)
    }
    fn saved_animal_can_stay(&self, position: WorldPosition) -> bool {
        if !self.config.valid_ground_position(position) {
            return false;
        }
        let tile = position.tile_floor();
        match &self.terrain {
            crate::Terrain::Uniform(_) => true,
            crate::Terrain::Map { generator, overlay } => {
                // The overlay also holds structures. Check the original ground
                // and any bridge deck so a new blocker cannot move the animal.
                overlay.bridge_connections(tile).is_some()
                    || generator
                        .walk_at_with_cancel(tile, &|| false)
                        .is_ok_and(|cell| cell.is_some_and(|cell| cell.passable))
            }
        }
    }

    /// A place a little off the middle of its tile, so herds do not stand in rows.
    pub(super) fn herd_place(&self, tile: TileCoord) -> Option<WorldPosition> {
        let at = WorldPosition::from_tile_center(tile).ok()?;
        let roll = self.start_roll(tile, 217);
        // A quarter tile at most: on the edge of the world that is still ground.
        let off = |bits: u64| (bits % 513) as i32 - 256;
        Some(WorldPosition::new(at.x + off(roll), at.y + off(roll >> 32)))
    }

    /// A wild animal placed this way adds to the numbers of its land.
    pub fn spawn_animal(
        &mut self,
        kind: AnimalKind,
        at: WorldPosition,
    ) -> Result<EntityId, EconomyError> {
        let id = self.spawn_animal_in(kind, at, false, None)?;
        self.count_wildlife(&[id]);
        Ok(id)
    }

    pub(super) fn spawn_herd_recruit(
        &mut self,
        kind: AnimalKind,
        at: WorldPosition,
    ) -> Result<EntityId, EconomyError> {
        self.spawn_animal_in(kind, at, true, None)
    }

    pub(crate) fn animal_hp_quarters_mut(&mut self, id: EntityId) -> Option<&mut u8> {
        self.wildlife
            .animals
            .get_mut(&id)
            .map(|a| &mut a.hp_quarters)
    }

    fn spawn_animal_in(
        &mut self,
        kind: AnimalKind,
        at: WorldPosition,
        recruit: bool,
        reserved: Option<EntityId>,
    ) -> Result<EntityId, EconomyError> {
        if !self.config.valid_ground_position(at)
            || !self.tile_passable(at.tile_floor())
            || (kind.is_predator() && !self.animal_spawn_open(at.tile_floor()))
        {
            return Err(crate::GameWorldError::InvalidPosition.into());
        }
        self.insert_animal(kind, at, recruit, reserved)
    }

    fn insert_animal(
        &mut self,
        kind: AnimalKind,
        at: WorldPosition,
        recruit: bool,
        reserved: Option<EntityId>,
    ) -> Result<EntityId, EconomyError> {
        let id = if let Some(id) = reserved {
            id
        } else if recruit {
            let id = HERD_RECRUIT_ID_START
                .checked_add(self.wildlife.next_herd_recruit)
                .filter(|&id| id < u32::MAX)
                .ok_or(crate::GameWorldError::EntityIdExhausted)?;
            self.wildlife.next_herd_recruit += 1;
            EntityId(id)
        } else {
            self.allocate_entity_id()?
        };
        self.wildlife.animals.insert(
            id,
            StoredAnimal {
                state: GameAnimal {
                    id,
                    kind,
                    owner: None,
                    hp: kind.rules().hp,
                    position: at,
                    task: AnimalTask::Idle,
                    food_remaining: kind.rules().food,
                    target: None,
                    facing: crate::game_world::facing::first(id),
                    moving: false,
                    death_tick: None,
                },
                home: at,
                graze: None,
                returning: false,
                hp_quarters: 0,
                cooldown: 0,
                speed_carry: 0,
                decay_carry: 0,
                herd: None,
            },
        );
        self.wildlife.wake_animal(id);
        self.wildlife.cells.entry(cell(at)).or_default().insert(id);
        self.list_animal(id);
        Ok(id)
    }

    #[cfg(test)]
    pub(crate) fn remove_animals(&mut self, kind: AnimalKind) {
        self.remove_animals_matching(|found| found == kind);
    }

    /// Drop the animals of one kind from the village kit and their indices.
    pub(crate) fn remove_animals_matching(&mut self, matches: impl Fn(AnimalKind) -> bool) {
        let found: Vec<_> = self
            .wildlife
            .animals
            .iter()
            .filter(|(_, a)| matches(a.state.kind))
            .map(|(id, a)| (*id, cell(a.state.position)))
            .collect();
        for (id, key) in found {
            // Removed on purpose: it leaves the numbers, so it never wakes again.
            if let Some((range, kind)) = self.unlist_animal(id) {
                self.wildlife.ranges.forget(range, kind);
            }
            self.drop_animal(id, key);
        }
    }

    pub(super) fn drop_animal(&mut self, id: EntityId, key: (i32, i32)) {
        self.unlist_animal(id);
        self.wildlife.forget_animal(id, self.config.tick_hz);
        self.wildlife.animals.remove(&id);
        self.wildlife.engaged.remove(&id);
        self.update_observer(id, None);
        self.unindex_animal(id, key);
    }

    /// The terrain generator has no animal hooks. A bounded local kit is
    /// placed after the resource kit without changing terrain or collision.
    /// Returns how many guaranteed boar/deer herds (food the village is owed)
    /// could not be placed in full, so the caller can report a partial start.
    pub(crate) fn initialize_wildlife(&mut self, center: TileCoord, root: TileCoord) -> usize {
        let mut pending = Vec::new();
        let mut kit = regions::Kit::default();
        let mut short_herds = 0;
        let region = self.animal_start_region(center, root);
        let mut used = std::collections::BTreeSet::new();
        let extra_boar = self.start_roll(center, 200).is_multiple_of(2);
        let mut sheep_anchors = Vec::new();
        // Keep the opening food allotment. The nearest flock is immediately
        // useful while discovery of both outlying flocks rewards scouting.
        for (salt, kind, founders, recruits, min, max) in [
            (
                210,
                AnimalKind::Sheep,
                if extra_boar { 3 } else { 4 },
                0,
                3_u64,
                8_u64,
            ),
            (214, AnimalKind::Sheep, 2, 0, 10, 14),
            (215, AnimalKind::Sheep, 2, 0, 15, 20),
            (
                211,
                AnimalKind::Boar,
                if extra_boar { 3 } else { 2 },
                1,
                9,
                15,
            ),
            (
                212,
                AnimalKind::Deer,
                if extra_boar { 2 } else { 4 },
                2,
                9,
                15,
            ),
            (213, AnimalKind::Wolf, 1, 0, 16, 20),
        ] {
            let distance = |t: TileCoord, c: TileCoord| {
                u64::from(t.x.abs_diff(c.x)).pow(2) + u64::from(t.y.abs_diff(c.y)).pow(2)
            };
            let mut candidates: Vec<_> = region
                .iter()
                .copied()
                .filter(|tile| {
                    (min.pow(2)..=max.pow(2)).contains(&distance(*tile, center))
                        && self.tile_free(*tile)
                        && (!kind.is_predator() || self.animal_spawn_open(*tile))
                })
                .collect();
            let salt = self.start_roll(center, salt);
            if kind.is_herdable() {
                candidates.retain(|tile| !self.living_animal_at(*tile) && !used.contains(tile));
                if candidates.len() < founders {
                    // Narrow starts can borrow legal ground from an adjacent
                    // band. Keep the flock within the same scouting radius.
                    let mut nearby: Vec<_> = region
                        .iter()
                        .copied()
                        .filter(|tile| {
                            (9..=400).contains(&distance(*tile, center))
                                && self.tile_free(*tile)
                                && !used.contains(tile)
                                && !self.living_animal_at(*tile)
                                && !candidates.contains(tile)
                        })
                        .collect();
                    nearby.sort_unstable_by_key(|&tile| {
                        let gap = distance(tile, center);
                        (
                            gap.saturating_sub(max.pow(2))
                                .max(min.pow(2).saturating_sub(gap)),
                            self.start_roll(tile, salt),
                        )
                    });
                    candidates.extend(nearby.into_iter().take(founders - candidates.len()));
                }
            }
            candidates.sort_by_key(|tile| self.start_roll(*tile, salt));
            let guaranteed = kind.huntable();
            // Prefer a tight flock clear of the previous anchors. A narrow
            // strip of land can still hold a flock if it has enough legal tiles.
            let anchor = if kind.is_herdable() {
                let legal = candidates
                    .iter()
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>();
                let patch = |at: TileCoord| {
                    (-2..=2).flat_map(move |dy| {
                        (-2..=2).filter_map(move |dx| {
                            (dx * dx + dy * dy <= 5).then_some(TileCoord::new(at.x + dx, at.y + dy))
                        })
                    })
                };
                candidates
                    .iter()
                    .copied()
                    .find(|&tile| {
                        sheep_anchors.iter().all(|&old| distance(tile, old) >= 36)
                            && patch(tile)
                                .filter(|other| legal.contains(other))
                                .take(founders)
                                .count()
                                == founders
                    })
                    .or_else(|| candidates.first().copied())
            } else {
                candidates.first().copied()
            };
            let Some(anchor) = anchor else {
                short_herds += usize::from(guaranteed);
                continue;
            };
            if kind.is_herdable() {
                sheep_anchors.push(anchor);
                candidates
                    .sort_by_key(|tile| (distance(*tile, anchor), self.start_roll(*tile, salt)));
            } else {
                candidates.sort_by_key(|tile| {
                    distance(*tile, anchor) * 8 + self.start_roll(*tile, salt) % 64
                });
            }
            let mut members = Vec::new();
            for tile in candidates
                .iter()
                .copied()
                .filter(|tile| !used.contains(tile))
                .take(founders)
                .collect::<Vec<_>>()
            {
                if let Some(at) = self.herd_place(tile)
                    && let Ok(id) = self.spawn_animal_in(kind, at, false, None)
                {
                    used.insert(tile);
                    members.push(id);
                }
            }
            if guaranteed {
                pending.push((kind, founders + recruits, members, candidates));
            } else {
                kit.record(kind, members);
            }
        }
        // Place the core wildlife of each village first. The additional game
        // can only use ground that those animals did not already claim.
        for (kind, target, mut members, candidates) in pending {
            for &tile in &candidates {
                if members.len() == target {
                    break;
                }
                if !used.contains(&tile)
                    && !self.living_animal_at(tile)
                    && let Some(at) = self.herd_place(tile)
                    && let Ok(id) = self.spawn_herd_recruit(kind, at)
                {
                    used.insert(tile);
                    members.push(id);
                }
            }
            short_herds += usize::from(members.len() < target);
            if kind.is_prey() {
                kit.spare = candidates;
            }
            kit.record(kind, members);
        }
        kit.settle(self, center);
        short_herds
    }
}
