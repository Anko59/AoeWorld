//! Group orders: attacking targets and marching in formation.
use super::super::{Ai, Ask, Known, Turn, gap, near};
use super::{ARROWS, CHUNK, Pace};
use aoe_sdk::{EntityId, Formation, Order, TileCoord, Unit, UnitKind, UnitTask};
use std::collections::{BTreeMap, BTreeSet};

impl Ai {
    /// `to` itself, or as near as the known ground allows.
    pub(super) fn reach(&self, turn: &Turn<'_>, from: TileCoord, to: TileCoord) -> TileCoord {
        let world = turn.world;
        let to = self.standable(world, to);
        if world.land_known(from)
            && !world.land_reachable(from, to)
            && let Some(edge) = world.land_frontier(from, to)
            && let Some(stop) = self.standable_from(world, edge, Some(from))
        {
            return stop;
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

    /// Gives every soldier the best unit to strike at. Returns who has one.
    pub(super) fn fight(
        &mut self,
        turn: &mut Turn<'_>,
        group: &[Unit],
        enemies: &[Unit],
        avoid: &[Known],
        reach: i32,
    ) -> BTreeSet<EntityId> {
        let mut engaged = BTreeSet::new();
        let targets: Vec<(Unit, f64)> = enemies
            .iter()
            .filter(|e| {
                !self.bad_target(e.id())
                    && !avoid.iter().any(|k| near(k.center(), e.tile(), ARROWS - 1))
            })
            .copied()
            .collect::<Vec<Unit>>()
            .into_iter()
            .map(|e| {
                let p = self.profile(e.kind());
                // Archers and siege die to a charge; spears are left for last.
                let mut s = -2.0 * f64::from(1.0 - e.health());
                s += if !e.is_military() {
                    if e.kind() == UnitKind::Villager {
                        -1.5
                    } else {
                        5.0
                    }
                } else if p.siege || p.range > 0 {
                    -6.0
                } else if p.line == UnitKind::Spearman {
                    -3.0
                } else {
                    -4.0
                };
                (e, s)
            })
            .collect();
        if targets.is_empty() {
            return engaged;
        }
        let mut volleys: BTreeMap<EntityId, Vec<EntityId>> = BTreeMap::new();
        let mut load: BTreeMap<EntityId, u32> = BTreeMap::new();
        for u in group {
            let profile = self.profile(u.kind());
            if profile.siege {
                continue;
            }
            let crowd = if profile.range > 0 { 12 } else { 4 };
            let best = targets
                .iter()
                .filter(|(e, _)| near(e.tile(), u.tile(), reach))
                .map(|(e, base)| {
                    let mut s = base + gap(e.tile(), u.tile());
                    if u.state.attack_target == Some(e.id()) {
                        s -= 2.5;
                    }
                    // Only so many find room around one victim.
                    if load.get(&e.id()).copied().unwrap_or(0) >= crowd {
                        s += 5.0;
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
        for (target, units) in volleys {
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
    /// its middle and walks as slowly as its slowest, so only neighbours of one pace share one.
    pub(super) fn march(
        &mut self,
        turn: &mut Turn<'_>,
        units: &[Unit],
        to: TileCoord,
        slack: i32,
        pace: Pace,
    ) {
        if units.is_empty()
            || self.bad_goals.contains_key(&to)
            || turn.world.passable(to) == Some(false)
        {
            return;
        }
        let mut parties: BTreeMap<(bool, i32, i32), Vec<EntityId>> = BTreeMap::new();
        for u in units {
            let fighting = u.state.task == UnitTask::Attacking && pace == Pace::Advance;
            if near(u.tile(), to, slack) || fighting {
                continue;
            }
            let wait = if u.idle() { 3 } else { 12 };
            let same = self
                .war
                .sent
                .get(&u.id())
                .is_some_and(|(goal, at)| near(*goal, to, 5) && turn.now < at + wait * turn.hz);
            if !same {
                self.war.sent.insert(u.id(), (to, turn.now));
                let slow = self.profile(u.kind()).siege;
                let cell = (slow, u.tile().x.div_euclid(24), u.tile().y.div_euclid(24));
                parties.entry(cell).or_default().push(u.id());
            }
        }
        for units in parties.into_values() {
            let order = Order::FormationMove {
                units,
                formation: Formation::Line,
                to,
                queued: false,
                attack_move: pace != Pace::Flee,
            };
            self.send(turn, order, Ask::Goal(to));
        }
    }
}
