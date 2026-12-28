//! Orders to the soldiers: whom to strike and where to walk.
use super::super::{Ai, Ask, Turn, gap, near};
use super::CHUNK;
use aoe_sdk::{EntityId, Formation, Order, TileCoord, Unit, UnitKind};
use std::collections::{BTreeMap, BTreeSet};

impl Ai {
    /// `to` itself, or as near to the goal as the known ground allows.
    pub(super) fn reach(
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
        mut units: Vec<EntityId>,
        target: EntityId,
        raze: bool,
    ) {
        units.retain(|u| !self.bows.evading.contains_key(u));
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

    /// Gives every soldier the best unit to strike at. Spears go for riders, swords for bows,
    /// siege and spears, bows for whoever comes at the swords; nobody crowds one victim. Returns
    /// who has a target.
    pub(super) fn fight(
        &mut self,
        turn: &mut Turn<'_>,
        group: &[Unit],
        enemies: &[Unit],
        reach: i32,
    ) -> BTreeSet<EntityId> {
        struct Mark {
            id: EntityId,
            tile: TileCoord,
            sword: f64,
            spear: f64,
            bow: f64,
            hp: u32,
            /// Under the arrows of his fort.
            under: bool,
            load: u32,
        }
        let mut engaged = BTreeSet::new();
        let mut marks: Vec<Mark> = Vec::new();
        for e in enemies {
            if marks.len() >= 80 {
                break;
            }
            if self.bad_target(e.id()) {
                continue;
            }
            let p = self.enemy_profile(e.kind());
            let hurt = -2.0 * f64::from(1.0 - e.health());
            let (sword, spear) = if !e.is_military() {
                if e.kind() == UnitKind::Villager {
                    (-3.0, -3.0)
                } else {
                    (4.0, 4.0)
                }
            } else if p.rider {
                (-3.0, -9.0)
            } else if p.siege || p.ranged {
                (-5.0, -4.0)
            } else if p.line == UnitKind::Spearman {
                (-7.0, -4.0)
            } else {
                (-5.0, -4.0)
            };
            // Arrows for the spears and swords that come at us, not for a ram.
            let bow = if !e.is_military() {
                sword + 1.0
            } else if p.siege {
                6.0
            } else if p.line == UnitKind::Spearman {
                -6.0
            } else {
                -5.0
            };
            marks.push(Mark {
                id: e.id(),
                tile: e.tile(),
                sword: sword + hurt,
                spear: spear + hurt,
                bow: bow + hurt,
                hp: u32::from(e.state.hp),
                under: self.covered(e.tile()),
                load: 0,
            });
        }
        if marks.is_empty() {
            return engaged;
        }
        let mut volleys: BTreeMap<EntityId, Vec<EntityId>> = BTreeMap::new();
        for u in group {
            // Whoever steps back between two shots gets his target from his own clock.
            if self.bows.evading.contains_key(&u.id()) {
                engaged.insert(u.id());
                continue;
            }
            let p = self.profile(u.kind());
            if p.siege {
                continue;
            }
            let spears = p.line == UnitKind::Spearman;
            let at = u.tile();
            let mut best: Option<(f64, usize)> = None;
            for (i, m) in marks.iter().enumerate() {
                // No bow follows anybody under the arrows of a fort.
                let far = if p.ranged && m.under {
                    reach.min(6)
                } else {
                    reach
                };
                if !near(m.tile, at, far) {
                    continue;
                }
                let away = gap(m.tile, at);
                let mut s = away
                    + if p.ranged {
                        m.bow
                    } else if spears {
                        m.spear
                    } else {
                        m.sword
                    };
                if u.state.attack_target == Some(m.id) {
                    // A new target means a new draw.
                    s -= if p.ranged && away < 7.0 { 9.0 } else { 2.5 };
                }
                let full = if p.ranged {
                    m.load * 4 > m.hp
                } else {
                    m.load >= 4
                };
                if full {
                    s += 4.5;
                }
                if best.is_none_or(|(b, j)| s < b || s == b && m.id < marks[j].id) {
                    best = Some((s, i));
                }
            }
            let Some((_, i)) = best else { continue };
            engaged.insert(u.id());
            marks[i].load += 1;
            let id = marks[i].id;
            if u.state.attack_target != Some(id) {
                self.war.sent.remove(&u.id());
                volleys.entry(id).or_default().push(u.id());
            }
        }
        for (target, units) in volleys.into_iter().take(14) {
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
    pub(super) fn march(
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
}
