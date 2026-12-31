//! Orders to raise an army: any number of men of several kinds, trained at the
//! producers that can deliver them soonest, where they gather. An order goes on by itself
//! until all its men are trained or its player cancels it. Its men stand in the
//! ordinary queues; the order knows which entries are its own, so neither the
//! rally points nor anybody else's entries change.
use super::super::{BuildingKind, EconomyError, VILLAGE_RULES};
use crate::{GameWorld, UnitKind};
use aoe_core::{
    ArmyLine, ArmyMix, ArmyReport, ArmyReports, ArmyWait, EntityId, PlayerId, WorldPosition,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod gathering;

mod arrival;
mod rebalance;
mod trips;
use arrival::Offers;
use trips::Trips;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ArmyOrder {
    player: PlayerId,
    /// Where the men gather.
    place: WorldPosition,
    lines: Vec<ArmyLine>,
    waits: ArmyWait,
    /// Display and benchmark data do not change simulation state. Reprice
    /// restored queues and omit samples whose start predates the recording.
    #[serde(skip)]
    arrival_seconds: Option<[u64; 2]>,
    #[serde(skip)]
    issued: Option<u64>,
    /// Priced walks are kept until their ground closes, so they are saved:
    /// a loaded game must not price them afresh.
    trips: Trips,
    /// The Captains who came to lead the men.
    captains: Vec<EntityId>,
    /// The line of each queue entry of this order, by building and entry.
    entries: BTreeMap<(EntityId, u64), u8>,
    /// Places given out around `place`.
    stood: u32,
}

/// Every open order, kept with the match and its saves.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct ArmyOrders {
    last: u32,
    open: BTreeMap<u32, ArmyOrder>,
}

impl GameWorld {
    /// A queue entry has already been paid for. The rest of the line
    /// still has first claim on the resources of its owner.
    pub(in crate::game_world) fn unpaid_army(
        &self,
        player: PlayerId,
    ) -> impl Iterator<Item = ArmyLine> + '_ {
        self.economy
            .armies_by_player
            .range((player, 0)..=(player, u32::MAX))
            .filter_map(|&(_, id)| self.economy.army_orders.open.get(&id))
            .flat_map(|o| o.lines.iter().copied())
            .filter(|line| line.left() != 0)
    }
}

impl ArmyOrders {
    /// The order of `player` that put this entry in the queue. Whoever took the
    /// building over since trains the man for himself.
    fn of(&self, player: PlayerId, building: EntityId, entry: u64) -> Option<u32> {
        let mut open = self.open.iter().filter(|(_, o)| o.player == player);
        open.find(|(_, order)| order.entries.contains_key(&(building, entry)))
            .map(|(&id, _)| id)
    }

    pub(crate) fn hash(&self, hash: &mut blake3::Hasher) {
        if self.last == 0 {
            return;
        }
        hash.update(&self.last.to_le_bytes());
        for (id, order) in &self.open {
            hash.update(&id.to_le_bytes());
            hash.update(&order.player.0.to_le_bytes());
            hash.update(&order.place.x.to_le_bytes());
            hash.update(&order.place.y.to_le_bytes());
            hash.update(&order.stood.to_le_bytes());
            hash.update(&[order.lines.len() as u8, order.captains.len() as u8]);
            for line in &order.lines {
                hash.update(&line.kind.to_le_bytes());
                for count in [line.wanted, line.trained, line.queued] {
                    hash.update(&count.to_le_bytes());
                }
            }
            for captain in &order.captains {
                hash.update(&captain.0.to_le_bytes());
            }
            for (&(building, entry), &line) in &order.entries {
                hash.update(&building.0.to_le_bytes());
                hash.update(&entry.to_le_bytes());
                hash.update(&[line]);
            }
            order.trips.hash(hash);
        }
    }
}

impl GameWorld {
    /// The open orders of `player`, the oldest first.
    pub fn army_orders(&self, player: PlayerId) -> ArmyReports {
        let open = self.economy.army_orders.open.iter();
        let leads = |captain: &&EntityId| {
            self.unit(**captain)
                .is_some_and(|g| g.hp > 0 && g.player == player)
        };
        let own = open
            .filter(|(_, order)| order.player == player)
            .map(|(&id, order)| ArmyReport {
                id,
                place: order.place,
                lines: order.lines.clone(),
                waits: order.waits,
                arrival_seconds: order.arrival_seconds,
                captains: order
                    .captains
                    .iter()
                    .filter(leads)
                    .count()
                    .try_into()
                    .unwrap_or(u8::MAX),
            });
        ArmyReports(own.collect())
    }

    /// Raises an army of `mix` at `place`. The men are paid for as they are
    /// queued, not in advance.
    pub fn issue_raise_army(
        &mut self,
        player: PlayerId,
        place: WorldPosition,
        mix: &ArmyMix,
    ) -> Result<u32, EconomyError> {
        if !self.economy.players.contains_key(&player) {
            return Err(EconomyError::NotOwner);
        }
        if !self.config.valid_map_position(place) {
            return Err(crate::GameWorldError::InvalidPosition.into());
        }
        if !mix.valid() {
            return Err(EconomyError::InvalidTarget);
        }
        for &(code, _) in &mix.0 {
            UnitKind::from_code(code).ok_or(EconomyError::WrongUnitKind)?;
        }
        let id = self
            .economy
            .army_orders
            .last
            .checked_add(1)
            .ok_or(EconomyError::Capacity)?;
        let line = |&(kind, wanted): &(u16, u32)| ArmyLine {
            kind,
            wanted,
            trained: 0,
            queued: 0,
        };
        let order = ArmyOrder {
            player,
            place: self.config.snap_ground_position(place),
            lines: mix.0.iter().map(line).collect(),
            waits: ArmyWait::Nothing,
            arrival_seconds: None,
            issued: Some(self.tick.0),
            trips: Trips::default(),
            captains: Vec::new(),
            entries: BTreeMap::new(),
            stood: 0,
        };
        let offers = self.army_sites(&order);
        if offers.iter().any(Offers::empty) {
            return Err(EconomyError::RequirementMissing);
        }
        self.economy.army_orders.last = id;
        self.economy.armies_by_player.insert((player, id));
        self.economy.army_orders.open.insert(id, order);
        if !self.fill_army_order(id, Some(offers)) {
            self.issue_cancel_army(player, id)?;
            return Err(EconomyError::RequirementMissing);
        }
        Ok(id)
    }

    /// Ends an order: what still stands in the queues is paid back, the men
    /// already trained stay.
    pub fn issue_cancel_army(&mut self, player: PlayerId, id: u32) -> Result<(), EconomyError> {
        let order = self.economy.army_orders.open.get(&id);
        if order.ok_or(EconomyError::UnknownEntity)?.player != player {
            return Err(EconomyError::NotOwner);
        }
        let Some(order) = self.economy.army_orders.open.remove(&id) else {
            return Err(EconomyError::UnknownEntity);
        };
        self.economy.armies_by_player.remove(&(player, id));
        for &(building, entry) in order.entries.keys() {
            // A building that fell took its queue along.
            let _ = self.issue_cancel_production(player, building, entry, false);
        }
        Ok(())
    }

    /// Fills the queues of every open order once a second.
    pub(in crate::game_world::economy) fn advance_army_orders(&mut self) {
        let second = u64::from(self.config.tick_hz);
        let phase = self.tick.0 % second;
        if phase == 0 && !self.economy.army_marches.is_empty() {
            self.observe_army_arrivals();
        }
        if self.economy.army_orders.open.is_empty() {
            return;
        }
        // The saved order number fixes the phase across worker counts and
        // reloads. Spread route work across the second even after a map edit.
        let open: Vec<_> = self
            .economy
            .army_orders
            .open
            .keys()
            .copied()
            .filter(|&id| u64::from(id.wrapping_sub(1)) % second == phase)
            .collect();
        for id in open {
            self.fill_army_order(id, None);
        }
    }

    fn army_sites(&self, order: &ArmyOrder) -> Vec<Offers> {
        order
            .lines
            .iter()
            .map(|line| {
                UnitKind::from_code(line.kind)
                    .filter(|_| line.trained < line.wanted)
                    .map_or_else(Offers::default, |kind| self.army_offers(order, kind))
            })
            .collect()
    }

    /// Puts as many men of an order into the queues as there are room, housing
    /// and resources for, each time of the kind the army lacks most. False when
    /// every producer refuses a kind of which not a single man is under way; a
    /// kind of which a building holds only one (a Steward) waits with the rest.
    fn fill_army_order(&mut self, id: u32, initial: Option<Vec<Offers>>) -> bool {
        let Some(mut order) = self.economy.army_orders.open.remove(&id) else {
            return true;
        };
        let mut possible = true;
        let player = order.player;
        // A building that fell took its queue along: those men are wanted again.
        let buildings = &self.economy.buildings;
        order.entries.retain(|(building, entry), _| {
            buildings.get(building).is_some_and(|b| {
                b.player == player && b.production_queue.iter().any(|e| e.id == *entry)
            })
        });
        order.waits = ArmyWait::Nothing;
        for (at, line) in order.lines.iter_mut().enumerate() {
            let own = order.entries.values().filter(|l| usize::from(**l) == at);
            line.queued = own.count() as u32;
        }
        let mut offers = initial.unwrap_or_else(|| self.army_sites(&order));
        let mut trips = std::mem::take(&mut order.trips);
        trips.begin(|id| self.economy.buildings.contains_key(id));
        let had_sites: Vec<_> = offers.iter().map(|sites| !sites.empty()).collect();
        let mut no_way = self.reconsider_army(&mut order, &mut offers, &mut trips);
        let mut stopped: Vec<_> = order.lines.iter().map(|line| line.left() == 0).collect();
        let homes = self.player_economy(player).map_or(0, |p| {
            p.population_cap.saturating_sub(p.population_used) as usize
        });
        loop {
            // The line that is furthest behind its share of the army.
            let share = |line: &ArmyLine| u64::from(line.trained + line.queued + 1);
            let behind = order
                .lines
                .iter()
                .enumerate()
                .filter(|(at, _)| !stopped[*at]);
            let next = behind.min_by(|(a, x), (b, y)| {
                (share(x) * u64::from(y.wanted))
                    .cmp(&(share(y) * u64::from(x.wanted)))
                    .then(a.cmp(b))
            });
            let Some(at) = next.map(|(at, _)| at) else {
                break;
            };
            if order.entries.len() >= homes {
                order.waits = ArmyWait::Houses;
                break;
            }
            let left = order.lines[at].left();
            let Some(building) = offers[at].next_slot(self, &order, &mut trips, left) else {
                stopped[at] = true;
                if offers[at].empty() {
                    no_way |= had_sites[at];
                    order.waits = ArmyWait::Producer;
                }
                continue;
            };
            let Some(kind) = UnitKind::from_code(order.lines[at].kind) else {
                break;
            };
            match self.enqueue_army(&mut order, &mut offers, at, building) {
                Ok(()) => {
                    stopped[at] = order.lines[at].left() == 0;
                }
                Err(EconomyError::InsufficientResources | EconomyError::InsufficientFood) => {
                    order.waits = self.army_shortage(player, kind);
                    stopped[at] = true;
                }
                // The next producer may still do: this one lacks something.
                Err(_) => {
                    offers[at].remove(building);
                    if offers[at].empty() {
                        stopped[at] = true;
                        order.waits = ArmyWait::Producer;
                        let line = &order.lines[at];
                        possible &= line.queued + line.trained > 0;
                    }
                }
            }
        }
        // Houses may burn while the last men stand in the queues.
        if order.waits == ArmyWait::Nothing && order.entries.len() > homes {
            order.waits = ArmyWait::Houses;
        }
        if no_way {
            order.waits = ArmyWait::NoRoute;
        }
        order.arrival_seconds = self.army_estimate(&order, &mut offers, &mut trips);
        self.route_metrics.army_route_queries += trips.searches;
        trips.done();
        order.trips = trips;
        let done = |line: &ArmyLine| line.trained >= line.wanted;
        if order.lines.iter().all(done) {
            self.economy.armies_by_player.remove(&(order.player, id));
        } else {
            self.economy.army_orders.open.insert(id, order);
        }
        possible
    }

    fn army_shortage(&self, player: PlayerId, kind: UnitKind) -> ArmyWait {
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let kind = self.upgrade_unit_kind(player, kind, researched);
        let stock = self.player_economy(player).map(|p| p.stockpile);
        let cost = self.player_unit_training(player, kind).map(|t| t.cost);
        let (Some(stock), Some(cost)) = (stock, cost) else {
            return ArmyWait::Producer;
        };
        if stock.wood < cost.wood {
            ArmyWait::Wood
        } else if stock.gold < cost.gold {
            ArmyWait::Gold
        } else if stock.stone < cost.stone {
            ArmyWait::Stone
        } else {
            ArmyWait::Food
        }
    }

    /// Where the man of a queue entry is going when it belongs to an army.
    pub(super) fn army_place(
        &self,
        player: PlayerId,
        building: EntityId,
        entry: u64,
    ) -> Option<WorldPosition> {
        let orders = &self.economy.army_orders;
        let id = orders.of(player, building, entry)?;
        orders.open.get(&id).map(|order| order.place)
    }

    /// A crossing vanished while the recruit was training. Pay back a
    /// completed head that cannot leave for the army, without reducing demand
    /// or blocking the player's own queue behind it.
    pub(super) fn retry_army_head(&mut self, player: PlayerId, id: EntityId, entry: u64) {
        let orders = &mut self.economy.army_orders;
        if let Some(order) = orders
            .of(player, id, entry)
            .and_then(|n| orders.open.get_mut(&n))
            && let Some(at) = order.entries.remove(&(id, entry))
        {
            let line = &mut order.lines[usize::from(at)];
            line.queued = line.queued.saturating_sub(1);
            order.waits = ArmyWait::NoRoute;
            order.arrival_seconds = None;
            let _ = self.issue_cancel_production(player, id, entry, false);
        }
    }

    /// A player who takes a man out of a queue wants one man fewer.
    pub(super) fn leave_army(&mut self, player: PlayerId, building: EntityId, entry: u64) {
        let orders = &mut self.economy.army_orders;
        let Some(order) = orders
            .of(player, building, entry)
            .and_then(|id| orders.open.get_mut(&id))
        else {
            return;
        };
        if let Some(line) = order.entries.remove(&(building, entry)) {
            let line = &mut order.lines[usize::from(line)];
            line.queued = line.queued.saturating_sub(1);
            line.wanted = line.wanted.saturating_sub(1);
        }
    }

    /// Every saved order must be one its player could have made. What it holds
    /// in the queues is counted afresh by its next filling.
    pub(crate) fn restore_army_orders(&mut self, mut orders: ArmyOrders) -> bool {
        let valid = orders.open.iter().all(|(&id, order)| {
            id <= orders.last
                && self.economy.players.contains_key(&order.player)
                && self.config.valid_map_position(order.place)
                && !order.lines.is_empty()
                && order
                    .lines
                    .iter()
                    .all(|line| UnitKind::from_code(line.kind).is_some())
                && order
                    .entries
                    .values()
                    .all(|&line| usize::from(line) < order.lines.len())
        });
        if !valid {
            return false;
        }
        for order in orders.open.values_mut() {
            order.issued = None;
            // The report must not add walks the saved game did not hold.
            let mut sites = self.army_sites(order);
            order.arrival_seconds = self.army_estimate(order, &mut sites, &mut order.trips.clone());
        }
        self.economy.armies_by_player = orders
            .open
            .iter()
            .map(|(&id, order)| (order.player, id))
            .collect();
        self.economy.army_orders = orders;
        true
    }
}
