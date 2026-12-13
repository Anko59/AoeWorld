//! Bounded typed offices inside an army. Each squad owns one ordinary shared
//! route; all squads consume the General's single bounded threat census.
use super::*;

#[cfg(test)]
#[path = "tests/march_churn.rs"]
mod march_churn_tests;

pub(super) const SQUAD_LIMIT: usize = 10;
const CAPACITY: [usize; 4] = [20, 15, 10, 5];

#[derive(Debug)]
pub(crate) struct Squad {
    pub arm: usize,
    pub members: Vec<EntityId>,
    /// Retained objective and the projected final ordinary formation goal.
    pub march: Option<(WorldPosition, WorldPosition)>,
    pub final_leg: bool,
}

pub(super) fn arm(kind: UnitKind) -> Option<usize> {
    role(kind).map(|role| if role == 4 { 2 } else { role })
}

impl Army {
    /// Include prepaid soldiers before admitting another body. Reservations
    /// fill existing offices first, then consume one of the ten free offices.
    pub(crate) fn room_for(&self, kind: UnitKind) -> bool {
        let mut offices: Vec<_> = self
            .squads
            .iter()
            .map(|s| (s.arm, s.members.len()))
            .collect();
        for kind in self.pending.values().copied().chain([kind]) {
            let Some(arm) = arm(kind) else { return false };
            if let Some((_, size)) = offices
                .iter_mut()
                .find(|(a, size)| *a == arm && *size < CAPACITY[arm])
            {
                *size += 1;
            } else if offices.len() < SQUAD_LIMIT {
                offices.push((arm, 1));
            } else {
                return false;
            }
        }
        true
    }

    pub(super) fn assign_squad(
        &mut self,
        id: EntityId,
        kind: UnitKind,
    ) -> Option<(Option<EntityId>, EntityId)> {
        let arm = arm(kind)?;
        if let Some(squad) = self
            .squads
            .iter_mut()
            .find(|s| s.arm == arm && s.members.len() < CAPACITY[arm])
        {
            let old = squad.members.first().copied();
            if let Err(at) = squad.members.binary_search(&id) {
                squad.members.insert(at, id);
            }
            let new = *squad.members.first()?;
            (old != Some(new)).then_some((old, new))
        } else {
            debug_assert!(self.squads.len() < SQUAD_LIMIT);
            self.squads.push(Squad {
                arm,
                members: vec![id],
                march: None,
                final_leg: false,
            });
            Some((None, id))
        }
    }

    pub(super) fn remove_from_squads(&mut self, id: EntityId) -> Option<EntityId> {
        let mut promoted = None;
        for squad in &mut self.squads {
            let leader = squad.members.first() == Some(&id);
            squad.members.retain(|&member| member != id);
            if leader {
                promoted = squad.members.first().copied();
            }
        }
        self.squads.retain(|squad| !squad.members.is_empty());
        promoted
    }
}

/// How far behind the rearmost soldier the commander may fall before he catches up.
const LAG: i64 = 12 * 1024;
/// A soldier this close to the objective needs no new click.
const ARRIVED: i64 = 12 * 1024;

impl GameWorld {
    /// The army marches as one ordinary formation, exactly as a plain
    /// attack-move would: one group, one pace, one arrival. The commander
    /// walks apart on a plain move that keeps him at or behind its centre, so he
    /// neither leads nor charges (#1934).
    pub(super) fn march_squads(
        &mut self,
        g: EntityId,
        army: &[GameUnit],
        to: WorldPosition,
        retreat: bool,
        changed: &mut Vec<EntityId>,
        work: &mut GeneralWork,
    ) {
        let Some(general) = self.unit(g) else { return };
        let player = general.player;
        let a = &self.economy.generals.armies[&g];
        let attack_move = a.owner_march.unwrap_or(true) && !retreat;
        let same = a
            .commander_march
            .is_some_and(|(objective, _)| objective == to);
        let heading = a.layout.map(|(_, h)| h).unwrap_or(WorldPosition::new(
            to.x - general.position.x,
            to.y - general.position.y,
        ));
        let goal = self.config.snap_ground_position(to);
        let troops: Vec<GameUnit> = army.iter().copied().filter(|u| u.id != g).collect();
        let busy = |w: &Self, u: &GameUnit| {
            u.moving
                || u.planning
                || u.attack_target.is_some()
                || w.combat.resuming.contains_key(&u.id)
                || w.formation(u.id).is_some()
        };
        let mut pending: Vec<EntityId> = troops
            .iter()
            .filter(|u| !same || (!busy(self, u) && distance(u.position, goal) > ARRIVED * ARRIVED))
            .map(|u| u.id)
            .collect();
        if retreat {
            // The whole army, commander included, falls back together.
            for u in army {
                self.general_override_stance(
                    g,
                    u.id,
                    aoe_core::CombatStance::Defensive,
                    stances::Reason::Retreat,
                );
            }
            if !same || !busy(self, &general) {
                pending.push(g);
            }
        }
        if let Some(army) = self.economy.generals.armies.get_mut(&g) {
            army.layout = Some((to, heading));
            army.commander_march = Some((to, goal));
            army.routed = Some(to);
            for squad in &mut army.squads {
                squad.march = Some((to, goal));
                squad.final_leg = true;
            }
        }
        if !pending.is_empty() {
            work.orders += 1;
            if self
                .issue_formation_move(
                    player,
                    &pending,
                    aoe_core::Formation::Line,
                    goal,
                    false,
                    attack_move,
                )
                .is_ok()
            {
                changed.extend(&pending);
            }
        }
        if !retreat {
            self.follow_army(general, &troops, goal, heading, changed, work);
        }
    }

    /// Keep the commander at or behind the army's centre, measured
    /// along its heading. One order when he has drifted, none otherwise.
    fn follow_army(
        &mut self,
        general: GameUnit,
        troops: &[GameUnit],
        objective: WorldPosition,
        heading: WorldPosition,
        changed: &mut Vec<EntityId>,
        work: &mut GeneralWork,
    ) {
        let length = (i64::from(heading.x).pow(2) + i64::from(heading.y).pow(2))
            .isqrt()
            .max(1);
        let (hx, hy) = (i64::from(heading.x), i64::from(heading.y));
        let along = |p: WorldPosition| (i64::from(p.x) * hx + i64::from(p.y) * hy) / length;
        let follow = if troops.is_empty() {
            objective
        } else {
            let n = troops.len() as i64;
            let cx = troops.iter().map(|u| i64::from(u.position.x)).sum::<i64>() / n;
            let cy = troops.iter().map(|u| i64::from(u.position.y)).sum::<i64>() / n;
            let centre = WorldPosition::new(cx as i32, cy as i32);
            let rear = troops.iter().map(|u| along(u.position)).min().unwrap_or(0);
            let at = along(general.position);
            // Anywhere from the army's centre back to a straggler's tail is fine.
            if at <= along(centre) && at >= rear - LAG {
                return;
            }
            centre
        };
        if general.planning {
            return;
        }
        let current = self.movement_goal(general.id).unwrap_or(general.position);
        if distance(current, follow) <= (6 * 1024_i64).pow(2)
            || (!general.moving
                && !general.planning
                && distance(general.position, follow) <= (6 * 1024_i64).pow(2))
        {
            return;
        }
        let follow = self.config.snap_ground_position(follow);
        work.orders += 1;
        if self
            .issue_formation_move(
                general.player,
                &[general.id],
                aoe_core::Formation::Line,
                follow,
                false,
                false,
            )
            .is_ok()
        {
            changed.push(general.id);
        }
    }
}
