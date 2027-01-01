use super::{GameWorld, GameWorldError};
mod stream;
pub(super) use stream::Stream;
#[cfg(test)]
mod tests;

fn movement_error_code(error: GameWorldError) -> u8 {
    match error {
        GameWorldError::InvalidConfig(error) => match error {
            aoe_core::CoordinateError::NegativeTile => 1,
            aoe_core::CoordinateError::Overflow => 2,
            aoe_core::CoordinateError::InvalidDimensions => 3,
            aoe_core::CoordinateError::InvalidSimulationConfig => 4,
        },
        GameWorldError::InvalidPosition => 5,
        GameWorldError::Unreachable => 6,
        GameWorldError::PathBudgetExceeded => 7,
        GameWorldError::UnknownEntity => 8,
        GameWorldError::StartSearchLimit => 9,
        GameWorldError::EntityIdExhausted => 10,
        GameWorldError::InvalidTerrain => 11,
        GameWorldError::Environment(error) => {
            20 + match error {
                aoe_map::EnvironmentPageError::Missing => 0,
                aoe_map::EnvironmentPageError::Corrupt => 1,
                aoe_map::EnvironmentPageError::Unavailable => 2,
                aoe_map::EnvironmentPageError::Cancelled => 3,
                aoe_map::EnvironmentPageError::Invalid => 4,
            }
        }
    }
}

/// Units per digest block of `canonical_hash`. Part of the hash's definition.
const UNIT_BLOCK: usize = 1024;

impl GameWorld {
    fn hash_unit_with_checkpoints(
        &self,
        hash: &mut Stream<'_>,
        unit: &super::StoredUnit,
        mut checkpoint: impl FnMut(usize, &mut Stream<'_>),
    ) {
        hash.update(&unit.state.id.0.to_le_bytes());
        self.ranks.hash_file(unit.state.id, hash);
        hash.update(&self.collisions.sampling_slot(unit.state.id).to_le_bytes());
        let wildlife_slot = match unit.wildlife_slot {
            usize::MAX => u64::MAX,
            slot => slot as u64,
        };
        hash.update(&wildlife_slot.to_le_bytes());
        hash.update(&unit.state.player.0.to_le_bytes());
        hash.update(&unit.state.position.x.to_le_bytes());
        hash.update(&unit.state.position.y.to_le_bytes());
        hash.update(&unit.state.previous_position.x.to_le_bytes());
        hash.update(&unit.state.previous_position.y.to_le_bytes());
        hash.update(&(unit.state.kind as u16).to_le_bytes());
        if let Some(root) = unit.state.upgrade_origin {
            hash.update(&(root as u16).to_le_bytes());
        }
        hash.update(&[
            unit.state.moving as u8,
            unit.state.planning as u8,
            unit.state.facing as u8,
            unit.state.task as u8,
        ]);
        hash.update(&[u8::from(unit.state.auto_scout)]);
        hash.update(&[unit.state.stance as u8]);
        hash.update(&unit.next_hit_tick.to_le_bytes());
        hash.update(&unit.state.hp.to_le_bytes());
        hash.update(&unit.state.max_hp.to_le_bytes());
        hash.update(
            &unit
                .state
                .attack_target
                .map_or(u32::MAX, |id| id.0)
                .to_le_bytes(),
        );
        hash.hit(unit.state.last_hit);
        hash.update(&[unit.state.death_hunt.map_or(u8::MAX, |k| k as u8)]);
        hash.update(
            &unit
                .state
                .death_tick
                .map_or(u64::MAX, |t| t.0)
                .to_le_bytes(),
        );
        if let Some(load) = unit.state.carried {
            hash.update(&[1, load.kind as u8]);
            hash.update(&load.amount.to_le_bytes());
        } else {
            hash.update(&[0]);
        }
        checkpoint(0, hash);
        if let Some(order) = unit.order {
            hash.update(&order.origin.x.to_le_bytes());
            hash.update(&order.origin.y.to_le_bytes());
            hash.update(&order.destination.x.to_le_bytes());
            hash.update(&order.destination.y.to_le_bytes());
            hash.update(&order.waypoint.x.to_le_bytes());
            hash.update(&order.waypoint.y.to_le_bytes());
            hash.update(&order.target_tile.x.to_le_bytes());
            hash.update(&order.target_tile.y.to_le_bytes());
            hash.update(&order.segment_length.to_le_bytes());
            hash.update(&order.travelled.to_le_bytes());
            hash.update(&order.speed_carry.to_le_bytes());
        } else {
            hash.update(&[0; 48]);
        }
        checkpoint(1, hash);
        hash.update(&(unit.route.len() as u64).to_le_bytes());
        for tile in &unit.route {
            hash.update(&tile.x.to_le_bytes());
            hash.update(&tile.y.to_le_bytes());
        }
        hash.update(&[u8::from(unit.fast_route_tried)]);
        checkpoint(2, hash);
        if let Some(obstruction) = unit.obstruction {
            hash.update(&[1]);
            hash.update(&obstruction.goal.x.to_le_bytes());
            hash.update(&obstruction.goal.y.to_le_bytes());
            hash.update(&obstruction.remaining.to_le_bytes());
            hash.update(&obstruction.blocked.to_le_bytes());
            hash.update(&obstruction.side.to_le_bytes());
            hash.update(&obstruction.last_tick.to_le_bytes());
            hash.update(&obstruction.search_tick.to_le_bytes());
            hash.update(&obstruction.pass_until.to_le_bytes());
        } else {
            hash.update(&[0]);
        }
        match unit.unreachable_memo {
            None => hash.update(&[0]),
            Some((from, to, at)) => {
                hash.update(&[1]);
                for value in [from.x, from.y, to.x, to.y] {
                    hash.update(&value.to_le_bytes());
                }
                hash.update(&at.to_le_bytes())
            }
        };
        checkpoint(3, hash);
        if let Some(planner) = &unit.planner {
            hash.update(&[1]);
            planner.update_hash(hash.flush());
        } else {
            hash.update(&[0]);
        }
        checkpoint(4, hash);
        if let Some(error) = unit.last_movement_error {
            hash.update(&[1, movement_error_code(error)]);
        } else {
            hash.update(&[0, 0]);
        }
        checkpoint(5, hash);
    }

    /// Compact cumulative fingerprints of each unit's state, in storage order.
    /// The last pair gives retained route work and expansions for diagnosis.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn unit_hash_checkpoints(&self) -> Vec<(u32, [u64; 6], [u32; 2])> {
        let mut digest = blake3::Hasher::new();
        let mut stream = Stream::new(&mut digest);
        self.units
            .iter()
            .map(|unit| {
                stream.flush().reset();
                let mut sections = [0; 6];
                self.hash_unit_with_checkpoints(&mut stream, unit, |index, hash| {
                    let digest = hash.flush().finalize();
                    let mut short = [0; 8];
                    short.copy_from_slice(&digest.as_bytes()[..8]);
                    sections[index] = u64::from_le_bytes(short);
                });
                let planner = unit
                    .planner
                    .as_ref()
                    .map_or([0, 0], |planner| [planner.work(), planner.expansions()]);
                (unit.state.id.0, sections, planner)
            })
            .collect()
    }

    /// Post-tick routing progress, for the units currently retaining a search.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn unit_route_diagnostics(&self) -> Vec<(u32, String)> {
        self.units
            .iter()
            .filter_map(|unit| {
                let planner = unit.planner.as_ref()?;
                let state = unit.state;
                let tile = state.position.tile_floor();
                let caller = unit.route_caller.map(|at| (at.file(), at.line()));
                let detail = format!(
                    "{:?} seat {} at ({},{}), {:?}, moving {}, planning {}, issuer {:?}, caller {caller:?}, {}",
                    state.kind, state.player.0, tile.x, tile.y, state.task, state.moving,
                    state.planning, unit.route_issuer, planner.replay_progress()
                );
                Some((state.id.0, detail))
            })
            .collect()
    }
}

impl GameWorld {
    pub fn canonical_hash(&self) -> [u8; 32] {
        self.hash_with_checkpoints(|_, _| {})
    }

    /// Record cumulative hashes to locate the first part of the world that
    /// differs between two replays. The returned canonical hash is unchanged.
    pub fn canonical_hash_with_checkpoints(
        &self,
        mut record: impl FnMut(&'static str, [u8; 32]),
    ) -> [u8; 32] {
        self.hash_with_checkpoints(|section, hash| record(section, *hash.finalize().as_bytes()))
    }

    fn hash_with_checkpoints(
        &self,
        mut checkpoint: impl FnMut(&'static str, &blake3::Hasher),
    ) -> [u8; 32] {
        let mut hash = blake3::Hasher::new();
        hash.update(&self.config.width_tiles.to_le_bytes());
        hash.update(&self.config.height_tiles.to_le_bytes());
        hash.update(&self.config.seed.0.to_le_bytes());
        hash.update(&self.config.tick_hz.to_le_bytes());
        hash.update(&self.config.move_speed_subunits_per_tick.to_le_bytes());
        hash.update(
            &self
                .config
                .move_speed_subunits_per_tick_denominator
                .to_le_bytes(),
        );
        hash.update(&self.tick.0.to_le_bytes());
        for (index, seat) in self
            .economy
            .civilisations
            .iter()
            .enumerate()
            .filter_map(|(index, seat)| Some((index, seat.as_ref()?)))
        {
            hash.update(b"civilisation");
            hash.update(&(index as u16).to_le_bytes());
            hash.update(&seat.digest);
        }
        checkpoint("world setup", &hash);
        if !self.economy.harvest_progress.is_empty() {
            hash.update(b"harvest progress");
            for ((player, source), progress) in &self.economy.harvest_progress {
                hash.update(&player.0.to_le_bytes());
                hash.update(&[*source]);
                progress.update_hash(&mut hash);
            }
        }
        if !self.economy.combat_reward_remainders.is_empty() {
            hash.update(b"combat reward remainders");
            for (player, remainders) in &self.economy.combat_reward_remainders {
                hash.update(&player.0.to_le_bytes());
                for remainder in remainders {
                    hash.update(&remainder.to_le_bytes());
                }
            }
        }
        checkpoint("civilisation economy balances", &hash);
        hash.update(&(self.planning_cursor as u64).to_le_bytes());
        checkpoint("movement scheduling", &hash);
        for (id, due) in &self.restored_routes {
            hash.update(&id.0.to_le_bytes());
            hash.update(&due.to_le_bytes());
        }
        hash.update(&self.planning_budget.unwrap_or(u32::MAX).to_le_bytes());
        checkpoint("route scheduling", &hash);
        hash.update(&self.fast_route_budget.unwrap_or(u32::MAX).to_le_bytes());
        checkpoint("navigation allowance", &hash);
        self.terrain.update_mutable_state_hash(&mut hash);
        self.economy.resource_recovery.hash(&mut hash);
        checkpoint("terrain and resources", &hash);
        hash.update(&self.next_entity_id.to_le_bytes());
        checkpoint("entity allocation", &hash);
        self.economy.update_hash(&mut hash, self.tick.0);
        if !self.economy.commuting.is_empty() {
            hash.update(b"commuting");
            hash.update(&(self.economy.commuting.len() as u64).to_le_bytes());
            for (id, (due, pos)) in &self.economy.commuting {
                hash.update(&id.0.to_le_bytes());
                hash.update(&due.to_le_bytes());
                hash.update(&pos.x.to_le_bytes());
                hash.update(&pos.y.to_le_bytes());
            }
        }
        checkpoint("economy", &hash);
        self.economy.offices.hash(&mut hash);
        checkpoint("offices", &hash);
        self.economy.navy.hash(&mut hash);
        self.economy.office_income.hash(&mut hash);
        checkpoint("navy and office income", &hash);
        self.combat.update_hash(&mut hash);
        checkpoint("combat", &hash);
        self.diplomacy.hash(self.tick.0, &mut hash);
        self.wildlife.update_hash(&mut hash);
        self.hash_relics(&mut hash);
        checkpoint("diplomacy, wildlife and relics", &hash);
        self.vision.update_hash(&mut hash);
        checkpoint("sight", &hash);
        // Units are hashed in fixed blocks on worker threads and the block
        // digests are folded in index order, so the result never depends on
        // the thread count.
        hash.update(&(self.units.len() as u64).to_le_bytes());
        checkpoint("unit count", &hash);
        for digest in super::parallel::par_map_each(
            &self.units.chunks(UNIT_BLOCK).collect::<Vec<_>>(),
            |block| {
                let mut hash = blake3::Hasher::new();
                let mut stream = Stream::new(&mut hash);
                for unit in *block {
                    self.hash_unit_with_checkpoints(&mut stream, unit, |_, _| {});
                }
                *stream.flush().finalize().as_bytes()
            },
        ) {
            hash.update(&digest);
            checkpoint("unit block", &hash);
        }
        if !self.move_queues.is_empty() {
            hash.update(b"player move queues\0");
            hash.update(&(self.move_queues.len() as u64).to_le_bytes());
            for (id, queue) in &self.move_queues {
                hash.update(&id.0.to_le_bytes());
                let length = queue.pending.len() as u64;
                hash.update(
                    &(length | (u64::from(queue.continuing_after_building) << 63)).to_le_bytes(),
                );
                for marker in &queue.pending {
                    let (point, attack_move) = marker.leg();
                    hash.update(&point.x.to_le_bytes());
                    hash.update(&point.y.to_le_bytes());
                    hash.update(&[u8::from(attack_move)]);
                }
            }
        }
        self.hash_formations(&mut hash);
        self.yields.update_hash(&mut hash);
        checkpoint("move queues and formations", &hash);
        let sergeants: Vec<_> = self
            .units
            .iter()
            .filter(|u| u.state.sergeant)
            .map(|u| u.state.id)
            .collect();
        if !sergeants.is_empty() {
            hash.update(b"sergeants");
            hash.update(&(sergeants.len() as u64).to_le_bytes());
            for id in sergeants {
                hash.update(&id.0.to_le_bytes());
            }
        }
        checkpoint("sergeants", &hash);
        *hash.finalize().as_bytes()
    }

    pub fn canonical_hash_hex(&self) -> String {
        self.canonical_hash()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}
