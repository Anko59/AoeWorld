//! Sheep, game, wolves and whoever stands idle.
use super::super::{Ai, Ask, Turn, around, gap, near, toward};
use super::Busy;
use aoe_sdk::{
    AnimalKind, Building, EntityId, Order, ResourceKind as R, TileCoord, Unit, UnitTask,
    distance_squared,
};

impl Ai {
    /// Early sheep, and work for whoever the Stewards leave standing.
    pub fn hands(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        villagers: &[Unit],
        buildings: &[Building],
        dark: bool,
        busy: &mut Busy,
    ) {
        let world = turn.world;
        let me = world.me();
        let reachable = |from: TileCoord, to: TileCoord| {
            !world.land_known(from) || world.land_reachable(from, to)
        };
        // Our sheep wherever they are: walked home, they are eaten under the Town Center.
        if dark && !self.boxed && self.due("herd", turn.now, 8 * turn.hz) {
            for a in world.animals() {
                if a.kind == AnimalKind::Sheep
                    && a.hp > 0
                    && me.is_some()
                    && a.owner == me
                    && !near(a.position.tile_floor(), home, 6)
                    && !self.bad_target(a.id)
                    && reachable(home, a.position.tile_floor())
                {
                    let to = self.standable(world, toward(home, a.position.tile_floor(), 3));
                    self.send(turn, Order::Move { unit: a.id, to }, Ask::Animal(a.id));
                }
            }
        }
        let mut flock = 0;
        if dark && !self.boxed && self.due("sheep", turn.now, 2 * turn.hz) {
            let herd: Vec<_> = world
                .animals()
                .into_iter()
                .filter(|a| {
                    let at = a.position.tile_floor();
                    let mine = a.owner.is_none() || a.owner == me;
                    a.food_remaining > 0
                        && !self.bad_target(a.id)
                        && reachable(home, at)
                        && ((a.kind == AnimalKind::Sheep && mine && near(at, home, 14))
                            || (a.hp == 0 && a.kind != AnimalKind::Wolf && near(at, home, 16)))
                })
                .collect();
            flock = herd.len();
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
                            && v.state.gathering != Some(R::Wood)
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
                        // A sheep nobody can reach is accepted for ever and holds Villagers from
                        // their fields.
                        let chases = self.chases.entry(a.id).or_insert(0);
                        *chases += 1;
                        if *chases > 150 {
                            *chases = 0;
                            self.bad_targets.insert(a.id, turn.now + 600 * turn.hz);
                            continue;
                        }
                        let order = Order::Hunt {
                            units: vec![v.id()],
                            animal: a.id,
                        };
                        self.send(turn, order, Ask::Animal(a.id));
                    }
                }
            }
        }
        // Sheep at the door come before far deer.
        if !self.boxed && (flock < 2 || villagers.len() >= 14) {
            self.big_game(turn, home, villagers, busy);
        }
        // The Steward gives idle Villagers work within seconds; the rest gather.
        if !self.due("idle", turn.now, 6 * turn.hz) {
            return;
        }
        // With a Steward seated, only those who stay idle far longer than he needs get an order.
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
        let patience = if seated { 20 * turn.hz } else { 0 };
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
        // Each of them sorts the trees round him: a few at a time, and those near by first.
        for (at, v) in idle.into_iter().take(6).enumerate() {
            let kind = match at % 3 {
                0 => R::Food,
                2 if turn.bank.gold < 600 => R::Gold,
                _ => R::Wood,
            };
            let from = v.tile();
            let node = [kind, R::Wood].into_iter().find_map(|kind| {
                let mut nodes = world.resources_in(Some(kind), around(from, 18));
                if nodes.len() < 12 {
                    nodes = world.resources_in(Some(kind), around(from, 45));
                }
                nodes.sort_by_key(|n| (distance_squared(n.tile, from), n.id));
                nodes
                    .into_iter()
                    .filter(|n| !self.bad_nodes.contains_key(&n.id) && !world.known_water(n.tile))
                    .take(32)
                    .filter(|n| world.land_reachable(from, toward(n.tile, from, 2)))
                    .nth(at / 3)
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
    /// One wolf can kill a whole logging camp: a volley before it gets there.
    pub fn wildlife_guard(&mut self, turn: &mut Turn<'_>, villagers: &[Unit], busy: &mut Busy) {
        if turn.world.seconds() > 2700 || !self.due("wildlife", turn.now, turn.hz) {
            return;
        }
        for a in turn.world.animals() {
            if a.hp == 0
                || !matches!(a.kind, AnimalKind::Wolf | AnimalKind::Boar)
                || self.bad_target(a.id)
            {
                continue;
            }
            let at = a.position.tile_floor();
            if !a
                .target
                .is_some_and(|id| villagers.iter().any(|v| v.id() == id))
                && !(a.kind == AnimalKind::Wolf && villagers.iter().any(|v| near(v.tile(), at, 7)))
            {
                continue;
            }
            let mut defenders: Vec<_> = villagers
                .iter()
                .filter(|v| !busy.contains(&v.id()) && near(v.tile(), at, 14))
                .collect();
            defenders.sort_by_key(|v| (distance_squared(v.tile(), at), v.id()));
            let mut units = Vec::new();
            for v in defenders.into_iter().take(8) {
                busy.insert(v.id());
                if v.state.hunt_target != Some(a.id) {
                    units.push(v.id());
                }
            }
            if !units.is_empty() {
                self.send(
                    turn,
                    Order::Hunt {
                        units,
                        animal: a.id,
                    },
                    Ask::Animal(a.id),
                );
            }
            break;
        }
    }
    /// The Steward never hunts. A party takes one boar or deer at a time, and only Villagers who
    /// arrive together: a boar kills those who come one by one.
    fn big_game(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        villagers: &[Unit],
        busy: &mut Busy,
    ) {
        let quiet = self.home_hit == 0 || turn.now > self.home_hit + 30 * turn.hz;
        if villagers.len() < if self.lean { 6 } else { 9 }
            || turn.world.seconds() > 1500
            || !quiet
            || !self.due("hunt", turn.now, 5 * turn.hz)
        {
            return;
        }
        let reach = if self.lean { 28 } else { 18 };
        let game: Vec<_> = turn
            .world
            .animals()
            .into_iter()
            .filter(|a| {
                matches!(a.kind, AnimalKind::Boar | AnimalKind::Deer)
                    && a.food_remaining > 0
                    && !self.bad_target(a.id)
                    && near(a.position.tile_floor(), home, reach)
                    && (!turn.world.land_known(home)
                        || turn.world.land_reachable(home, a.position.tile_floor()))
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
        let size = if fierce {
            8
        } else if self.lean {
            3
        } else {
            4
        };
        if fierce && villagers.len() < 13 {
            return;
        }
        let mut party: Vec<(f64, EntityId)> = villagers
            .iter()
            .filter(|v| {
                v.state.hp >= 20
                    && !busy.contains(&v.id())
                    && v.state.carried.is_none_or(|c| c.amount < 7)
                    && !matches!(
                        v.state.task,
                        UnitTask::Building | UnitTask::Seeding | UnitTask::Farming
                    )
                    && v.state.hunt_target.is_none()
                    && near(v.tile(), home, 24)
            })
            .map(|v| (gap(v.tile(), at), v.id()))
            .collect();
        if party.len() < size {
            return;
        }
        party.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        // Those whose ways are the most alike.
        let spread = |w: &[(f64, EntityId)]| w[w.len() - 1].0 - w[0].0;
        let Some(best) = party
            .windows(size)
            .min_by(|a, b| spread(a).total_cmp(&spread(b)))
        else {
            return;
        };
        if fierce && spread(best) > 3.5 {
            return;
        }
        let chosen = if fierce { best } else { &party[..size] };
        let units: Vec<EntityId> = chosen.iter().map(|(_, id)| *id).collect();
        busy.extend(units.iter().copied());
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
