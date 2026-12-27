//! One decision of the whole war: who is where, which base needs help and who marches.
use super::super::{Ai, Turn, gap, near};
use super::{HOSTS, Post, Watch, mean, nearest};
use aoe_sdk::{BuildingKind as B, TileCoord, Unit, UnitKind, distance_squared};
use std::collections::BTreeSet;

impl Ai {
    pub(in crate::levels::storm_and_tide) fn run_war(&mut self, turn: &mut Turn<'_>) {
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
        if spy.is_none() && self.known.is_empty() && soldiers.len() >= 4 {
            // One soldier takes the dead Scout's place while no enemy is known.
            spy = soldiers
                .iter()
                .find(|u| !self.profile(u.kind()).siege)
                .copied();
            self.war.spy = spy.map(|u| u.id());
        }
        soldiers.retain(|u| Some(u.id()) != self.war.spy && u.kind() != UnitKind::Scout);
        let mut enemies = world.visible_enemies();
        enemies.retain(|e| !self.profile(e.kind()).naval);
        self.watch_prey(turn, &soldiers, &enemies);
        if let Some(spy) = spy {
            self.scout(turn, home, spy);
        }

        // --- Our bases.
        let mut bases = vec![home];
        for b in world.my_buildings(Some(B::TownCenter)) {
            if b.complete() && bases.iter().all(|t| !near(*t, b.center(), 40)) {
                bases.push(b.center());
            }
        }
        self.war.bases = bases.clone();
        self.war
            .alarms
            .retain(|_, (_, _, at)| turn.now < *at + 14 * turn.hz);

        // --- Who is where.
        let seeker = self.seek(turn, home, &soldiers, &enemies);
        soldiers.retain(|u| !self.war.seekers.contains_key(&u.id()));
        let alive: BTreeSet<_> = soldiers.iter().map(|u| u.id()).collect();
        self.war.sent.retain(|id, _| alive.contains(id));
        self.war.feared.retain(|_, until| *until > turn.now);
        self.war.beaten.retain(|_, (_, until)| *until > turn.now);
        self.pack.band.retain(|id| alive.contains(id));
        let mut fronts: [Vec<Unit>; HOSTS] = Default::default();
        for (host, front) in self.war.hosts.iter_mut().zip(fronts.iter_mut()) {
            host.front.retain(|id| alive.contains(id));
            front.extend(soldiers.iter().filter(|u| host.front.contains(&u.id())));
        }
        self.join(turn, &bases, &soldiers, &mut fronts);
        let mut band: Vec<Unit> = Vec::new();
        let mut groups: Vec<Vec<Unit>> = vec![Vec::new(); bases.len()];
        for u in &soldiers {
            if self.pack.band.contains(&u.id()) {
                band.push(*u);
            } else if !self.war.hosts.iter().any(|h| h.front.contains(&u.id())) {
                groups[nearest(&bases, u.tile())].push(*u);
            }
        }

        // --- Each base is held by its own guard.
        let holdings: Vec<(TileCoord, usize)> = world
            .my_buildings(None)
            .iter()
            .filter(|b| b.kind() != B::Bridge)
            .map(|b| (b.center(), nearest(&bases, b.center())))
            .filter(|(at, i)| near(*at, bases[*i], 45))
            .collect();
        let mut raiders: Vec<Vec<Unit>> = vec![Vec::new(); bases.len()];
        for e in enemies.iter().take(300) {
            let by = holdings
                .iter()
                .find(|(at, _)| near(*at, e.tile(), 11))
                .map(|(_, i)| *i)
                .or_else(|| bases.iter().position(|b| near(*b, e.tile(), 28)));
            if let Some(i) = by {
                raiders[i].push(*e);
            }
        }
        let mut dangers = Vec::new();
        let mut guards = Vec::new();
        let mut presents: Vec<Vec<Unit>> = Vec::new();
        for (i, base) in bases.iter().enumerate() {
            let armed: Vec<Unit> = raiders[i]
                .iter()
                .filter(|e| e.is_military())
                .copied()
                .collect();
            let seen = self.worth(&armed);
            if seen > 0.0 {
                self.war
                    .alarms
                    .insert(*base, (seen, mean(&armed), turn.now));
            }
            // What was at the gate a moment ago still is, also when the view is elsewhere.
            let alarm = self.war.alarms.get(base).copied();
            let danger = alarm.map_or(0.0, |a| a.0);
            // Only who stands there guards it: an army on its way back is not there yet.
            let present: Vec<Unit> = groups[i]
                .iter()
                .filter(|u| near(u.tile(), *base, 45))
                .copied()
                .collect();
            let guard = self.worth(&present);
            let coming = self.worth(&groups[i]);
            // Starving another town is worth nothing while our own burns.
            if (danger > 12.0 || danger > coming * 1.1 + 5.0)
                && !band.is_empty()
                && soldiers.len() < 160
                && near(mean(&band), *base, 170)
            {
                self.pack.band.clear();
                self.pack.rest_until = turn.now + 120 * turn.hz;
                band.clear();
            }
            if danger > coming * 1.1 + 5.0 {
                let reach = if i == 0 { 150.0 } else { 70.0 };
                let help = (0..HOSTS)
                    .filter(|h| !fronts[*h].is_empty())
                    .map(|h| (gap(mean(&fronts[h]), *base), h))
                    .filter(|(far, _)| *far < 60.0 || (*far < reach && danger > 14.0))
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((_, h)) = help {
                    self.recall(turn, h, &mut fronts[h], *base, danger - coming);
                }
            }
            if !groups[i].is_empty() {
                let group = std::mem::take(&mut groups[i]);
                let watch = Watch {
                    base: *base,
                    alarm: alarm.map(|a| a.1),
                    guard,
                    danger,
                };
                self.defend(turn, &watch, &group, &raiders[i]);
                groups[i] = group;
            }
            dangers.push(danger);
            guards.push(guard);
            presents.push(present);
        }

        // --- The storm lives in the nearest enemy's fields until a host comes for that town.
        let wild = self.run_pack(turn, home, &band, &enemies);
        self.muster(turn, home, &presents[0], dangers[0]);
        if let Some(at) = wild {
            for host in &mut self.war.hosts {
                if !host.front.is_empty() && host.place.is_some_and(|p| near(p, at, 24)) {
                    host.front.append(&mut self.pack.band);
                }
            }
        }

        // --- Launch and reinforce, from every base.
        let away: usize = fronts.iter().map(Vec::len).sum();
        let trouble = dangers.iter().copied().fold(0.0, f64::max);
        for (i, base) in bases.iter().enumerate() {
            if dangers[i] < 3.0 && trouble < 15.0 && turn.now >= self.war.retreat_until {
                // The towns never stand empty: the guard grows with the army.
                let stay = if i == 0 { (away / 7).clamp(6, 40) } else { 5 };
                let post = Post {
                    i,
                    base: *base,
                    present: &presents[i],
                    guard: guards[i],
                    stay,
                };
                self.levy(turn, &post, &fronts);
            }
        }
        self.split(turn, home, &fronts);

        for (i, front) in fronts.iter().enumerate() {
            if !front.is_empty() && !self.war.hosts[i].front.is_empty() {
                let others = self.taken(i);
                let mut host = std::mem::take(&mut self.war.hosts[i]);
                let place = self.campaign(turn, home, &mut host, &others, front, &enemies);
                host.place = if host.front.is_empty() {
                    None
                } else {
                    Some(place)
                };
                self.war.hosts[i] = host;
            }
        }
        self.look(
            turn,
            home,
            seeker,
            wild,
            spy.map(|u| u.tile()),
            dangers[0] > 0.0,
        );
    }

    /// Whoever was trained nearer to a host than to a town of ours walks straight to it.
    fn join(
        &mut self,
        turn: &Turn<'_>,
        bases: &[TileCoord],
        soldiers: &[Unit],
        fronts: &mut [Vec<Unit>; HOSTS],
    ) {
        let places: Vec<(usize, TileCoord)> = (0..HOSTS)
            .filter(|i| fronts[*i].len() >= 12)
            .filter_map(|i| self.war.hosts[i].place.map(|p| (i, p)))
            .collect();
        if !places.is_empty() && turn.now >= self.war.retreat_until {
            for u in soldiers {
                let at = u.tile();
                if self.pack.band.contains(&u.id())
                    || self.war.hosts.iter().any(|h| h.front.contains(&u.id()))
                {
                    continue;
                }
                let town = gap(bases[nearest(bases, at)], at);
                let best = places.iter().min_by_key(|(_, p)| distance_squared(*p, at));
                if let Some((i, p)) = best
                    && town > 40.0
                    && gap(*p, at) < 0.8 * town
                    && near(*p, at, 90)
                {
                    self.war.hosts[*i].front.insert(u.id());
                    fronts[*i].push(*u);
                }
            }
        }
    }
}
