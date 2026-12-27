//! Sheep, deer, boars and wolves, and work for whoever stands idle.
use super::super::{Ai, Ask, Turn, around, gap, near, toward};
use super::approach;
use aoe_sdk::{
    AnimalKind, Building, BuildingKind as B, EntityId, Order, ResourceKind as R, TileCoord, Unit,
    UnitTask, distance_squared,
};
use std::collections::BTreeSet;

impl Ai {
    /// Early sheep, and work for whoever the Stewards leave standing.
    pub(in crate::levels::storm_and_tide) fn hands(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        villagers: &[Unit],
        buildings: &[Building],
        dark: bool,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let world = turn.world;
        let mut sheep_left = false;
        if dark {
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
                        && approach(turn, home, at)
                })
                .collect();
            sheep_left = herd.iter().any(|a| a.kind == AnimalKind::Sheep);
            // Our own sheep walk to the Town Center by themselves: a carcass far from it costs
            // more steps than food.
            if self.due("herd", turn.now, 2 * turn.hz) {
                let strays: Vec<(EntityId, TileCoord)> = world
                    .animals()
                    .into_iter()
                    .filter(|a| {
                        let at = a.position.tile_floor();
                        a.kind == AnimalKind::Sheep
                            && a.hp > 0
                            && a.owner.is_some()
                            && a.owner == me
                            && !near(at, home, 6)
                            && !villagers.iter().any(|v| v.state.hunt_target == Some(a.id))
                    })
                    .map(|a| (a.id, a.position.tile_floor()))
                    .take(6)
                    .collect();
                for (id, at) in strays {
                    let to = self.standable(world, toward(home, at, 4));
                    if self.due_unit(id, turn.now, 12 * turn.hz)
                        && (!world.land_known(at) || world.land_reachable(at, to))
                    {
                        self.send(turn, Order::Move { unit: id, to }, Ask::Other);
                    }
                }
            }
            let shepherds = villagers
                .iter()
                .filter(|v| v.state.hunt_target.is_some())
                .count();
            let wanted = if villagers.len() < 5 { 3 } else { 7 }.min(herd.len() * 5);
            if shepherds < wanted && self.due("sheep", turn.now, 2 * turn.hz) {
                let mut free: Vec<&Unit> = villagers
                    .iter()
                    .filter(|v| {
                        v.state.hunt_target.is_none()
                            && !busy.contains(&v.id())
                            && v.state.carried.is_none_or(|c| c.amount < 3)
                            && !matches!(v.state.task, UnitTask::Building | UnitTask::Seeding)
                            && v.state.gathering != Some(R::Wood)
                            && near(v.tile(), home, 20)
                    })
                    .collect();
                free.sort_by_key(|v| (!v.idle(), distance_squared(v.tile(), home), v.id()));
                for v in free.into_iter().take(wanted - shepherds) {
                    // One open carcass after the other, the nearest to the Town Center first.
                    let best = herd.iter().min_by_key(|a| {
                        let at = a.position.tile_floor();
                        let alive = i64::from(a.hp > 0) * 60;
                        (
                            distance_squared(at, home) + distance_squared(at, v.tile()) / 2 + alive,
                            a.id,
                        )
                    });
                    if let Some(a) = best {
                        self.chase(a.id, a.food_remaining, turn.now, turn.hz);
                        self.jobs.insert(v.id(), turn.now + 5 * turn.hz);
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
        if !sheep_left || villagers.len() >= 14 {
            self.big_game(turn, home, villagers, busy);
        }
        // The Steward gives idle Villagers work within seconds; the rest gather. A manual order
        // takes a Villager away from him, so with a Steward seated only those get one who stay
        // idle far longer than he needs.
        if !self.due("idle", turn.now, 6 * turn.hz) {
            return;
        }
        let seated = buildings
            .iter()
            .flat_map(|b| b.garrison())
            .any(|g| g.steward.is_some());
        let now = turn.now;
        for v in villagers {
            if v.idle() {
                self.idle_since.entry(v.id()).or_insert(now);
            } else {
                self.idle_since.remove(&v.id());
            }
        }
        let patience = if seated { 16 * turn.hz } else { 0 };
        let idle: Vec<&Unit> = villagers
            .iter()
            .filter(|v| {
                v.idle()
                    && !busy.contains(&v.id())
                    && self
                        .idle_since
                        .get(&v.id())
                        .is_some_and(|t| now >= t + patience)
            })
            .collect();
        let camps: Vec<TileCoord> = buildings
            .iter()
            .filter(|b| b.complete() && matches!(b.kind(), B::LumberCamp | B::MiningCamp))
            .map(Building::center)
            .collect();
        for (at, v) in idle.into_iter().take(14).enumerate() {
            let kind = match at % 3 {
                0 if turn.bank.food < 400 => R::Food,
                2 if turn.bank.gold < 600 => R::Gold,
                _ => R::Wood,
            };
            // Near him, or else near the camp that is nearest to him.
            let from = v.tile();
            let camp = camps
                .iter()
                .min_by_key(|c| (distance_squared(**c, from), **c))
                .copied();
            let node = [
                (kind, from, 14),
                (R::Wood, camp.unwrap_or(from), 14),
                (R::Wood, from, 40),
            ]
            .into_iter()
            .find_map(|(kind, middle, reach)| {
                let mut nodes = world.resources_in(Some(kind), around(middle, reach));
                nodes.retain(|n| !self.bad_nodes.contains_key(&n.id) && !world.known_water(n.tile));
                nodes.sort_by_key(|n| (distance_squared(n.tile, middle), n.id));
                nodes.into_iter().nth(at / 2)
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

    /// One wolf eats ten Villagers one by one, and hunters whose deer is gone go for a boar
    /// alone. Whoever is near stands together at once: a boar killed like that is food as well.
    pub(in crate::levels::storm_and_tide) fn beasts(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        villagers: &[Unit],
        busy: &mut BTreeSet<EntityId>,
    ) {
        if turn.world.seconds() > 2400 || !self.due("beasts", turn.now, turn.hz) {
            return;
        }
        for a in turn.world.animals() {
            let at = a.position.tile_floor();
            let wolf = a.kind == AnimalKind::Wolf;
            let angry = a.kind == AnimalKind::Boar && a.target.is_some();
            if a.hp == 0
                || !(wolf || angry)
                || self.bad_target(a.id)
                || !near(at, home, 30)
                || (wolf && !villagers.iter().any(|v| near(v.tile(), at, 8)))
            {
                continue;
            }
            let on_it =
                |v: &Unit| v.state.attack_target == Some(a.id) || v.state.hunt_target == Some(a.id);
            let already = villagers.iter().filter(|v| on_it(v)).count();
            let wanted: usize = if wolf { 6 } else { 8 };
            let mut party: Vec<&Unit> = villagers
                .iter()
                .filter(|v| !on_it(v) && !busy.contains(&v.id()) && near(v.tile(), at, 15))
                .collect();
            party.sort_by_key(|v| (distance_squared(v.tile(), at), v.id()));
            party.truncate(wanted.saturating_sub(already));
            if party.is_empty() || party.len() + already < 3 {
                continue;
            }
            let units: Vec<EntityId> = party.iter().map(|v| v.id()).collect();
            busy.extend(units.iter().copied());
            let order = if wolf {
                Order::AttackSelection {
                    units,
                    target: a.id,
                }
            } else {
                Order::Hunt {
                    units,
                    animal: a.id,
                }
            };
            self.send(turn, order, Ask::Animal(a.id));
        }
    }

    /// The Steward never hunts. A party takes one boar or deer at a time, and only Villagers who
    /// arrive together: a boar kills those who come one by one.
    fn big_game(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        villagers: &[Unit],
        busy: &mut BTreeSet<EntityId>,
    ) {
        let quiet = self.home_hit == 0 || turn.now > self.home_hit + 30 * turn.hz;
        if villagers.len() < 9
            || turn.world.seconds() > 1500
            || !quiet
            || !self.due("hunt", turn.now, 5 * turn.hz)
        {
            return;
        }
        let game: Vec<_> = turn
            .world
            .animals()
            .into_iter()
            .filter(|a| {
                matches!(a.kind, AnimalKind::Boar | AnimalKind::Deer)
                    && a.food_remaining > 0
                    && !self.bad_target(a.id)
                    && near(a.position.tile_floor(), home, 18)
                    && approach(turn, home, a.position.tile_floor())
            })
            .collect();
        let hunting = villagers
            .iter()
            .filter(|v| game.iter().any(|a| v.state.hunt_target == Some(a.id)))
            .count();
        if hunting >= 3 {
            return;
        }
        let Some(prey) = game.iter().min_by_key(|a| {
            // An open carcass rots, so it comes first.
            let alive = i64::from(a.hp > 0) * 400;
            (
                distance_squared(a.position.tile_floor(), home) + alive,
                a.id,
            )
        }) else {
            return;
        };
        let at = prey.position.tile_floor();
        let fierce = prey.kind == AnimalKind::Boar && prey.hp > 0;
        let size = if fierce { 8 } else { 4 };
        if fierce && villagers.len() < 13 {
            return;
        }
        let mut party: Vec<(f64, &Unit)> = villagers
            .iter()
            .filter(|v| {
                v.state.hp >= 20
                    && !busy.contains(&v.id())
                    && v.state.carried.is_none_or(|c| c.amount < 7)
                    && !matches!(
                        v.state.task,
                        UnitTask::Building | UnitTask::Seeding | UnitTask::Farming
                    )
                    && near(v.tile(), home, 24)
            })
            .map(|v| (gap(v.tile(), at), v))
            .collect();
        if party.len() < size {
            return;
        }
        party.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id().cmp(&b.1.id())));
        // Those whose ways are the most alike.
        let Some(best) = party
            .windows(size)
            .min_by(|a, b| (a[size - 1].0 - a[0].0).total_cmp(&(b[size - 1].0 - b[0].0)))
        else {
            return;
        };
        if fierce && best[size - 1].0 - best[0].0 > 3.5 {
            return;
        }
        let chosen = if fierce { best } else { &party[..size] };
        let units: Vec<EntityId> = chosen.iter().map(|(_, v)| v.id()).collect();
        busy.extend(units.iter().copied());
        self.chase(prey.id, prey.food_remaining, turn.now, turn.hz);
        for id in &units {
            self.jobs.insert(*id, turn.now + 6 * turn.hz);
        }
        self.send(
            turn,
            Order::Hunt {
                units,
                animal: prey.id,
            },
            Ask::Animal(prey.id),
        );
    }
}
