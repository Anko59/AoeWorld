//! Eyes: the soldiers who look for enemies one by one, the rider and the view window.
use super::super::{Ai, Ask, Turn, gap, near};
use super::{HOSTS, harmless};
use aoe_sdk::{EntityId, Order, TileCoord, Unit, Visibility, distance_squared};

impl Ai {
    /// While no enemy building is known, up to twelve soldiers go to unseen corners, each alone.
    /// Two always do once the army is big: the next victim must be known before this one falls.
    /// Returns what the view should show.
    pub(super) fn seek(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        soldiers: &[Unit],
        enemies: &[Unit],
    ) -> Option<TileCoord> {
        let blind = !self
            .known
            .iter()
            .any(|(id, k)| !harmless(k.kind) && !self.bad_target(*id));
        let big = (0..HOSTS)
            .max_by_key(|i| self.war.hosts[*i].front.len())
            .unwrap_or(0);
        let front = self.war.hosts[big].front.len();
        self.war
            .seekers
            .retain(|id, _| soldiers.iter().any(|u| u.id() == *id));
        let wanted = if blind && front >= 24 {
            (front / 10).clamp(6, 12)
        } else if blind && soldiers.len() >= 16 && turn.world.seconds() > 1500 {
            // Nobody found yet: a few go and look, the rest stays together at home.
            3
        } else if front >= 40 {
            2
        } else {
            0
        };
        while self.war.seekers.len() > wanted {
            // Back to the army, which needs everybody now.
            let Some((id, _)) = self.war.seekers.pop_last() else {
                break;
            };
            if front > 0 {
                self.war.hosts[big].front.insert(id);
            }
        }
        if wanted == 0 {
            self.war.trail = None;
            return None;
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
        if self.war.seekers.len() < wanted {
            // Riders are the fastest eyes.
            let mut eyes: Vec<(bool, EntityId, TileCoord)> = Vec::new();
            for u in soldiers {
                let p = self.profile(u.kind());
                if !p.siege
                    && !self.war.seekers.contains_key(&u.id())
                    && (front == 0 || self.war.hosts[big].front.contains(&u.id()))
                {
                    eyes.push((!p.rider, u.id(), u.tile()));
                }
            }
            eyes.sort_by_key(|(slow, id, _)| (*slow, *id));
            for (_, id, tile) in eyes.into_iter().take(wanted - self.war.seekers.len()) {
                self.war.hosts[big].front.remove(&id);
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
                && let Some(to) = self.unseen(turn, u.tile())
            {
                self.war.seekers.insert(id, (to, turn.now + 90 * turn.hz));
                self.send(turn, Order::Move { unit: id, to }, Ask::Goal(to));
            }
        }
        // Somebody stood at each of these banks by now, so the far side is explored.
        if blind && self.war.shores.len() > 4 {
            let (edge, tile) = self.war.shores[0];
            if self.timers.get("bridge").is_none_or(|t| *t <= turn.now) {
                self.war.shores.remove(0);
                self.bridge(turn, edge, tile);
            }
        }
        // Three of four glances go to the seekers while nobody is known, else one of six.
        let glance = turn.world.seconds() as usize / 3;
        let show = if blind {
            glance % 4 != 3
        } else {
            glance % 6 == 1
        };
        if show && !seen.is_empty() {
            Some(seen[glance / 2 % seen.len()])
        } else {
            None
        }
    }

    /// A reachable place to look at next; it is marked as looked at.
    fn unseen(&mut self, turn: &Turn<'_>, from: TileCoord) -> Option<TileCoord> {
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
                self.war.swept.insert(tile, turn.now + 1500 * turn.hz);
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
        if world.seconds() < 120 && scout.state.can_auto_scout {
            if !scout.state.auto_scout && self.due("autoscout", turn.now, 3 * turn.hz) {
                let order = Order::AutoScout {
                    unit: scout.id(),
                    enabled: true,
                };
                self.send(turn, order, Ask::Other);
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
        // Those who cannot scout by themselves ride one ring round home for the sheep.
        if world.seconds() < 150 {
            let leg = world.seconds() as f64 / 14.0;
            let ring = TileCoord::new(
                home.x + (leg.cos() * 17.0) as i32,
                home.y + (leg.sin() * 17.0) as i32,
            );
            let to = self.standable(world, ring);
            if !world.land_known(at) || world.land_reachable(at, to) {
                self.war.scout_goal = Some((to, turn.now + 12 * turn.hz));
                self.send(
                    turn,
                    Order::Move {
                        unit: scout.id(),
                        to,
                    },
                    Ask::Goal(to),
                );
                return;
            }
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

    /// The view window covers 128 tiles: the hosts and the band in turn, home often, the other
    /// bases now and then, the rider when nothing else is on.
    pub(super) fn look(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        seeker: Option<TileCoord>,
        wild: Option<TileCoord>,
        spy: Option<TileCoord>,
        hit: bool,
    ) {
        if !self.due("look", turn.now, 2 * turn.hz) {
            return;
        }
        self.war.looking += 1;
        let slot = self.war.looking;
        let mut fields: Vec<TileCoord> = self.war.hosts.iter().filter_map(|h| h.place).collect();
        fields.extend(wild);
        let far = &self.war.bases[1..];
        let hit = hit || (self.home_hit > 0 && turn.now < self.home_hit + 12 * turn.hz);
        #[allow(clippy::if_same_then_else)] // home for two reasons, in order
        let tile = if slot.is_multiple_of(5) || (hit && slot.is_multiple_of(2)) {
            home
        } else if slot % 5 == 2 && !far.is_empty() {
            far[slot / 5 % far.len()]
        } else if let Some(at) = seeker {
            at
        } else if !fields.is_empty() {
            fields[slot % fields.len()]
        } else if hit || turn.world.seconds() <= 100 {
            home
        } else {
            spy.unwrap_or(home)
        };
        turn.orders.focus_view(Some(tile));
    }
}
