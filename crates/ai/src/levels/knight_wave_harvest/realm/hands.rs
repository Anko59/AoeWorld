//! Fields, forests, early sheep, and work for whoever the Steward leaves standing.
use super::super::{Ai, Ask, Turn, around, near};
use super::build::plan;
use aoe_sdk::{
    AnimalKind, Building, BuildingKind, EntityId, Order, ResourceKind, TileCoord, Unit, UnitTask,
    distance_squared,
};
use std::collections::BTreeSet;

impl Ai {
    pub(super) fn field(
        &mut self,
        turn: &mut Turn<'_>,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        if turn.bank.wood < turn.building_cost(BuildingKind::Farm).wood {
            turn.bank.wood = 0;
            return;
        }
        let mut drops: Vec<_> = buildings
            .iter()
            .filter(|b| {
                b.complete() && matches!(b.kind(), BuildingKind::TownCenter | BuildingKind::Mill)
            })
            .map(Building::center)
            .collect();
        drops.sort_by_key(|at| {
            buildings
                .iter()
                .filter(|b| b.kind() == BuildingKind::Farm && near(*at, b.center(), 9))
                .count()
        });
        if !drops.is_empty() {
            let at = drops[(turn.world.seconds() as usize / 5) % drops.len()];
            self.build(turn, plan(BuildingKind::Farm, at, 9, 1), villagers, busy);
        }
    }

    pub(super) fn seed(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        let field = buildings
            .iter()
            .filter(|b| {
                b.complete() && matches!(b.kind(), BuildingKind::TownCenter | BuildingKind::Mill)
            })
            .map(Building::center)
            .filter(|t| {
                !self
                    .known
                    .values()
                    .any(|k| k.kind == BuildingKind::TownCenter && near(k.center(), *t, 18))
            })
            .min_by_key(|t| {
                let crowded = buildings
                    .iter()
                    .filter(|b| b.kind() == BuildingKind::Farm && near(*t, b.center(), 8))
                    .count();
                (crowded, distance_squared(*t, home), *t)
            });
        if let Some(at) = field {
            self.build(turn, plan(BuildingKind::Farm, at, 7, 1), villagers, busy);
        }
    }

    pub(super) fn wood_line(
        &self,
        turn: &Turn<'_>,
        home: TileCoord,
        buildings: &[Building],
    ) -> Option<TileCoord> {
        let world = turn.world;
        world
            .resources_in(Some(ResourceKind::Wood), around(home, 35))
            .into_iter()
            .filter(|n| {
                !buildings
                    .iter()
                    .any(|b| b.kind() == BuildingKind::LumberCamp && near(b.center(), n.tile, 7))
            })
            .filter(|n| {
                !self
                    .known
                    .values()
                    .any(|k| k.kind == BuildingKind::TownCenter && near(k.center(), n.tile, 18))
            })
            .min_by_key(|n| (distance_squared(n.tile, home), n.id))
            .map(|n| n.tile)
    }

    /// Early sheep, and work for whoever the Steward leaves standing.
    pub(super) fn hands(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        villagers: &[Unit],
        buildings: &[Building],
        dark: bool,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let world = turn.world;
        if dark && self.due("sheep", turn.now, 2 * turn.hz) {
            let me = world.me();
            let herd: Vec<_> = world
                .animals()
                .into_iter()
                .filter(|a| {
                    let at = a.position.tile_floor();
                    let mine = a.owner.is_none() || a.owner == me;
                    a.food_remaining > 0
                        && !self.bad_target(a.id)
                        && ((a.kind == AnimalKind::Sheep && mine && near(at, home, 14))
                            || (a.hp == 0 && a.kind != AnimalKind::Wolf && near(at, home, 16)))
                })
                .collect();
            let shepherds = villagers
                .iter()
                .filter(|v| v.state.hunt_target.is_some())
                .count();
            let wanted = if villagers.len() < 5 { 3 } else { 6 }.min(herd.len() * 5);
            if shepherds < wanted {
                let mut free: Vec<&Unit> = villagers
                    .iter()
                    .filter(|v| {
                        v.state.hunt_target.is_none()
                            && !busy.contains(&v.id())
                            && v.state.carried.is_none_or(|c| c.amount < 3)
                            && !matches!(v.state.task, UnitTask::Building | UnitTask::Seeding)
                            && v.state.gathering != Some(ResourceKind::Wood)
                            && near(v.tile(), home, 20)
                    })
                    .collect();
                free.sort_by_key(|v| (!v.idle(), distance_squared(v.tile(), home), v.id()));
                for v in free.into_iter().take(wanted - shepherds) {
                    let best = herd.iter().min_by_key(|a| {
                        let alive = i64::from(a.hp > 0) * 60;
                        (
                            distance_squared(a.position.tile_floor(), v.tile()) + alive,
                            a.id,
                        )
                    });
                    if let Some(a) = best {
                        busy.insert(v.id());
                        let order = Order::Hunt {
                            units: vec![v.id()],
                            animal: a.id,
                        };
                        self.send(turn, order, Ask::Animal(a.id));
                    }
                }
            }
        }
        self.big_game(turn, home, villagers, busy);
        // The Steward gives idle Villagers work within seconds; the rest gather wood or gold.
        if !self.due("idle", turn.now, 12 * turn.hz) {
            return;
        }
        let seated = buildings
            .iter()
            .flat_map(|b| b.garrison())
            .any(|g| g.steward.is_some());
        let mut idle: Vec<&Unit> = villagers
            .iter()
            .filter(|v| v.idle() && !busy.contains(&v.id()))
            .collect();
        if seated {
            let towns = buildings
                .iter()
                .filter(|b| b.kind() == BuildingKind::TownCenter)
                .filter(|b| b.garrison().iter().any(|g| g.steward.is_some()))
                .collect::<Vec<_>>();
            idle.retain(|v| !towns.iter().any(|t| near(t.center(), v.tile(), 30)));
        }
        for (at, v) in idle.into_iter().take(12).enumerate() {
            let kind = match at % 3 {
                0 => ResourceKind::Food,
                1 => ResourceKind::Wood,
                _ => ResourceKind::Gold,
            };
            let from = v.tile();
            let node = [kind, ResourceKind::Wood].into_iter().find_map(|kind| {
                let mut nodes = world.resources_in(Some(kind), around(from, 30));
                nodes.sort_by_key(|n| (distance_squared(n.tile, from), n.id));
                nodes
                    .into_iter()
                    .filter(|n| !self.bad_nodes.contains_key(&n.id) && !world.known_water(n.tile))
                    .filter(|n| {
                        [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(x, y)| {
                            world.land_reachable(from, TileCoord::new(n.tile.x + x, n.tile.y + y))
                        })
                    })
                    .nth(at / 2)
            });
            if let Some(node) = node {
                let order = Order::Gather {
                    unit: v.id(),
                    resource: node.id,
                };
                self.send(turn, order, Ask::Node(node.id));
            }
        }
    }
}
