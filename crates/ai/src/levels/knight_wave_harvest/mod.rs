//! Knight Wave Harvest, a tournament entry (docs/ai-league.md), written by Claude Sonnet 5.6.
//! A Feudal screen protects the farms and Market that pay for the Knight wave. A local reserve
//! holds the economy while the expedition finishes enemy production.
mod ground;
mod memory;
mod realm;
mod war;

use aoe_sdk::{
    BuildingKind, EntityId, Event, Stockpile, Tech, TileCoord, TileRect, UnitKind, World,
    program::{Orders, Player},
};
use ground::{around, gap, near, toward};
use std::collections::{BTreeMap, VecDeque};

/// What an order was about, so that a refusal teaches something.
#[derive(Clone, Debug)]
enum Ask {
    Site(TileCoord),
    Foe(EntityId),
    Raze(EntityId),
    Node(u64),
    Animal(EntityId),
    Study(Tech),
    Goal(TileCoord),
    Other,
}

/// An enemy building seen once; it stays known after the view window moves on.
#[derive(Clone, Copy, Debug)]
struct Known {
    owner: u64,
    kind: BuildingKind,
    area: TileRect,
}

impl Known {
    fn center(&self) -> TileCoord {
        TileCoord::new(
            (self.area.min.x + self.area.max.x) / 2,
            (self.area.min.y + self.area.max.y) / 2,
        )
    }
}

/// Villagers on the way to one animal, waiting for each other.
struct HuntParty {
    animal: EntityId,
    workers: Vec<EntityId>,
    expires: u64,
}

#[derive(Default)]
struct Ai {
    home: Option<TileCoord>,
    owners: Vec<aoe_sdk::PlayerId>,
    asked: BTreeMap<u64, Ask>,
    bad_sites: Vec<(TileCoord, u64)>,
    no_site: BTreeMap<BuildingKind, u64>,
    bad_nodes: BTreeMap<u64, u64>,
    bad_targets: BTreeMap<EntityId, u64>,
    bad_goals: BTreeMap<TileCoord, u64>,
    bad_techs: BTreeMap<u8, u64>,
    timers: BTreeMap<&'static str, u64>,
    progress: BTreeMap<EntityId, u16>,
    known: BTreeMap<EntityId, Known>,
    /// Whether this civilisation has Knights.
    riders: Option<bool>,
    table: Option<Vec<aoe_sdk::rules::Technology>>,
    home_hit: u64,
    worker_losses: VecDeque<(u64, TileCoord)>,
    scout_id: Option<EntityId>,
    hunt_party: Option<HuntParty>,
    belled: bool,
    bell_at: u64,
    war: war::War,
}

pub(crate) fn player() -> Box<dyn Player + Send + Sync> {
    Box::new(Ai::default())
}

/// One decision: the world, where orders go, and what is left to spend.
struct Turn<'a> {
    world: &'a World,
    orders: &'a mut Orders,
    bank: Stockpile,
    now: u64,
    hz: u64,
    researched: Vec<Tech>,
    refunded: bool,
    sent: usize,
    planned_sites: Vec<TileRect>,
}

impl Turn<'_> {
    fn unit_cost(&self, kind: UnitKind) -> Stockpile {
        self.world.civilisation().map_or_else(
            || aoe_sdk::rules::unit_cost(kind),
            |c| c.unit_cost(kind, &self.researched),
        )
    }

    fn building_cost(&self, kind: BuildingKind) -> Stockpile {
        self.world.civilisation().map_or_else(
            || aoe_sdk::rules::building_cost(kind),
            |c| c.building_cost(kind, &self.researched),
        )
    }

    fn tech_cost(&self, tech: Tech) -> Stockpile {
        self.world.civilisation().map_or_else(
            || aoe_sdk::rules::tech_cost(tech),
            |c| c.tech_cost(tech, &self.researched),
        )
    }

    /// What costs none of a resource does not mind that it is short.
    fn has(&self, cost: Stockpile) -> bool {
        let b = self.bank;
        b.food >= cost.food && b.wood >= cost.wood && b.gold >= cost.gold && b.stone >= cost.stone
    }

    fn pay(&mut self, cost: Stockpile) -> bool {
        let ok = self.has(cost);
        if ok {
            self.save(cost);
        }
        ok
    }

    /// Puts resources aside for something that matters more than what follows.
    fn save(&mut self, cost: Stockpile) {
        self.bank.food = self.bank.food.saturating_sub(cost.food);
        self.bank.wood = self.bank.wood.saturating_sub(cost.wood);
        self.bank.gold = self.bank.gold.saturating_sub(cost.gold);
        self.bank.stone = self.bank.stone.saturating_sub(cost.stone);
    }
}

impl Player for Ai {
    fn decide(&mut self, world: &World, events: &[Event], orders: &mut Orders) {
        let Some(economy) = world.economy() else {
            return;
        };
        let hz = u64::from(world.tick_hz().max(1));
        let mut turn = Turn {
            world,
            orders,
            bank: economy.stockpile(),
            now: world.tick(),
            hz,
            researched: economy.researched().collect(),
            refunded: false,
            sent: 0,
            planned_sites: Vec::new(),
        };
        if let Some(town) = world.town_center() {
            self.home = Some(town.center());
        } else if self.due("find survivors", turn.now, 8 * hz) {
            let workers = world.my_units(Some(UnitKind::Villager));
            if let Some(first) = workers.first() {
                let mut patches = BTreeMap::<(i32, i32), usize>::new();
                for worker in &workers {
                    let tile = worker.tile();
                    *patches
                        .entry((tile.x.div_euclid(12), tile.y.div_euclid(12)))
                        .or_default() += 1;
                }
                let refuge = workers
                    .iter()
                    .max_by_key(|u| {
                        let t = u.tile();
                        patches
                            .get(&(t.x.div_euclid(12), t.y.div_euclid(12)))
                            .copied()
                            .unwrap_or(0)
                    })
                    .unwrap_or(first);
                self.home = Some(refuge.tile());
            } else if self.home.is_none() {
                self.home = world.my_units(None).first().map(|u| u.tile());
            }
        }
        if self.scout_id.is_none() && world.seconds() < 150 {
            let kind = world
                .civilisation()
                .map_or(UnitKind::Scout, |c| c.starting_scout());
            self.scout_id = world.my_units(Some(kind)).first().map(|u| u.id());
        }
        self.learn(&turn, events);
        self.remember(world);
        if self.due("realm", turn.now, hz) {
            self.run_realm(&mut turn, &economy);
        }
        self.run_war(&mut turn);
    }
}
