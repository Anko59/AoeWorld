//! Everything the marching army does: stand, fall back, raze, hunt or search.
use super::super::{Ai, Known, Turn, near, toward};
use super::{ARROWS, Pace, fort, mean, trains};
use aoe_sdk::{BuildingKind, TileCoord, Unit, UnitKind, distance_squared};
use std::collections::{BTreeMap, BTreeSet};

impl Ai {
    /// Everything the marching army does. Returns where the fight is.
    pub(super) fn campaign(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        front: &[Unit],
        enemies: &[Unit],
    ) -> TileCoord {
        let world = turn.world;
        self.pick_victim(turn, mean(front), home);
        let aim = self
            .war
            .target
            .and_then(|id| self.known.get(&id))
            .map(Known::center)
            .or_else(|| self.goal(mean(front)))
            .unwrap_or(mean(front));
        let mut cells = BTreeMap::<(i32, i32), usize>::new();
        for u in front {
            *cells
                .entry((u.tile().x.div_euclid(10), u.tile().y.div_euclid(10)))
                .or_default() += 1;
        }
        let leader = front
            .iter()
            .min_by_key(|u| {
                let (x, y) = (u.tile().x.div_euclid(10), u.tile().y.div_euclid(10));
                let company: usize = (-1..=1)
                    .flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)))
                    .filter_map(|cell| cells.get(&cell))
                    .sum();
                (
                    company * 3 < front.len(),
                    distance_squared(u.tile(), aim),
                    u.id(),
                )
            })
            .map_or(home, Unit::tile);
        let (group, late): (Vec<Unit>, Vec<Unit>) =
            front.iter().partition(|u| near(u.tile(), leader, 16));
        let center = mean(&group);
        let (mut rams, mut riders) = (0, 0);
        for u in &group {
            let p = self.profile(u.kind());
            rams += usize::from(p.siege);
            riders += usize::from(p.line == UnitKind::Knight);
        }
        // Knights hack a Town Center down in half a minute; Castles are for rams or a horde.
        let strong = riders >= 14 || group.len() >= 72 || (rams >= 1 && group.len() >= 12);
        let sieger = (rams >= 2 && group.len() >= 16) || riders >= 45 || group.len() >= 95;

        // Count both sides before standing and fighting.
        let close: Vec<Unit> = enemies
            .iter()
            .filter(|e| near(e.tile(), center, 18))
            .copied()
            .collect();
        let forts: Vec<Known> = self
            .known
            .values()
            .filter(|k| fort(k.kind) && near(k.center(), center, 40))
            .copied()
            .collect();
        let armed: Vec<Unit> = close.iter().filter(|e| e.is_military()).copied().collect();
        let under = forts.iter().filter(|k| near(k.center(), center, 8)).count() as f64;
        let theirs = self.worth(&armed) + 5.0 * under;
        let ours = self.worth(&group);
        let beaten = theirs > 4.0 && ours < 0.7 * theirs;
        if beaten && group.len() * 2 < front.len() {
            let body = self.standable(world, mean(&late));
            self.march(turn, &group, body, 4, Pace::Flee);
            self.war.mood = "falling back";
            return center;
        }
        if beaten || front.len() < 5 {
            if let Some(victim) = self.war.victim.take() {
                self.war.feared.insert(victim, turn.now + 400 * turn.hz);
            }
            self.war.front.clear();
            self.war.sent.clear();
            self.war.retreat_until = turn.now + 25 * turn.hz;
            let post = self.standable(world, toward(home, center, 7));
            self.march(turn, front, post, 5, Pace::Flee);
            self.war.mood = "retreat";
            return center;
        }

        // Nobody stays under the arrows of what this army cannot take.
        let taken = |k: &Known| {
            if k.kind == BuildingKind::TownCenter {
                strong
            } else {
                sieger
            }
        };
        let avoid: Vec<Known> = forts.iter().filter(|k| !taken(k)).copied().collect();
        let mut burnt = BTreeSet::new();
        if let Some(k) = avoid
            .iter()
            .min_by_key(|k| distance_squared(k.center(), center))
        {
            let hot: Vec<Unit> = group
                .iter()
                .filter(|u| near(u.tile(), k.center(), ARROWS - 2))
                .copied()
                .collect();
            if !hot.is_empty() {
                burnt.extend(hot.iter().map(|u| u.id()));
                let out = self.standable(world, toward(k.center(), center, ARROWS + 3));
                self.march(turn, &hot, out, 2, Pace::Flee);
            }
        }
        let cool: Vec<Unit> = group
            .iter()
            .filter(|u| !burnt.contains(&u.id()))
            .copied()
            .collect();
        let engaged = self.fight(turn, &cool, &close, &avoid, 13);
        let free: Vec<Unit> = cool
            .iter()
            .filter(|u| !engaged.contains(&u.id()))
            .copied()
            .collect();
        let meet = self.standable(world, center);
        self.march(turn, &late, meet, 8, Pace::Advance);
        let next = self.choose(center, strong, sieger);
        let stretched = group.len() * 5 < front.len() * 3
            && engaged.is_empty()
            && next.is_some_and(|(_, k)| near(k.center(), center, 32));
        if stretched {
            let since = *self.war.gathering_since.get_or_insert(turn.now);
            if turn.now < since + 24 * turn.hz {
                self.war.mood = "gathering";
                return center;
            }
        } else {
            self.war.gathering_since = None;
        }

        let mut target = next;
        if let Some((id, k)) = target
            && self.stuck(turn, id, center, k)
        {
            if self.breach(turn, center, k, &free) {
                return center;
            }
            self.bad_targets.insert(id, turn.now + 180 * turn.hz);
            target = self.choose(center, strong, sieger);
        }
        self.war.target = target.map(|(id, _)| id);
        let covered = |ai: &Ai, tile: TileCoord| {
            !strong
                && ai
                    .known
                    .values()
                    .any(|k| fort(k.kind) && near(k.center(), tile, ARROWS))
        };
        // Villagers in the open are worth more than any house; a few riders are enough for them.
        let heart = target.is_some_and(|(_, k)| trains(k.kind));
        let game = self
            .war
            .prey
            .values()
            .filter(|(_, _, owner)| self.war.victim.is_none_or(|v| v == *owner))
            .map(|(tile, _, _)| *tile)
            .filter(|t| near(*t, center, 33) && !covered(self, *t))
            .min_by_key(|t| (distance_squared(*t, center), *t));
        let mut free = free;
        if let Some(tile) = game {
            let to = self.reach(turn, center, tile);
            if !heart {
                self.march(turn, &free, to, 3, Pace::Advance);
                self.war.mood = "hunting";
                return center;
            }
            if free.len() >= 18 {
                let mut party: Vec<_> = free
                    .iter()
                    .filter(|u| self.profile(u.kind()).line == UnitKind::Knight)
                    .copied()
                    .collect();
                party.sort_by_key(|u| (distance_squared(u.tile(), tile), u.id()));
                party.truncate((party.len() / 4).min(6));
                if !party.is_empty() {
                    free.retain(|u| !party.iter().any(|raider| raider.id() == u.id()));
                    self.march(turn, &party, to, 3, Pace::Advance);
                }
            }
        }
        if let Some((id, k)) = target {
            self.war.mood = if strong { "siege" } else { "razing" };
            let shown = world.building(id).is_some_and(|b| b.visible);
            if shown && near(k.center(), center, 17) {
                let mut hands = Vec::new();
                for u in &free {
                    if u.state.attack_target != Some(id)
                        && self.fresh(u, k.center(), turn.now, 5 * turn.hz)
                    {
                        hands.push(u.id());
                    }
                }
                self.strike(turn, hands, id, true);
            } else {
                let side = k.area.width().max(k.area.height()) / 2 + 3;
                let stop = self.standable(world, toward(k.center(), center, side));
                let to = self.reach(turn, center, stop);
                self.march(turn, &free, to, 3, Pace::Advance);
            }
            return center;
        }
        // Everything left stands under arrows: circle it, so that no wood line is ever safe.
        let den = self
            .known
            .values()
            .filter(|k| Some(k.owner) == self.war.victim && fort(k.kind))
            .map(Known::center)
            .min_by_key(|c| (distance_squared(*c, center), *c));
        if let Some(den) = den {
            let step = (turn.now / (35 * turn.hz)) % 8;
            let mut post = None;
            for skip in 0..8 {
                let angle = ((step + skip) % 8) as f64 * std::f64::consts::FRAC_PI_4;
                let at = TileCoord::new(
                    den.x + (angle.cos() * f64::from(ARROWS + 4)).round() as i32,
                    den.y + (angle.sin() * f64::from(ARROWS + 4)).round() as i32,
                );
                let at = self.standable(world, at);
                if !world.land_known(center) || world.land_reachable(center, at) {
                    post = Some(at);
                    break;
                }
            }
            let to = post.unwrap_or_else(|| self.reach(turn, center, den));
            self.march(turn, &free, to, 4, Pace::Advance);
            self.war.mood = "circling";
            return center;
        }
        self.war.mood = "searching";
        self.sweep(turn, &free);
        center
    }
}
