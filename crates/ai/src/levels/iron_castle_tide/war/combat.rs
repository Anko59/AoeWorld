//! Whom each soldier strikes, and when a host is stuck.
use super::super::{Ai, Ask, Turn, gap, near};
use super::{CHUNK, Host};
use aoe_sdk::{EntityId, Order, Unit, UnitKind};
use std::collections::{BTreeMap, BTreeSet};

impl Ai {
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

    /// Gives every soldier the best unit to strike at. Spears go for riders, swords for bows,
    /// siege and spears; nobody crowds one victim. Returns who has a target.
    pub(super) fn fight(
        &mut self,
        turn: &mut Turn<'_>,
        group: &[Unit],
        enemies: &[Unit],
        reach: i32,
    ) -> BTreeSet<EntityId> {
        let mut engaged = BTreeSet::new();
        // For each enemy: worth to a sword, worth to a spear.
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
            #[allow(clippy::if_same_then_else)]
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
            targets.push((*e, sword + hurt, spear + hurt));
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
            let spears = p.line == UnitKind::Spearman;
            let best = targets
                .iter()
                .filter(|(e, _, _)| near(e.tile(), u.tile(), reach))
                .map(|(e, sword, spear)| {
                    let mut s = gap(e.tile(), u.tile()) + if spears { *spear } else { *sword };
                    if u.state.attack_target == Some(e.id()) {
                        s -= 2.5;
                    }
                    if load.get(&e.id()).copied().unwrap_or(0) >= 4 {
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
            // Beside the building the swords need their time.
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
