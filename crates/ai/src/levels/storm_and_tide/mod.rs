//! Storm and Tide, a tournament AI (docs/ai-league.md) written by Claude Opus 5.6. Feudal
//! Archers haunt the nearest rival's wood lines, step back from blades and shoot again. From the
//! Castle Age on the food that bows leave over becomes swordsmen from many Barracks: they break
//! towns while the bows shoot from behind them, and pikes meet the riders.
mod colony;
mod geometry;
mod land;
mod memory;
mod pack;
mod realm;
mod vanguard;
mod volley;
mod war;

use aoe_sdk::{
    Building, BuildingKind, EntityId, Event, Stockpile, Tech, TileCoord, TileRect, Unit, UnitKind,
    World,
    program::{Orders, Player},
};
use geometry::{around, gap, near, toward};
use std::collections::{BTreeMap, BTreeSet};

/// What an order was about, so that a refusal teaches something.
#[derive(Clone, Copy, Debug)]
pub enum Ask {
    Site(BuildingKind, TileCoord),
    Foe(EntityId),
    Raze(EntityId),
    Node(u64),
    Animal(EntityId),
    Study(Tech),
    Goal(TileCoord),
    Finish(EntityId),
    Other,
}

/// An enemy building seen once. The world forgets what leaves the view window; this does not.
#[derive(Clone, Copy, Debug)]
pub struct Known {
    pub owner: u64,
    pub kind: BuildingKind,
    pub area: TileRect,
}

impl Known {
    pub fn center(&self) -> TileCoord {
        TileCoord::new(
            (self.area.min.x + self.area.max.x) / 2,
            (self.area.min.y + self.area.max.y) / 2,
        )
    }
}

#[derive(Default)]
pub struct Ai {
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
    walks: BTreeMap<EntityId, u64>,
    /// Villagers on their way to a job of ours, and until when nobody else may call them.
    jobs: BTreeMap<EntityId, u64>,
    /// How often an animal was asked for, and the food it had then: some stand behind water.
    chased: BTreeMap<EntityId, (u32, u16)>,
    /// Foundations nobody can walk to.
    stranded: BTreeMap<EntityId, u32>,
    progress: BTreeMap<EntityId, u16>,
    idle_since: BTreeMap<EntityId, u64>,
    known: BTreeMap<EntityId, Known>,
    /// Standing buildings of a realm that the server lets nobody attack: that realm is out.
    ruins: BTreeMap<u64, BTreeSet<EntityId>>,
    /// Realms that are out, and until when we believe it.
    dead: BTreeMap<u64, u64>,
    /// Where enemy Town Centers fell, and when.
    taken_towns: Vec<(TileCoord, u64)>,
    trek: Option<colony::Trek>,
    /// Places where no colony could be founded.
    barren: Vec<(TileCoord, u64)>,
    home_hit: u64,
    /// The last blow anywhere on our land.
    hit_at: Option<(TileCoord, u64)>,
    farm_goal: usize,
    /// The crew that raises schools behind the biggest host.
    camp: Option<vanguard::Camp>,
    /// Hardly any food comes in and the larder is empty.
    starving: bool,
    fed_at: u64,
    /// Hardly any wood comes in and none is left.
    woodless: bool,
    /// The one building the town is stuck without, and since when its wood is awaited.
    owed: Option<(BuildingKind, u64)>,
    /// Debts that could not be paid in time: until when the next one has its turn.
    waived: BTreeMap<BuildingKind, u64>,
    /// Where Villagers of ours were killed lately.
    graves: Vec<(TileCoord, u64)>,
    fallen: BTreeSet<EntityId>,
    war: war::War,
    pack: pack::Pack,
    bows: volley::Bows,
    land: land::Land,
}

/// The town as one decision counts it.
#[derive(Clone, Copy)]
struct Village<'a> {
    home: TileCoord,
    count: usize,
    soldiers: usize,
    villagers: &'a [Unit],
    buildings: &'a [Building],
}

/// What to build, near which tile, how far from it and with how many builders.
struct Plot {
    kind: BuildingKind,
    at: TileCoord,
    radius: i32,
    hands: usize,
}

pub(crate) fn player() -> Box<dyn Player + Send + Sync> {
    Box::new(Ai::default())
}

/// One decision: the world, where orders go, and what is left to spend.
pub struct Turn<'a> {
    pub world: &'a World,
    pub orders: &'a mut Orders,
    pub bank: Stockpile,
    pub research: Vec<Tech>,
    pub sent: usize,
    pub now: u64,
    pub hz: u64,
}

impl Turn<'_> {
    fn unit_cost(&self, kind: UnitKind) -> Stockpile {
        self.world.civilisation().map_or_else(
            || aoe_sdk::rules::unit_cost(kind),
            |c| c.unit_cost(kind, &self.research),
        )
    }

    fn tech_cost(&self, tech: Tech) -> Stockpile {
        self.world.civilisation().map_or_else(
            || aoe_sdk::rules::tech_cost(tech),
            |c| c.tech_cost(tech, &self.research),
        )
    }

    fn building_cost(&self, kind: BuildingKind) -> Stockpile {
        self.world.civilisation().map_or_else(
            || aoe_sdk::rules::building_cost(kind),
            |c| c.building_cost(kind, &self.research),
        )
    }

    pub fn has(&self, cost: Stockpile) -> bool {
        let b = self.bank;
        b.food >= cost.food && b.wood >= cost.wood && b.gold >= cost.gold && b.stone >= cost.stone
    }

    pub fn pay(&mut self, cost: Stockpile) -> bool {
        let ok = self.has(cost);
        if ok {
            self.save(cost);
        }
        ok
    }

    /// Put resources aside for something that matters more than what follows.
    pub fn save(&mut self, cost: Stockpile) {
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
            research: economy.researched().collect(),
            sent: 0,
            now: world.tick(),
            hz,
        };
        if let Some(town) = world.town_center() {
            // Stay with the first town while it stands.
            let held = self.home.is_some_and(|h| {
                world
                    .my_buildings(Some(BuildingKind::TownCenter))
                    .iter()
                    .any(|b| near(b.center(), h, 3))
            });
            if !held {
                self.home = Some(town.center());
            }
        } else if self.home.is_none() {
            self.home = world.my_units(None).first().map(|u| u.tile());
        }
        self.learn(&turn, events);
        self.remember(world);
        // Bows first: a step back that comes late is a dead Archer.
        self.volleys(&mut turn);
        self.run_realm(&mut turn, &economy);
        self.run_war(&mut turn);
    }
}
