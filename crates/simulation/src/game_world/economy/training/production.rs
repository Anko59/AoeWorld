use crate::{EconomyError, GameWorld, Tech, UnitCost, UnitKind};
use aoe_core::{EntityId, PlayerId};
use serde::{Deserialize, Serialize};

/// The number of waiting units a player can remove with one Shift-click.
const SHIFT_CANCEL_BATCH_SIZE: usize = 5;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ProductionKind {
    Unit(UnitKind),
    Technology(Tech),
    Upgraded { origin: UnitKind, current: UnitKind },
}

impl ProductionKind {
    pub(crate) fn origin(self) -> Option<UnitKind> {
        if let Self::Upgraded { origin, .. } = self {
            Some(origin)
        } else {
            None
        }
    }

    pub(crate) fn trained(origin: Option<UnitKind>, current: UnitKind) -> Self {
        origin.map_or(Self::Unit(current), |origin| Self::Upgraded {
            origin,
            current,
        })
    }

    pub fn unit(self) -> Option<UnitKind> {
        match self {
            Self::Unit(kind) | Self::Upgraded { current: kind, .. } => Some(kind),
            Self::Technology(_) => None,
        }
    }

    pub fn technology(self) -> Option<Tech> {
        match self {
            Self::Unit(_) | Self::Upgraded { .. } => None,
            Self::Technology(tech) => Some(tech),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProductionEntry {
    pub id: u64,
    pub kind: ProductionKind,
    pub progress_ticks: u64,
    pub total_ticks: u64,
    pub paid: UnitCost,
}

impl GameWorld {
    pub(crate) fn enqueue_production(
        &mut self,
        building: EntityId,
        player: PlayerId,
        kind: ProductionKind,
        total_ticks: u64,
        paid: UnitCost,
    ) -> Result<(), EconomyError> {
        if self.economy.managed {
            let defending = kind.unit().is_some_and(|unit| {
                self.base_unit_stats(player, unit).attack > 0 && unit != UnitKind::Villager
            }) && self
                .economy
                .buildings
                .get(&building)
                .is_some_and(|b| self.office_danger_at(player, b.footprint.min));
            if !defending {
                self.check_manager_funds(player, paid.into())?;
            }
        }
        let site = self
            .economy
            .buildings
            .get_mut(&building)
            .ok_or(EconomyError::UnknownEntity)?;
        let id = site
            .last_production_id
            .checked_add(1)
            .ok_or(EconomyError::Capacity)?;
        let stockpile = self
            .economy
            .players
            .get_mut(&player)
            .ok_or(EconomyError::NotOwner)?
            .debit_stock();
        Self::pay_production_cost(stockpile, paid)?;
        site.last_production_id = id;
        site.production_queue.push_back(ProductionEntry {
            id,
            kind,
            progress_ticks: 0,
            total_ticks,
            paid,
        });
        let starts = site.production_queue.len() == 1;
        self.reserve_production(player, kind);
        self.mark_building_changed(building);
        if starts {
            self.start_production_head(building);
        }
        Ok(())
    }

    pub(crate) fn start_production_head(&mut self, id: EntityId) {
        let Some(building) = self.economy.buildings.get(&id) else {
            return;
        };
        match building.production_queue.front().map(|entry| entry.kind) {
            Some(ProductionKind::Unit(_) | ProductionKind::Upgraded { .. }) => {
                self.economy.active_training.insert(id);
                self.economy.queues.training.awake.insert(id);
                self.economy.queues.register_training(id, building.player);
            }
            Some(ProductionKind::Technology(_)) => {
                self.economy.active_research.insert(id);
                self.economy.queues.research.awake.insert(id);
            }
            None => {}
        }
    }

    /// Cancel the entry the caller saw, even if other entries have since
    /// moved. Shift-cancelling units takes up to five matching waiters from
    /// the back, preserving the building's active work.
    pub fn issue_cancel_production(
        &mut self,
        player: PlayerId,
        building: EntityId,
        entry_id: u64,
        batch: bool,
    ) -> Result<(), EconomyError> {
        let site = self
            .economy
            .buildings
            .get(&building)
            .ok_or(EconomyError::UnknownEntity)?;
        if site.player != player {
            return Err(EconomyError::NotOwner);
        }
        let Some(index) = site
            .production_queue
            .iter()
            .position(|entry| entry.id == entry_id)
        else {
            return Ok(());
        };
        let kind = site.production_queue[index].kind;
        if batch && kind.unit().is_some() {
            let mut matches = site
                .production_queue
                .iter()
                .enumerate()
                .skip(1)
                .rev()
                .filter(|(_, entry)| entry.kind.unit() == kind.unit())
                .map(|(index, _)| index);
            let matching: [_; SHIFT_CANCEL_BATCH_SIZE] = std::array::from_fn(|_| matches.next());
            for index in matching.into_iter().flatten() {
                self.cancel_production_at(player, building, index);
            }
        } else {
            self.cancel_production_at(player, building, index);
        }
        Ok(())
    }

    fn cancel_production_at(&mut self, player: PlayerId, building: EntityId, index: usize) {
        let Some(entry) = self
            .economy
            .buildings
            .get_mut(&building)
            .and_then(|site| site.production_queue.remove(index))
        else {
            return;
        };
        self.leave_army(player, building, entry.id);
        self.release_production_reservation(player, entry.kind);
        self.refund_production_cost(player, entry.paid);
        if index == 0 {
            self.stop_production_head(building);
            self.cancel_general_recruit(building);
            self.cancel_captain_recruit(building);
            self.start_production_head(building);
        }
        if matches!(entry.kind, ProductionKind::Technology(_)) {
            self.recheck_automatic_research(player);
        }
        self.mark_building_changed(building);
    }

    pub(crate) fn reserve_production(&mut self, player: PlayerId, kind: ProductionKind) {
        match kind {
            ProductionKind::Unit(_) | ProductionKind::Upgraded { .. } => {
                *self.economy.queued_units.entry(player).or_default() += 1
            }
            ProductionKind::Technology(tech) => {
                self.economy
                    .queued_technologies
                    .insert((player, tech as u8));
            }
        }
    }

    pub(crate) fn release_production_reservation(
        &mut self,
        player: PlayerId,
        kind: ProductionKind,
    ) {
        if let ProductionKind::Technology(tech) = kind {
            if tech == crate::Tech::Spies {
                self.economy.spies.intel.pending.remove(&player);
            }
            self.economy
                .queued_technologies
                .remove(&(player, tech as u8));
        } else {
            self.release_queued_units(player, 1);
        }
    }

    pub(crate) fn release_queued_units(&mut self, player: PlayerId, count: usize) {
        if count == 0 {
            return;
        }
        use std::collections::btree_map::Entry;
        if let Entry::Occupied(mut entry) = self.economy.queued_units.entry(player) {
            let remaining = entry.get().saturating_sub(count);
            if remaining == 0 {
                entry.remove();
            } else {
                entry.insert(remaining);
            }
        }
    }
}

pub(in crate::game_world) fn hash_production(
    hash: &mut crate::game_world::hash::Stream<'_>,
    building: &crate::GameBuilding,
) {
    hash.update(&building.last_production_id.to_le_bytes());
    hash.update(&[building.production_queue.len() as u8]);
    for entry in &building.production_queue {
        match entry.kind {
            ProductionKind::Upgraded { origin, current } => {
                hash.update(&[2]);
                hash.update(&(origin as u16).to_le_bytes());
                hash.update(&(current as u16).to_le_bytes());
            }
            ProductionKind::Unit(kind) => {
                hash.update(&[0]);
                hash.update(&(kind as u16).to_le_bytes());
            }
            ProductionKind::Technology(tech) => {
                hash.update(&[1, tech as u8]);
            }
        }
        for value in [entry.id, entry.progress_ticks, entry.total_ticks] {
            hash.update(&value.to_le_bytes());
        }
        for value in [
            entry.paid.food,
            entry.paid.wood,
            entry.paid.gold,
            entry.paid.stone,
        ] {
            hash.update(&value.to_le_bytes());
        }
    }
}
