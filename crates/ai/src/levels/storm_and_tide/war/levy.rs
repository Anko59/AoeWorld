//! What the bases do with their soldiers: calling them back, launching hosts and feeding
//! them, and holding the walls.
use super::super::{Ai, Turn, gap, near, toward};
use super::{HOSTS, Host, Post, SPLIT, Watch, blade, trains};
use aoe_sdk::{Age, TileCoord, Unit, distance_squared};
use std::collections::BTreeSet;

impl Ai {
    /// A raid calls back only the men it needs, when enough are left to go on with the war.
    pub(super) fn recall(
        &mut self,
        turn: &Turn<'_>,
        h: usize,
        front: &mut Vec<Unit>,
        base: TileCoord,
        need: f64,
    ) {
        let whole = self.worth(front);
        front.sort_by_key(|u| (distance_squared(u.tile(), base), u.id()));
        let mut sum = 0.0;
        let mut go = 0;
        while go < front.len() {
            if sum > need * 1.4 + 6.0 {
                break;
            }
            sum += self.profile(front[go].kind()).worth;
            go += 1;
        }
        if whole - sum < 45.0 {
            go = front.len();
        }
        for u in front.drain(..go) {
            self.war.sent.remove(&u.id());
            self.war.hosts[h].front.remove(&u.id());
        }
        if front.is_empty() {
            self.war.hosts[h] = Host::default();
        }
        // Nobody leaves again before that raid is over.
        self.war.retreat_until = turn.now + 40 * turn.hz;
    }

    /// What a base does with the soldiers who stand there: the first march, a new host for a
    /// realm nobody of ours fights yet, or a wave for a host in the field.
    pub(super) fn levy(
        &mut self,
        turn: &Turn<'_>,
        &Post {
            i,
            base,
            present,
            guard,
            stay,
        }: &Post<'_>,
        fronts: &[Vec<Unit>; HOSTS],
    ) {
        if present.len() < 12 {
            return;
        }
        let world = turn.world;
        let age = world.economy().map(|e| e.age());
        let advanced = matches!(age, Some(Age::Castle | Age::Imperial));
        let vacant = (0..HOSTS).find(|h| self.war.hosts[*h].front.is_empty());
        if self.war.idle() {
            let need = 55.0;
            let late = world.seconds() > 3000 && guard > 90.0;
            // The starved realm falls first.
            let den = self
                .pack
                .den
                .map(|(owner, _)| owner)
                .filter(|o| !self.war.beaten.contains_key(o))
                .filter(|o| self.known.values().any(|k| k.owner == *o && trains(k.kind)));
            let victim = den.or_else(|| self.next_victim(base, base, &[]));
            let foe = victim.map_or(0.0, |v| self.demand(v));
            // Bows alone die under a Town Center: a small host waits for its rams.
            let mut breakers = 0;
            for u in present {
                let p = self.profile(u.kind());
                // Swords hack the gates down.
                breakers += if p.siege { 6 } else { usize::from(blade(&p)) };
            }
            // The band out there joins the host on its way.
            let band = self.pack.band.len() as f64;
            if ((advanced && guard + band * 0.7 > need && breakers >= 12)
                || guard > 1.7 * need
                || late)
                && guard > 1.1 * foe
            {
                let stay = if present.len() >= 40 {
                    present.len() / 7
                } else {
                    4
                };
                self.launch(turn, 0, victim, &present[..present.len() - stay]);
            }
            return;
        }
        let taken = self.taken(HOSTS);
        let strong = self
            .war
            .hosts
            .iter()
            .all(|h| h.front.is_empty() || h.front.len() >= 32);
        let fresh = self
            .next_victim(base, base, &taken)
            .filter(|v| !taken.contains(v));
        if let (Some(slot), Some(victim), true) = (vacant, fresh, strong) {
            // The hosts abroad are strong enough: what grows here now is the next one.
            let bar = if i == 0 { 80.0 } else { 60.0 };
            if guard > bar && guard > 1.1 * self.demand(victim) && present.len() > stay + 24 {
                self.launch(turn, slot, Some(victim), &present[..present.len() - stay]);
            }
        } else if present.len() >= 16 + stay && guard > 36.0 {
            // Waves big enough to survive the road, to a host that is weak or near.
            let to = (0..HOSTS)
                .filter(|h| !fronts[*h].is_empty() && !self.war.hosts[*h].front.is_empty())
                .min_by_key(|h| {
                    let far = self.war.hosts[*h].place.map_or(0.0, |p| gap(p, base));
                    (fronts[*h].len() + far as usize, *h)
                });
            if let Some(h) = to {
                let go = present[..present.len() - stay].iter().map(|u| u.id());
                self.war.hosts[h].front.extend(go);
            }
        }
    }

    pub(super) fn launch(
        &mut self,
        turn: &Turn<'_>,
        i: usize,
        victim: Option<u64>,
        units: &[Unit],
    ) {
        self.war.hosts[i] = Host {
            front: units.iter().map(|u| u.id()).collect(),
            victim,
            heart: turn.now,
            mood: "leaving",
            ..Host::default()
        };
    }

    /// The guard of one base: together under the arrows against more, out in the fields against
    /// fewer. Whoever is far away walks there in every case.
    pub(super) fn defend(
        &mut self,
        turn: &mut Turn<'_>,
        &Watch {
            base,
            alarm,
            guard,
            danger,
        }: &Watch,
        group: &[Unit],
        raiders: &[Unit],
    ) {
        let world = turn.world;
        let (engaged, at, fight) = if let Some(alarm) = alarm.filter(|_| danger > guard * 1.15) {
            let close: Vec<Unit> = raiders
                .iter()
                .filter(|e| near(e.tile(), base, 11))
                .copied()
                .collect();
            (
                self.fight(turn, group, &close, 10),
                toward(base, alarm, 4),
                false,
            )
        } else if !raiders.is_empty() || alarm.is_some() {
            let engaged = self.fight(turn, group, raiders, 18);
            let at = raiders
                .iter()
                .min_by_key(|e| (!e.is_military(), distance_squared(e.tile(), base), e.id()))
                .map(Unit::tile)
                .or(alarm)
                .unwrap_or(base);
            (engaged, at, true)
        } else {
            let to = self.goal(base).unwrap_or_else(|| {
                let (w, h) = world.map_size();
                TileCoord::new(w / 2, h / 2)
            });
            (BTreeSet::new(), toward(base, to, 9), true)
        };
        let free: Vec<Unit> = group
            .iter()
            .filter(|u| !engaged.contains(&u.id()))
            .copied()
            .collect();
        if free.is_empty() {
            return;
        }
        let mut at = self.standable(world, at);
        if world.land_known(base) && !world.land_reachable(base, at) {
            at = self.standable(world, base);
        }
        self.march(turn, &free, at, 7, fight);
    }

    /// One realm at a time takes hours with twenty of them: a big host becomes two.
    pub(super) fn split(&mut self, turn: &Turn<'_>, home: TileCoord, fronts: &[Vec<Unit>; HOSTS]) {
        let Some(slot) = (0..HOSTS).find(|h| self.war.hosts[*h].front.is_empty()) else {
            return;
        };
        let Some(big) = (0..HOSTS)
            .filter(|h| fronts[*h].len() >= SPLIT && self.war.hosts[*h].front.len() >= SPLIT)
            .max_by_key(|h| fronts[*h].len())
        else {
            return;
        };
        let Some(place) = self.war.hosts[big].place else {
            return;
        };
        let taken = self.taken(HOSTS);
        let Some(victim) = self
            .next_victim(place, home, &taken)
            .filter(|v| !taken.contains(v))
        else {
            return;
        };
        let half: Vec<Unit> = fronts[big].iter().step_by(2).copied().collect();
        if self.worth(&half) < 1.2 * self.demand(victim)
            || !self.due("split", turn.now, 45 * turn.hz)
        {
            return;
        }
        for u in &half {
            self.war.hosts[big].front.remove(&u.id());
            self.war.sent.remove(&u.id());
        }
        self.launch(turn, slot, Some(victim), &half);
    }
}
