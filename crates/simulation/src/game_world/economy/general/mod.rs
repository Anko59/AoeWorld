//! Army command is sparse. Only Generals own rosters. A Captain keeps his companies,
//! orders and Engineer when the link above him disappears.
use crate::{BuildingKind, CaptainState, EconomyError, GameUnit, GameWorld, UnitKind};
use aoe_core::{
    ArmyState, EntityId, GENERAL_ARMIES, GeneralArmy, GeneralOrder, GeneralStatus, PlayerId,
    WorldPosition,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

mod mind;
mod recruitment;
mod route;
mod saved;
mod turn;
pub use mind::{
    ArmyDispatch, ArmyReportView, GeneralMind, GeneralPlan, GeneralView, TodaysGeneral,
};

#[derive(Default, Debug)]
pub(crate) struct Manager {
    pub commands: crate::game_world::changes::Reports<Command>,
    /// Successful army orders since the start of this measurement.
    pub dispatches: u64,
    // Derived reverse indexes. Queue entries are identified by both Castle and serial.
    pub leaders: BTreeMap<EntityId, EntityId>,
    pub castles: BTreeMap<EntityId, EntityId>,
    pub fallen: BTreeMap<EntityId, EntityId>,
    /// Set only around the Castle spawn so a successor cannot census a second army.
    pub commissioning_successor: bool,
    minds: BTreeMap<PlayerId, Arc<dyn GeneralMind>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Command {
    order: Option<GeneralOrder>,
    wanted: u8,
    // Last objective accepted by each Captain. A player order breaks delegation.
    captains: BTreeMap<EntityId, Option<WorldPosition>>,
    held: BTreeSet<EntityId>,
    // Reconsider a refused destination after the route has had time to change.
    retry: BTreeMap<EntityId, (WorldPosition, u64)>,
    pending: BTreeMap<EntityId, u64>,
    lost: BTreeSet<EntityId>,
    waypoints: VecDeque<WorldPosition>,
    journey: Option<WorldPosition>,
    scout: u32,
    contact: Option<EntityId>,
}

impl Manager {
    pub(crate) fn reset_rosters(&mut self) {
        *self = Self {
            minds: std::mem::take(&mut self.minds),
            ..Default::default()
        };
    }

    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{set, tree};
        self.commands.storage_bytes()
            + tree(&self.leaders)
            + tree(&self.castles)
            + tree(&self.fallen)
            + tree(&self.minds)
            + self
                .commands
                .values()
                .map(|c| {
                    tree(&c.captains)
                        + tree(&c.retry)
                        + tree(&c.pending)
                        + set(&c.lost)
                        + set(&c.held)
                        + c.waypoints.capacity() * std::mem::size_of::<WorldPosition>()
                })
                .sum::<usize>()
    }
}

impl GameWorld {
    pub fn set_general_mind(&mut self, player: PlayerId, mind: Arc<dyn GeneralMind>) {
        self.economy.generals.minds.insert(player, mind);
    }

    pub fn general_of(&self, captain: EntityId) -> Option<EntityId> {
        self.economy.generals.leaders.get(&captain).copied()
    }

    pub(crate) fn register_general(&mut self, id: EntityId) {
        self.economy
            .generals
            .commands
            .insert(id, Command::default());
        self.gather_idle_captains(id, GENERAL_ARMIES);
    }

    fn gather_idle_captains(&mut self, id: EntityId, limit: usize) {
        let c = &self.economy.generals.commands[&id];
        if c.captains.len() + c.pending.len() >= limit {
            return;
        }
        let Some(unit) = self.unit(id) else { return };
        let centre = unit.position.tile_floor();
        let tile = |d: i32| {
            aoe_core::TileCoord::new(
                (centre.x + d).clamp(0, self.config.width_tiles),
                (centre.y + d).clamp(0, self.config.height_tiles),
            )
        };
        let (mut nearby, _) = self.query(aoe_core::TileRect {
            min: tile(-24),
            max: tile(25),
        });
        nearby.sort_unstable_by_key(|u| u.id);
        for u in nearby
            .into_iter()
            .filter(|u| u.kind == UnitKind::Captain && u.player == unit.player)
        {
            let c = &self.economy.generals.commands[&id];
            if c.captains.len() + c.pending.len() >= limit {
                break;
            }
            if self.general_of(u.id).is_none()
                && self.economy.captains.armies.contains_key(&u.id)
                && u.hp > 0
                && !self.embarked(u.id)
                && !self.captain_has_owner_order(u)
                && !self.captain_unit_busy(&u)
                && super::captain::distance(unit.position, u.position) <= (24 * 1024_i64).pow(2)
            {
                self.attach_army(id, u.id);
            }
        }
    }

    pub(super) fn attach_army(&mut self, id: EntityId, captain: EntityId) {
        let m = &mut self.economy.generals;
        if let Some(command) = m.commands.get_mut(&id) {
            command.captains.insert(captain, None);
            m.leaders.insert(captain, id);
        }
    }

    pub(crate) fn forget_general_link(&mut self, id: EntityId) {
        let m = &mut self.economy.generals;
        if let Some(command) = m.commands.remove(&id) {
            for captain in command.captains.keys() {
                m.leaders.remove(captain);
            }
            for castle in command.pending.keys() {
                m.castles.remove(castle);
            }
            for dead in command.lost {
                m.fallen.remove(&dead);
            }
        }
        if let Some(general) = m.leaders.remove(&id)
            && let Some(command) = m.commands.get_mut(&general)
        {
            command.captains.remove(&id);
            command.held.remove(&id);
            command.retry.remove(&id);
            if self.economy.captains.vacancies.contains_key(&id)
                && command.lost.len() < usize::from(command.wanted)
            {
                command.lost.insert(id);
                m.fallen.insert(id, general);
            }
        }
    }

    pub(crate) fn captain_takes_player_order(&mut self, id: EntityId) {
        if let Some(g) = self.general_of(id)
            && let Some(c) = self.economy.generals.commands.get_mut(&g)
        {
            c.held.remove(&id);
            c.retry.remove(&id);
            c.captains.insert(id, None);
        }
    }

    /// Stop on a delegated march holds that army until the next General
    /// order. Cancelling a player's own detour returns it to command.
    pub(crate) fn hold_delegated_captain(&mut self, id: EntityId) {
        let Some(g) = self.general_of(id) else { return };
        // A Stop can arrive before the first dispatch of a new campaign.
        let delegated = !self.captain_under_player(g, id);
        if let Some(c) = self.economy.generals.commands.get_mut(&g) {
            c.captains.insert(id, None);
            if delegated && c.order.is_some() {
                c.held.insert(id);
            }
        }
    }

    pub(super) fn captain_under_player(&self, general: EntityId, captain: EntityId) -> bool {
        let c = &self.economy.generals.commands[&general];
        c.held.contains(&captain)
            || self
                .unit(captain)
                .is_some_and(|u| self.player_busy(u, c.captains[&captain]))
    }

    fn player_busy(&self, u: GameUnit, last: Option<WorldPosition>) -> bool {
        let army = &self.economy.captains.armies[&u.id];
        // The Captain can muster on reachable ground beside the requested
        // objective. Only a new player order breaks delegation.
        self.captain_has_owner_order(u)
            && (last.is_none()
                || army.owner_march.is_none()
                || !army.waypoints.is_empty()
                || self.awaiting_captain(u.id)
                || self.economy.garrison_orders.contains_key(&u.id))
    }

    pub fn general_status(&self, id: EntityId) -> Option<GeneralStatus> {
        let c = self.economy.generals.commands.get(&id)?;
        let mut armies = [None; GENERAL_ARMIES];
        for (row, (&captain, &last)) in armies.iter_mut().zip(&c.captains) {
            let a = self.economy.captains.armies.get(&captain)?;
            let engineer = a.engineer().is_some();
            let soldiers = (a.members.len() as u16).saturating_sub(u16::from(engineer));
            let mustering = a.training
                && soldiers == 0
                && matches!(
                    c.order,
                    Some(GeneralOrder::Move(_) | GeneralOrder::Defeat(_))
                );
            let state = if self.awaiting_captain(captain) {
                ArmyState::Joining
            } else if c.held.contains(&captain)
                || self
                    .unit(captain)
                    .is_none_or(|u| self.embarked(captain) || self.player_busy(u, last))
            {
                ArmyState::PlayerOrder
            } else if mustering {
                // A new commission needs troops before its first campaign.
                // Keep it out of both dispatch and rear-escort selection.
                ArmyState::Joining
            } else {
                match a.state {
                    CaptainState::Idle => ArmyState::Idle,
                    CaptainState::Marching => ArmyState::Marching,
                    CaptainState::Fighting => ArmyState::Fighting,
                }
            };
            *row = Some(GeneralArmy {
                captain,
                state,
                engineer,
                soldiers,
            });
        }
        Some(GeneralStatus {
            order: c.order,
            wanted: c.wanted,
            queued: c.pending.len().min(c.open_places()) as u8,
            released: c.pending.len().saturating_sub(c.open_places()) as u8,
            armies,
        })
    }

    pub fn issue_general_order(
        &mut self,
        player: PlayerId,
        id: EntityId,
        order: GeneralOrder,
    ) -> Result<(), EconomyError> {
        self.order_general(player, id, order, false)
    }

    pub(in crate::game_world::economy) fn order_general(
        &mut self,
        player: PlayerId,
        id: EntityId,
        order: GeneralOrder,
        queued: bool,
    ) -> Result<(), EconomyError> {
        let u = self.unit(id).ok_or(EconomyError::UnknownEntity)?;
        if u.player != player {
            return Err(EconomyError::NotOwner);
        }
        if u.kind != UnitKind::General || u.hp == 0 || self.embarked(id) {
            return Err(EconomyError::WrongUnitKind);
        }
        if !order.valid_for(player)
            || order
                .destination()
                .is_some_and(|at| !self.config.valid_map_position(at))
            || matches!(order, GeneralOrder::Defeat(target)
                if !self.has_met(player,target) || self.player_economy(target).is_none()
                || self.defeated(target) || !self.is_enemy(player,target))
        {
            return Err(EconomyError::InvalidTarget);
        }
        // Validate first. A blocked click must leave the campaign and
        // every delegated march intact.
        let order = if let Some(at) = order.destination() {
            let at = self.muster_destination(
                player,
                &[id],
                u.position,
                self.config.snap_ground_position(at),
            )?;
            let at = self.validate_queued_leg(id, at, true)?;
            match order {
                GeneralOrder::Form { captains, .. } => GeneralOrder::Form {
                    captains,
                    gather: at,
                },
                _ => GeneralOrder::Move(at),
            }
        } else {
            order
        };
        if queued
            && let GeneralOrder::Move(to) = order
            && let Some(c) = self.economy.generals.commands.get_mut(&id)
            && c.order.is_some()
        {
            if c.waypoints.len() + 1 >= Self::move_queue_width() {
                return Err(EconomyError::OrderTooLarge);
            }
            c.waypoints.push_back(to);
            return Ok(());
        }
        self.issue_stop(player, id)?;
        let m = &mut self.economy.generals;
        let command = m.commands.get_mut(&id).ok_or(EconomyError::WrongUnitKind)?;
        if let GeneralOrder::Form { captains, .. } = order {
            command.wanted = captains;
            let n = usize::from(captains);
            while command.captains.len() > n {
                if let Some((captain, _)) = command.captains.pop_last() {
                    m.leaders.remove(&captain);
                }
            }
            // Keep the paid receipts until delivery. If the player raises
            // the target again, those Captains have already been paid for.
            while command.lost.len() + command.captains.len() > n {
                if let Some(dead) = command.lost.pop_last() {
                    m.fallen.remove(&dead);
                }
            }
        }
        command.order = Some(order);
        if let GeneralOrder::Form { captains, .. } = order {
            self.gather_idle_captains(id, usize::from(captains));
        }
        Ok(())
    }

    pub(crate) fn stop_general(&mut self, player: PlayerId, id: EntityId) {
        let Some(c) = self.economy.generals.commands.get_mut(&id) else {
            return;
        };
        c.order = None;
        c.held.clear();
        c.retry.clear();
        c.waypoints.clear();
        c.journey = None;
        c.contact = None;
        let delegated: Vec<_> = c
            .captains
            .iter_mut()
            .filter_map(|(&captain, last)| last.take().map(|_| captain))
            .collect();
        for captain in delegated {
            if self
                .economy
                .captains
                .armies
                .get(&captain)
                .is_some_and(|a| a.owner_march.is_some() && a.waypoints.is_empty())
            {
                let _ = self.issue_stop(player, captain);
            }
        }
    }
}
