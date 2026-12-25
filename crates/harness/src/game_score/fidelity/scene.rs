//! What is looked at while a moment is played: once a second of the game, and at the end.
use super::moments::{Cast, Moment};
use super::scenarios::CLASSES;
use aoe_core::{EntityId, PlayerId, TileRect, WorldPosition};
use aoe_simulation::{GameWorld, UnitKind, UnitTask, army_class};
use std::collections::{BTreeMap, BTreeSet};

/// The number a figure had at the end of one run.
pub(super) type Figures = BTreeMap<String, f64>;

/// A run ends here at the latest, in seconds of the game.
const TOWN_SECONDS: u64 = 30 * 60;
const MARCH_SECONDS: u64 = 15 * 60;
const BATTLE_SECONDS: u64 = 12 * 60;
/// A battle is over when nobody has fallen for so long.
const CALM_SECONDS: u64 = 120;
/// An army of which no more than a quarter lives is beaten.
const BEATEN: usize = 4;

const SIDES: [&str; 2] = ["large", "small"];

#[derive(Default)]
struct Army {
    men: Vec<(EntityId, UnitKind)>,
    /// Those who had somebody to fight at some second.
    fought: BTreeSet<EntityId>,
}

enum Seen {
    Town {
        realm: PlayerId,
        idle: u64,
        looks: u64,
        /// Finished buildings at the start.
        stood: usize,
    },
    March {
        men: Vec<(EntityId, WorldPosition)>,
        arrived: BTreeMap<EntityId, u64>,
    },
    Battle {
        armies: [Army; 2],
        alive: usize,
        first_loss: Option<u64>,
        last_loss: u64,
    },
}

pub(super) struct Scene {
    place: TileRect,
    seen: Seen,
}

/// How near the goal a man counts as arrived: the ground a formation of `men` covers, and some.
fn near(men: usize) -> f64 {
    6.0 + (men as f64).sqrt()
}

fn tiles(at: WorldPosition, goal: WorldPosition) -> f64 {
    let along = |a: i32, b: i32| f64::from(a - b) / f64::from(aoe_core::FIXED_SUBUNITS_PER_TILE);
    along(at.x, goal.x).hypot(along(at.y, goal.y))
}

fn share(part: usize, whole: usize) -> f64 {
    100.0 * part as f64 / whole.max(1) as f64
}

fn finished(world: &GameWorld, realm: PlayerId) -> usize {
    let own = world.buildings().filter(|b| b.player == realm);
    own.filter(|b| b.is_complete()).count()
}

impl Scene {
    pub fn new(world: &GameWorld, moment: &Moment) -> Self {
        let seen = match &moment.cast {
            Cast::Town(realm) => Seen::Town {
                realm: *realm,
                idle: 0,
                looks: 0,
                stood: finished(world, *realm),
            },
            Cast::March(men) => Seen::March {
                men: men.clone(),
                arrived: BTreeMap::new(),
            },
            Cast::Battle(armies) => Seen::Battle {
                armies: armies.clone().map(|men| Army {
                    men,
                    ..Army::default()
                }),
                alive: armies.iter().map(Vec::len).sum(),
                first_loss: None,
                last_loss: 0,
            },
        };
        Self {
            place: moment.place,
            seen,
        }
    }

    /// Looks at the world, once a second of the game; true when the moment is over.
    pub fn look(&mut self, world: &GameWorld, second: u64) -> bool {
        match &mut self.seen {
            Seen::Town {
                realm, idle, looks, ..
            } => {
                for unit in world.units() {
                    if unit.player == *realm && unit.kind == UnitKind::Villager && unit.hp > 0 {
                        *looks += 1;
                        *idle += u64::from(unit.task == UnitTask::Idle);
                    }
                }
                second >= TOWN_SECONDS
            }
            Seen::March { men, arrived } => {
                let near = near(men.len());
                let mut on_the_way = false;
                for &(id, goal) in men.iter() {
                    let Some(unit) = world.unit(id).filter(|unit| unit.hp > 0) else {
                        continue;
                    };
                    if tiles(unit.position, goal) <= near {
                        arrived.entry(id).or_insert(second);
                    }
                    on_the_way |= !arrived.contains_key(&id);
                }
                second >= MARCH_SECONDS || !on_the_way
            }
            Seen::Battle {
                armies,
                alive,
                first_loss,
                last_loss,
            } => {
                let mut living = [0; 2];
                for (army, living) in armies.iter_mut().zip(&mut living) {
                    for &(id, _) in &army.men {
                        let Some(unit) = world.unit(id).filter(|unit| unit.hp > 0) else {
                            continue;
                        };
                        *living += 1;
                        if unit.attack_target.is_some() {
                            army.fought.insert(id);
                        }
                    }
                }
                let now = living[0] + living[1];
                if now < *alive {
                    first_loss.get_or_insert(second);
                    *last_loss = second;
                    *alive = now;
                }
                second >= BATTLE_SECONDS.min(*last_loss + CALM_SECONDS) || living.contains(&0)
            }
        }
    }

    /// What happened.
    pub fn figures(&self, world: &mut GameWorld) -> Figures {
        let mut found = Figures::new();
        let mut put = |id: &str, value: f64| {
            found.insert(id.to_owned(), value);
        };
        match &self.seen {
            Seen::Town {
                realm,
                idle,
                looks,
                stood,
            } => {
                let statistics = world.take_match_statistics();
                if let Some(row) = statistics.realms.iter().find(|r| r.player == *realm) {
                    let hz = f64::from(aoe_core::REFERENCE_HZ);
                    let minutes = (row.villager_ticks as f64 / hz / 60.0).max(1.0);
                    let brought = ["food", "wood", "gold", "stone"];
                    for (name, amount) in brought.iter().zip(row.villager_deliveries) {
                        put(name, amount as f64 / minutes);
                    }
                    put("villagers", f64::from(row.villagers));
                }
                put("idle", 100.0 * *idle as f64 / (*looks).max(1) as f64);
                put("buildings", finished(world, *realm) as f64 - *stood as f64);
            }
            Seen::March { men, arrived } => {
                let mut times: Vec<u64> = arrived.values().copied().collect();
                times.sort_unstable();
                let of = |percent: usize| times.get((men.len() * percent).div_ceil(100) - 1);
                for (id, time) in [("first", times.first()), ("half", of(50)), ("most", of(95))] {
                    if let Some(&time) = time {
                        put(id, time as f64);
                    }
                }
                let (mut far, mut living, mut stood) = (0.0, 0, BTreeSet::new());
                for &(id, goal) in men {
                    if let Some(unit) = world.unit(id).filter(|unit| unit.hp > 0) {
                        living += 1;
                        far += tiles(unit.position, goal);
                        let tile = unit.position.tile_floor();
                        stood.insert((tile.x, tile.y));
                    }
                }
                put("missing", share(men.len() - times.len(), men.len()));
                put("fallen", share(men.len() - living, men.len()));
                if living > 0 {
                    put("from_goal", far / living as f64);
                    put("per_tile", living as f64 / stood.len() as f64);
                }
            }
            Seen::Battle {
                armies,
                first_loss,
                last_loss,
                ..
            } => {
                let mut left = [0; 2];
                for (side, army) in armies.iter().enumerate() {
                    let name = SIDES[side];
                    let (mut health, mut full) = (0, 0);
                    // Of each class: at the start, and lost.
                    let mut classes = [[0; 2]; CLASSES.len()];
                    for &(id, kind) in &army.men {
                        let unit = world.unit(id).filter(|unit| unit.hp > 0);
                        if let Some(class) = army_class(kind) {
                            classes[class][0] += 1;
                            classes[class][1] += usize::from(unit.is_none());
                        }
                        if let Some(unit) = unit {
                            left[side] += 1;
                            health += u64::from(unit.hp);
                            full += u64::from(unit.max_hp);
                        }
                    }
                    let men = army.men.len();
                    put(&format!("lost_{name}"), share(men - left[side], men));
                    put(&format!("fought_{name}"), share(army.fought.len(), men));
                    for (class, [stood, lost]) in CLASSES.iter().zip(classes) {
                        if stood > 0 {
                            put(&format!("lost_{name}_{class}"), share(lost, stood));
                        }
                    }
                    if full > 0 {
                        let health = 100.0 * health as f64 / full as f64;
                        put(&format!("health_{name}"), health);
                    }
                }
                let beaten = |side: usize| left[side] * BEATEN <= armies[side].men.len();
                let is = |so: bool| f64::from(u8::from(so));
                put("won_large", is(beaten(1) && !beaten(0)));
                put("undecided", is(beaten(0) == beaten(1)));
                if let Some(first) = first_loss {
                    put("first_loss", *first as f64);
                    put("length", (last_loss - first) as f64);
                }
            }
        }
        found
    }

    /// Where those the moment is about stand, in tiles from the corner of the place, and whose
    /// they are.
    pub fn ends(&self, world: &GameWorld) -> Vec<(i32, i32, &'static str)> {
        let of = |id: EntityId, side: &'static str| {
            let unit = world.unit(id).filter(|unit| unit.hp > 0)?;
            let tile = unit.position.tile_floor();
            Some((tile.x - self.place.min.x, tile.y - self.place.min.y, side))
        };
        match &self.seen {
            Seen::Town { realm, .. } => world
                .units()
                .filter(|unit| unit.player == *realm)
                .filter_map(|unit| of(unit.id, "blue"))
                .collect(),
            Seen::March { men, .. } => men.iter().filter_map(|&(id, _)| of(id, "blue")).collect(),
            Seen::Battle { armies, .. } => armies
                .iter()
                .zip(["blue", "red"])
                .flat_map(|(army, side)| army.men.iter().filter_map(move |&(id, _)| of(id, side)))
                .collect(),
        }
    }
}
