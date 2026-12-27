//! One war decision: the fleet, the scouts, the guard at home and the marching front.
use super::super::{Ai, Turn, near, toward};
use super::{Pace, mean};
use aoe_sdk::{BuildingKind, EntityId, Unit, distance_squared};
use std::collections::BTreeSet;

impl Ai {
    pub(in crate::levels::knight_wave_harvest) fn run_war(&mut self, turn: &mut Turn<'_>) {
        let world = turn.world;
        let Some(home) = self.home else { return };
        let mut soldiers = Vec::new();
        let mut fleet = Vec::new();
        let scout_id = self.scout_id;
        for unit in world
            .my_units(None)
            .into_iter()
            .filter(|u| u.is_military() && Some(u.id()) != scout_id)
        {
            if self.profile(unit.kind()).naval {
                fleet.push(unit);
            } else {
                soldiers.push(unit);
            }
        }
        let mut enemies = world.visible_enemies();
        self.navy(turn, &fleet, &enemies);
        enemies.retain(|e| !self.profile(e.kind()).naval);
        self.watch_prey(turn, &soldiers, &enemies);
        self.scout(turn, &soldiers);
        self.explore(turn, home, &soldiers);
        soldiers.retain(|u| Some(u.id()) != self.war.spy && !self.war.scouts.contains_key(&u.id()));

        let alive: BTreeSet<EntityId> = soldiers.iter().map(|u| u.id()).collect();
        self.war.front.retain(|id| alive.contains(id));
        self.war.sent.retain(|id, _| alive.contains(id));
        self.war.feared.retain(|_, until| *until > turn.now);
        let (front, reserve): (Vec<Unit>, Vec<Unit>) = soldiers
            .iter()
            .partition(|u| self.war.front.contains(&u.id()));

        // A standing reserve intercepts raids without sending the expedition home
        // whenever an isolated attacker wanders into sight.
        let towns: Vec<_> = world
            .my_buildings(Some(BuildingKind::TownCenter))
            .iter()
            .map(|t| t.center())
            .chain([home])
            .collect();
        let raiders: Vec<_> = enemies
            .iter()
            .filter(|e| e.is_military() && towns.iter().any(|t| near(e.tile(), *t, 33)))
            .copied()
            .collect();
        let danger = self.worth(&raiders);
        let guard = self.worth(&reserve);
        let raid = raiders
            .iter()
            .min_by_key(|e| distance_squared(e.tile(), home))
            .map(Unit::tile);
        self.strongpoint(turn, &reserve, &raiders, guard, danger);
        let reserve: Vec<_> = reserve
            .into_iter()
            .filter(|u| !self.war.entering.contains_key(&u.id()))
            .collect();

        if let Some(raid) = raid {
            if raiders.len() >= 3 {
                self.war.raid_until = turn.now + 42 * turn.hz;
            }
            let town = towns
                .iter()
                .min_by_key(|t| distance_squared(**t, raid))
                .copied()
                .unwrap_or(home);
            let losses = self
                .worker_losses
                .iter()
                .filter(|(_, t)| near(*t, town, 34))
                .count();
            let crisis = losses >= 4 && danger > 9.0;
            if (crisis || danger > 12.0)
                && guard < danger * 0.85
                && !front.is_empty()
                && (crisis || near(mean(&front), town, 115))
                && self.due("relieve", turn.now, 20 * turn.hz)
            {
                let mut relief = front.clone();
                relief.sort_by_key(|u| (distance_squared(u.tile(), town), u.id()));
                let take = ((danger - guard) as usize + 8)
                    .max(if crisis { relief.len() * 3 / 5 } else { 0 })
                    .min(relief.len());
                for u in &relief[..take] {
                    self.war.front.remove(&u.id());
                }
                let post = self.standable(world, toward(town, raid, 4));
                self.march(turn, &relief[..take], post, 5, Pace::Join);
                self.war.mood = "relieving town";
                self.look(turn, home, Some(town));
                return;
            }
            if guard * 1.7 >= danger || near(raid, town, 8) {
                let engaged = self.fight(turn, &reserve, &raiders, &[], 14);
                let free: Vec<_> = reserve
                    .iter()
                    .filter(|u| !engaged.contains(&u.id()))
                    .copied()
                    .collect();
                let post = self.standable(world, toward(town, raid, 8));
                self.march(turn, &free, post, 4, Pace::Join);
            } else {
                let post = self.standable(world, toward(town, raid, 2));
                self.march(turn, &reserve, post, 4, Pace::Flee);
            }
        } else {
            // Reinforcements join at their current location. Only the guard gets a home order.
            let keep = if front.is_empty() || turn.now < self.war.raid_until {
                reserve.len()
            } else {
                (soldiers.len() / 5).clamp(6, 40)
            };
            let mut guards = reserve.clone();
            guards.sort_by_key(|u| (distance_squared(u.tile(), home), u.id()));
            for u in guards.drain(keep.min(guards.len())..) {
                self.war.front.insert(u.id());
            }
            let post = self.standable(world, home);
            self.march(turn, &guards, post, 8, Pace::Advance);
        }

        if front.is_empty() {
            let castle = world
                .economy()
                .is_some_and(|e| e.age() >= aoe_sdk::Age::Castle);
            // Every wave that came back was too small: the next one is larger.
            let first = 16 + self.war.launches.min(6) as usize * 7;
            if castle
                && reserve.len() >= first
                && turn.now >= self.war.retreat_until
                && turn.now >= self.war.raid_until
                && danger < 3.0
            {
                let mut wave = reserve;
                wave.sort_by_key(|u| (distance_squared(u.tile(), home), u.id()));
                let keep = (wave.len() / 5).clamp(3, 10);
                self.war.launches += 1;
                self.war.front = wave[keep..].iter().map(Unit::id).collect();
                self.war.advance = None;
                self.war.gathering_since = None;
                self.war.victim = None;
            }
            self.look(turn, home, None);
            return;
        }
        let place = self.campaign(turn, home, &front, &enemies);
        self.look(turn, home, Some(place));
    }
}
