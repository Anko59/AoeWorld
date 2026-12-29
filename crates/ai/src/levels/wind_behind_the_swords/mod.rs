//! Wind behind the Swords, a tournament AI (docs/ai-league.md) written by Claude Opus 5.6. An
//! early Castle Age town buys its axes and barrows when they pay for themselves. Swordsmen and
//! rams break the forts, bows led by the clock of their weapon stand behind them out of the
//! arrows, and at home the outnumbered go under the roof and shoot from there.
mod boom;
mod colony;
mod ground;
mod horde;
mod land;
mod memory;
mod purse;
mod realm;
mod start;
mod vanguard;
mod war;

use aoe_sdk::{
    Building, BuildingKind, EntityId, Event, Stockpile, Tech, TileCoord, TileRect, Unit, UnitKind,
    World,
    program::{Orders, Player},
};
use ground::{around, dangerous, gap, near, table, toward, trains};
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
    Other(&'static str),
}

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
    progress: BTreeMap<EntityId, u16>,
    idle_since: BTreeMap<EntityId, u64>,
    /// How often somebody was sent after each sheep.
    chases: BTreeMap<EntityId, u32>,
    known: BTreeMap<EntityId, Known>,
    home_hit: u64,
    worker_losses: std::collections::VecDeque<(u64, TileCoord)>,
    belled: bool,
    farm_goal: usize,
    /// How many miners find a place at our camps.
    gold_room: usize,
    lode: Option<TileCoord>,
    /// The gold an age waits for: the Market leaves it alone.
    purse: u32,
    /// Trees refused again and again: the map remembers forests that others felled.
    stumps: BTreeMap<u64, u8>,
    /// Whether any of our towns still has a forest to cut.
    timber: bool,
    /// Wild food on land and in the sea, and when it was counted.
    wild: Option<(u64, u32, u32)>,
    /// The mine nearest to the first town, and when it was looked up.
    vein: Option<(u64, Option<aoe_sdk::ResourceNode>)>,
    turns: u64,
    /// The ground under our buildings, as the last look at the town found it: every marching
    /// order reads it.
    plots: Vec<TileRect>,
    men: Vec<UnitKind>,
    /// How many of the men shoot.
    archers: usize,
    /// Only our soldiers use seated prices and combat stats.
    own_profiles: BTreeMap<u16, war::Profile>,
    /// The next forest that wants a Lumber Camp.
    grove: Option<TileCoord>,
    /// Since when no House finds a place although the town is full and can pay for one.
    boxed_since: u64,
    boxed: bool,
    spans: usize,
    /// The last moment when anything was delivered.
    barren_since: u64,
    escapes: u32,
    starving: bool,
    lean: bool,
    woodless: bool,
    /// Hardly a tree near home and no Market yet: its 175 wood come before everything.
    tight: bool,
    /// No trees, but a Market: gold buys the wood.
    dry: bool,
    /// Who died since the last decision.
    fallen: BTreeSet<EntityId>,
    start: start::Start,
    war: war::War,
    bows: horde::Bows,
    /// Where enemy Town Centers fell, and when.
    taken_towns: Vec<(TileCoord, u64)>,
    trek: Option<colony::Trek>,
    /// The crew that raises Barracks behind the host.
    camp: Option<vanguard::Camp>,
    /// Places where no colony could be founded.
    barren: Vec<(TileCoord, u64)>,
    /// Order clocks of colonists.
    walks: BTreeMap<EntityId, u64>,
}
/// The town as one decision counts it.
#[derive(Clone, Copy)]
pub struct Census<'a> {
    pub home: TileCoord,
    pub count: usize,
    pub soldiers: usize,
    pub villagers: &'a [Unit],
    pub buildings: &'a [Building],
}

/// What to build, where, how far from there it may stand, and with how many builders.
#[derive(Clone, Copy)]
pub struct Works {
    pub kind: BuildingKind,
    pub at: TileCoord,
    pub radius: i32,
    pub hands: usize,
}

/// A new instance of this AI for one seat.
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
    pub refunded: bool,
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
            refunded: false,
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
        self.skirmish(&mut turn);
        // Town and war decide in turns: each looks at the whole realm, and one second is soon
        // enough for both. In the opening every second of a Villager counts and little is there.
        self.turns += 1;
        let early = world.seconds() < 900;
        let war = self.turns.is_multiple_of(2);
        // A grown town has deep queues: every other second is enough for it.
        let grown = self.men.len() >= 120 && self.plots.len() >= 200;
        if early || (!war && !(grown && self.turns % 4 == 3)) {
            self.run_realm(&mut turn, &economy);
        }
        if early || war {
            if early || self.turns.is_multiple_of(4) {
                self.remember(world);
            }
            self.run_war(&mut turn);
        }
    }
}
