use super::super::{Ai, Ask, Turn, dangerous, gap, near, toward};
use super::*;
use aoe_sdk::{Age, EntityId, Order, TileCoord, Unit, UnitKind, distance_squared};
use std::collections::BTreeSet;

impl Ai {
    pub(in crate::levels::harvest_ledger) fn run_war(&mut self, turn: &mut Turn<'_>) {
        let world = turn.world;
        let Some(home) = self.home else { return };
        let rider = world
            .civilisation()
            .map_or(UnitKind::Scout, |c| c.starting_scout());
        let mut soldiers: Vec<Unit> = world
            .my_units(None)
            .into_iter()
            .filter(|u| u.is_military() || u.kind() == rider)
            .collect();
        soldiers.retain(|u| !self.profile(u.kind()).naval);
        if world.seconds() < 60 && self.war.spy.is_none() {
            self.war.spy = soldiers.iter().find(|u| u.kind() == rider).map(Unit::id);
        }
        let mut spy = soldiers
            .iter()
            .find(|u| Some(u.id()) == self.war.spy)
            .copied();
        if spy.is_none() && soldiers.len() >= 12 && self.known.len() < 60 {
            // One soldier takes the dead Scout's place.
            spy = soldiers
                .iter()
                .find(|u| !self.profile(u.kind()).siege)
                .copied();
            self.war.spy = spy.map(|u| u.id());
        }
        soldiers.retain(|u| Some(u.id()) != self.war.spy && u.kind() != UnitKind::Scout);
        let mut enemies = world.visible_enemies();
        enemies.retain(|e| !self.profile(e.kind()).naval);
        self.watch(turn, &soldiers, &enemies);
        if let Some(spy) = spy {
            self.scout(turn, home, spy);
        }

        let seeker = self.seek(turn, home, &soldiers, &enemies);
        soldiers.retain(|u| !self.war.seekers.contains_key(&u.id()));
        let alive: BTreeSet<EntityId> = soldiers.iter().map(|u| u.id()).collect();
        self.war.sent.retain(|id, _| alive.contains(id));
        self.war.feared.retain(|_, until| *until > turn.now);
        let mut fronts: [Vec<Unit>; HOSTS] = Default::default();
        for (host, front) in self.war.hosts.iter_mut().zip(fronts.iter_mut()) {
            host.front.retain(|id| alive.contains(id));
            front.extend(soldiers.iter().filter(|u| host.front.contains(&u.id())));
        }
        let reserve: Vec<Unit> = soldiers
            .iter()
            .filter(|u| !self.war.hosts.iter().any(|h| h.front.contains(&u.id())))
            .copied()
            .collect();

        // --- Home: whoever is near any of my buildings gets fought.
        let holdings: Vec<TileCoord> = world
            .my_buildings(None)
            .iter()
            .filter(|b| near(b.center(), home, 70))
            .map(|b| b.center())
            .collect();
        let raiders: Vec<Unit> = enemies
            .iter()
            .filter(|e| near(e.tile(), home, 28) || holdings.iter().any(|t| near(e.tile(), *t, 11)))
            .take(120)
            .copied()
            .collect();
        let armed: Vec<Unit> = raiders
            .iter()
            .filter(|e| dangerous(world, e))
            .copied()
            .collect();
        let seen = self.worth(&armed);
        if seen > 0.0 {
            self.war.alarm = Some((seen, mean(&armed), turn.now));
        }
        // What was at the gate a moment ago still is, also when the view is elsewhere.
        let alarm = self
            .war
            .alarm
            .filter(|(_, _, at)| turn.now < at + 14 * turn.hz);
        let danger = alarm.map_or(0.0, |a| a.0);
        // Only who stands at home guards it: an army on its way back is not there yet.
        let present: Vec<Unit> = reserve
            .iter()
            .filter(|u| near(u.tile(), home, 55))
            .copied()
            .collect();
        let guard = self.worth(&present);
        let coming = self.worth(&reserve);
        if danger > coming * 1.1 + 5.0 {
            let nearest = (0..HOSTS)
                .filter(|i| !fronts[*i].is_empty())
                .map(|i| (gap(mean(&fronts[i]), home), i))
                .filter(|(far, _)| *far < 80.0 || danger > 14.0)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, i)) = nearest {
                self.war.hosts[i] = Host { ..Host::default() };
                for u in &fronts[i] {
                    self.war.sent.remove(&u.id());
                }
                return;
            }
        }
        if !reserve.is_empty() {
            self.defend(
                turn,
                home,
                &reserve,
                &raiders,
                alarm.map(|a| a.1),
                guard,
                danger,
            );
        }

        // --- Launch and reinforce.
        let age = world.economy().map(|e| e.age());
        let advanced = matches!(age, Some(Age::Castle | Age::Imperial));
        let ready = turn.now >= self.war.retreat_until && danger < 3.0;
        let marching: Vec<usize> = (0..HOSTS).filter(|i| !fronts[*i].is_empty()).collect();
        let taken: Vec<u64> = marching
            .iter()
            .filter_map(|i| self.war.hosts[*i].victim)
            .collect();
        if marching.is_empty() {
            let need = 42.0 + 16.0 * f64::from(self.war.launches.min(6));
            let late = world.seconds() > 3300 && guard > 45.0;
            let foe = self
                .next_victim(turn, home, home, &[])
                .map_or(0.0, |v| self.foe_strength(Some(v)));
            let rams = present
                .iter()
                .filter(|u| self.profile(u.kind()).siege)
                .count();
            if ready
                && ((advanced && guard > need && rams >= 2) || guard > 1.7 * need || late)
                && guard > 1.15 * foe
            {
                self.launch(turn, 0, home, &present, &taken);
            }
        } else if let Some(free) = (0..HOSTS).find(|i| fronts[*i].is_empty())
            && marching.iter().all(|i| fronts[*i].len() >= 50)
            && self
                .next_victim(turn, home, home, &taken)
                .is_some_and(|v| !taken.contains(&v))
        {
            // The hosts abroad are strong enough: what grows at home now takes another realm.
            if ready && guard > 100.0 {
                self.launch(turn, free, home, &present, &taken);
            }
        } else if ready && present.len() >= 24 && guard > 60.0 {
            // New soldiers follow in waves big enough to survive the road; some stay.
            let weak = marching
                .iter()
                .min_by_key(|i| fronts[**i].len())
                .copied()
                .unwrap_or(0);
            let stay = if fronts[weak].len() > 60 { 14 } else { 5 };
            let go = present.iter().skip(stay).map(|u| u.id());
            self.war.hosts[weak].front.extend(go);
        }

        // One host of five hundred takes one town at a time while the last realms build new ones.
        if ready
            && let Some(free) = (0..HOSTS).find(|i| self.war.hosts[*i].front.is_empty())
            && let Some(big) = marching.iter().copied().find(|i| fronts[*i].len() >= 200)
        {
            let from = mean(&fronts[big]);
            let victim = self.next_victim(turn, from, home, &taken);
            let other = victim.is_some_and(|v| !taken.contains(&v));
            let force = self.worth(&fronts[big]);
            if (other || fronts[big].len() >= 320) && force * 0.45 > self.foe_strength(None) {
                let mut rear: Vec<(i64, EntityId)> = fronts[big]
                    .iter()
                    .map(|u| (-distance_squared(u.tile(), from), u.id()))
                    .collect();
                rear.sort_unstable();
                rear.truncate(fronts[big].len() / 2);
                for (_, id) in &rear {
                    self.war.hosts[big].front.remove(id);
                }
                fronts[big].retain(|u| !rear.iter().any(|(_, id)| *id == u.id()));
                self.war.hosts[free] = Host {
                    front: rear.into_iter().map(|(_, id)| id).collect(),
                    victim,
                    heart: turn.now,
                    ..Host::default()
                };
            }
        }

        for (i, front) in fronts.iter().enumerate() {
            if !front.is_empty() {
                let mut host = std::mem::take(&mut self.war.hosts[i]);
                let others: Vec<u64> = self.war.hosts.iter().filter_map(|h| h.victim).collect();
                let place = self.campaign(turn, home, &mut host, &others, front, &enemies);
                host.place = if host.front.is_empty() {
                    None
                } else {
                    Some(place)
                };
                self.war.hosts[i] = host;
            }
        }
        self.look(turn, home, seeker, spy.map(|u| u.tile()), danger > 0.0);
    }

    pub(in crate::levels::harvest_ledger) fn launch(
        &mut self,
        turn: &Turn<'_>,
        i: usize,
        home: TileCoord,
        units: &[Unit],
        taken: &[u64],
    ) {
        self.war.launches += 1;
        let victim = self.next_victim(turn, home, home, taken);
        // A few always stay with the fields.
        let stay = if units.len() >= 60 {
            units.len() / 8
        } else {
            0
        };
        self.war.hosts[i] = Host {
            front: units.iter().skip(stay).map(|u| u.id()).collect(),
            victim,
            heart: turn.now,
            ..Host::default()
        };
    }

    /// The reserve: together under the arrows against more, out in the fields against fewer.
    /// Whoever is far away walks home in every case.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::levels::harvest_ledger) fn defend(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        reserve: &[Unit],
        raiders: &[Unit],
        alarm: Option<TileCoord>,
        guard: f64,
        danger: f64,
    ) {
        let world = turn.world;
        let (engaged, at, fight) = if let Some(alarm) = alarm.filter(|_| danger > guard * 1.15) {
            let close: Vec<Unit> = raiders
                .iter()
                .filter(|e| near(e.tile(), home, 11))
                .copied()
                .collect();
            (
                self.fight(turn, reserve, &close, 10),
                toward(home, alarm, 4),
                false,
            )
        } else if !raiders.is_empty() || alarm.is_some() {
            let engaged = self.fight(turn, reserve, raiders, 18);
            let at = raiders
                .iter()
                .min_by_key(|e| (!e.is_military(), distance_squared(e.tile(), home), e.id()))
                .map(Unit::tile)
                .or(alarm)
                .unwrap_or(home);
            (engaged, at, true)
        } else {
            let to = self.goal(home).unwrap_or_else(|| {
                let (w, h) = world.map_size();
                TileCoord::new(w / 2, h / 2)
            });
            (BTreeSet::new(), toward(home, to, 9), true)
        };
        let free: Vec<Unit> = reserve
            .iter()
            .filter(|u| !engaged.contains(&u.id()))
            .copied()
            .collect();
        let mut at = self.standable(world, at);
        if world.land_known(home) && !world.land_reachable(home, at) {
            at = self.standable(world, home);
        }
        self.march(turn, &free, at, 6, fight);
    }

    /// While no enemy building is known soldiers go to unseen corners, each alone, and the view
    /// visits them in turn. Enemy units met far from home show where to look next.
    pub(in crate::levels::harvest_ledger) fn seek(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        soldiers: &[Unit],
        enemies: &[Unit],
    ) -> Option<TileCoord> {
        let blind = !self
            .known
            .iter()
            .any(|(id, k)| trains(k.kind) && !self.bad_target(*id));
        if !blind || turn.world.seconds() < 1500 || soldiers.len() < 24 {
            self.war.seekers.clear();
            self.war.trail = None;
            return None;
        }
        let far = enemies
            .iter()
            .filter(|e| !near(e.tile(), home, 40))
            .max_by_key(|e| (distance_squared(e.tile(), home), e.id()));
        if let Some(e) = far {
            let old = self
                .war
                .trail
                .filter(|(_, at)| turn.now < at + 180 * turn.hz);
            if old.is_none_or(|(t, _)| gap(e.tile(), home) > gap(t, home)) {
                self.war.trail = Some((e.tile(), turn.now));
            }
        }
        self.war
            .seekers
            .retain(|id, _| soldiers.iter().any(|u| u.id() == *id));
        // Riders are the fastest eyes.
        let mut eyes: Vec<(bool, EntityId, TileCoord)> = Vec::new();
        for u in soldiers {
            let p = self.profile(u.kind());
            if !p.siege && !self.war.seekers.contains_key(&u.id()) {
                eyes.push((!p.rider, u.id(), u.tile()));
            }
        }
        eyes.sort();
        let wanted = (soldiers.len() / 8).clamp(3, 10);
        for (_, id, tile) in eyes {
            if self.war.seekers.len() >= wanted {
                break;
            }
            for host in &mut self.war.hosts {
                host.front.remove(&id);
            }
            self.war.seekers.insert(id, (tile, 0));
        }
        let ids: Vec<EntityId> = self.war.seekers.keys().copied().collect();
        let mut seen = Vec::new();
        for id in ids {
            let Some(u) = soldiers.iter().find(|u| u.id() == id) else {
                continue;
            };
            seen.push(u.tile());
            let (goal, until) = self.war.seekers[&id];
            if (near(goal, u.tile(), 6) || turn.now > until)
                && let Some(to) = self.unseen(turn, u.tile())
            {
                self.war.seekers.insert(id, (to, turn.now + 90 * turn.hz));
                self.send(turn, Order::Move { unit: id, to }, Ask::Goal(to));
            }
        }
        // Somebody stood at each of these banks by now, so the far side is explored.
        if self.war.shores.len() > 4 {
            let (edge, tile) = self.war.shores[0];
            if self.timers.get("bridge").is_none_or(|t| *t <= turn.now) {
                self.war.shores.remove(0);
                self.bridge(turn, edge, tile);
            }
        }
        // Three of four glances go to the seekers, the last to the army.
        let glance = turn.world.seconds() as usize / 3;
        if glance % 4 == 3 || seen.is_empty() {
            None
        } else {
            Some(seen[glance % seen.len()])
        }
    }
}
