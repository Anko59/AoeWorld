//! Orders to soldiers: routes, targets, marching, searching and bridges.
use super::super::{Ai, Ask, Turn, gap, near, toward};
use super::{CHUNK, Host, search_spots};
use aoe_sdk::{
    BuildingKind as B, EntityId, Formation, Order, TileCoord, Unit, UnitKind, UnitTask, Visibility,
    distance_squared,
};
use std::collections::{BTreeMap, BTreeSet};

impl Ai {
    /// The tile `steps` along the known walk from `from` to `to`.
    pub(in crate::levels::storm_and_tide) fn waypoint(
        &self,
        turn: &Turn<'_>,
        from: TileCoord,
        to: TileCoord,
        steps: i32,
    ) -> Option<TileCoord> {
        let world = turn.world;
        if !world.land_known(from) || !world.land_reachable(from, to) {
            return None;
        }
        let route = world.land_route(from, to)?;
        route
            .iter()
            .find(|t| !near(**t, from, steps))
            .copied()
            .or(Some(to))
    }

    /// `to` itself, or as near to the goal as the known ground allows.
    pub(in crate::levels::storm_and_tide) fn reach(
        &self,
        turn: &Turn<'_>,
        from: TileCoord,
        to: TileCoord,
        goal: TileCoord,
    ) -> TileCoord {
        let world = turn.world;
        if world.land_known(from)
            && !world.land_reachable(from, to)
            && let Some(edge) = world.land_frontier(from, goal)
        {
            return edge;
        }
        to
    }

    /// Group orders to attack one target.
    pub(super) fn strike(
        &mut self,
        turn: &mut Turn<'_>,
        units: Vec<EntityId>,
        target: EntityId,
        raze: bool,
    ) {
        for part in units.chunks(CHUNK) {
            let order = Order::AttackSelection {
                units: part.to_vec(),
                target,
            };
            let ask = if raze {
                Ask::Raze(target)
            } else {
                Ask::Foe(target)
            };
            self.send(turn, order, ask);
        }
    }

    /// Gives every soldier the best unit to strike at. Swords go for spears, bows and siege, our
    /// spears for riders, bows for whoever is dear; nobody crowds one victim. Returns who has a
    /// target.
    pub(in crate::levels::storm_and_tide) fn fight(
        &mut self,
        turn: &mut Turn<'_>,
        group: &[Unit],
        enemies: &[Unit],
        reach: i32,
    ) -> BTreeSet<EntityId> {
        let mut engaged = BTreeSet::new();
        // For each enemy: worth to a sword, to a spear, to a bow.
        let mut targets: Vec<(Unit, [f64; 3])> = Vec::new();
        for e in enemies {
            if targets.len() >= 70 {
                break;
            }
            if self.bad_target(e.id()) {
                continue;
            }
            let p = self.profile(e.kind());
            let hurt = -2.0 * f64::from(1.0 - e.health());
            let worth = if !e.is_military() {
                if e.kind() == UnitKind::Villager {
                    [-2.5, -2.5, -2.0]
                } else {
                    [4.0; 3]
                }
            } else if p.siege {
                [-6.0, -4.0, -1.0]
            } else if p.rider {
                [-3.0, -9.0, -6.0]
            } else if p.ranged {
                [-5.0, -4.0, -4.0]
            } else if p.line == UnitKind::Spearman {
                [-7.0, -4.0, -5.0]
            } else {
                [-5.0, -4.0, -6.0]
            };
            targets.push((*e, worth.map(|w| w + hurt)));
        }
        if targets.is_empty() {
            return engaged;
        }
        let mut volleys: BTreeMap<EntityId, Vec<EntityId>> = BTreeMap::new();
        let mut load: BTreeMap<EntityId, u32> = BTreeMap::new();
        for u in group {
            let p = self.profile(u.kind());
            if p.siege {
                continue;
            }
            // He steps back between two arrows and gets his next target when he turns.
            if self.bows.evading.contains_key(&u.id()) {
                engaged.insert(u.id());
                continue;
            }
            let arm = if p.ranged {
                2
            } else {
                usize::from(p.line == UnitKind::Spearman)
            };
            let best = targets
                .iter()
                .filter(|(e, _)| near(e.tile(), u.tile(), reach))
                .map(|(e, worth)| {
                    let mut s = gap(e.tile(), u.tile()) + worth[arm];
                    if u.state.attack_target == Some(e.id()) {
                        s -= 2.5;
                    }
                    let crowd = load.get(&e.id()).copied().unwrap_or(0);
                    let full = if p.ranged {
                        crowd * 4 > u32::from(e.state.hp)
                    } else {
                        crowd >= 4
                    };
                    if full {
                        s += 4.5;
                    }
                    (s, e.id())
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let Some((_, best)) = best else { continue };
            engaged.insert(u.id());
            *load.entry(best).or_insert(0) += 1;
            if u.state.attack_target != Some(best) {
                self.war.sent.remove(&u.id());
                volleys.entry(best).or_default().push(u.id());
            }
        }
        // The largest volleys first: all hosts share the orders of one decision.
        let mut volleys: Vec<_> = volleys.into_iter().collect();
        volleys.sort_by_key(|(id, units)| (std::cmp::Reverse(units.len()), *id));
        for (target, units) in volleys.into_iter().take(12) {
            self.strike(turn, units, target, false);
        }
        engaged
    }

    /// True when this soldier has no equal order from the last `wait` ticks.
    pub(super) fn fresh(&mut self, u: &Unit, to: TileCoord, now: u64, wait: u64) -> bool {
        if let Some((goal, at)) = self.war.sent.get(&u.id())
            && *goal == to
            && now < at + wait
        {
            return false;
        }
        self.war.sent.insert(u.id(), (to, now));
        true
    }

    /// Group orders for everyone who is not there and not on the way. A formation gathers around
    /// its middle and walks as slowly as its slowest: only neighbours of one pace share one.
    pub(in crate::levels::storm_and_tide) fn march(
        &mut self,
        turn: &mut Turn<'_>,
        units: &[Unit],
        to: TileCoord,
        slack: i32,
        fight: bool,
    ) {
        let mut parties: BTreeMap<(bool, i32, i32), Vec<EntityId>> = BTreeMap::new();
        for u in units {
            if near(u.tile(), to, slack) || self.bows.evading.contains_key(&u.id()) {
                continue;
            }
            let wait = if u.idle() { 3 } else { 12 };
            let same = self
                .war
                .sent
                .get(&u.id())
                .is_some_and(|(goal, at)| near(*goal, to, 5) && turn.now < at + wait * turn.hz);
            if !same {
                let siege = self.profile(u.kind()).siege;
                let cell = (siege, u.tile().x.div_euclid(24), u.tile().y.div_euclid(24));
                parties.entry(cell).or_default().push(u.id());
            }
        }
        // Those without an order this time get theirs with the next decision.
        for units in parties.into_values().take(8) {
            for part in units.chunks(60) {
                // Beyond the limit of one decision an order would be lost and yet remembered.
                if turn.sent >= 46 {
                    return;
                }
                for id in part {
                    self.war.sent.insert(*id, (to, turn.now));
                }
                let order = Order::FormationMove {
                    units: part.to_vec(),
                    formation: Formation::Box,
                    to,
                    queued: false,
                    attack_move: fight,
                };
                self.send(turn, order, Ask::Goal(to));
            }
        }
    }

    /// No enemy known: the whole host visits one likely start after another. Where the road
    /// ends at water it builds a bridge.
    pub(super) fn search(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        host: &mut Host,
        units: &[Unit],
        center: TileCoord,
        gathering: bool,
    ) {
        if gathering || units.is_empty() {
            return;
        }
        let world = turn.world;
        let spots = search_spots(world.map_size(), home);
        // On the first round only places nobody has seen: a town in seen country is known.
        for _ in 0..spots.len() {
            if host.spot >= spots.len()
                || world.visibility(spots[host.spot]) == Visibility::Unexplored
            {
                break;
            }
            host.spot += 1;
        }
        let mut goal = spots[host.spot % spots.len()];
        if let Some((trail, at)) = self.war.trail {
            if near(trail, center, 12) || turn.now > at + 240 * turn.hz {
                self.war.trail = None;
            } else {
                goal = trail;
            }
        }
        // The goal is done with when seen from close by, or when the army stops getting nearer.
        let distance = gap(center, goal) as i64;
        if distance + 4 < host.best || host.since == 0 {
            host.best = distance;
            host.since = turn.now;
        }
        if distance < 14 || turn.now > host.since + 100 * turn.hz {
            host.spot += 1;
            self.war.trail = None;
            host.best = i64::MAX;
            host.since = 0;
            return;
        }
        let mut to = self.standable(world, goal);
        if world.land_known(center) && !world.land_reachable(center, to) {
            self.bridge(turn, center, goal);
            if let Some(edge) = world.land_frontier(center, goal) {
                to = self.standable(world, edge);
            }
        } else if gap(center, goal) > 40.0 {
            to = self.standable(world, toward(center, goal, 30));
        }
        self.march(turn, units, to, 3, true);
    }

    /// Lay a bridge from the bank near `at` toward the goal, and finish the one begun.
    pub(in crate::levels::storm_and_tide) fn bridge(
        &mut self,
        turn: &mut Turn<'_>,
        at: TileCoord,
        goal: TileCoord,
    ) {
        if !self.due("bridge", turn.now, 14 * turn.hz) {
            return;
        }
        let world = turn.world;
        let mut hands: Vec<Unit> = world.my_units(Some(UnitKind::Villager));
        hands.retain(|v| !matches!(v.state.task, UnitTask::Building | UnitTask::Seeding));
        let open = world
            .my_buildings(Some(B::Bridge))
            .into_iter()
            .find(|b| !b.complete());
        if let Some(span) = open
            && self.due("span", turn.now, 90 * turn.hz)
        {
            hands.sort_by_key(|v| (distance_squared(v.tile(), span.center()), v.id()));
            let builders: Vec<EntityId> = hands.iter().take(6).map(Unit::id).collect();
            if !builders.is_empty() {
                let order = Order::Construct {
                    builders,
                    building: span.id(),
                };
                self.send(turn, order, Ask::Other);
            }
            return;
        }
        let bank = world.land_frontier(at, goal).unwrap_or(at);
        // One bank and one goal always give the same span: after a refusal the other direction
        // and the other bank have their turn.
        let mut spans = Vec::new();
        for start in [bank, at] {
            let aims = [
                goal,
                TileCoord::new(goal.x, start.y),
                TileCoord::new(start.x, goal.y),
            ];
            spans.extend(
                aims.into_iter()
                    .filter_map(|aim| world.find_bridge_site(start, aim)),
            );
        }
        let Some((from, to)) = spans
            .into_iter()
            .find(|(from, _)| !self.bad_sites.iter().any(|(t, _)| t == from))
        else {
            return;
        };
        hands.retain(|v| !world.land_known(v.tile()) || world.land_reachable(v.tile(), from));
        hands.sort_by_key(|v| (distance_squared(v.tile(), from), v.id()));
        let builders: Vec<EntityId> = hands.iter().take(5).map(Unit::id).collect();
        if !builders.is_empty() {
            self.send(
                turn,
                Order::BuildBridge { builders, from, to },
                Ask::Site(B::Bridge, from),
            );
        }
    }
}
