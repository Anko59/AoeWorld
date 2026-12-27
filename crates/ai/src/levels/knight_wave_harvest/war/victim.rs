//! Choosing the realm under attack and its next building, and getting through to it.
use super::super::{Ai, Ask, Known, Turn, gap, near, toward};
use super::{ARROWS, fort, harmless, trains};
use aoe_sdk::{
    BuildingKind, EntityId, Order, TileCoord, Unit, UnitKind, UnitTask, distance_squared,
};

impl Ai {
    /// The nearest thing to conquer, seen from `from`.
    pub(super) fn goal(&self, from: TileCoord) -> Option<TileCoord> {
        self.known
            .values()
            .filter(|k| !harmless(k.kind))
            .map(Known::center)
            .min_by_key(|c| (distance_squared(*c, from), *c))
    }

    /// The realm under attack: near, not feared; and then that one until it can train nobody.
    pub(super) fn pick_victim(&mut self, turn: &Turn<'_>, from: TileCoord, home: TileCoord) {
        let (now, hz) = (turn.now, turn.hz);
        if let Some(victim) = self.war.victim {
            let rest = |heart: bool| {
                self.known.iter().any(|(id, k)| {
                    k.owner == victim
                        && !harmless(k.kind)
                        && !self.bad_target(*id)
                        && (!heart || trains(k.kind))
                })
            };
            if rest(true) {
                self.war.heart = now;
                return;
            }
            // Houses and camps: his last Villagers are near them, but not for ever.
            if rest(false) && now < self.war.heart + 240 * hz {
                return;
            }
            self.war.victim = None;
        }
        self.war.victim = self
            .known
            .iter()
            .filter(|(id, k)| !harmless(k.kind) && !self.bad_target(**id))
            .map(|(_, k)| {
                let mut score = gap(k.center(), from) + 0.4 * gap(k.center(), home);
                if self.war.feared.contains_key(&k.owner) {
                    score += 120.0;
                }
                if !trains(k.kind) {
                    score += 150.0;
                }
                (score, k.owner)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, owner)| owner);
        self.war.heart = now;
    }

    /// The victim's next building: what trains comes first, forts only in strength.
    pub(super) fn choose(
        &self,
        from: TileCoord,
        strong: bool,
        sieger: bool,
    ) -> Option<(EntityId, Known)> {
        let shooters: Vec<TileCoord> = self
            .known
            .values()
            .filter(|k| fort(k.kind))
            .filter(|k| {
                if k.kind == BuildingKind::TownCenter {
                    !strong
                } else {
                    !sieger
                }
            })
            .map(Known::center)
            .collect();
        self.known
            .iter()
            .filter(|(id, k)| {
                Some(k.owner) == self.war.victim && !harmless(k.kind) && !self.bad_target(**id)
            })
            .filter(|(_, k)| !shooters.iter().any(|s| near(*s, k.center(), ARROWS + 1)))
            .min_by_key(|(id, k)| {
                let mut score = gap(k.center(), from) as i64;
                score += match k.kind {
                    BuildingKind::TownCenter => -18,
                    BuildingKind::Castle => 25,
                    BuildingKind::Dock | BuildingKind::Market => 30,
                    k if trains(k) => 0,
                    BuildingKind::LumberCamp | BuildingKind::MiningCamp | BuildingKind::Mill => 45,
                    _ => 60,
                };
                if self.war.target == Some(**id) {
                    score -= 8;
                }
                (score, **id)
            })
            .map(|(id, k)| (*id, *k))
    }

    pub(super) fn stuck(
        &mut self,
        turn: &Turn<'_>,
        id: EntityId,
        at: TileCoord,
        target: Known,
    ) -> bool {
        let distance = distance_squared(at, target.center());
        let hp = turn
            .world
            .building(id)
            .filter(|b| b.visible)
            .map_or(0, |b| b.state.hp);
        // Moving at least two tiles closer or actually damaging the objective counts as progress.
        let metric = if distance < 20 * 20 && hp > 0 {
            -1_000_000 + i64::from(hp)
        } else {
            distance
        };
        if let Some((old, best, since)) = self.war.advance
            && id == old
            && metric >= best
        {
            turn.now > since + 60 * turn.hz
        } else {
            self.war.advance = Some((id, metric, turn.now));
            false
        }
    }

    pub(super) fn breach(
        &mut self,
        turn: &mut Turn<'_>,
        center: TileCoord,
        target: Known,
        free: &[Unit],
    ) -> bool {
        let obstruction = self
            .known
            .iter()
            .filter(|(_, k)| k.kind.is_gate() || k.kind.is_wall())
            .filter(|(id, k)| {
                !self.bad_target(**id)
                    && near(k.center(), center, 16)
                    && turn.world.building(**id).is_some_and(|b| b.visible)
                    && distance_squared(k.center(), target.center())
                        < distance_squared(center, target.center())
            })
            .min_by_key(|(id, k)| (k.kind.is_wall(), distance_squared(k.center(), center), **id))
            .map(|(id, k)| (*id, *k));
        if let Some((id, k)) = obstruction {
            self.war.mood = "breaching";
            let units = free
                .iter()
                .filter(|u| u.state.attack_target != Some(id))
                .filter(|u| self.fresh(u, k.center(), turn.now, 6 * turn.hz))
                .map(Unit::id)
                .collect();
            self.strike(turn, units, id, true);
            return true;
        }

        let world = turn.world;
        let to = self.standable(world, toward(target.center(), center, 4));
        if world.land_reachable(center, to) {
            return false;
        }
        let Some(bank) = world
            .land_frontier(center, to)
            .filter(|b| near(*b, center, 24))
        else {
            return false;
        };
        if !self.due("bridge", turn.now, 22 * turn.hz) {
            return false;
        }
        let Some((from, to)) = world.find_bridge_site(bank, to) else {
            return false;
        };
        if world
            .my_buildings(Some(BuildingKind::Bridge))
            .iter()
            .any(|b| !b.complete())
            || !turn.has(turn.building_cost(BuildingKind::Bridge))
        {
            return false;
        }
        let mut workers: Vec<_> = world
            .my_units(Some(UnitKind::Villager))
            .into_iter()
            .filter(|u| {
                near(u.tile(), from, 48)
                    && world.land_reachable(u.tile(), from)
                    && !matches!(u.state.task, UnitTask::Building | UnitTask::Seeding)
            })
            .collect();
        workers.sort_by_key(|u| (distance_squared(u.tile(), from), u.id()));
        let builders: Vec<_> = workers.iter().take(4).map(Unit::id).collect();
        if builders.is_empty() {
            return false;
        }
        let order = Order::BuildBridge { builders, from, to };
        self.send(turn, order, Ask::Other);
        self.war.advance = None;
        self.war.mood = "bridging";
        true
    }
}
