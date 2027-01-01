//! One decision's view: the world, the budget and the order helpers.
mod bill;
mod civilisation;
mod enemies;
mod ids;
mod land;
mod manager;
mod resources;

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

use aoe_sdk::{Age, BuildingKind, EntityId, Event, Order, ResourceKind, UnitKind};

use crate::blackboard::{Blackboard, Settlements, Tracked, slot};
use crate::config::Config;
use crate::geometry::{clamp_tile, dist};
use crate::seat::Seat;
use crate::view::{Building, Economy, Node, Tile, Unit, View};
pub use ids::Ids;

/// Tile distances one memo keeps before starting over.
const DROPOFF_MEMO: usize = 65_536;

/// Ends a manager's admitted work before it sends an excess order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrderBudgetExhausted;

/// A cost as food, wood, gold, stone.
pub type Cost = [u32; 4];

/// Soldiers per unit line, in the order the lines were first counted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lines(Vec<(UnitKind, u32)>);

impl Lines {
    pub fn add(&mut self, line: UnitKind, count: u32) {
        match self.0.iter_mut().find(|(kind, _)| *kind == line) {
            Some((_, n)) => *n += count,
            None => self.0.push((line, count)),
        }
    }

    pub fn get(&self, line: UnitKind) -> u32 {
        self.0
            .iter()
            .find(|(kind, _)| *kind == line)
            .map_or(0, |(_, n)| *n)
    }

    pub fn values(&self) -> impl Iterator<Item = &u32> {
        self.0.iter().map(|(_, n)| n)
    }

    pub fn iter(&self) -> impl Iterator<Item = (UnitKind, u32)> {
        self.0.iter().copied()
    }
}

/// The resources that take each kind as a drop-off.
fn dropoff_kinds(kind: ResourceKind) -> [BuildingKind; 2] {
    let camp = match kind {
        ResourceKind::Food => BuildingKind::Mill,
        ResourceKind::Wood => BuildingKind::LumberCamp,
        ResourceKind::Gold | ResourceKind::Stone => BuildingKind::MiningCamp,
    };
    [BuildingKind::TownCenter, camp]
}

/// Units an order gives work to.
fn worked_units(order: &Order) -> Vec<u32> {
    let ids = |list: &[EntityId]| list.iter().map(|id| id.0).collect();
    match order {
        Order::Gather { unit, .. }
        | Order::Farm { unit, .. }
        | Order::Move { unit, .. }
        | Order::AutoScout { unit, .. }
        | Order::Attack { unit, .. }
        | Order::Stop { unit }
        | Order::Garrison { unit, .. }
        | Order::Relic(aoe_sdk::RelicAction::PickUp { monk: unit, .. })
        | Order::Relic(aoe_sdk::RelicAction::Drop { monk: unit }) => vec![unit.0],
        Order::Build { builders, .. }
        | Order::BuildBridge { builders, .. }
        | Order::Construct { builders, .. } => ids(builders),
        Order::Hunt { units, .. } | Order::FormationMove { units, .. } => ids(units),
        _ => Vec::new(),
    }
}

/// Everything a manager needs for one decision, computed once.
pub struct Context<'a> {
    pub world: &'a dyn View,
    civ: Option<&'a aoe_sdk::rules::Civilisation>,
    tick_hz: u32,
    known_land: std::cell::RefCell<BTreeMap<Tile, bool>>,
    pub events: &'a [Event],
    pub board: &'a mut Blackboard,
    pub config: &'a Config,
    seat: &'a mut dyn Seat,
    pub tick: u64,
    pub economy: Option<Economy>,
    pub units: Vec<Unit>,
    pub villagers: Vec<Unit>,
    pub late_economy: bool,
    pub scouts: Vec<Unit>,
    /// Soldiers a Captain leads take his orders, not ours.
    pub led: Vec<Unit>,
    pub army: Vec<Unit>,
    pub fleet: Vec<Unit>,
    pub buildings: Vec<Building>,
    building_counts: [[usize; 2]; BuildingKind::CODES.len()],
    pub enemies: Vec<Unit>,
    pub center: Option<Building>,
    pub home: Option<Tile>,
    pub queued: u32,
    pub spent: Cost,
    /// Set by a manager that needs the Town Center's queue to drain.
    pub hold_town_center: bool,
    pub saving_castle: bool,
    pub hold_military_training: bool,
    /// Producers held for research or already given a Castle opening order.
    pub draining: BTreeSet<u32>,
    pub production_drain: bool,
    /// Units that already got an order this decision.
    pub busy: BTreeSet<u32>,
    pub scout_intercept_target: Option<u32>,
    resources: [Option<Vec<Node>>; 4],
    spots: [Option<Vec<Tile>>; 4],
    land_routes: BTreeMap<(Tile, Tile), Option<Vec<Tile>>>,
    land_checks: BTreeMap<(Tile, Tile), bool>,
    land_queries: u32,
    pub land_query_limit: u32,
    site_queries: u32,
    pub orders: u32,
    pub order_limit: u32,
    pub centers: Vec<Tile>,
    pub reserved_workers: BTreeSet<u32>,
    lines: OnceCell<Lines>,
    specialists: [OnceCell<Option<BuildingKind>>; 4],
    enemy_buildings: OnceCell<Vec<Building>>,
}

impl<'a> Context<'a> {
    pub fn new(
        world: &'a dyn View,
        events: &'a [Event],
        board: &'a mut Blackboard,
        config: &'a Config,
        seat: &'a mut dyn Seat,
    ) -> Self {
        let tick = world.tick();
        let economy = world.economy();
        let units = world.my_units();
        let villagers: Vec<Unit> = units
            .iter()
            .filter(|u| u.kind == UnitKind::Villager)
            .cloned()
            .collect();
        let castle = economy
            .as_ref()
            .is_some_and(|e| matches!(e.age, Age::Castle | Age::Imperial));
        let late_economy = castle && villagers.len() >= config.late_economy_min_villagers;
        let (scouts, military, fleet) = civilisation::forces(world, &units);
        let led = military
            .iter()
            .filter(|u| u.commanded_by.is_some())
            .map(|u| (*u).clone())
            .collect();
        let army: Vec<Unit> = military
            .iter()
            .filter(|u| u.commanded_by.is_none())
            .map(|u| (*u).clone())
            .collect();
        let buildings = world.my_buildings();
        let enemies = world.visible_enemies();
        let center = world.town_center();
        if let Some(c) = &center {
            board.home = Some(c.center());
        } else if let Some(v) = villagers.first() {
            board.home = Some(v.tile());
        }
        let home = center.as_ref().map(Building::center).or(board.home);
        // All managers read this same view. Count foundations and complete
        // buildings while reading the queue, once for the whole decision.
        let mut queued = 0;
        let mut centers = Vec::new();
        let mut building_counts = [[0; 2]; BuildingKind::CODES.len()];
        let mut managers: Vec<_> = units.iter().map(|u| u.id).collect();
        for b in &buildings {
            queued += b.queued_units.len() as u32;
            let totals = &mut building_counts[b.kind as usize];
            totals[0] += 1;
            totals[1] += usize::from(b.complete);
            if b.kind == BuildingKind::TownCenter && b.complete {
                centers.push(b.center());
            }
            managers.extend(b.garrison.iter().map(|g| g.0));
        }
        // Each node's distance to every Town Center is kept while the sites stay.
        let sites = (centers.clone(), home);
        if board.settlements.sites.as_ref() != Some(&sites)
            || board.settlements.distances.len() > DROPOFF_MEMO
        {
            board.settlements = Settlements {
                sites: Some(sites),
                distances: BTreeMap::new(),
            };
        }
        let managers = Ids::new(managers);
        board.captains.retain(|i| managers.contains(*i));
        let building_ids = Ids::new(buildings.iter().map(|b| b.id));
        board
            .seated
            .retain(|i, target| managers.contains(*i) && building_ids.contains(*target));
        managers.prune(&mut board.manager_settings);
        managers.prune(&mut board.gather_retries);
        managers.prune(&mut board.captain_training);
        // Until a Town Center is complete, Vassal workers are free to rebuild one.
        let recovering = centers.is_empty();
        let reserved_workers = if recovering {
            BTreeSet::new()
        } else {
            board.vassal_workers.values().flatten().copied().collect()
        };
        let army_ids = Ids::new(army.iter().filter(|u| u.alive).map(|u| u.id));
        army_ids.prune(&mut board.marched);
        army_ids.prune(&mut board.march_sent);
        army_ids.prune(&mut board.march_kept);
        land::refresh_memory(board, world, tick);
        Self {
            world,
            civ: world.civilisation(),
            tick_hz: world.tick_hz(),
            known_land: Default::default(),
            events,
            board,
            config,
            seat,
            tick,
            economy,
            units,
            villagers,
            late_economy,
            scouts,
            led,
            army,
            fleet,
            buildings,
            building_counts,
            enemies,
            center,
            home,
            queued,
            spent: [0; 4],
            hold_town_center: false,
            saving_castle: false,
            hold_military_training: false,
            draining: BTreeSet::new(),
            production_drain: false,
            busy: BTreeSet::new(),
            scout_intercept_target: None,
            resources: Default::default(),
            spots: Default::default(),
            land_routes: BTreeMap::new(),
            land_checks: BTreeMap::new(),
            land_queries: 0,
            land_query_limit: config.land_queries_per_decision,
            site_queries: 0,
            orders: 0,
            order_limit: config.orders_per_decision,
            centers,
            reserved_workers,
            lines: OnceCell::new(),
            specialists: Default::default(),
            enemy_buildings: OnceCell::new(),
        }
    }

    pub fn settlement_distance(&mut self, tile: Tile) -> f64 {
        if let Some(known) = self.board.settlements.distances.get(&tile) {
            return *known;
        }
        let distance = if self.centers.is_empty() {
            self.home.map_or(1e9, |home| dist(tile, home))
        } else {
            self.centers
                .iter()
                .map(|center| dist(tile, *center))
                .fold(f64::INFINITY, f64::min)
        };
        self.board.settlements.distances.insert(tile, distance);
        distance
    }

    // ----- queries ----------------------------------------------------------
    pub fn feudal(&self) -> bool {
        self.economy
            .as_ref()
            .is_some_and(|e| matches!(e.age, Age::Feudal | Age::Castle | Age::Imperial))
    }

    /// Castle Age or later: every Castle capability stays in Imperial Age.
    pub fn castle(&self) -> bool {
        self.economy
            .as_ref()
            .is_some_and(|e| matches!(e.age, Age::Castle | Age::Imperial))
    }

    pub fn imperial(&self) -> bool {
        self.economy
            .as_ref()
            .is_some_and(|e| e.age == Age::Imperial)
    }

    pub fn count(&self, kind: BuildingKind, complete: bool) -> usize {
        self.building_counts[kind as usize][usize::from(complete)]
    }

    /// Tiles from a node to the nearest finished building that takes it.
    pub fn dropoff_distance(&mut self, node: &Node) -> f64 {
        let i = slot(node.kind);
        if self.spots[i].is_none() {
            let kinds = dropoff_kinds(node.kind);
            let spots: Vec<Tile> = self
                .buildings
                .iter()
                .filter(|b| b.complete && kinds.contains(&b.kind))
                .map(Building::center)
                .collect();
            // Distances are kept while the kind's sites stay the same.
            let stale = self.board.dropoffs[i]
                .as_ref()
                .is_none_or(|(held, known)| *held != spots || known.len() > DROPOFF_MEMO);
            if stale {
                self.board.dropoffs[i] = Some((spots.clone(), BTreeMap::new()));
            }
            self.spots[i] = Some(spots);
        }
        let spots = self.spots[i].as_deref().unwrap_or_default();
        if spots.is_empty() {
            return 1e9;
        }
        let Some((_, known)) = self.board.dropoffs[i].as_mut() else {
            return 1e9;
        };
        *known.entry(node.tile()).or_insert_with(|| {
            spots
                .iter()
                .map(|s| dist(node.tile(), *s))
                .fold(f64::INFINITY, f64::min)
        })
    }

    /// `tile`, or the nearest tile around it the server has not refused as a
    /// destination (a tree, water or a building: asking again changes nothing).
    pub fn unrefused(&self, tile: Tile) -> Tile {
        let bad = &self.board.bad_moves;
        if !bad.contains(&tile) {
            return tile;
        }
        let size = self.world.map_size();
        for radius in [2, 4, 6, 9, 13] {
            for (dx, dy) in [
                (1, 0),
                (0, 1),
                (-1, 0),
                (0, -1),
                (1, 1),
                (-1, 1),
                (1, -1),
                (-1, -1),
            ] {
                let candidate = clamp_tile((tile.0 + dx * radius, tile.1 + dy * radius), size, 3);
                if !bad.contains(&candidate) {
                    return candidate;
                }
            }
        }
        tile
    }

    // ----- budget -----------------------------------------------------------
    pub fn combat_lines(&self) -> &Lines {
        self.lines.get_or_init(|| {
            let mut kinds = Lines::default();
            let soldiers = self.army.iter().chain(&self.led).filter(|u| u.alive);
            for unit in soldiers {
                kinds.add(unit.kind, 1);
            }
            for unit in self.fleet.iter().filter(|u| u.alive) {
                kinds.add(unit.kind, 1);
            }
            for building in &self.buildings {
                if building.queue_length > 0 {
                    for kind in &building.queued_units {
                        if self.land_soldier(*kind) || self.warship(*kind) {
                            kinds.add(*kind, 1);
                        }
                    }
                }
                for (_, kind, hp, _) in &building.garrison {
                    if *hp > 0 && self.land_soldier(*kind) {
                        kinds.add(*kind, 1);
                    }
                }
            }
            let mut lines = Lines::default();
            for (kind, count) in kinds.iter() {
                lines.add(self.unit_profile(kind).line, count);
            }
            lines
        })
    }

    pub fn spend(&mut self, cost: Cost) -> Result<(), OrderBudgetExhausted> {
        self.require_order_budget()?;
        for (spent, price) in self.spent.iter_mut().zip(cost) {
            *spent += price;
        }
        Ok(())
    }

    /// Set aside at most what is left of the stock.
    pub fn reserve(&mut self, cost: Cost) {
        let Some(e) = &self.economy else {
            return;
        };
        let have = [e.food, e.wood, e.gold, e.stone];
        for i in 0..4 {
            self.spent[i] += cost[i].min(have[i].saturating_sub(self.spent[i]));
        }
    }

    pub fn try_spend(&mut self, cost: Cost) -> Result<bool, OrderBudgetExhausted> {
        if self.can_afford(cost) {
            self.spend(cost)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Room left in the population cap after what is queued.
    pub fn free_population(&self) -> i64 {
        self.economy.as_ref().map_or(0, |e| {
            i64::from(e.population_cap) - i64::from(e.population) - i64::from(self.queued)
        })
    }

    // ----- orders -----------------------------------------------------------
    pub fn require_order_budget(&self) -> Result<(), OrderBudgetExhausted> {
        if self.orders >= self.order_limit.min(self.config.orders_per_decision) {
            Err(OrderBudgetExhausted)
        } else {
            Ok(())
        }
    }

    /// Send an order and remember it until its verdict arrives. `None` when
    /// the order budget is spent: nothing is sent then.
    pub fn order(&mut self, name: &str, order: Order) -> Option<u64> {
        self.require_order_budget().ok()?;
        let workers = worked_units(&order);
        crate::play::constructor::errands::record(self, &order, &workers);
        for unit in workers {
            self.busy.insert(unit);
            // Another order ends the march it was on; `march` notes its own.
            self.board.march_sent.remove(&unit);
        }
        let sequence = self.seat.send(order.clone());
        let tracked = &mut self.board.tracked;
        tracked.insert(
            sequence,
            Tracked {
                name: name.to_owned(),
                order,
                tick: self.tick,
            },
        );
        if tracked.len() > 4096 {
            let stale: Vec<u64> = tracked.keys().take(1024).copied().collect();
            for sequence in stale {
                tracked.remove(&sequence);
            }
        }
        self.orders += 1;
        self.board.bump("orders");
        self.board.bump(&format!("order:{name}"));
        Some(sequence)
    }
}
