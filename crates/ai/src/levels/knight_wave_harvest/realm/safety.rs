//! Keeping Villagers alive: running from raids, the town bell and dangerous animals.
use super::super::{Ai, Ask, Turn, near, toward};
use aoe_sdk::{
    AnimalKind, Building, BuildingKind, EntityId, Order, TileCoord, Unit, UnitKind,
    distance_squared,
};
use std::collections::BTreeSet;

impl Ai {
    /// When a raid is killing workers, send the exposed workers to a quiet
    /// drop-off so the next wave still has an economy to return to.
    pub(super) fn evacuate(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        villagers: &[Unit],
        buildings: &[Building],
        enemies: &[Unit],
        busy: &mut BTreeSet<EntityId>,
    ) {
        if self.worker_losses.len() < 4 || !self.due("evacuate", turn.now, 8 * turn.hz) {
            return;
        }
        let Some(&(_, struck)) = self.worker_losses.back() else {
            return;
        };
        let raiders: Vec<_> = enemies
            .iter()
            .filter(|e| e.is_military() && near(e.tile(), struck, 20))
            .collect();
        if raiders.len() < 4 {
            return;
        }
        let drops = buildings
            .iter()
            .filter(|b| {
                b.complete()
                    && matches!(
                        b.kind(),
                        BuildingKind::TownCenter | BuildingKind::Mill | BuildingKind::LumberCamp
                    )
            })
            .map(Building::center)
            .filter(|t| raiders.iter().all(|e| !near(e.tile(), *t, 19)));
        let goal = drops
            .min_by_key(|t| (distance_squared(*t, struck), *t))
            .unwrap_or_else(|| {
                raiders
                    .iter()
                    .min_by_key(|e| distance_squared(e.tile(), home))
                    .map_or(home, |raider| toward(home, raider.tile(), -23))
            });
        let to = self.standable(turn.world, goal);
        let mut escapees: Vec<_> = villagers
            .iter()
            .filter(|v| {
                !busy.contains(&v.id())
                    && near(v.tile(), struck, 14)
                    && raiders.iter().any(|e| near(v.tile(), e.tile(), 10))
                    && turn.world.land_reachable(v.tile(), to)
            })
            .collect();
        escapees.sort_by_key(|v| (v.state.hp, distance_squared(v.tile(), struck), v.id()));
        for v in escapees.into_iter().take(14) {
            busy.insert(v.id());
            self.send(turn, Order::Move { unit: v.id(), to }, Ask::Goal(to));
        }
    }

    /// The bell for real raids, back to work as soon as it is quiet.
    pub(super) fn shelter(&mut self, turn: &mut Turn<'_>, home: TileCoord, buildings: &[Building]) {
        let Some(town) = buildings
            .iter()
            .find(|b| b.kind() == BuildingKind::TownCenter && b.complete())
        else {
            return;
        };
        let raiders = turn
            .world
            .visible_enemies()
            .iter()
            .filter(|e| e.is_military() && near(e.tile(), home, 18))
            .count();
        let guards = turn
            .world
            .my_units(None)
            .iter()
            .filter(|u| u.is_military() && near(u.tile(), home, 24))
            .count();
        let at_door = turn
            .world
            .visible_enemies()
            .iter()
            .filter(|e| e.is_military() && near(e.tile(), home, 9))
            .count();
        let hit = self.home_hit > 0 && turn.now < self.home_hit + 6 * turn.hz;
        if !self.belled {
            if hit && raiders >= 3 && guards < raiders && self.due("bell", turn.now, 35 * turn.hz) {
                self.belled = true;
                self.bell_at = turn.now;
                let order = Order::TownBell {
                    building: town.id(),
                };
                self.send(turn, order, Ask::Other);
            }
        } else if (raiders < 2
            || guards > raiders + 2
            || (at_door < 2 && turn.now >= self.bell_at + 32 * turn.hz))
            && self.due("work", turn.now, 6 * turn.hz)
        {
            let inside: Vec<EntityId> = buildings
                .iter()
                .filter(|b| b.garrison().iter().any(|g| g.kind == UnitKind::Villager))
                .map(Building::id)
                .collect();
            if inside.is_empty() {
                self.belled = false;
            }
            for building in inside {
                self.send(turn, Order::BackToWork { building }, Ask::Other);
            }
        }
    }

    pub(super) fn wildlife_guard(
        &mut self,
        turn: &mut Turn<'_>,
        villagers: &[Unit],
        busy: &mut BTreeSet<EntityId>,
    ) {
        if !self.due("wildlife", turn.now, 2 * turn.hz) {
            return;
        }
        for a in turn.world.animals() {
            let at = a.position.tile_floor();
            let attacked = a
                .target
                .is_some_and(|id| villagers.iter().any(|v| v.id() == id));
            if a.hp == 0
                || self.bad_target(a.id)
                || !(a.kind == AnimalKind::Boar && attacked
                    || a.kind == AnimalKind::Wolf
                        && villagers.iter().any(|v| near(v.tile(), at, 6)))
            {
                continue;
            }
            let mut defenders: Vec<_> = villagers
                .iter()
                .filter(|v| v.state.hp >= 12 && near(v.tile(), at, 12))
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
                let order = Order::Hunt {
                    units,
                    animal: a.id,
                };
                self.send(turn, order, Ask::Animal(a.id));
            }
            break;
        }
    }
}
