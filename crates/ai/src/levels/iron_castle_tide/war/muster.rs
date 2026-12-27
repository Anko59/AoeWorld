//! One war decision: home, reinforcements, launches and every marching host.
use super::super::{Ai, Known, Turn, dangerous, gap, near};
use super::{HOSTS, Host, Marching, Odds, fort, mean};
use aoe_sdk::{Age, BuildingKind as B, EntityId, TileCoord, Unit, UnitKind, distance_squared};
use std::collections::BTreeSet;

impl Ai {
    /// One war decision: home, reinforcements, launches and every marching host.
    pub(in crate::levels::iron_castle_tide) fn run_war(&mut self, turn: &mut Turn<'_>) {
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
        let mut reserve: Vec<Unit> = soldiers
            .iter()
            .filter(|u| !self.war.hosts.iter().any(|h| h.front.contains(&u.id())))
            .copied()
            .collect();

        // --- Home: whoever is near any of my buildings gets fought.
        // Nobody runs under the arrows of an enemy fort for a camp that stands beside it.
        let forts: Vec<TileCoord> = self
            .known
            .values()
            .filter(|k| fort(k.kind))
            .map(Known::center)
            .collect();
        let holdings: Vec<TileCoord> = self
            .plots
            .iter()
            .map(|r| TileCoord::new((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2))
            .filter(|c| near(*c, home, 70) && !near(*c, home, 18))
            .filter(|c| !forts.iter().any(|f| near(*f, *c, 13)))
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
        let raid = alarm.map_or(home, |a| a.1);
        let crisis = self
            .worker_losses
            .iter()
            .filter(|(_, t)| near(*t, raid, 32))
            .count()
            >= 3;
        let towns = world.my_complete_buildings(Some(B::TownCenter));
        let base = towns
            .iter()
            .min_by_key(|t| (distance_squared(t.center(), raid), t.id()))
            .map_or(home, |b| b.center());
        let coming = self.worth(&reserve);
        // Relief: only the strength that is missing comes back, from the nearest host.
        if danger > 4.0
            && coming < danger * 1.1 + 3.0
            && self.due("relieve", turn.now, 12 * turn.hz)
        {
            let nearest = (0..HOSTS)
                .filter(|i| !fronts[*i].is_empty())
                .map(|i| (gap(mean(&fronts[i]), raid), i))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((far, i)) = nearest {
                let mut shortfall = danger * 1.32 + 3.0 - coming;
                if shortfall > 0.0 && (crisis || far < 95.0 || danger > 14.0) {
                    fronts[i].sort_by_key(|u| {
                        (
                            self.profile(u.kind()).siege,
                            distance_squared(u.tile(), raid),
                            u.id(),
                        )
                    });
                    for u in &fronts[i] {
                        let p = self.profile(u.kind());
                        if shortfall <= 0.0 || p.siege || (!crisis && !near(u.tile(), raid, 95)) {
                            break;
                        }
                        shortfall -= p.worth;
                        self.war.hosts[i].front.remove(&u.id());
                        self.war.sent.remove(&u.id());
                        reserve.push(*u);
                    }
                    fronts[i].retain(|u| self.war.hosts[i].front.contains(&u.id()));
                }
            }
        }
        let quiet = danger < 3.0;
        // --- Whoever was trained nearer to a host than to the town walks straight to it.
        if quiet && turn.now >= self.war.retreat_until {
            let places: Vec<(usize, TileCoord)> = (0..HOSTS)
                .filter(|i| fronts[*i].len() >= 6)
                .filter_map(|i| self.war.hosts[i].place.map(|p| (i, p)))
                .collect();
            for u in &reserve {
                let best = places
                    .iter()
                    .min_by_key(|(_, p)| distance_squared(*p, u.tile()));
                if let Some((i, p)) = best
                    && gap(*p, u.tile()) < 0.8 * gap(base, u.tile())
                    && near(*p, u.tile(), 90)
                {
                    self.war.hosts[*i].front.insert(u.id());
                }
            }
            reserve.retain(|u| !self.war.hosts.iter().any(|h| h.front.contains(&u.id())));
        }
        let mut present: Vec<Unit> = reserve
            .iter()
            .filter(|u| near(u.tile(), base, 55))
            .copied()
            .collect();
        // Those at the end of the list march: the rams always, the guard stays.
        present.sort_by_key(|u| (self.profile(u.kind()).siege, u.id()));
        let mut rams = 0;
        for u in &present {
            rams += usize::from(self.profile(u.kind()).siege);
        }
        let guard = self.worth(&present);
        if !reserve.is_empty() {
            self.defend(
                turn,
                base,
                &reserve,
                &raiders,
                Odds {
                    alarm: alarm.map(|a| a.1),
                    guard,
                    danger,
                },
            );
        }

        // --- Launch and reinforce: up to three hosts, each on its own victim.
        let age = world.economy().map(|e| e.age());
        let advanced = matches!(age, Some(Age::Castle | Age::Imperial));
        let ready = turn.now >= self.war.retreat_until
            && quiet
            && self.war.hosts.iter().all(|h| h.rally <= turn.now);
        let marching: Vec<usize> = (0..HOSTS).filter(|i| !fronts[*i].is_empty()).collect();
        let taken: Vec<u64> = marching
            .iter()
            .filter_map(|i| self.war.hosts[*i].victim)
            .collect();
        if marching.is_empty() {
            // No Feudal trickle of early raids.
            // Every later host is larger and must be superior to the force already seen.
            let need = if advanced {
                38.0 + 14.0 * f64::from(self.war.launches.min(6))
            } else {
                f64::INFINITY
            };
            let late = world.seconds() > 3300 && guard > 60.0;
            // Without rams a host only feeds the arrows of the first Town Center it meets.
            let armed = rams >= 2 || self.war.ramless || guard > need * 1.8;
            if ready && armed && (guard > need || late) {
                let victim = self.next_victim(turn, base, home, &[]);
                let foe = victim.map_or(0.0, |v| self.foe_strength(Some(v)));
                if guard > 1.4 * foe {
                    self.launch(turn, 0, base, home, &present, &taken);
                }
            }
        } else if let Some(free) = (0..HOSTS).find(|i| fronts[*i].is_empty())
            && marching.iter().all(|i| fronts[*i].len() >= 80)
            && self
                .next_victim(turn, base, home, &taken)
                .is_some_and(|v| !taken.contains(&v))
        {
            if ready && guard > 110.0 {
                self.launch(turn, free, base, home, &present, &taken);
            }
        } else if ready {
            // No pause: every full company follows.
            let stay = if advanced {
                (soldiers.len() / 3).clamp(12, 50)
            } else {
                8
            };
            // Rams go with half a company: the host outside the walls waits for them.
            let company = if !advanced {
                8
            } else if rams >= 2 {
                12
            } else {
                22
            };
            if present.len() >= stay + company {
                let weak = marching
                    .iter()
                    .min_by_key(|i| fronts[**i].len())
                    .copied()
                    .unwrap_or(0);
                self.war.hosts[weak]
                    .front
                    .extend(present.iter().skip(stay).map(|u| u.id()));
            }
        }
        // A very large host splits, so that two towns fall at once.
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
                let rear: BTreeSet<EntityId> = rear.into_iter().map(|(_, id)| id).collect();
                self.war.hosts[big].front.retain(|id| !rear.contains(id));
                fronts[big].retain(|u| !rear.contains(&u.id()));
                self.war.hosts[free] = Host {
                    front: rear,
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
                let place = self.campaign(
                    turn,
                    home,
                    &mut host,
                    Marching {
                        others: &others,
                        front,
                        enemies: &enemies,
                        advanced,
                    },
                );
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

    fn launch(
        &mut self,
        turn: &Turn<'_>,
        i: usize,
        from: TileCoord,
        home: TileCoord,
        units: &[Unit],
        taken: &[u64],
    ) {
        self.war.launches += 1;
        let victim = self.next_victim(turn, from, home, taken);
        // A growing guard always stays with the fields.
        let stay = (units.len() / 3).clamp(10, 60);
        self.war.hosts[i] = Host {
            front: units.iter().skip(stay).map(|u| u.id()).collect(),
            victim,
            heart: turn.now,
            ..Host::default()
        };
    }
}
