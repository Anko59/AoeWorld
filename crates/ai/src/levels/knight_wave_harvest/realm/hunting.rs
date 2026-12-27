//! Boar and deer, taken by a party that shoots together.
use super::super::{Ai, Ask, HuntParty, Turn, around, near};
use super::build::available;
use aoe_sdk::{
    AnimalKind, Building, Economy, EntityId, Order, ResourceKind, Tech, TileCoord, Unit, UnitTask,
    distance_squared,
};
use std::collections::BTreeSet;

impl Ai {
    /// On a slow food start, assemble the whole hunting party before anyone
    /// shoots. Nearby hunters then turn the carcass into the age-up fund.
    pub(super) fn stage_hunt(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        home: TileCoord,
        villagers: &[Unit],
        busy: &mut BTreeSet<EntityId>,
    ) {
        let world = turn.world;
        if let Some(party) = self.hunt_party.take() {
            if let Some(boar) = world
                .animals()
                .into_iter()
                .find(|a| a.id == party.animal && a.food_remaining > 0)
            {
                let at = boar.position.tile_floor();
                let arrived: Vec<_> = villagers
                    .iter()
                    .filter(|v| {
                        party.workers.contains(&v.id())
                            && !busy.contains(&v.id())
                            && near(v.tile(), at, 4)
                    })
                    .map(Unit::id)
                    .collect();
                if arrived.len() >= 6 || (boar.hp == 0 && arrived.len() >= 3) {
                    busy.extend(arrived.iter().copied());
                    let order = Order::Hunt {
                        units: arrived,
                        animal: boar.id,
                    };
                    self.send(turn, order, Ask::Animal(boar.id));
                } else if turn.now < party.expires && boar.target.is_none() {
                    busy.extend(party.workers.iter().copied());
                    self.hunt_party = Some(party);
                }
            }
            return;
        }

        if !(260..=1070).contains(&world.seconds())
            || villagers.len() < 12
            || !eco.has_researched(Tech::Loom)
            || eco.stockpile().food >= 360
            || eco.state.recent_deliveries[0] >= 175
            || (self.home_hit != 0 && turn.now < self.home_hit + 25 * turn.hz)
            || villagers
                .iter()
                .filter(|v| v.state.hunt_target.is_some())
                .count()
                >= 5
            || !self.due("hunt rendezvous", turn.now, 58 * turn.hz)
        {
            return;
        }
        let Some(boar) = world
            .animals()
            .into_iter()
            .filter(|a| {
                a.kind == AnimalKind::Boar
                    && a.hp > 0
                    && a.target.is_none()
                    && !self.bad_target(a.id)
                    && near(a.position.tile_floor(), home, 18)
            })
            .min_by_key(|a| (distance_squared(a.position.tile_floor(), home), a.id))
        else {
            return;
        };
        let at = boar.position.tile_floor();
        let unavailable = world.resources_in(None, around(at, 5));
        let footprints: Vec<_> = world
            .my_buildings(None)
            .iter()
            .map(Building::footprint)
            .collect();
        let mut posts: Vec<_> = (-3..=3)
            .flat_map(|x| (-3..=3).map(move |y| TileCoord::new(at.x + x, at.y + y)))
            .filter(|t| {
                near(*t, at, 3)
                    && *t != at
                    && !near(*t, at, 1)
                    && world.passable(*t) == Some(true)
                    && !self.bad_goals.contains_key(t)
                    && !unavailable.iter().any(|n| n.tile == *t)
                    && !footprints.iter().any(|r| r.contains(*t))
            })
            .collect();
        let mut hunters: Vec<_> = villagers
            .iter()
            .filter(|v| {
                available(v, busy)
                    && v.health() >= 0.8
                    && near(v.tile(), at, 17)
                    && v.state.hunt_target.is_none()
                    && v.state.task != UnitTask::Farming
                    && v.state.carried.is_none_or(|load| load.amount <= 5)
            })
            .collect();
        hunters.sort_by_key(|v| {
            (
                v.state.gathering == Some(ResourceKind::Wood),
                distance_squared(v.tile(), at),
                v.id(),
            )
        });
        let mut assignments = Vec::new();
        for v in hunters.into_iter().take(11) {
            posts.sort_by_key(|t| (distance_squared(*t, v.tile()), *t));
            if let Some(i) = posts
                .iter()
                .position(|t| world.land_reachable(v.tile(), *t))
            {
                assignments.push((v.id(), posts.remove(i)));
            }
            if assignments.len() == 7 {
                break;
            }
        }
        if assignments.len() < 6 {
            return;
        }
        let workers: Vec<_> = assignments.iter().map(|(id, _)| *id).collect();
        for (unit, to) in assignments {
            busy.insert(unit);
            self.send(turn, Order::Move { unit, to }, Ask::Goal(to));
        }
        self.hunt_party = Some(HuntParty {
            animal: boar.id,
            workers,
            expires: turn.now + 28 * turn.hz,
        });
    }

    /// The Steward never hunts. A party takes one boar or deer at a time: together, because a
    /// boar kills Villagers who arrive one by one.
    pub(super) fn big_game(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        villagers: &[Unit],
        busy: &mut BTreeSet<EntityId>,
    ) {
        let quiet = self.home_hit == 0 || turn.now > self.home_hit + 30 * turn.hz;
        if self.hunt_party.is_some()
            || villagers.len() < 10
            || turn.world.seconds() > 1400
            || !quiet
            || !self.due("hunt", turn.now, 10 * turn.hz)
        {
            return;
        }
        let game: Vec<_> = turn
            .world
            .animals()
            .into_iter()
            .filter(|a| {
                matches!(a.kind, AnimalKind::Boar | AnimalKind::Deer)
                    && (a.kind != AnimalKind::Boar
                        || a.hp == 0
                        || villagers
                            .iter()
                            .filter(|v| {
                                v.state.hp >= 24 && near(v.tile(), a.position.tile_floor(), 5)
                            })
                            .count()
                            >= 6)
                    && a.food_remaining > 0
                    && !self.bad_target(a.id)
                    && near(a.position.tile_floor(), home, 20)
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
        let size = if prey.kind == AnimalKind::Boar && prey.hp > 0 {
            6
        } else {
            4
        };
        let mut party: Vec<&Unit> = villagers
            .iter()
            .filter(|v| {
                v.state.hp >= 20
                    && !busy.contains(&v.id())
                    && v.state.carried.is_none_or(|c| c.amount < 5)
                    && !matches!(
                        v.state.task,
                        UnitTask::Building | UnitTask::Seeding | UnitTask::Farming
                    )
                    && near(v.tile(), home, 24)
                    && (prey.kind != AnimalKind::Boar || prey.hp == 0 || near(v.tile(), at, 6))
            })
            .collect();
        if party.len() < size {
            return;
        }
        party.sort_by_key(|v| (distance_squared(v.tile(), at), v.id()));
        let units: Vec<EntityId> = party.iter().take(size).map(|v| v.id()).collect();
        busy.extend(units.iter().copied());
        let order = Order::Hunt {
            units,
            animal: prey.id,
        };
        self.send(turn, order, Ask::Animal(prey.id));
    }
}
