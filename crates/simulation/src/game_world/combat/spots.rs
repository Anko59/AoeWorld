//! Unit contact uses free points around the target. Land melee attackers share
//! the edge of a building, and ranged attacks keep their weapon's boundaries.
use super::{approach::FiringArea, tick::Goal};
use crate::game_world::movement_step::slots::{perimeter_positions, squared};
use crate::{GameWorld, UnitKind};
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, WorldPosition};

impl GameWorld {
    /// March directly towards the contact ring of a distant unit. There is
    /// little point in resolving an exact free slot while the target can
    /// move several tiles before the pursuer gets there. Check the static
    /// destination here, then let the ordinary walk plan and prove the way.
    pub(super) fn field_rendezvous(
        &self,
        unit: &crate::GameUnit,
        goal: &Goal,
        min: i64,
        range: i64,
    ) -> Option<WorldPosition> {
        let Goal::Unit(at, _) = *goal else {
            return None;
        };
        let d = goal.distance_squared(unit.position);
        if d <= (range + 3 * i64::from(FIXED_SUBUNITS_PER_TILE)).pow(2)
            || unit.kind.is_naval()
            || self.vision.human_seats.is_empty()
            || self.vision.human_seats.contains(&unit.player)
            // A legal endpoint can be retained for the whole march. Player
            // and watched orders must consider a breach on the first search.
            || !self.holdable(unit.id)
            || self.watched_tile(at.tile_floor())
            || !super::office::plain_weapon(unit.kind)
        {
            return None;
        }
        if self.melee_attack_positions(unit) {
            return self.melee_positions(unit, range, goal).next();
        }
        let stop = direct_firing_tile(unit.position, at, d.isqrt(), range)?;
        let valid = |p: &WorldPosition| {
            let t = p.tile_floor();
            (min * min..=range * range).contains(&goal.distance_squared(*p))
                && self.config.valid_ground_position(*p)
                && !self.economy.blocked_tiles.contains(&t)
                && self
                    .unit_tile_passable(unit.kind, t, &|| false)
                    .unwrap_or(false)
                && self.body_position_clear(unit.kind, *p)
                && self.melee_point_reachable(unit, *p)
        };
        if valid(&stop) {
            return Some(stop);
        }
        let mut rim = circle_positions(at, range as i32 - 1);
        rim.sort_unstable_by_key(|&p| (squared(p, unit.position), p.y, p.x));
        rim.into_iter().find(valid)
    }

    /// The archer closest to a contact should be able to shoot without a
    /// flood-fill. Look first at the ray towards the target, then at the
    /// nearby centres on that edge. Accept only a straight, legal free shot.
    pub(super) fn direct_firing_place(
        &self,
        unit: &crate::GameUnit,
        goal: &Goal,
        min: i64,
        range: i64,
    ) -> Option<WorldPosition> {
        let Goal::Unit(at, _) = *goal else {
            return None;
        };
        let d = goal.distance_squared(unit.position);
        if d <= range * range {
            return None;
        }
        let distance = d.isqrt();
        let valid = |&p: &WorldPosition| {
            (min * min..=range * range).contains(&goal.distance_squared(p))
                && self.interaction_point_free(unit.id, p)
                && self.interaction_line_clear(unit.kind, unit.position, p)
        };
        // On a straight shore the centre exactly at weapon range can be
        // legal. Try it before rounding inwards by half a tile.
        let edge = tile_along_ray(unit.position, at, distance, distance - range)?;
        if valid(&edge) {
            return Some(edge);
        }
        let direct = direct_firing_tile(unit.position, at, distance, range)?;
        if direct != edge && valid(&direct) {
            return Some(direct);
        }
        let tile = direct.tile_floor();
        let mut offsets = [
            (0, -1),
            (-1, 0),
            (1, 0),
            (0, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ];
        offsets.rotate_left(unit.id.0 as usize & 7);
        offsets
            .into_iter()
            .filter_map(|(dx, dy)| {
                WorldPosition::from_tile_center(aoe_core::TileCoord::new(tile.x + dx, tile.y + dy))
                    .ok()
            })
            .find(valid)
    }

    pub(super) fn retains_attack_destination(
        &self,
        unit: crate::GameUnit,
        attacker: super::Attacker,
        goal: Goal,
        destination: WorldPosition,
    ) -> bool {
        if self.melee_attack_positions(&unit) {
            return attacker.goal_tile == Some(goal.centre().tile_floor())
                && self.interaction_point_free(unit.id, destination);
        }
        let stats = self.unit_state_stats(&unit);
        let (min, range) = self.native_attack_ranges(unit.player, &stats);
        (min * min..=range * range).contains(&goal.distance_squared(destination))
    }

    pub(super) fn can_strike_on_approach(
        &self,
        id: EntityId,
        goal: &Goal,
        distance: i64,
        range: i64,
    ) -> bool {
        // A unit can finish walking to its contact slot while swinging at
        // a target already in reach. The source of the order does not change
        // its weapon range.
        distance <= range * range
            && matches!(goal, Goal::Unit(..))
            && self.combat.attackers.contains_key(&id)
    }

    /// Reuse contact pressure only while this mover owns the sequential turn.
    pub(crate) fn melee_contact_traffic(&self, id: EntityId, goal: &Goal) -> bool {
        if let Some((cached, at, clear)) = self.melee_traffic_clearance
            && cached == id
            && self
                .lookup
                .get(&id)
                .is_some_and(|&index| self.units[index].state.position == at)
        {
            return clear;
        }
        self.crowded_melee_contact(id, goal)
    }

    pub(crate) fn crowded_melee_contact(&self, id: EntityId, goal: &Goal) -> bool {
        let Goal::Unit(_, target_radius) = *goal else {
            return false;
        };
        let Some(&index) = self.lookup.get(&id) else {
            return false;
        };
        let unit = self.units[index].state;
        let kind = unit.kind;
        if kind.is_naval() || !self.melee_attack_positions(&unit) {
            return false;
        }
        // Integer circumference (~6r) divided by one full body diameter.
        let radius = kind.collision_radius();
        let capacity = ((radius + target_radius) * 6 / (2 * radius)).max(2) as usize;
        self.friendly_contact_pressure(index, capacity)
    }

    pub(super) fn approaching_melee_slot(&self, index: usize) -> bool {
        let unit = self.units[index].state;
        self.melee_attack_positions(&unit)
            && (self.units[index]
                .order
                .is_some_and(|o| squared(unit.position, o.destination) > 64 * 64)
                || !self.arrival_position_free(index))
    }

    /// Only call on points just returned by melee_positions. They passed
    /// the static and region checks already. Reservations and standing
    /// bodies are the two tests left before choosing a point.
    pub(super) fn contact_unclaimed(&self, id: EntityId, at: WorldPosition) -> bool {
        !self.destination_point_reserved(at, id)
            && self
                .lookup
                .get(&id)
                .is_some_and(|&index| !self.position_occupied(index, at, true))
    }

    /// The legal melee spots round `goal`, nearest first. Each spot's checks
    /// run only when the caller reaches it: most searches stop at the first
    /// free one (#978). When no contact spot is legal (a target standing in
    /// newly blocked ground), the spots of its full reach follow instead.
    pub(super) fn melee_positions<'a>(
        &'a self,
        unit: &'a crate::GameUnit,
        range: i64,
        goal: &'a Goal,
    ) -> impl Iterator<Item = WorldPosition> + 'a {
        let id = unit.id;
        let points = match goal {
            Goal::Building(rect) => perimeter_positions(*rect, unit.kind),
            Goal::Unit(at, target_radius) => {
                let contact = (unit.kind.collision_radius() + target_radius + 8).min(range as i32);
                let mut points = circle_positions(*at, contact);
                // Contact points guide the final approach, but a free point
                // anywhere in actual reach also admits a crowded fighter.
                if contact < range as i32 && self.crowded_melee_contact(id, goal) {
                    points.extend(circle_positions(*at, range as i32));
                }
                points
            }
        };
        // Nearest first, ties by (y, x): a heap yields them in that order and
        // a search that stops at the first free spot never sorts the rest.
        let nearest = move |points: Vec<WorldPosition>| {
            let mut heap = points
                .into_iter()
                .map(|at| std::cmp::Reverse((squared(unit.position, at), at.y, at.x, at)))
                .collect::<std::collections::BinaryHeap<_>>();
            std::iter::from_fn(move || heap.pop().map(|std::cmp::Reverse((.., at))| at))
        };
        let vouched = std::rc::Rc::new(std::cell::Cell::new(false));
        let valid = move |at: &WorldPosition| {
            let at = *at;
            goal.distance_squared(at) <= range * range
                && self.interaction_static_clear(unit.kind, at)
                && self.ring_point_reachable(unit, goal, at, &vouched)
        };
        let found = std::rc::Rc::new(std::cell::Cell::new(false));
        let seen = found.clone();
        let reach = match goal {
            Goal::Unit(at, _) => Some(*at),
            Goal::Building(_) => None,
        };
        let valid_again = valid.clone();
        nearest(points)
            .filter(valid)
            .inspect(move |_| seen.set(true))
            .chain(
                std::iter::once(())
                    .filter_map(move |()| {
                        let at = reach.filter(|_| !found.get())?;
                        Some(nearest(circle_positions(at, range as i32)))
                    })
                    .flatten()
                    .filter(valid_again),
            )
    }

    /// An autonomous target must fit the soldier's stance and have a
    /// firing position. A close-range fighter also needs room at contact.
    pub(crate) fn attack_spot_free(&self, id: EntityId, target: EntityId) -> bool {
        let Some(unit) = self.unit(id) else {
            return false;
        };
        let Some(goal) = self.attack_order_goal(target, unit.player, true) else {
            return false;
        };
        self.spot_for_attack(unit, goal, |_, _| true)
    }

    pub(super) fn spot_for_attack(
        &self,
        unit: crate::GameUnit,
        goal: Goal,
        approach: impl FnOnce(i64, bool) -> bool,
    ) -> bool {
        let id = unit.id;
        let (min, range) = self.native_attack_ranges(unit.player, &self.unit_state_stats(&unit));
        let distance = goal.distance_squared(unit.position);
        if distance < min * min
            || !super::acquisition::within_autonomous_pursuit(unit.stance, distance, range)
        {
            return false;
        }
        if distance <= range * range {
            return true;
        }
        // Pick a building from sight and stance; the attack order itself finds
        // a path to it if one is needed. Only a wall full of comrades has no
        // room for one more melee attacker.
        if matches!(goal, Goal::Building(_)) {
            return !self.melee_attack_positions(&unit)
                || self.melee_position_free(&unit, range, &goal);
        }
        if self.melee_attack_positions(&unit) {
            return approach(range, true) && self.melee_position_free(&unit, range, &goal);
        }
        // Prove the position on the direct approach fits before using the
        // broader firing-area check.
        if let Goal::Unit(at, _) = goal
            && let Some(stop) = direct_firing_tile(unit.position, at, distance.isqrt(), range)
            && (min * min..=range * range).contains(&goal.distance_squared(stop))
            && self.interaction_point_free(id, stop)
            && self.interaction_line_clear(unit.kind, unit.position, stop)
        {
            return true;
        }
        // Check the firing area against land connectivity. The winning
        // target gets the full approach search when it is assigned.
        if unit.kind.is_naval() {
            return self
                .attack_search_core(id, &goal, &mut None, None)
                .is_ok_and(|search| {
                    search
                        .destination
                        .is_some_and(|at| self.interaction_point_free(id, at))
                        || search.wait.is_some()
                });
        }
        approach(range, false)
            && self
                .firing_area_destination(&unit, &goal, min, range, FiringArea::Acquisition)
                .is_ok_and(|destination| destination.is_some())
    }

    /// `melee_positions(unit, range, goal).any(interaction_point_free)` without
    /// building or sorting the list: the first free legal spot ends the scan.
    fn melee_position_free(&self, unit: &crate::GameUnit, range: i64, goal: &Goal) -> bool {
        let id = unit.id;
        let vouched = std::cell::Cell::new(false);
        let valid = |at: WorldPosition| {
            goal.distance_squared(at) <= range * range
                && self.config.valid_ground_position(at)
                && !self.economy.blocked_tiles.contains(&at.tile_floor())
                && self
                    .unit_tile_passable(unit.kind, at.tile_floor(), &|| false)
                    .unwrap_or(false)
                && self.body_position_clear(unit.kind, at)
                && self.ring_point_reachable(unit, goal, at, &vouched)
        };
        // Some(true): a free spot; Some(false): legal spots, all taken.
        let scan = |points: Vec<WorldPosition>| {
            let mut any_valid = false;
            for at in points {
                // A free point is legal by definition (`interaction_point_free`
                // repeats every other legality test), so only a taken one
                // needs the separate legality check.
                if goal.distance_squared(at) <= range * range {
                    if self.interaction_point_free(id, at)
                        && self.ring_point_reachable(unit, goal, at, &vouched)
                    {
                        return Some(true);
                    }
                    any_valid = any_valid || valid(at);
                }
            }
            any_valid.then_some(false)
        };
        let ring = match goal {
            Goal::Building(rect) => perimeter_positions(*rect, unit.kind),
            Goal::Unit(at, target_radius) => circle_positions(
                *at,
                (unit.kind.collision_radius() + target_radius + 8).min(range as i32),
            ),
        };
        match (scan(ring), goal) {
            (Some(true), _) => true,
            (Some(false), _) => self.crowded_melee_contact(id, goal),
            (None, Goal::Unit(at, _)) => scan(circle_positions(*at, range as i32))
                .is_some_and(|free| free || self.crowded_melee_contact(id, goal)),
            // No side in reach yet: the order looks for a way in, or a breach.
            (None, Goal::Building(_)) => true,
        }
    }

    /// An attack the unit chose itself (acquisition, or an attack-move
    /// member) gives up a target whose every spot is taken (`wait` is
    /// `Crowded`) while it stands, with no route, out of reach: it looks for another enemy or marches on rather than
    /// wait there. An explicit order keeps waiting, and so does a soldier
    /// whose way on is closed by that building.
    pub(super) fn gives_up_ringed_target(
        &self,
        id: EntityId,
        attacker: &super::Attacker,
        goal: Goal,
        wait: Option<super::SearchWait>,
        standing: bool,
    ) -> bool {
        wait == Some(super::SearchWait::Crowded)
            && standing
            && (attacker.origin.is_some() || attacker.resume.is_some())
            && !self.bars_the_march(id, attacker)
            && self
                .unit(id)
                .zip(self.unit_stats(id))
                .is_some_and(|(u, stats)| {
                    let range = self.native_attack_ranges(u.player, &stats).1;
                    goal.distance_squared(u.position) > range * range
                })
    }

    /// Whether the building attacked stands between the soldier and the place
    /// it marches to: giving it up would lead straight back to it.
    fn bars_the_march(&self, id: EntityId, attacker: &super::Attacker) -> bool {
        self.building(attacker.target).is_some()
            && attacker
                .resume
                .as_ref()
                .zip(self.unit(id))
                .is_some_and(|(leg, unit)| {
                    self.direct_blocker(unit.player, unit.position, leg.slot)
                        .is_some_and(|(_, first)| first == attacker.target)
                })
    }

    /// Points of one contact ring are proven in turn until one is reachable;
    /// that one vouches for the rest, whose routes still prove every step. A
    /// building can have a side nobody gets to, such as the inside of a wall:
    /// every point round it is proven. One certificate per point round units
    /// cost 132M instructions a tick on the Anatolia scoreboard
    /// (`docs/scale/scoreboard.md`).
    fn ring_point_reachable(
        &self,
        unit: &crate::GameUnit,
        goal: &Goal,
        at: WorldPosition,
        vouched: &std::cell::Cell<bool>,
    ) -> bool {
        if vouched.get() {
            return true;
        }
        let reachable = self.melee_point_reachable(unit, at);
        vouched.set(reachable && matches!(goal, Goal::Unit(..)));
        reachable
    }

    /// A connected contact can skip the detour search only if the original
    /// attack line has no hostile blocker. Use the same corner crossings as
    /// attack_breach, including both side tiles on a diagonal.
    pub(super) fn bends_around_ground(
        &self,
        unit: &crate::GameUnit,
        goal: &Goal,
        at: WorldPosition,
    ) -> bool {
        let (from, to) = (unit.position.tile_floor(), at.tile_floor());
        let count = (to.x - from.x).abs().max((to.y - from.y).abs());
        i64::from(count) <= super::approach::FAR_REUSE_TILES
            && self
                .direct_blocker(unit.player, unit.position, goal.centre())
                .is_none()
            && aoe_map::LandBucket::for_radius(unit.kind.collision_radius()).is_some_and(|b| {
                self.land_reachable_bounded(unit.player, b, from, to)
                    .is_ok_and(|answer| answer.is_reachable())
            })
    }

    /// A bounded shared region certificate rejects sealed melee endpoints
    /// before they consume an attack-search slot. Unknown keeps ordinary
    /// planning, including escape from a body newly overlapped by a wall.
    fn melee_point_reachable(&self, unit: &crate::GameUnit, at: WorldPosition) -> bool {
        let Some(bucket) = aoe_map::LandBucket::for_radius(unit.kind.collision_radius()) else {
            return true;
        };
        if !self.has_route_navigation()
            || !self
                .unit_tile_passable(unit.kind, unit.position.tile_floor(), &|| false)
                .unwrap_or(false)
        {
            return true;
        }
        !matches!(
            self.land_reachable_bounded(
                unit.player,
                bucket,
                unit.position.tile_floor(),
                at.tile_floor()
            ),
            Ok(aoe_map::RegionReachability::Unreachable)
        )
    }

    pub(crate) fn uses_melee_position(kind: UnitKind) -> bool {
        let stats = super::unit_combat(kind);
        stats.attack_kind == super::DamageKind::Melee && stats.range <= 1
    }
}

mod geometry;
use geometry::{circle_positions, direct_firing_tile, tile_along_ray};
