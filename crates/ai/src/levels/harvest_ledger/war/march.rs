use super::super::{Ai, Ask, Turn, gap, near, toward};
use super::*;
use aoe_sdk::{
    BuildingKind as B, EntityId, Formation, Order, TileCoord, Unit, UnitKind, UnitTask, Visibility,
    distance_squared,
};
use std::collections::{BTreeMap, BTreeSet};

impl Ai {
    /// Gives every soldier the best unit to strike at. Riders go for bows and siege and leave
    /// the spears to the Archers; nobody crowds one victim. Returns who has a target.
    pub(in crate::levels::harvest_ledger) fn fight(
        &mut self,
        turn: &mut Turn<'_>,
        group: &[Unit],
        enemies: &[Unit],
        reach: i32,
    ) -> BTreeSet<EntityId> {
        let mut engaged = BTreeSet::new();
        // For each enemy: worth to a rider, worth to a bow.
        let mut targets: Vec<(Unit, f64, f64)> = Vec::new();
        for e in enemies {
            if targets.len() >= 80 {
                break;
            }
            if self.bad_target(e.id()) {
                continue;
            }
            let p = self.profile(e.kind());
            let hurt = -2.0 * f64::from(1.0 - e.health());
            let (lance, bow) = if !e.is_military() {
                if e.kind() == UnitKind::Villager {
                    (-2.0, -2.0)
                } else {
                    (4.0, 4.0)
                }
            } else if p.siege || p.ranged {
                (-7.0, -5.0)
            } else if p.line == UnitKind::Spearman {
                (-3.0, -6.0)
            } else {
                (-5.0, -5.0)
            };
            targets.push((*e, lance + hurt, bow + hurt));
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
            let best = targets
                .iter()
                .filter(|(e, _, _)| near(e.tile(), u.tile(), reach))
                .map(|(e, lance, bow)| {
                    let mut s = gap(e.tile(), u.tile()) + if p.ranged { *bow } else { *lance };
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
        for (target, units) in volleys.into_iter().take(14) {
            self.strike(turn, units, target, false);
        }
        engaged
    }

    /// True when this soldier has no equal order from the last `wait` ticks.
    pub(in crate::levels::harvest_ledger) fn fresh(
        &mut self,
        u: &Unit,
        to: TileCoord,
        now: u64,
        wait: u64,
    ) -> bool {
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
    pub(in crate::levels::harvest_ledger) fn march(
        &mut self,
        turn: &mut Turn<'_>,
        units: &[Unit],
        to: TileCoord,
        slack: i32,
        fight: bool,
    ) {
        let mut parties: BTreeMap<(bool, i32, i32), Vec<EntityId>> = BTreeMap::new();
        for u in units {
            if near(u.tile(), to, slack) {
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
            for id in &units {
                self.war.sent.insert(*id, (to, turn.now));
            }
            for part in units.chunks(60) {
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
    pub(in crate::levels::harvest_ledger) fn search(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        host: &mut Host,
        units: &[Unit],
        center: TileCoord,
        gathering: bool,
    ) {
        if gathering || units.is_empty() || !self.due("search", turn.now, turn.hz) {
            return;
        }
        let world = turn.world;
        let spots = search_spots(world.map_size(), home);
        // On the first round only places nobody has seen: a town in seen country is known.
        while host.spot < spots.len()
            && world.visibility(spots[host.spot]) != Visibility::Unexplored
        {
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

    /// Lay a bridge from the bank near `at` toward the goal, or finish the one that was begun.
    pub(in crate::levels::harvest_ledger) fn bridge(
        &mut self,
        turn: &mut Turn<'_>,
        at: TileCoord,
        goal: TileCoord,
    ) {
        if turn.bank.wood < 25 || turn.bank.stone < 5 || !self.due("bridge", turn.now, 14 * turn.hz)
        {
            return;
        }
        let world = turn.world;
        let mut hands: Vec<Unit> = world.my_units(Some(UnitKind::Villager));
        hands.retain(|v| !matches!(v.state.task, UnitTask::Building | UnitTask::Seeding));
        let span = world
            .my_buildings(Some(B::Bridge))
            .into_iter()
            .find(|b| !b.complete());
        if let Some(span) = span {
            hands.sort_by_key(|v| (distance_squared(v.tile(), span.center()), v.id()));
            let builders: Vec<EntityId> = hands.iter().take(6).map(Unit::id).collect();
            if !builders.is_empty() {
                let order = Order::Construct {
                    builders,
                    building: span.id(),
                };
                self.send(turn, order, Ask::Other("bridge hands"));
            }
            return;
        }
        let bank = world.land_frontier(at, goal).unwrap_or(at);
        let Some((from, to)) = world
            .find_bridge_site(bank, goal)
            .or_else(|| world.find_bridge_site(at, goal))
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

/// Walking back and forth at a river is movement but it is not progress: only a new best distance
/// to the same target counts, or blows on it.
pub(super) fn stuck(
    host: &mut Host,
    turn: &Turn<'_>,
    id: EntityId,
    distance: i64,
    fighting: bool,
) -> bool {
    match host.anchor {
        Some((last, best, since)) if last == id && !fighting && distance + 3 >= best => {
            // Beside the building the rams need their time.
            let patience = if distance < 8 { 200 } else { 130 };
            if turn.now > since + patience * turn.hz {
                host.anchor = None;
                return true;
            }
        }
        _ => host.anchor = Some((id, distance, turn.now)),
    }
    false
}
