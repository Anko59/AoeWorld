//! Dock-based naval command uses the same office mailboxes as land commands.
use super::*;
use crate::game_world::economy::placement::{distance_squared, perimeter};
use crate::game_world::office::worker::map_due;
use crate::game_world::parallel::par_map_into;
use crate::game_world::{IdList, IdMap, IdTree};
use crate::{BuildingKind, Goal, Intent, OfficeId, OfficeRank, OfficeReport, Territory};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;

mod checkpoint;
mod commands;
mod ferry;
mod roster;
mod skipper;
pub(crate) use checkpoint::FleetCheckpoint;
use ferry::Ferry;

const FLOTILLA: usize = 10;
const NAVY_ZONE_RADII: RangeInclusive<u8> = 4..=32;
const PATROL_ZONE: u8 = 6;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum NavyGoal {
    Hold,
    Control { radius: u8 },
    Scout { radius: u8 },
    Ferry { army: OfficeId, from: TileCoord },
}

#[derive(Debug, Default)]
pub(crate) struct FleetWork {
    ferries: IdMap<Ferry>,
    held_armies: IdTree,
    orders: IdMap<Intent>,
    automatic: bool,
    landed: u64,
    pub(in crate::game_world) crossings: super::landings::Crossings,
}

impl GameWorld {
    /// Place a player-selected fleet under a completed, same-water Dock.
    pub fn appoint_navy(
        &mut self,
        player: PlayerId,
        harbor: EntityId,
        ships: &[EntityId],
    ) -> Result<OfficeId, EconomyError> {
        if ships.is_empty() {
            return Err(EconomyError::OrderTooLarge);
        }
        let dock = self.building(harbor).ok_or(EconomyError::UnknownEntity)?;
        if dock.player != player {
            return Err(EconomyError::NotOwner);
        }
        if dock.kind != BuildingKind::Dock || dock.hp == 0 || !dock.is_complete() {
            return Err(EconomyError::InvalidTarget);
        }
        let selected: IdList = ships.iter().copied().collect();
        if selected.len() != ships.len() {
            return Err(EconomyError::OrderTooLarge);
        }
        let berth = self.navy_berth(harbor).ok_or(EconomyError::InvalidTarget)?;
        for &id in &selected {
            let unit = self.unit(id).ok_or(EconomyError::UnknownEntity)?;
            if unit.player != player {
                return Err(EconomyError::NotOwner);
            }
            if !self.fleet_ship(unit.player, unit.kind) {
                return Err(EconomyError::WrongUnitKind);
            }
            if unit.hp == 0 || self.naval_route_disconnected(unit.position.tile_floor(), berth) {
                return Err(EconomyError::InvalidTarget);
            }
            if self.economy.navy.ferries.contains_key(&id) && !self.transport_cargo(id).is_empty() {
                return Err(EconomyError::InvalidTarget);
            }
        }

        let admiral = OfficeId::new(harbor, OfficeRank::Admiral);
        let territory = Territory::site(berth);
        let second = u64::from(self.config.tick_hz);
        self.economy
            .offices
            .found(admiral, player, territory, Some(harbor), 5 * second);
        self.economy.offices.appoint(admiral, harbor);
        self.seat_navy_fleet(admiral, player, territory, selected, second);
        Ok(admiral)
    }

    /// A blockade is a control zone with its centre at the enemy port.
    pub fn issue_navy_intent(&mut self, player: PlayerId, id: OfficeId, intent: Intent) -> bool {
        let Some(office) = self.office(id).filter(|office| office.player == player) else {
            return false;
        };
        let valid = match intent.goal {
            Goal::Navy(NavyGoal::Hold) => true,
            Goal::Navy(NavyGoal::Control { radius } | NavyGoal::Scout { radius }) => {
                NAVY_ZONE_RADII.contains(&radius)
                    && self.navy_water(intent.at)
                    && !self.naval_route_disconnected(office.territory.seat, intent.at)
            }
            Goal::Navy(NavyGoal::Ferry { army, from }) => {
                id.rank == OfficeRank::Admiral
                    && army.rank == OfficeRank::Captain
                    && self
                        .office(army)
                        .is_some_and(|office| office.player == player)
                    && from != intent.at
                    && self.tile_passable(from)
                    && self.tile_passable(intent.at)
            }
            _ => false,
        };
        if !valid || !self.economy.offices.direct(player, id, intent) {
            return false;
        }
        self.cancel_unboarded_ferries(id, intent);
        true
    }

    pub fn navy_passengers_landed(&self) -> u64 {
        self.economy.navy.landed
    }

    /// Existing group patrol input can give the selected warships a zone around
    /// the clicked tile when a friendly port can support them.
    pub fn issue_navy_patrol_selection(
        &mut self,
        player: PlayerId,
        ships: &[EntityId],
        destination: WorldPosition,
    ) -> bool {
        let [_, _, ..] = ships else {
            return false;
        };
        let at = destination.tile_floor();
        if Self::validate_group_order_size(ships.len()).is_err() || !self.navy_water(at) {
            return false;
        }
        let Some(positions): Option<Vec<_>> = ships
            .iter()
            .map(|&id| {
                let ship = self.unit(id)?;
                (ship.player == player
                    && ship.hp > 0
                    && self.fleet_ship(ship.player, ship.kind)
                    && ship.kind != UnitKind::TransportShip)
                    .then_some(ship.position.tile_floor())
            })
            .collect()
        else {
            return false;
        };
        let Some(harbor) = self.navy_dock_near(player, &positions, at) else {
            return false;
        };
        if self.appoint_navy(player, harbor, ships).is_err() {
            return false;
        }
        let intent = Intent::ongoing(
            Goal::Navy(NavyGoal::Control {
                radius: PATROL_ZONE,
            }),
            at,
        );
        for &ship in ships {
            self.economy
                .offices
                .direct(player, OfficeId::new(ship, OfficeRank::Skipper), intent);
        }
        true
    }

    fn navy_dock_near(
        &self,
        player: PlayerId,
        starts: &[TileCoord],
        target: TileCoord,
    ) -> Option<EntityId> {
        self.economy
            .dropoffs
            .get(&(player, BuildingKind::Dock))
            .into_iter()
            .flatten()
            .filter_map(|&id| {
                let building = self.building(id)?;
                (building.hp > 0 && building.is_complete()).then_some(())?;
                let berth = self.navy_berth(id)?;
                let distance = starts
                    .iter()
                    .map(|&tile| distance_squared(tile, berth))
                    .max()?;
                (in_navy_reach(distance)
                    && !self.naval_route_disconnected(berth, target)
                    && starts
                        .iter()
                        .all(|&ship| !self.naval_route_disconnected(ship, berth)))
                .then_some((distance, id))
            })
            .min()
            .map(|(_, harbor)| harbor)
    }

    pub(crate) fn advance_navy(&mut self, changed: &mut Vec<EntityId>) {
        if !self.economy.offices.has_rank(OfficeRank::Skipper) {
            return;
        }
        let tick = self.tick.0;
        self.economy.navy.automatic = true;
        for rank in [OfficeRank::Admiral, OfficeRank::Commodore] {
            let due = self.economy.offices.due(rank, tick);
            let reports = map_due(&due, |&id| self.economy.offices.aggregate(id, tick));
            for (id, report) in due.into_iter().zip(reports) {
                self.relay_navy(id, report);
            }
        }
        let skippers = self.economy.offices.due(OfficeRank::Skipper, tick);
        // The parallel helper keeps small fleets local and gives large fleets coarse batches.
        let mut decisions = Vec::with_capacity(skippers.len());
        par_map_into(skippers.len(), &mut decisions, |index| {
            self.observe_skipper(skippers[index])
        });
        for (id, decision) in skippers.into_iter().zip(decisions) {
            if let Some(decision) = decision {
                self.apply_skipper(id, decision, changed);
            }
        }
        self.economy.navy.automatic = false;
    }

    fn relay_navy(&mut self, id: OfficeId, report: OfficeReport) {
        let intent = self
            .office(id)
            .and_then(|office| office.intent(self.tick.0));
        let children: Vec<_> = self.economy.offices.children(id).collect();
        if let Some(intent) = intent {
            if id.rank == OfficeRank::Admiral
                && let Goal::Navy(NavyGoal::Ferry { army, from }) = intent.goal
            {
                self.reserve_ferries(id, army, from, intent.at);
            }
            for child in children {
                self.economy.offices.send(id, child, intent);
            }
        }
        self.economy.offices.report(id, report);
    }

    fn navy_berth(&self, harbor: EntityId) -> Option<TileCoord> {
        let dock = self.building(harbor)?;
        perimeter(dock.footprint)
            .into_iter()
            .find(|&at| self.navy_water(at))
    }

    fn navy_water(&self, at: TileCoord) -> bool {
        self.unit_tile_passable(UnitKind::Galley, at, &|| false)
            .unwrap_or(false)
    }

    pub(crate) fn forget_navy_holder(&mut self, holder: EntityId) {
        self.release_navy_ferry(holder);
        self.economy.navy.orders.remove(&holder);
        for rank in [
            OfficeRank::Skipper,
            OfficeRank::Commodore,
            OfficeRank::Admiral,
        ] {
            if let Some(id) = self.economy.offices.held_by(rank, holder) {
                self.notify_holder_lost(id);
            }
        }
    }

    pub(crate) fn navy_player_override(&mut self, ship: EntityId) {
        use crate::OrderIssuer;
        if self.economy.navy.automatic
            || !matches!(
                self.order_diagnostics.issuer,
                OrderIssuer::Player | OrderIssuer::ExternalAi | OrderIssuer::RustAi
            )
        {
            return;
        }
        if let Some(skipper) = self.economy.offices.held_by(OfficeRank::Skipper, ship) {
            self.release_navy_ferry(ship);
            self.economy.navy.orders.remove(&ship);
            self.economy.offices.vacate(skipper);
            self.economy.offices.report(
                skipper,
                OfficeReport {
                    tick: self.tick.0,
                    ..OfficeReport::default()
                },
            );
        }
    }
}

impl GameWorld {
    fn fleet_ship(&self, player: PlayerId, kind: UnitKind) -> bool {
        kind == UnitKind::TransportShip || (kind.is_naval() && self.armed(player, kind))
    }
}

fn in_navy_reach(distance_squared: u64) -> bool {
    distance_squared <= u64::from(*NAVY_ZONE_RADII.end()).pow(2)
}
