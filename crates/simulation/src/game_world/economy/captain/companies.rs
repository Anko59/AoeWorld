//! Bounded typed offices inside an army. Each company owns one ordinary shared
//! route; all companies consume the Captain's single bounded threat census.
use super::*;

#[cfg(test)]
#[path = "tests/march_churn.rs"]
mod march_churn_tests;

/// Ten fighting companies and a separate place for the Captain's Engineer.
pub(super) const COMPANIES: usize = 11;
/// The Engineer builds and has no share in the five combat sliders.
pub(super) const ENGINEERS: usize = 4;

#[derive(Debug)]
pub(crate) struct Company {
    pub arm: usize,
    pub members: Vec<EntityId>,
    /// Retained objective and the projected final ordinary formation goal.
    pub march: Option<(WorldPosition, WorldPosition)>,
    pub final_leg: bool,
    /// The mind's order to this company alone, and whether it is an attack-move.
    /// A recruit joining keeps it; the army's next march ends it.
    pub order: Option<(WorldPosition, bool)>,
    /// The mind's choice. Not saved: a loaded game asks it again.
    pub formation: aoe_core::Formation,
    /// The company has yet to line up that way.
    pub reform: bool,
}

impl Company {
    pub(super) fn kind(&self) -> CompanyKind {
        [
            CompanyKind::Infantry,
            CompanyKind::Archers,
            CompanyKind::Cavalry,
            CompanyKind::Siege,
            CompanyKind::Engineers,
        ][self.arm]
    }

    fn accepts(&self, arm: usize) -> bool {
        self.arm == arm && self.members.len() < usize::from(self.kind().capacity())
    }
}

impl GameWorld {
    /// The company arm of a unit an army takes: scouts ride with the cavalry,
    /// Engineers, who are no soldiers, walk in a company of their own.
    pub(crate) fn company_arm(&self, player: PlayerId, kind: UnitKind) -> Option<usize> {
        if kind == UnitKind::Engineer {
            return Some(ENGINEERS);
        }
        self.unit_class(player, kind).company()
    }

    /// Include prepaid soldiers before admitting another body. Reservations
    /// fill existing offices first, then consume one of the ten free offices.
    pub(crate) fn army_has_room(&self, army: &Army, player: PlayerId, kind: UnitKind) -> bool {
        if kind == UnitKind::Engineer {
            return army.engineer_vacancy();
        }
        self.army_has_class_room(army, player, self.unit_class(player, kind))
    }

    pub(super) fn army_has_class_room(
        &self,
        army: &Army,
        player: PlayerId,
        class: aoe_core::UnitClass,
    ) -> bool {
        self.fits_companies(army, player, Some(class), 0)
    }

    fn fits_companies(
        &self,
        army: &Army,
        player: PlayerId,
        next: Option<aoe_core::UnitClass>,
        extra: usize,
    ) -> bool {
        let mut spare = [0usize; 4];
        let mut used = extra;
        for c in army.companies.iter().filter(|c| c.arm != ENGINEERS) {
            used += 1;
            spare[c.arm] += usize::from(c.kind().capacity()) - c.members.len();
        }
        // Every paid recruit consumes a vacancy before we can promise a new one.
        for class in army
            .pending
            .values()
            .filter(|&&kind| kind != UnitKind::Engineer)
            .map(|&kind| self.unit_class(player, kind))
            .chain(next)
        {
            let Some(kind) = CompanyKind::for_class(class) else {
                return false;
            };
            let free = &mut spare[kind as usize];
            if *free == 0 {
                used += 1;
                *free = usize::from(kind.capacity());
            }
            *free -= 1;
        }
        CompanyKind::roster_fits(used, 0)
    }

    /// Divide a fighting company in roster order. The first soldier of each half leads.
    pub fn split_company(&mut self, captain: EntityId, leader: EntityId) -> bool {
        let Some(unit) = self.unit(captain) else {
            return false;
        };
        let Some(army) = self.economy.captains.armies.get(&captain) else {
            return false;
        };
        let Some(index) = army
            .companies
            .iter()
            .position(|c| c.arm != ENGINEERS && c.members.len() > 1 && c.members[0] == leader)
        else {
            return false;
        };
        if !self.fits_companies(army, unit.player, None, 1) {
            return false;
        }
        let Some(army) = self.economy.captains.armies.get_mut(&captain) else {
            return false;
        };
        let c = &mut army.companies[index];
        let members = c.members.split_off(c.members.len().div_ceil(2));
        let promoted = members[0];
        let other = Company {
            arm: c.arm,
            members,
            march: c.march,
            final_leg: c.final_leg,
            order: c.order,
            formation: c.formation,
            reform: c.reform,
        };
        army.companies.insert(index + 1, other);
        self.set_sergeant(promoted, true);
        true
    }
}

impl Army {
    pub(in crate::game_world::economy) fn engineer(&self) -> Option<EntityId> {
        self.companies
            .iter()
            .find(|c| c.arm == ENGINEERS)?
            .members
            .first()
            .copied()
    }

    pub(super) fn engineer_pending(&self) -> bool {
        self.pending
            .values()
            .any(|&kind| kind == UnitKind::Engineer)
    }

    /// A paid recruit or an Engineer on a direct order still owns the place.
    pub(super) fn engineer_vacancy(&self) -> bool {
        self.engineer().is_none() && !self.engineer_pending()
    }

    pub(super) fn assign_company(
        &mut self,
        id: EntityId,
        arm: usize,
    ) -> Option<(Option<EntityId>, EntityId)> {
        if let Some(company) = self.companies.iter_mut().find(|s| s.accepts(arm)) {
            let old = company.members.first().copied();
            if let Err(at) = company.members.binary_search(&id) {
                company.members.insert(at, id);
                company.march = None;
                company.final_leg = false;
            }
            let new = *company.members.first()?;
            (old != Some(new)).then_some((old, new))
        } else {
            debug_assert!(self.companies.len() < COMPANIES);
            self.companies.push(Company {
                arm,
                members: vec![id],
                march: None,
                final_leg: false,
                order: None,
                formation: Default::default(),
                reform: false,
            });
            Some((None, id))
        }
    }

    pub(super) fn remove_from_companies(&mut self, id: EntityId) -> Option<EntityId> {
        let mut promoted = None;
        for company in &mut self.companies {
            let leader = company.members.first() == Some(&id);
            company.members.retain(|&member| member != id);
            if leader {
                promoted = company.members.first().copied();
            }
        }
        self.companies.retain(|company| !company.members.is_empty());
        promoted
    }
}

/// How far behind the army's final position the commander stands.
const BEHIND: i64 = 24 * 1024;
/// A new objective this close to the army's current one keeps its order.
pub(in crate::game_world::economy) const NEAR_OBJECTIVE: i64 = 16 * 1024;
/// A soldier this close to the objective needs no new click.
pub(super) const ARRIVED: i64 = 12 * 1024;

impl GameWorld {
    /// The army marches as one ordinary formation, exactly as a plain
    /// attack-move would: one group, one pace, one arrival. The commander
    /// walks apart on a plain move that keeps him at or behind its centre, so he
    /// neither leads nor charges (#1934).
    pub(super) fn march_companies(
        &mut self,
        g: EntityId,
        army: &[GameUnit],
        to: WorldPosition,
        apart: &BTreeMap<mind::CaptainActor, mind::CaptainOrder>,
        changed: &mut Vec<EntityId>,
        work: &mut CaptainWork,
    ) {
        let Some(captain) = self.unit(g) else { return };
        let player = captain.player;
        let a = &self.economy.captains.armies[&g];
        let attack_move = true;
        let form = a.common_formation(apart);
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
            to.x - captain.position.x,
            to.y - captain.position.y,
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
        // A company that had an order of its own joins the march again.
        let elsewhere: BTreeSet<EntityId> = a
            .companies
            .iter()
            .filter(|c| c.order.is_some())
            .flat_map(|c| c.members.iter().copied())
            .collect();
        let pending: Vec<EntityId> = troops
            .iter()
            .filter(|u| {
                !same
                    || elsewhere.contains(&u.id)
                    || (!busy(self, u) && distance(u.position, goal) > ARRIVED * ARRIVED)
            })
            .map(|u| u.id)
            .collect();
        if let Some(army) = self.economy.captains.armies.get_mut(&g) {
            army.layout = Some((to, heading));
            army.commander_march = Some((to, goal));
            army.routed = Some(to);
            if !apart.contains_key(&mind::CaptainActor::Captain) {
                army.order = None;
            }
            for company in &mut army.companies {
                if apart.contains_key(&mind::CaptainActor::Company(company.members[0])) {
                    continue;
                }
                company.march = Some((to, goal));
                company.order = None;
                company.final_leg = true;
                if !same {
                    company.reform = company.arm != ENGINEERS && company.formation != form;
                }
            }
        }
        // An unreachable contact (walled in, across water) never consumes the
        // march: the army, and the commander behind it, go on to the objective
        // the army was sent to.
        let ids: Vec<EntityId> = troops.iter().map(|u| u.id).collect();
        let lead = match self.economy.captains.armies[&g].destination {
            Some(destination)
                if destination != to
                    && !ids.is_empty()
                    && !self.contact_reachable(player, &ids, goal, form, attack_move) =>
            {
                destination
            }
            _ => to,
        };
        // A Captain sent back stands on his old spot again, behind his ranks:
        // dense ranks round that very point would stand on it.
        let goal = if self.captain_returning(g) && !ids.is_empty() {
            self.ranks_ahead_of(captain.kind, lead, heading, &ids)
        } else {
            lead
        };
        let goal = self.config.snap_ground_position(goal);
        if !pending.is_empty() {
            work.orders += 1;
            let issued =
                self.issue_formation_move(player, &pending, form, goal, false, attack_move);
            if issued.is_ok() {
                changed.extend(&pending);
            }
        }
        let marching = troops
            .iter()
            .any(|u| u.moving || u.planning || u.attack_target.is_some());
        if !apart.contains_key(&mind::CaptainActor::Captain) {
            self.follow_army(captain, &troops, lead, heading, marching, changed, work);
        }
    }

    /// Whether the formation can stage an approach to `at`: the question the
    /// old per-company legs asked before ordering a click.
    fn contact_reachable(
        &self,
        player: PlayerId,
        ids: &[EntityId],
        at: WorldPosition,
        form: aoe_core::Formation,
        attack_move: bool,
    ) -> bool {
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

    /// Leave a lane for the approaching column. An ordinary scalar move
    /// would replace the army's objective, so move just the officer's formation.
    fn yield_to_column(&mut self, captain: GameUnit, heading: WorldPosition, len: i64) {
        let from = captain.position;
        for side in [2048, -2048] {
            let to = WorldPosition::new(
                from.x - (i64::from(heading.y) * side / len) as i32,
                from.y + (i64::from(heading.x) * side / len) as i32,
            );
            if self.config.valid_ground_position(to)
                && self.straight_walk_clear(captain.kind, from, to, 3).0
                && self
                    .issue_formation_move(
                        captain.player,
                        &[captain.id],
                        aoe_core::Formation::Line,
                        to,
                        false,
                        false,
                    )
                    .is_ok()
            {
                return;
            }
        }
        self.stop_unit_orders(self.lookup[&captain.id]);
    }

    /// The commander is ordered once per objective, as an ordinary one-member
    /// formation at the army's slowest pace, to a point behind where the army
    /// will stand. A Captain found in the army's front quarter steps aside and lets
    /// it pass; one left behind by a stalled march is ordered on again.
    #[allow(clippy::too_many_arguments)]
    fn follow_army(
        &mut self,
        captain: GameUnit,
        troops: &[GameUnit],
        objective: WorldPosition,
        heading: WorldPosition,
        marching: bool,
        changed: &mut Vec<EntityId>,
        work: &mut CaptainWork,
    ) {
        let player = captain.player;
        let fresh = self.economy.captains.armies[&captain.id]
            .follow
            .is_none_or(|old| {
                // A lone Captain goes exactly where he is sent (a recall, his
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
        let at = along(captain.position);
        let travelling = captain.moving || captain.planning;
        let returning = self.captain_returning(captain.id);
        if !fresh
            && !returning
            && marching
            && travelling
            && at > centre + (front - centre) / 2 + 2048
        {
            // Only interrupt forward travel. Let the sideways step finish.
            if captain.attack_target.is_none()
                && self
                    .movement_goal(captain.id)
                    .is_some_and(|p| along(p) > at + 512)
            {
                self.yield_to_column(captain, heading, len);
                work.orders += 1;
                changed.push(captain.id);
            }
            return;
        }
        let stopped = !self.captain_unit_busy(&captain);
        // Let the column clear him by a tile. Starting shoulder to shoulder
        // lets the faster officer overtake it as he slots back into line.
        let passed = troops.is_empty() || centre - at >= 1024;
        if !(fresh || (stopped && marching && passed)) {
            return;
        }
        // Never farther back than half the way to the objective: a Captain who
        // backs off from a nearby contact blinds the army to it.
        let to_go = distance(captain.position, objective).isqrt();
        let behind = if troops.is_empty() || returning {
            0
        } else {
            BEHIND.min(to_go / 2)
        };
        // Exact, not a tile centre: a recalled Captain stops within an eighth of a
        // tile of the spot he left.
        let post = self.config.clamp_ground_position(WorldPosition::new(
            (i64::from(objective.x) - i64::from(heading.x) * behind / len) as i32,
            (i64::from(objective.y) - i64::from(heading.y) * behind / len) as i32,
        ));
        if !fresh && distance(captain.position, post) <= (12 * 1024_i64).pow(2) {
            return;
        }
        let pace = troops
            .iter()
            .chain(std::iter::once(&captain))
            .map(|u| self.movement_speed(u.kind, u.player))
            .min_by(|a, b| {
                (u128::from(a.0) * u128::from(b.1)).cmp(&(u128::from(b.0) * u128::from(a.1)))
            });
        work.orders += 1;
        if self
            .issue_formation_move(
                player,
                &[captain.id],
                aoe_core::Formation::Line,
                post,
                false,
                false,
            )
            .is_ok()
        {
            let _ = self.issue_formation_pace(player, captain.id, pace);
            changed.push(captain.id);
            if let Some(a) = self.economy.captains.armies.get_mut(&captain.id) {
                a.follow = Some(objective);
            }
        }
    }
}
