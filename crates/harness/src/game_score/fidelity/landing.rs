//! Soldiers aboard ships near an enemy's shore: the search for them, what a player would order, and
//! what is looked at. A cut keeps no order of a fleet, so both ways of playing get the same ones:
//! every ship lands its men at the water nearest the goal, and each man attacks from there.
pub(super) mod expedition;
use super::moments::{AROUND, Cast, Found, Game, is_soldier};
use super::scene::{Buildings, CALM_SECONDS, dead, finished, razed, share};
use super::towns::is_work;
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect, WorldPosition};
use aoe_map::WaterKind;
use aoe_simulation::{GameWorld, Terrain, UnitKind};
use std::collections::{BTreeMap, BTreeSet};

const LANDING_SECONDS: u64 = 15 * 60;
/// Tiles a ship may be from the building it is sent to.
const SAIL: i32 = 48;
/// Fewer soldiers of a realm aboard are no landing.
const PARTY: usize = 5;
/// Beaches a ship is sent to one after another until it takes one.
const TRIES: usize = 60;

fn far(a: TileCoord, b: TileCoord) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

impl Game {
    /// Ships of one realm with soldiers aboard near a building of an enemy who has soldiers, Towers
    /// or a Castle there; the most soldiers first.
    pub fn landings(&self) -> Vec<Found> {
        let ships = self.outdoors(|kind| kind == UnitKind::TransportShip);
        let mut aboard: BTreeMap<EntityId, Vec<EntityId>> = BTreeMap::new();
        for man in &self.world.units {
            if let Some(ship) = man.embarked_in
                && is_soldier(man.unit.kind)
                && man.unit.hp > 0
            {
                aboard.entry(ship).or_default().push(man.unit.id);
            }
        }
        let men = self.soldiers();
        let mut found = Vec::new();
        for ship in ships.iter().filter(|ship| aboard.contains_key(&ship.id)) {
            let near = self.world.buildings.iter();
            let near = near.filter(|b| far(b.footprint.min, ship.tile) <= SAIL);
            let enemies = near.filter(|b| self.world.at_war(ship.player, b.player));
            let nearest = enemies.min_by_key(|b| (far(b.footprint.min, ship.tile), b.id));
            let Some(goal) = nearest else {
                continue;
            };
            let (at, to) = (ship.tile, goal.footprint.min);
            let place = TileRect::new(
                TileCoord::new(at.x.min(to.x) - AROUND, at.y.min(to.y) - AROUND),
                TileCoord::new(at.x.max(to.x) + AROUND, at.y.max(to.y) + AROUND),
            );
            let fleet: Vec<EntityId> = ships
                .iter()
                .filter(|other| other.player == ship.player && far(other.tile, to) <= SAIL)
                .filter(|other| place.contains(other.tile) && aboard.contains_key(&other.id))
                .map(|other| other.id)
                .collect();
            let party: Vec<EntityId> = fleet.iter().flat_map(|ship| aboard[ship].clone()).collect();
            let defend = men.iter().filter(|man| man.player == goal.player);
            let defend = defend.filter(|man| place.contains(man.tile));
            let defend: Vec<EntityId> = defend.map(|man| man.id).collect();
            let works = self.world.buildings.iter().any(|b| {
                b.player == goal.player && is_work(b.kind) && place.contains(b.footprint.min)
            });
            if party.len() >= PARTY && (works || !defend.is_empty()) {
                found.push(Found {
                    place,
                    off: 1.0 / party.len() as f64,
                    cast: Cast::Landing(goal.player, to, fleet, [party, defend]),
                });
            }
        }
        found
    }
}

/// Dry tiles no farther than `SAIL` from the ship at the water it floats on, the nearest to the
/// goal first. `water` tells whether a tile is water; none outside the map.
pub(super) fn beaches(
    ship: TileCoord,
    goal: TileCoord,
    water: impl Fn(TileCoord) -> Option<bool>,
) -> Vec<TileCoord> {
    let around = |at: TileCoord| {
        (-1..=1).flat_map(move |y| (-1..=1).map(move |x| TileCoord::new(at.x + x, at.y + y)))
    };
    // From the ship on over the water: a pond nearer to the goal has shores it never reaches.
    let mut seen = BTreeSet::from([ship]);
    let mut afloat = vec![ship];
    let mut found = Vec::new();
    while let Some(tile) = afloat.pop() {
        for next in around(tile).filter(|&next| far(next, ship) <= SAIL) {
            if seen.insert(next) {
                match water(next) {
                    Some(true) => afloat.push(next),
                    Some(false) => found.push(next),
                    None => {}
                }
            }
        }
    }
    let steps = |a: TileCoord, b: TileCoord| (a.x - b.x).pow(2) + (a.y - b.y).pow(2);
    found.sort_by_key(|&tile| (steps(tile, goal), steps(tile, ship), tile.y, tile.x));
    found
}

pub(super) struct Landing {
    realm: PlayerId,
    goal: TileCoord,
    ships: Vec<EntityId>,
    /// The men aboard at the start, and those who defend the shore.
    pub armies: [Vec<EntityId>; 2],
    /// The enemy's finished buildings at the start.
    stood: Buildings,
    sent: bool,
    /// When each man stepped ashore, and who was sent on from there.
    ashore: BTreeMap<EntityId, u64>,
    marching: BTreeSet<EntityId>,
    alive: usize,
    /// The last second somebody fell or stepped ashore.
    stirred: u64,
}

impl Landing {
    pub fn new(
        world: &GameWorld,
        realm: PlayerId,
        goal: TileCoord,
        ships: &[EntityId],
        armies: &[Vec<EntityId>; 2],
    ) -> Self {
        Self {
            realm,
            goal,
            ships: ships.to_vec(),
            armies: armies.clone(),
            stood: finished(world, realm),
            sent: false,
            ashore: BTreeMap::new(),
            marching: BTreeSet::new(),
            alive: armies.iter().map(Vec::len).sum(),
            stirred: 0,
        }
    }

    /// What a player would order now.
    pub fn orders(&mut self, world: &mut GameWorld) {
        if !self.sent {
            self.sent = true;
            for &ship in &self.ships {
                self.send(world, ship);
            }
        }
        for &id in self.ashore.keys() {
            if self.marching.insert(id)
                && let Ok(at) = WorldPosition::from_tile_center(self.goal)
            {
                // Refused, he fights whoever comes near.
                let _ = world.issue_attack_move(id, at);
            }
        }
    }

    fn send(&self, world: &mut GameWorld, ship: EntityId) {
        let Some(unit) = world.unit(ship) else {
            return;
        };
        let beaches = match world.terrain() {
            Terrain::Map { generator, .. } => {
                beaches(unit.position.tile_floor(), self.goal, |tile| {
                    Some(generator.tile_at(tile)?.water != WaterKind::None)
                })
            }
            Terrain::Uniform(_) => Vec::new(),
        };
        for beach in beaches.into_iter().take(TRIES) {
            if world.issue_unload(unit.player, ship, beach).is_ok() {
                break;
            }
        }
    }

    /// True when it is over: no man of the landing lives, or nobody lands or falls any more.
    pub fn look(&mut self, world: &GameWorld, second: u64) -> bool {
        let ships = self.ships.iter();
        let aboard: BTreeSet<EntityId> = ships
            .flat_map(|&ship| world.transport_cargo(ship))
            .copied()
            .collect();
        let before = self.ashore.len();
        for &id in &self.armies[0] {
            if !aboard.contains(&id) && world.unit(id).is_some_and(|unit| unit.hp > 0) {
                self.ashore.entry(id).or_insert(second);
            }
        }
        let [land, defend] = [0, 1].map(|side| {
            let army = &self.armies[side];
            army.len() - dead(world, army)
        });
        if land + defend < self.alive || self.ashore.len() > before {
            self.alive = land + defend;
            self.stirred = second;
        }
        land == 0 || second >= LANDING_SECONDS.min(self.stirred + 2 * CALM_SECONDS)
    }

    pub fn figures(&self, world: &mut GameWorld, mut put: impl FnMut(&str, f64)) {
        let [party, defend] = &self.armies;
        let starting_defenders: BTreeSet<_> = defend.iter().copied().collect();
        let mut landed = 0;
        let mut held = 0;
        for unit in world
            .field_units()
            .filter(|u| u.hp > 0 && far(self.goal, u.position.tile_floor()) <= 12)
        {
            if unit.player == self.realm && starting_defenders.contains(&unit.id) {
                held += 1;
            }
            if unit.player != self.realm && self.ashore.contains_key(&unit.id) {
                landed += 1;
            }
        }
        put("held", f64::from(u8::from(landed > held)));
        let goods = world
            .take_match_statistics()
            .realms
            .iter()
            .filter(|r| r.player == self.realm)
            .flat_map(|r| r.deliveries)
            .map(|n| n as f64)
            .sum();
        put("goods", goods);
        put("landed", share(self.ashore.len(), party.len()));
        if let (Some(first), Some(last)) = (self.ashore.values().min(), self.ashore.values().max())
        {
            put("first", *first as f64);
            put("ashore", *last as f64);
        }
        put("lost_party", share(dead(world, party), party.len()));
        if !defend.is_empty() {
            put("lost_defenders", share(dead(world, defend), defend.len()));
        }
        put("ships", share(dead(world, &self.ships), self.ships.len()));
        put("razed", razed(world, &self.stood) as f64);
    }
}
