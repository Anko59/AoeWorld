//! Bounded typed offices inside an army. Each squad owns one ordinary shared
//! route; all squads consume the General's single bounded threat census.
use super::*;

#[cfg(test)]
#[path = "tests/march_churn.rs"]
mod march_churn_tests;

/// Squads that fight; the one of Engineers comes on top, so a full army still
/// takes its Engineers along.
pub(super) const SQUAD_LIMIT: usize = 10;
pub(super) const SQUADS: usize = 11;
const CAPACITY: [usize; 5] = [20, 15, 10, 5, 10];
/// The one squad that builds: Engineers fill no fighting role, so an army
/// neither buys them nor counts them in its mix.
pub(super) const ENGINEERS: usize = 4;

#[derive(Debug)]
pub(crate) struct Squad {
    pub arm: usize,
    pub members: Vec<EntityId>,
    /// Retained objective and the projected final ordinary formation goal.
    pub march: Option<(WorldPosition, WorldPosition)>,
    pub final_leg: bool,
}

impl Squad {
    fn accepts(&self, arm: usize) -> bool {
        self.arm == arm && self.members.len() < CAPACITY[arm]
    }
}

impl GameWorld {
    /// The squad arm of a unit an army takes: scouts ride with the cavalry,
    /// Engineers, who are no soldiers, walk in a squad of their own.
    pub(super) fn squad_arm(&self, player: PlayerId, kind: UnitKind) -> Option<usize> {
        if kind == UnitKind::Engineer {
            return Some(ENGINEERS);
        }
        self.unit_class(player, kind).squad()
    }

    /// Include prepaid soldiers before admitting another body. Reservations
    /// fill existing offices first, then consume one of the ten free offices.
    pub(crate) fn army_has_room(&self, army: &Army, player: PlayerId, kind: UnitKind) -> bool {
        if kind == UnitKind::Engineer {
            return army
                .squads
                .iter()
                .find(|s| s.arm == ENGINEERS)
                .is_none_or(|s| s.accepts(ENGINEERS));
        }
        self.army_has_class_room(army, player, self.unit_class(player, kind))
    }

    pub(super) fn army_has_class_room(
        &self,
        army: &Army,
        player: PlayerId,
        class: aoe_core::UnitClass,
    ) -> bool {
        let mut offices: Vec<_> = army
            .squads
            .iter()
            .filter(|s| s.arm != ENGINEERS)
            .map(|s| (s.arm, s.members.len()))
            .collect();
        let pending = army
            .pending
            .values()
            .map(|&kind| self.unit_class(player, kind));
        for candidate in pending.chain([class]) {
            let Some(arm) = candidate.squad() else {
                return false;
            };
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
}

impl Army {
    pub(super) fn assign_squad(
        &mut self,
        id: EntityId,
        arm: usize,
    ) -> Option<(Option<EntityId>, EntityId)> {
        if let Some(squad) = self.squads.iter_mut().find(|s| s.accepts(arm)) {
            let old = squad.members.first().copied();
            if let Err(at) = squad.members.binary_search(&id) {
                squad.members.insert(at, id);
                squad.march = None;
                squad.final_leg = false;
            }
            let new = *squad.members.first()?;
            (old != Some(new)).then_some((old, new))
        } else {
            debug_assert!(self.squads.len() < SQUADS);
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

/// How far behind the army's final position the commander stands.
const BEHIND: i64 = 24 * 1024;
/// A new objective this close to the army's current one keeps its order.
const NEAR_OBJECTIVE: i64 = 16 * 1024;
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
        // A contact that has only drifted a few tiles is the objective the army
        // already marches on: its attack-move meets the enemy there. Re-clicking
        // the whole army at every step of a moving enemy would cancel its orders.
        let held = a
            .commander_march
            .map(|(objective, _)| objective)
            .filter(|&objective| distance(objective, to) <= NEAR_OBJECTIVE * NEAR_OBJECTIVE);
        let same = held.is_some();
        let to = held.unwrap_or(to);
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
        // An unreachable contact (walled in, across water) never consumes the
        // march: the army, and the commander behind it, go on to the objective
        // the army was sent to.
        let ids: Vec<EntityId> = troops.iter().map(|u| u.id).collect();
        let lead = match self.economy.generals.armies[&g].destination {
            Some(destination)
                if destination != to
                    && !ids.is_empty()
                    && !self.contact_reachable(player, &ids, goal, attack_move) =>
            {
                destination
            }
            _ => to,
        };
        // A General sent back stands on his old spot again, behind his ranks:
        // dense ranks round that very point would stand on it.
        let goal = if self.general_returning(g) && !ids.is_empty() {
            self.ranks_ahead_of(general.kind, lead, heading, &ids)
        } else {
            lead
        };
        let goal = self.config.snap_ground_position(goal);
        if !pending.is_empty() {
            work.orders += 1;
            let issued = self.issue_formation_move(
                player,
                &pending,
                aoe_core::Formation::Line,
                goal,
                false,
                attack_move,
            );
            if issued.is_ok() {
                changed.extend(&pending);
            }
        }
        if !retreat {
            let marching = troops
                .iter()
                .any(|u| u.moving || u.planning || u.attack_target.is_some());
            self.follow_army(general, &troops, lead, heading, marching, changed, work);
        }
    }

    /// Whether the formation can stage an approach to `at`: the question the
    /// old per-squad legs asked before ordering a click.
    fn contact_reachable(
        &self,
        player: PlayerId,
        ids: &[EntityId],
        at: WorldPosition,
        attack_move: bool,
    ) -> bool {
        let form = aoe_core::Formation::Line;
        let Ok((_, centre)) = self.formation_members(player, ids) else {
            return false;
        };
        let Ok(origin) = self.formation_origin(ids, centre) else {
            return false;
        };
        // A reply other than the requested point is a frontier: the ground is
        // cut off (a wall or building to breach is still a way in).
        if attack_move {
            return self
                .formation_leg(player, origin, at, form, ids, true)
                .is_ok_and(|(point, breach)| point == at || breach.is_some());
        }
        self.formation_goal_from(player, origin, at, form, ids, None)
            .is_ok_and(|point| point == at)
    }

    /// The commander is ordered once per objective, as an ordinary one-member
    /// formation at the army's slowest pace, to a point behind where the army
    /// will stand. A General found in the army's front quarter halts and lets
    /// it pass; one left behind by a stalled march is ordered on again.
    #[allow(clippy::too_many_arguments)]
    fn follow_army(
        &mut self,
        general: GameUnit,
        troops: &[GameUnit],
        objective: WorldPosition,
        heading: WorldPosition,
        marching: bool,
        changed: &mut Vec<EntityId>,
        work: &mut GeneralWork,
    ) {
        let player = general.player;
        let fresh = self.economy.generals.armies[&general.id]
            .follow
            .is_none_or(|old| {
                // A General alone goes exactly where he is sent (a recall, his
                // return); an army's commander tolerates a nearby new objective.
                if troops.is_empty() {
                    old != objective
                } else {
                    distance(old, objective) > (20 * 1024_i64).pow(2)
                }
            });
        let len = (i64::from(heading.x).pow(2) + i64::from(heading.y).pow(2))
            .isqrt()
            .max(1);
        let along = |p: WorldPosition| {
            (i64::from(p.x) * i64::from(heading.x) + i64::from(p.y) * i64::from(heading.y)) / len
        };
        let n = troops.len().max(1) as i64;
        let centre = troops.iter().map(|u| along(u.position)).sum::<i64>() / n;
        let front = troops
            .iter()
            .map(|u| along(u.position))
            .max()
            .unwrap_or(centre);
        let at = along(general.position);
        let travelling = general.moving || general.planning;
        let returning = self.general_returning(general.id);
        if !fresh
            && !returning
            && marching
            && travelling
            && at > centre + (front - centre) / 2 + 2048
        {
            // He falls back into the army rather than waiting for it in the open.
            let n = troops.len().max(1) as i64;
            let middle = self.config.snap_ground_position(WorldPosition::new(
                (troops.iter().map(|u| i64::from(u.position.x)).sum::<i64>() / n) as i32,
                (troops.iter().map(|u| i64::from(u.position.y)).sum::<i64>() / n) as i32,
            ));
            let heading_to = self.movement_goal(general.id).unwrap_or(general.position);
            if distance(heading_to, middle) > (6 * 1024_i64).pow(2) {
                work.orders += 1;
                if self.issue_move(general.id, middle).is_ok() {
                    changed.push(general.id);
                }
            }
            return;
        }
        let stopped = !travelling && self.formation(general.id).is_none();
        if !(fresh || (stopped && marching && (troops.is_empty() || at < centre))) {
            return;
        }
        // Never farther back than half the way to the objective: a General who
        // backs off from a nearby contact blinds the army to it.
        let to_go = distance(general.position, objective).isqrt();
        let behind = if troops.is_empty() || returning {
            0
        } else {
            BEHIND.min(to_go / 2)
        };
        // Exact, not a tile centre: a recalled General stops within an eighth of a
        // tile of the spot he left.
        let post = self.config.clamp_ground_position(WorldPosition::new(
            (i64::from(objective.x) - i64::from(heading.x) * behind / len) as i32,
            (i64::from(objective.y) - i64::from(heading.y) * behind / len) as i32,
        ));
        if !fresh && distance(general.position, post) <= (12 * 1024_i64).pow(2) {
            return;
        }
        let pace = troops
            .iter()
            .chain(std::iter::once(&general))
            .map(|u| self.movement_speed(u.kind, u.player))
            .min_by(|a, b| {
                (u128::from(a.0) * u128::from(b.1)).cmp(&(u128::from(b.0) * u128::from(a.1)))
            });
        work.orders += 1;
        if self
            .issue_formation_move(
                player,
                &[general.id],
                aoe_core::Formation::Line,
                post,
                false,
                false,
            )
            .is_ok()
        {
            let _ = self.issue_formation_pace(player, general.id, pace);
            changed.push(general.id);
            if let Some(a) = self.economy.generals.armies.get_mut(&general.id) {
                a.follow = Some(objective);
            }
        }
    }
}
