//! Looking for enemies: the seekers and the rider.
use super::super::{Ai, Ask, Turn, gap, near, trains};
use aoe_sdk::{EntityId, Order, TileCoord, Unit, Visibility, distance_squared};
use std::collections::BTreeSet;

impl Ai {
    /// While no enemy building is known soldiers go to unseen corners, each alone, and the view
    /// visits them in turn. Enemy units met far from home show where to look next.
    pub(super) fn seek(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        soldiers: &[Unit],
        enemies: &[Unit],
    ) -> Option<TileCoord> {
        let rivals: BTreeSet<u64> = self
            .known
            .iter()
            .filter(|(id, k)| trains(k.kind) && !self.bad_target(**id))
            .map(|(_, k)| k.owner)
            .collect();
        let blind = rivals.is_empty();
        // The next victim is looked for while the last ones still fall: 800 men once stood about
        // for a quarter of an hour because nobody had ever looked at the south. (The list of seats
        // names nobody we never met, so it cannot tell: a grown army always spares some eyes.)
        let ahead = !blind && rivals.len() < 3 && soldiers.len() >= 50;
        if !(blind || ahead) || turn.world.seconds() < 1200 || soldiers.len() < 12 {
            self.war.seekers.clear();
            self.war.trail = None;
            return None;
        }
        let wanted = if blind {
            (soldiers.len() / 8).clamp(2, 16)
        } else {
            (soldiers.len() / 40).clamp(1, 4)
        };
        while self.war.seekers.len() > wanted {
            self.war.seekers.pop_last();
        }
        let far = enemies
            .iter()
            .filter(|e| blind && !near(e.tile(), home, 40))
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
        if self.war.seekers.len() < wanted {
            let mut eyes: Vec<(bool, EntityId, TileCoord)> = Vec::new();
            for u in soldiers {
                let p = self.profile(u.kind());
                if !p.siege && !self.war.seekers.contains_key(&u.id()) {
                    eyes.push((!p.rider, u.id(), u.tile()));
                }
            }
            eyes.sort();
            for (_, id, tile) in eyes {
                if self.war.seekers.len() >= wanted {
                    break;
                }
                for host in &mut self.war.hosts {
                    host.front.remove(&id);
                }
                self.war.seekers.insert(id, (tile, 0));
            }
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
                && self.due_unit(id, turn.now, 6 * turn.hz)
                && let Some(to) = self.unseen(turn, u.tile())
            {
                self.war.seekers.insert(id, (to, turn.now + 90 * turn.hz));
                self.send(turn, Order::Move { unit: id, to }, Ask::Goal(to));
            }
        }
        // Somebody stood at each of these banks by now, so the far side is explored.
        if self.war.shores.len() > if blind { 1 } else { 4 } {
            let (edge, tile) = self.war.shores[0];
            if self.timers.get("bridge").is_none_or(|t| *t <= turn.now) {
                self.war.shores.remove(0);
                self.bridge(turn, edge, tile);
            }
        }
        // Three of four glances go to the seekers when nobody is known, one while hosts fight.
        let glance = turn.world.seconds() as usize / 3;
        let theirs = if blind {
            glance % 4 != 3
        } else {
            glance % 4 == 1
        };
        if theirs && !seen.is_empty() {
            Some(seen[glance / 4 % seen.len()])
        } else {
            None
        }
    }

    /// A reachable place to look at next; it is marked as looked at.
    pub(super) fn unseen(&mut self, turn: &Turn<'_>, from: TileCoord) -> Option<TileCoord> {
        let world = turn.world;
        let home = self.home.unwrap_or(from);
        let (w, h) = world.map_size();
        let step = (w.max(h) / 24).max(10);
        let mut spots = Vec::new();
        for y in (step / 2..h).step_by(step as usize) {
            for x in (step / 2..w).step_by(step as usize) {
                let tile = TileCoord::new(x, y);
                let seen = self.war.swept.get(&tile).copied().unwrap_or(0) / turn.hz;
                let fog = match world.visibility(tile) {
                    Visibility::Unexplored => 0,
                    Visibility::Explored => 600,
                    Visibility::Visible => 4000,
                };
                let close = if near(tile, home, 40) { 200 } else { 0 };
                spots.push((seen + fog + close + gap(tile, from) as u64 * 4, tile));
            }
        }
        spots.sort();
        for (_, tile) in spots.into_iter().take(6) {
            self.war.swept.insert(tile, turn.now + 120 * turn.hz);
            let spot = self.standable(world, tile);
            if !world.land_known(from) || world.land_reachable(from, spot) {
                return Some(spot);
            }
            if let Some(edge) = world.land_frontier(from, tile) {
                let edge = self.standable(world, edge);
                // Nobody can walk there: one look from the near side, a bridge, and then the
                // rest of the map before this place comes up again.
                self.war.swept.insert(tile, turn.now + 700 * turn.hz);
                self.war.shores.push((edge, tile));
                if !near(edge, from, 3) {
                    return Some(edge);
                }
            }
        }
        None
    }

    /// The rider circles the town for sheep, then goes to where enemies are likely.
    pub(super) fn scout(&mut self, turn: &mut Turn<'_>, home: TileCoord, scout: Unit) {
        let world = turn.world;
        if world.seconds() < 120 {
            if !self.war.no_auto {
                if !scout.state.auto_scout && self.due("autoscout", turn.now, 3 * turn.hz) {
                    let order = Order::AutoScout {
                        unit: scout.id(),
                        enabled: true,
                    };
                    self.send(turn, order, Ask::Other("autoscout"));
                }
            } else if (scout.idle()
                || self
                    .war
                    .scout_goal
                    .is_none_or(|(goal, _)| near(goal, scout.tile(), 4)))
                && self.due("circle", turn.now, 2 * turn.hz)
            {
                // A scout who cannot scout by himself goes round the town: the sheep are there.
                const RING: [(i32, i32); 8] = [
                    (16, 0),
                    (11, 11),
                    (0, 16),
                    (-11, 11),
                    (-16, 0),
                    (-11, -11),
                    (0, -16),
                    (11, -11),
                ];
                let d = RING[self.war.circled % 8];
                let wide = 1 + self.war.circled as i32 / 8;
                self.war.circled += 1;
                let to = TileCoord::new(home.x + d.0 * wide, home.y + d.1 * wide);
                let to = self.standable(world, to);
                self.war.scout_goal = Some((to, turn.now + 30 * turn.hz));
                self.send(
                    turn,
                    Order::Move {
                        unit: scout.id(),
                        to,
                    },
                    Ask::Goal(to),
                );
            }
            return;
        }
        let at = scout.tile();
        let arrived = self
            .war
            .scout_goal
            .is_none_or(|(goal, until)| near(goal, at, 5) || turn.now > until);
        if !(arrived || scout.idle()) || !self.due("ride", turn.now, 2 * turn.hz) {
            return;
        }
        let (w, h) = world.map_size();
        let far = TileCoord::new(w - 1 - home.x, h - 1 - home.y);
        let mut goal = None;
        if self.known.is_empty() && world.visibility(far) == Visibility::Unexplored {
            goal = world
                .land_frontier(at, far)
                .map(|edge| self.standable(world, edge))
                .filter(|edge| !near(*edge, at, 3));
        }
        if let Some(to) = goal.or_else(|| self.unseen(turn, at)) {
            self.war.scout_goal = Some((to, turn.now + 60 * turn.hz));
            self.send(
                turn,
                Order::Move {
                    unit: scout.id(),
                    to,
                },
                Ask::Goal(to),
            );
        }
    }
}
