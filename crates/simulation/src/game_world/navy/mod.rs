//! Shore rendezvous and boarding; carried units retain their identity.
use crate::{EconomyError, GameWorld, UnitKind, UnitTask};
use aoe_core::{ChunkCoord, EntityId, PlayerId, TileCoord, WorldPosition};
use std::collections::BTreeSet;

#[cfg(any(test, feature = "bench-fixtures"))]
#[path = "../tests/navy/crossing/channel.rs"]
pub(super) mod channel;
mod combat;
mod journeys;
mod landings;
pub(crate) use journeys::Journey;
mod office;
pub use office::NavyGoal;
pub(crate) use office::{FleetCheckpoint, FleetWork};
mod stats;
pub(super) use stats::attack_range;

fn adjacent(a: TileCoord, b: TileCoord) -> bool {
    a.x.abs_diff(b.x) <= 1 && a.y.abs_diff(b.y) <= 1
}

impl GameWorld {
    pub fn transport_cargo(&self, transport: EntityId) -> &[EntityId] {
        self.economy
            .cargo
            .get(&transport)
            .map_or(&[], Vec::as_slice)
    }

    /// DE object 545 starts with twenty seats. Neither University armour tech changes it.
    pub fn transport_capacity(&self, player: PlayerId) -> u8 {
        self.civilisation_rules(player)
            .and_then(|rules| rules.transport_capacity)
            .unwrap_or(20)
    }

    fn transport_accepts_manifest(&self, player: PlayerId, passengers: usize) -> bool {
        (1..=usize::from(self.transport_capacity(player))).contains(&passengers)
    }

    fn transport_open_seats(&self, transport: EntityId) -> usize {
        self.unit(transport)
            .map_or(0, |ship| usize::from(self.transport_capacity(ship.player)))
            .saturating_sub(self.transport_cargo(transport).len())
    }

    pub(crate) fn embarked(&self, id: EntityId) -> bool {
        self.economy.embarked.contains_key(&id)
    }

    fn validate_transport(
        &self,
        player: PlayerId,
        id: EntityId,
    ) -> Result<TileCoord, EconomyError> {
        let unit = self.unit(id).ok_or(EconomyError::UnknownEntity)?;
        if unit.player != player {
            return Err(EconomyError::NotOwner);
        }
        if unit.kind != UnitKind::TransportShip {
            return Err(EconomyError::WrongUnitKind);
        }
        if unit.hp == 0 {
            return Err(EconomyError::InvalidTarget);
        }
        Ok(unit.position.tile_floor())
    }

    /// Validate the entire group before cancelling any task or adding cargo.
    pub fn issue_load(
        &mut self,
        player: PlayerId,
        ids: &[EntityId],
        transport: EntityId,
    ) -> Result<(), EconomyError> {
        let bank = self.validate_transport(player, transport)?;
        // A selection may hold men who have just deserted: the rest board.
        let staying: Vec<EntityId> = ids
            .iter()
            .copied()
            .filter(|&id| !self.is_deserter(id))
            .collect();
        if staying.is_empty() && !ids.is_empty() {
            return Err(EconomyError::InvalidTarget);
        }
        let ids = staying.as_slice();
        if !self.transport_accepts_manifest(player, ids.len()) {
            return Err(EconomyError::OrderTooLarge);
        }
        if ids.len() > self.transport_open_seats(transport) {
            return Err(EconomyError::Capacity);
        }
        let canonical = ids.iter().copied().collect::<BTreeSet<_>>();
        if canonical.len() != ids.len() {
            return Err(EconomyError::OrderTooLarge);
        }
        let mut passengers = Vec::with_capacity(canonical.len());
        for &id in &canonical {
            let index = *self.lookup.get(&id).ok_or(EconomyError::UnknownEntity)?;
            let unit = self.units[index].state;
            if unit.player != player {
                return Err(EconomyError::NotOwner);
            }
            if unit.kind.is_naval() {
                return Err(EconomyError::WrongUnitKind);
            }
            if unit.hp == 0 || self.embarked(id) {
                return Err(EconomyError::InvalidTarget);
            }
            passengers.push((id, index, unit.position));
        }
        if passengers
            .iter()
            .any(|(_, _, at)| !adjacent(at.tile_floor(), bank))
        {
            let (land, water) = self
                .boarding_shore(passengers[0].2.tile_floor(), bank)
                .ok_or(EconomyError::InvalidTarget)?;
            // First: the soldiers of a ferry it releases were not called by the player.
            self.navy_player_override(transport);
            let passengers = self
                .with_waiting_passengers(transport, player, &canonical, land)
                .into_iter()
                .collect();
            self.queue_transport_journey(
                transport,
                Journey {
                    player,
                    passengers,
                    land,
                    water,
                    unloading: false,
                },
            );
            return Ok(());
        }
        self.navy_player_override(transport);
        for (id, index, at) in passengers {
            self.deploy_file(id);
            if !self.navy_ferry_boards(transport, id) {
                self.stop_captain(id);
            }
            self.stop_unit_orders(index);
            self.cancel_hunt(id);
            self.move_queues.remove(&id);
            self.untrack_unit_at(id, at);
            self.update_observer(id, None);
            self.economy.navy.crossings.take(id);
            self.economy.embarked.insert(id, transport);
            self.units[index].state.task = UnitTask::Idle;
        }
        let cargo = self.economy.cargo.entry(transport).or_default();
        if cargo.is_empty() {
            self.economy.navy.crossings.loads += 1;
        }
        cargo.extend(canonical);
        cargo.sort_unstable();
        Ok(())
    }

    /// A save puts a passenger back aboard `transport`.
    pub(crate) fn restore_embarked(&mut self, id: EntityId, transport: EntityId) -> bool {
        let Some(&index) = self.lookup.get(&id) else {
            return false;
        };
        let at = self.units[index].state.position;
        self.untrack_unit_at(id, at);
        self.update_observer(id, None);
        self.economy.embarked.insert(id, transport);
        let cargo = self.economy.cargo.entry(transport).or_default();
        if let Err(at) = cargo.binary_search(&id) {
            cargo.insert(at, id);
        }
        true
    }

    /// All passengers land on a validated adjacent dry tile. Soft spacing
    /// spreads the group on later ticks, just like other stacked units.
    pub fn issue_unload(
        &mut self,
        player: PlayerId,
        transport: EntityId,
        tile: TileCoord,
    ) -> Result<(), EconomyError> {
        let bank = self.validate_transport(player, transport)?;
        let at = WorldPosition::from_tile_center(tile).map_err(|_| EconomyError::InvalidTarget)?;
        if !self.config.valid_ground_position(at) || self.economy.blocked_tiles.contains(&tile) {
            return Err(EconomyError::InvalidTarget);
        }
        let water = self
            .unloading_shore(tile, bank)
            .ok_or(EconomyError::InvalidTarget)?;
        self.navy_player_override(transport);
        if !adjacent(bank, tile) {
            self.queue_transport_journey(
                transport,
                Journey {
                    player,
                    passengers: Vec::new(),
                    land: tile,
                    water,
                    unloading: true,
                },
            );
            return Ok(());
        }
        self.cancel_transport_journey(transport);
        let ids = self.economy.cargo.remove(&transport).unwrap_or_default();
        for id in ids {
            self.economy.embarked.remove(&id);
            let index = self.lookup[&id];
            let state = &self.units[index].state;
            let soldier = self
                .unit_class(state.player, state.kind)
                .soldier_role()
                .is_some();
            self.economy.navy.crossings.land(
                id,
                state.kind,
                soldier,
                state.position.tile_floor(),
                tile,
            );
            let state = &mut self.units[index].state;
            state.position = at;
            state.previous_position = at;
            state.task = UnitTask::Idle;
            let unit = *state;
            if self.units[index].bucket != ChunkCoord::from_position(at) {
                self.move_bucket(index, ChunkCoord::from_position(at));
            }
            self.track_unit_cell(&unit);
            self.refresh_spacing_order(id);
            self.update_unit_vision(id);
        }
        Ok(())
    }

    pub(super) fn sink_cargo(
        &mut self,
        transport: EntityId,
        cause: super::match_statistics::Death,
    ) {
        // Every death comes here: a soldier's ends no journey, the others still board.
        self.economy.transport_journeys.remove(&transport);
        let ids = self.economy.cargo.remove(&transport).unwrap_or_default();
        for id in ids {
            // Keep dead passengers hidden until their normal corpse removal.
            if let Some(&index) = self.lookup.get(&id) {
                self.kill_unit_with_cause(index, cause);
            }
        }
    }
}
