use super::{Facing, GameUnit, GameWorld, GameWorldError, StoredUnit, UnitKind, UnitTask};
use aoe_core::{ChunkCoord, EntityId, PlayerId, WorldPosition};
use std::collections::VecDeque;

impl GameWorld {
    /// In control trials the same officer fights as an ordinary unit without directing the army.
    #[cfg(feature = "bench-fixtures")]
    pub fn stage_without_command(&mut self, officer: EntityId) {
        self.forget_captain(officer);
    }

    /// A staged realm knows everything its civilisation teaches in the ages before its own.
    /// Call it after the age is set and before its soldiers stand on the map.
    #[cfg(feature = "bench-fixtures")]
    pub fn stage_learned(&mut self, player: PlayerId) {
        let Some(age) = self.player_economy(player).map(|e| e.age) else {
            return;
        };
        let rules = self.civilisation_rules(player);
        let techs: Vec<_> = crate::civilisation::Catalogue(rules)
            .technologies()
            .filter(|rule| rule.age < age && rule.tech != crate::Tech::Spies)
            .filter(|rule| rules.is_none_or(|own| own.tech_available(rule.tech)))
            .map(|rule| rule.tech)
            .collect();
        for tech in techs {
            let known = self.player_economy(player).map_or(0, |e| e.researched);
            if known & tech.bit() == 0 {
                self.complete_research(player, tech, &mut Vec::new());
            }
        }
    }

    /// Nightly fixture: fill missing seats at an AI frontier. Stage lists omit
    /// officials sheltered inside buildings. Use the same arrival as a restore.
    #[cfg(feature = "bench-fixtures")]
    pub fn stage_court(&mut self, player: PlayerId, town: EntityId) -> Result<(), GameWorldError> {
        let b = self
            .building(town)
            .filter(|b| {
                b.player == player && b.kind == crate::BuildingKind::TownCenter && b.is_complete()
            })
            .ok_or(GameWorldError::UnknownEntity)?;
        let at = b.footprint.min;
        let position =
            WorldPosition::from_tile_center(at).map_err(|_| GameWorldError::InvalidPosition)?;
        let steward = self.steward_reserved(&b, None);
        let governor = self
            .economy
            .provinces
            .at(at)
            .is_none_or(|province| self.province_claimed(player, province, None));
        for (kind, present) in [
            (UnitKind::King, self.king(player).is_some()),
            (UnitKind::Governor, governor),
            (UnitKind::Steward, steward),
        ] {
            if present {
                continue;
            }
            let b = self.building(town).ok_or(GameWorldError::UnknownEntity)?;
            if b.garrison.len() >= usize::from(self.building_garrison_capacity(&b)) {
                break;
            }
            let id = self.spawn_placed(player, kind, position)?;
            if !self.shelter_restored(id, town, Default::default()) {
                return Err(GameWorldError::UnknownEntity);
            }
        }
        Ok(())
    }

    /// Nightly fixture. Seat a mixed company on an empty transport at sea.
    #[cfg(feature = "bench-fixtures")]
    pub fn stage_landing_party(
        &mut self,
        ship: EntityId,
        roster: &[UnitKind],
    ) -> Result<Vec<EntityId>, GameWorldError> {
        let boat = self.unit(ship).ok_or(GameWorldError::UnknownEntity)?;
        if boat.kind != UnitKind::TransportShip
            || boat.hp == 0
            || !self.transport_cargo(ship).is_empty()
            || roster.is_empty()
            || usize::from(self.transport_capacity(boat.player)) < roster.len()
            || roster.iter().any(|kind| {
                !matches!(
                    kind,
                    UnitKind::ManAtArms | UnitKind::Archer | UnitKind::Knight
                )
            })
        {
            return Err(GameWorldError::UnknownEntity);
        }
        let mut passengers = Vec::new();
        for &kind in roster {
            let id = self.spawn_placed(boat.player, kind, boat.position)?;
            passengers.push(id);
        }
        self.issue_load(boat.player, &passengers, ship)
            .map_err(|_| GameWorldError::UnknownEntity)?;
        Ok(passengers)
    }

    pub fn default_with_village(seed: aoe_core::Seed) -> (Self, EntityId) {
        let config = crate::movement_speed::cavalry_config(aoe_core::WorldConfig {
            seed,
            ..aoe_core::WorldConfig::default()
        });
        let mut world = Self::from_valid_config(config);
        let center = aoe_core::TileCoord::new(config.width_tiles / 2, config.height_tiles / 2);
        let id = world
            .initialize_village(PlayerId(0), center)
            .unwrap_or(EntityId(0));
        (world, id)
    }

    pub(crate) fn allocate_entity_id(&mut self) -> Result<EntityId, GameWorldError> {
        if self.next_entity_id >= u64::from(super::wildlife::HERD_RECRUIT_ID_START) {
            return Err(GameWorldError::EntityIdExhausted);
        }
        let id = EntityId(self.next_entity_id as u32);
        self.next_entity_id += 1;
        self.combat.hp_quarters.push(0);
        self.combat.records.born.push(self.tick.0 as u32);
        Ok(id)
    }
    pub fn spawn_unit(
        &mut self,
        player: PlayerId,
        position: WorldPosition,
    ) -> Result<EntityId, GameWorldError> {
        self.spawn_kind(player, UnitKind::Scout, position)
    }
    pub fn spawn_villager(
        &mut self,
        player: PlayerId,
        position: WorldPosition,
    ) -> Result<EntityId, GameWorldError> {
        self.spawn_kind(player, UnitKind::Villager, position)
    }
    /// Construct a unit for a server-owned scenario. Gameplay clients train
    /// units through a production building and cannot call this constructor.
    pub fn spawn_kind(
        &mut self,
        player: PlayerId,
        kind: UnitKind,
        position: WorldPosition,
    ) -> Result<EntityId, GameWorldError> {
        if (kind == UnitKind::King && (self.king(player).is_some() || self.defeated(player)))
            || !self.has_unit_definition(player, kind)
        {
            return Err(GameWorldError::UnknownEntity);
        }
        if !self.config.valid_ground_position(position) {
            return Err(GameWorldError::InvalidPosition);
        }
        let passable = self
            .unit_tile_passable(kind, position.tile_floor(), &|| false)
            .map_err(GameWorldError::Environment)?;
        if !passable || self.economy.blocked_tiles.contains(&position.tile_floor()) {
            return Err(GameWorldError::InvalidPosition);
        }
        self.spawn_placed(player, kind, position)
    }

    /// Create the unit at a position the caller vouches for: a council seat is born inside
    /// its Palace, on a tile no unit could stand on.
    pub(crate) fn spawn_placed(
        &mut self,
        player: PlayerId,
        kind: UnitKind,
        position: WorldPosition,
    ) -> Result<EntityId, GameWorldError> {
        let id = self.allocate_entity_id()?;
        let hp = self.unit_max_hit_points(player, kind);
        let state = GameUnit {
            id,
            player,
            position,
            previous_position: position,
            moving: false,
            planning: false,
            facing: Facing::South,
            kind,
            task: UnitTask::Idle,
            carried: None,
            holds_relic: false,
            hp,
            max_hp: hp,
            attack_target: None,
            last_hit: None,
            death_tick: None,
            death_hunt: None,
            auto_scout: false,
            sergeant: false,
            // A Spy never picks a fight: only an order makes it strike (and reveals it).
            stance: if kind == UnitKind::Spy {
                aoe_core::CombatStance::NoAttack
            } else if kind.is_ram() {
                aoe_core::CombatStance::Defensive
            } else {
                Default::default()
            },
            stance_ordered: false,
        };
        if kind == UnitKind::King {
            if self.king(player).is_none() {
                self.crown_at(player, id, None);
            }
        } else if let Some(player) = self.economy.players.get_mut(&player) {
            player.population_used = player.population_used.saturating_add(1);
        }
        self.wake_player_training(player);
        self.note_stray_idle(&state);
        if kind == UnitKind::Spy {
            self.register_spy(id, player);
        }
        self.insert_map_unit(state, 0);
        self.change_unit_census(player, None, Some(kind), 1);
        if kind == UnitKind::Abbot {
            self.register_abbot(id, player);
        }
        if kind == UnitKind::Ranger {
            self.register_ranger(id, player);
        }
        if kind == UnitKind::General {
            self.register_general(id);
        }
        if kind == UnitKind::Captain {
            self.register_captain(id);
        }
        if kind == UnitKind::Steward {
            self.register_steward(id, player, position);
        }
        Ok(id)
    }

    pub(crate) fn insert_map_unit(&mut self, state: GameUnit, next_hit_tick: u64) {
        self.waste.register(&state);
        let (id, position) = (state.id, state.position);
        if state.kind == UnitKind::Villager && state.hp > 0 {
            self.economy
                .villagers
                .entry(state.player)
                .or_default()
                .insert(id);
        }
        // A unit placed on the map joins domains like one that stepped in.
        self.management_tile_changed(id);
        if state.hp > 0 && (state.hp < state.max_hp || self.ranks.injured(id)) {
            self.note_wounded(state.player, id);
        }
        if state.kind == UnitKind::Monk {
            self.combat.healers.insert(id);
            self.combat.healing.register(id);
        }
        if self.autonomous_kind(state.player, state.kind) {
            self.combat.seekers.insert(id);
            self.combat.quiet.join(id);
        }
        let bucket = ChunkCoord::from_position(position);
        self.wake_chunk_for(bucket, state.player);
        let owner = state.death_tick.is_none().then_some(state.player);
        if let Some(player) = owner {
            self.wake_formations_by_arrival(bucket, player);
        }
        let bucket_slot = self.chunks.push(bucket, id, owner);
        self.register_load_owner(state.player);
        self.lookup.insert(id, self.units.len(), state.player);
        self.units.push(StoredUnit {
            formation: None,
            state,
            order: None,
            obstruction: None,
            bucket,
            bucket_slot,
            wildlife_slot: usize::MAX,
            route: VecDeque::new(),
            planner: None,
            last_movement_error: None,
            next_hit_tick,
            planning_since: 0,
            fast_route_tried: false,
            unreachable_memo: None,
            route_caller: None,
            route_issuer: None,
            route_work_kind: Default::default(),
            lookahead_work: None,
            route_renewals: 0,
            deserting: false,
        });
        let state = self.units[self.units.len() - 1].state;
        self.track_unit_cell(&state);
        self.idle_spacing.insert(id, state.position.tile_floor());
        self.update_unit_vision(id);
        self.sleep_new_seeker(id);
    }
}

pub(super) fn next_random(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}
