//! Wood that old buildings cost their owner (#2586). A building is free for an
//! hour of game time after its completion; from then on it costs 2 % of its own
//! wood price a minute. The bill is one sum a player, changed when a building
//! falls due, is lost or changes hands: buildings are never scanned for it.
use crate::{BuildingKind, GameBuilding, GameWorld};
use aoe_core::{EntityId, PlayerId};
use std::collections::{BTreeMap, BTreeSet};

/// Game minutes a finished building costs nothing.
pub const WOOD_UPKEEP_FREE_MINUTES: u64 = 60;
/// Minutes in which a building costs its own wood price once more: 2 % each.
pub const WOOD_UPKEEP_PRICE_MINUTES: u32 = 50;
/// Upkeep never takes the last of the wood: what lays a farm, a house or a
/// camp stays, so nobody is kept from growing out of the shortage.
pub const WOOD_UPKEEP_LEAVES: u32 = 100;
const SECONDS_PER_PRICE: u64 = 60 * WOOD_UPKEEP_PRICE_MINUTES as u64;
/// Seconds paid in full before the buildings work at full speed again, so a
/// stock that hovers at nothing does not switch them every second.
const PAID_SECONDS: u8 = 10;

#[derive(Debug, Default)]
pub(crate) struct WoodUpkeep {
    /// Wood price of each player's buildings that cost upkeep now. Derived.
    due: BTreeMap<PlayerId, u64>,
    /// Finished buildings still free, by the tick their upkeep starts. Derived.
    waiting: BTreeSet<(u64, EntityId)>,
    /// Wood paid since this world was made or loaded (observation only).
    pub(crate) paid: u64,
}

impl BuildingKind {
    /// What villagers live in and deliver to costs nothing to keep, nor do
    /// barriers and ways. A farm or fish trap is paid for again each time it is
    /// renewed.
    pub const fn is_free_of_upkeep(self) -> bool {
        self.is_barrier()
            || matches!(
                self,
                Self::House
                    | Self::Mill
                    | Self::LumberCamp
                    | Self::MiningCamp
                    | Self::Farm
                    | Self::FishTrap
                    | Self::Road
                    | Self::Bridge
            )
    }
}

impl GameWorld {
    /// The wood bill per game minute, rounded up, and whether it goes unpaid.
    pub fn wood_upkeep(&self, player: PlayerId) -> (u32, bool) {
        let due = self.economy.wood.due.get(&player).copied().unwrap_or(0);
        let rate = due.div_ceil(u64::from(WOOD_UPKEEP_PRICE_MINUTES));
        let short = self
            .economy
            .players
            .get(&player)
            .is_some_and(|state| state.wood_short_seconds > 0);
        (u32::try_from(rate).unwrap_or(u32::MAX), short)
    }

    pub(crate) fn upkeep_price(&self, player: PlayerId, kind: BuildingKind) -> u32 {
        // An imported drop-off (Folwark, Mule Cart, Settlement) stands in for
        // the mill or camp its civilisation lacks.
        let imported_dropoff = self
            .imported_building_stats(player, kind)
            .is_some_and(|building| building.accepts.contains(&true));
        if kind.is_free_of_upkeep() || imported_dropoff {
            return 0;
        }
        self.building_baseline(player, kind)
            .map_or(kind.rules().cost, |base| base.cost)
            .wood
    }

    /// A building was finished: its free hour starts.
    pub(crate) fn begin_upkeep(&mut self, id: EntityId) {
        let free = WOOD_UPKEEP_FREE_MINUTES * 60 * u64::from(self.config.tick_hz);
        self.upkeep_starts_at(id, self.tick.0 + free);
    }

    /// The world has not advanced yet and changed its pace: an hour is another
    /// number of ticks now.
    pub(crate) fn restart_free_hours(&mut self) {
        let waiting: Vec<_> = self.economy.wood.waiting.iter().map(|row| row.1).collect();
        for id in waiting {
            self.begin_upkeep(id);
        }
    }

    /// Upkeep of a finished building runs from tick `from`, which may be past.
    pub(crate) fn upkeep_starts_at(&mut self, id: EntityId, from: u64) {
        self.end_upkeep(id);
        let Some((player, kind)) = self
            .economy
            .buildings
            .get(&id)
            .filter(|b| b.is_complete())
            .map(|b| (b.player, b.kind))
        else {
            return;
        };
        let price = self.upkeep_price(player, kind);
        if price == 0 {
            return;
        }
        // The owner's page shows it, and the queue changes pace when it is due.
        if let Some(building) = self.building_mut(id) {
            building.upkeep_from = Some(from);
            building.upkeep_price = price;
        }
        if from > self.tick.0 {
            self.economy.wood.waiting.insert((from, id));
        } else {
            self.upkeep_falls_due(id);
        }
    }

    fn upkeep_falls_due(&mut self, id: EntityId) {
        // The queue changes pace here when its owner is out of wood.
        self.wake_queues(id);
        if let Some(building) = self.economy.buildings.get(&id) {
            *self.economy.wood.due.entry(building.player).or_default() +=
                u64::from(building.upkeep_price);
        }
    }

    /// The building is lost or changes owner or kind. Returns when its upkeep
    /// started or would have.
    pub(crate) fn end_upkeep(&mut self, id: EntityId) -> Option<u64> {
        let building = self.economy.buildings.get_mut(&id)?;
        let from = building.upkeep_from.take()?;
        let price = u64::from(std::mem::take(&mut building.upkeep_price));
        self.vision.dirty_buildings.insert(id);
        let wood = &mut self.economy.wood;
        if !wood.waiting.remove(&(from, id))
            && let Some(due) = wood.due.get_mut(&building.player)
        {
            *due -= price;
            if *due == 0 {
                wood.due.remove(&building.player);
            }
        }
        Some(from)
    }

    /// Buildings that cost upkeep train and research at half speed while their
    /// owner cannot pay for it. A Town Center keeps its pace: new villagers are
    /// the way out of the shortage.
    pub(super) fn queue_is_slow(&self, building: &GameBuilding) -> bool {
        building.kind != BuildingKind::TownCenter
            && building.costs_upkeep(self.tick.0)
            && self
                .economy
                .players
                .get(&building.player)
                .is_some_and(|state| state.wood_short_seconds > 0)
    }

    /// Ticks of queue work this building does in the current tick.
    pub(crate) fn queue_step(&self, id: EntityId) -> u64 {
        let slow = self
            .economy
            .buildings
            .get(&id)
            .is_some_and(|building| self.queue_is_slow(building));
        u64::from(!slow || self.tick.0.is_multiple_of(2))
    }

    /// Once a game second. Wood that is missing is forgiven.
    pub(super) fn charge_wood_upkeep(&mut self) {
        while let Some(&(from, id)) = self.economy.wood.waiting.first()
            && from <= self.tick.0
        {
            self.economy.wood.waiting.pop_first();
            self.upkeep_falls_due(id);
        }
        if !self.tick.0.is_multiple_of(u64::from(self.config.tick_hz)) {
            return;
        }
        let mut turned = BTreeSet::new();
        for (player, state) in &mut self.economy.players {
            let was_short = state.wood_short_seconds > 0;
            let due = self.economy.wood.due.get(player).copied().unwrap_or(0);
            if due == 0 {
                state.wood_short_seconds = 0;
            } else {
                let owed = u64::from(state.wood_remainder) + due;
                let bill = u32::try_from(owed / SECONDS_PER_PRICE).unwrap_or(u32::MAX);
                state.wood_remainder = (owed % SECONDS_PER_PRICE) as u32;
                let spare = state.stockpile.wood.saturating_sub(WOOD_UPKEEP_LEAVES);
                self.economy.wood.paid += u64::from(bill.min(spare));
                state.stockpile.wood -= bill.min(spare);
                if bill > spare {
                    state.wood_short_seconds = PAID_SECONDS;
                } else if spare > 0 {
                    state.wood_short_seconds = state.wood_short_seconds.saturating_sub(1);
                }
            }
            if was_short != (state.wood_short_seconds > 0) {
                turned.insert(*player);
            }
        }
        if turned.is_empty() {
            return;
        }
        let (economy, now) = (&self.economy, self.tick.0);
        let ids: Vec<EntityId> = economy
            .active_training
            .iter()
            .chain(&economy.active_research)
            .copied()
            .filter(|id| {
                economy
                    .buildings
                    .get(id)
                    .is_some_and(|b| turned.contains(&b.player) && b.costs_upkeep(now))
            })
            .collect();
        for id in ids {
            self.wake_queues(id);
        }
    }
}
