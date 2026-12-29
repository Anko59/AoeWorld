//! One decision of the band in the enemy's fields.
use super::super::volley::arrows;
use super::super::war::{fort, mean};
use super::super::{Ai, Known, Turn, around, gap, near, toward};
use aoe_sdk::{
    BuildingKind as B, EntityId, ResourceKind, TileCoord, Unit, World, distance_squared,
};
use std::collections::BTreeMap;

impl Ai {
    /// Where the den's people work: his camps, mines and Mills, and the woods and gold round his
    /// town, as far as no arrow covers them.
    fn chart(&mut self, turn: &Turn<'_>, owner: u64, den: TileCoord) {
        if !self.due("chart", turn.now, 15 * turn.hz) {
            return;
        }
        let mut spots: Vec<(i64, TileCoord)> = Vec::new();
        for k in self
            .known
            .values()
            .filter(|k| k.owner == owner && near(k.center(), den, 60))
        {
            let rank = match k.kind {
                B::LumberCamp => 0,
                B::MiningCamp => 10,
                B::Mill => 20,
                B::Farm => 45,
                _ => continue,
            };
            spots.push((rank, k.center()));
        }
        for kind in [ResourceKind::Wood, ResourceKind::Gold] {
            let mut cells: BTreeMap<(i32, i32), (usize, TileCoord)> = BTreeMap::new();
            for n in turn.world.resources_in(Some(kind), around(den, 34)) {
                let cell = (n.tile.x.div_euclid(9), n.tile.y.div_euclid(9));
                let entry = cells.entry(cell).or_insert((0, n.tile));
                entry.0 += 1;
                if distance_squared(n.tile, den) < distance_squared(entry.1, den) {
                    entry.1 = n.tile;
                }
            }
            for (size, tile) in cells.into_values() {
                if size >= if kind == ResourceKind::Gold { 1 } else { 6 } {
                    spots.push((30 + gap(tile, den) as i64, tile));
                }
            }
        }
        spots.sort_unstable();
        let old = std::mem::take(&mut self.pack.haunts);
        for (_, tile) in spots {
            // The place where one stands to shoot at it.
            let post = toward(tile, den, -4);
            if self.covered(post) || self.pack.haunts.keys().any(|h| near(*h, post, 9)) {
                continue;
            }
            let last = old
                .iter()
                .filter(|(t, _)| near(**t, post, 9))
                .map(|(_, at)| *at)
                .max();
            self.pack.haunts.insert(post, last.unwrap_or(0));
            if self.pack.haunts.len() >= 14 {
                break;
            }
        }
    }

    /// One decision of the band. Returns where it is.
    pub(in crate::levels::storm_and_tide) fn run_pack(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        band: &[Unit],
        enemies: &[Unit],
    ) -> Option<TileCoord> {
        if band.is_empty() {
            self.pack.band.clear();
            return None;
        }
        let world = turn.world;
        self.pick_den(home);
        let Some((owner, den)) = self.pack.den else {
            self.disband(turn, 20);
            return None;
        };
        // Their army is bigger.
        if self.foe_strength(Some(owner)) > 1.7 * band.len() as f64 {
            self.disband(turn, 60);
            return None;
        }
        // Too few.
        if band.len() < 5 {
            self.disband(turn, 60);
            return None;
        }
        // The body: the Archer with company who is nearest to the town, and all around him.
        let company = |u: &Unit| band.iter().filter(|o| near(o.tile(), u.tile(), 10)).count();
        let lead = band
            .iter()
            .min_by_key(|u| {
                (
                    company(u) * 5 < band.len() * 2,
                    distance_squared(u.tile(), den),
                    u.id(),
                )
            })
            .map_or(home, Unit::tile);
        let (group, late): (Vec<Unit>, Vec<Unit>) =
            band.iter().partition(|u| near(u.tile(), lead, 14));
        let center = mean(&group);

        if turn.now < self.pack.flee_until {
            let back = self.standable(world, toward(center, home, 22));
            let back = self.reach(turn, center, back, home);
            self.march(turn, band, back, 4, false);
            return Some(center);
        }
        let close: Vec<Unit> = enemies
            .iter()
            .filter(|e| near(e.tile(), center, 17))
            .copied()
            .collect();
        // Who steps back between two arrows hardly fears a man on foot with a blade.
        let mut theirs = 0.0;
        for e in close.iter().filter(|e| e.is_military()) {
            let p = self.profile(e.kind());
            let part = if p.ranged || p.rider || p.siege {
                1.0
            } else {
                0.7
            };
            theirs += p.worth * part * (0.3 + 0.7 * f64::from(e.health()));
        }
        let ours = self.worth(&group);
        // Nobody on foot runs away from a Knight: whoever turns his back dies without a shot.
        let mut hooves = 0;
        for e in close
            .iter()
            .filter(|e| e.is_military() && near(e.tile(), center, 11))
        {
            hooves += usize::from(self.profile(e.kind()).rider);
        }
        let caught = hooves * 2 > close.iter().filter(|e| e.is_military()).count();
        if theirs > 1.5 && ours < theirs * 0.95 && !caught {
            self.pack.flee_until = turn.now + 14 * turn.hz;
            if let Some((at, _)) = self.pack.haunt.take() {
                self.pack.haunts.insert(at, turn.now);
            }
            return Some(center);
        }

        // Nobody stays under the arrows.
        let forts: Vec<Known> = self
            .known
            .values()
            .filter(|k| fort(k.kind) && near(k.center(), center, 40))
            .copied()
            .collect();
        let (hot, cool): (Vec<Unit>, Vec<Unit>) = group.iter().partition(|u| {
            forts
                .iter()
                .any(|k| near(k.center(), u.tile(), arrows(k.kind) - 1))
        });
        if let Some(first) = hot.first()
            && let Some(k) = forts
                .iter()
                .min_by_key(|k| distance_squared(k.center(), first.tile()))
        {
            let side = if near(k.center(), center, 4) {
                home
            } else {
                center
            };
            let out = self.standable(world, toward(k.center(), side, arrows(k.kind) + 4));
            self.march(turn, &hot, out, 2, false);
        }
        let open: Vec<Unit> = close
            .iter()
            .filter(|e| !self.covered(e.tile()))
            .copied()
            .collect();
        let engaged = self.fight(turn, &cool, &open, 13);
        let free: Vec<Unit> = cool
            .iter()
            .filter(|u| !engaged.contains(&u.id()))
            .copied()
            .collect();
        let meet = self.standable(world, center);
        self.march(turn, &late, meet, 5, true);
        if !engaged.is_empty() {
            self.pack.since = turn.now;
            return Some(center);
        }
        // Gathering.
        if late.len() * 2 > band.len() {
            return Some(center);
        }

        // Workers seen lately and out of the arrows' reach.
        let game = self
            .pack
            .prey
            .values()
            .filter(|(_, at, _)| turn.now < *at + 60 * turn.hz)
            .map(|(tile, _, _)| *tile)
            .filter(|t| near(*t, center, 40) && !self.covered(*t))
            .min_by_key(|t| (distance_squared(*t, center), *t));
        if let Some(tile) = game {
            let to = self.standable(world, tile);
            let to = self.reach(turn, center, to, tile);
            let to = self.aside(world, center, to);
            self.march(turn, &free, to, 3, false);
            return Some(center);
        }
        let distance = gap(center, den) as i64;
        if distance > 44 {
            // On the road. No progress for two minutes: water or walls, leave it to the host.
            if distance + 4 < self.pack.best || self.pack.since == 0 {
                self.pack.best = distance;
                self.pack.since = turn.now;
            }
            if turn.now > self.pack.since + 120 * turn.hz {
                let ids: Vec<EntityId> = self
                    .known
                    .iter()
                    .filter(|(_, k)| k.owner == owner)
                    .map(|(id, _)| *id)
                    .collect();
                for id in ids {
                    self.bad_targets.insert(id, turn.now + 90 * turn.hz);
                }
                // No way.
                self.disband(turn, 120);
                return None;
            }
            let stop = self
                .waypoint(
                    turn,
                    center,
                    self.standable(world, toward(den, center, 16)),
                    26,
                )
                .unwrap_or_else(|| toward(center, den, 26));
            let to = self.standable(world, stop);
            let to = self.reach(turn, center, to, den);
            self.march(turn, &free, to, 3, true);
            return Some(center);
        }

        // From one working place to the next, the longest unvisited first.
        self.pack.since = turn.now;
        self.chart(turn, owner, den);
        if let Some((at, until)) = self.pack.haunt
            && (near(at, center, 5) || turn.now > until || self.covered(at))
        {
            self.pack.haunts.insert(at, turn.now);
            self.pack.haunt = None;
        }
        if self.pack.haunt.is_none() {
            let mut order: Vec<(u64, TileCoord)> = self
                .pack
                .haunts
                .iter()
                .map(|(at, last)| (last / (20 * turn.hz) * 40 + gap(*at, center) as u64, *at))
                .collect();
            order.sort_unstable();
            let next = order.into_iter().take(6).map(|(_, at)| at).find(|at| {
                let to = self.standable(world, *at);
                !world.land_known(center) || world.land_reachable(center, to)
            });
            self.pack.haunt = next.map(|at| (at, turn.now + 35 * turn.hz));
        }
        let to = self
            .pack
            .haunt
            .map_or_else(|| toward(den, center, 16), |(at, _)| at);
        let to = self.standable(world, to);
        let to = self.aside(world, center, to);
        // Without attack-move: on it they stop under his arrows for whoever stands there.
        self.march(turn, &free, to, 3, false);
        Some(center)
    }

    /// The way round a town: when the straight line to `to` leads under arrows, a corner beside
    /// them comes first.
    fn aside(&self, world: &World, from: TileCoord, to: TileCoord) -> TileCoord {
        let length = gap(from, to) as i32;
        let hit = (1..length)
            .step_by(2)
            .map(|s| toward(from, to, s))
            .find_map(|at| {
                self.known
                    .values()
                    .find(|k| arrows(k.kind) > 0 && near(k.center(), at, arrows(k.kind)))
            })
            .map(|k| (k.center(), arrows(k.kind)));
        let Some((fort, reach)) = hit else { return to };
        if near(fort, to, reach) || near(fort, from, reach) {
            return to;
        }
        // Walk round it on the shorter side, an eighth of a turn at a time.
        let angle = |t: TileCoord| f64::from(t.y - fort.y).atan2(f64::from(t.x - fort.x));
        let mut turn_by = angle(to) - angle(from);
        while turn_by > std::f64::consts::PI {
            turn_by -= std::f64::consts::TAU;
        }
        while turn_by < -std::f64::consts::PI {
            turn_by += std::f64::consts::TAU;
        }
        let ring = f64::from(reach + 5);
        for way in [turn_by.signum(), -turn_by.signum()] {
            let next = angle(from) + way * turn_by.abs().min(0.9);
            let at = self.standable(
                world,
                TileCoord::new(
                    fort.x + (next.cos() * ring) as i32,
                    fort.y + (next.sin() * ring) as i32,
                ),
            );
            if !self.covered(at) && (!world.land_known(from) || world.land_reachable(from, at)) {
                return at;
            }
        }
        to
    }
}
