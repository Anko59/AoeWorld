//! A soldier back from a fight takes its place in its own army again, in the
//! shape the player chose. The army never turns back for it: the soldier is
//! added where it stands and closes up along the army's path like any member
//! that trails its slot.
use super::*;
use aoe_map::LandBucket;

/// A soldier further behind than this marches with the others left behind
/// (`regroup`): an unseen army's arrival sets all its members on their slots.
const REACH: i64 = 24 * 1024;

/// Marches a returning soldier can join, by the order they carry out.
pub(super) type Marches = BTreeMap<u32, Vec<EntityId>>;

impl GameWorld {
    /// Returns the soldiers whose army is gone, or too far ahead to catch.
    pub(super) fn rejoin_marches(
        &mut self,
        ready: Vec<(EntityId, Resume)>,
        marches: &Marches,
        changed: &mut Vec<EntityId>,
    ) -> Vec<(EntityId, Resume)> {
        let mut joining = BTreeMap::<EntityId, Vec<(EntityId, Resume)>>::new();
        let mut left = Vec::new();
        for (id, resume) in ready {
            match self.march_to_rejoin(id, resume, marches, &joining) {
                Some(leader) => joining.entry(leader).or_default().push((id, resume)),
                None => left.push((id, resume)),
            }
        }
        for (leader, soldiers) in joining {
            changed.extend(soldiers.iter().map(|(id, _)| *id));
            self.join_group(leader, &soldiers);
        }
        left
    }

    /// The nearest march of the soldier's order, or of a later leg of it that
    /// the army has begun meanwhile. The player may have given the army another
    /// shape since: the soldier falls in with it as it marches now.
    fn march_to_rejoin(
        &self,
        id: EntityId,
        resume: Resume,
        marches: &Marches,
        joining: &BTreeMap<EntityId, Vec<(EntityId, Resume)>>,
    ) -> Option<EntityId> {
        // A General goes back to his own place behind the army, not into a rank.
        if !resume.marker.attack_move
            || self.combat.patrols.contains_key(&id)
            || self.economy.generals.armies.contains_key(&id)
        {
            return None;
        }
        let unit = self
            .unit(id)
            .filter(|unit| selection::takes_a_slot(unit.kind))?;
        let pending = self
            .move_queues
            .get(&id)
            .into_iter()
            .flat_map(|queue| queue.pending.iter());
        let near = std::iter::once(&resume.marker)
            .chain(pending)
            .find_map(|leg| marches.get(&leg.order_id))?;
        let mut near: Vec<_> = near
            .iter()
            .filter_map(|leader| {
                let group = self.formations.get(leader)?;
                let size = group.members.len() + joining.get(leader).map_or(0, Vec::len) + 1;
                let distance = path::distance(unit.position, group.anchor);
                // An army already in place keeps its slots: only a soldier
                // whose own slot is still open can come back to it.
                let open = !group.settled || group.open_slot(&resume).is_some();
                (open
                    && Self::validate_group_order_size(size).is_ok()
                    && distance <= REACH + i64::from(group.half_width))
                .then_some((distance, *leader))
            })
            .collect();
        near.sort_unstable();
        // Near in a straight line is not enough: an army over the river or
        // behind a wall is out of reach for a body that only closes up. That
        // soldier walks its own route, all the way round if there is one.
        // A trebuchet is wider than every bucket: it asks with the widest.
        let bucket =
            LandBucket::for_radius(unit.kind.collision_radius()).unwrap_or(LandBucket::Large);
        let from = unit.position.tile_floor();
        near.into_iter().map(|(_, leader)| leader).find(|leader| {
            let to = self.formations[leader].anchor.tile_floor();
            self.land_reachable_bounded(unit.player, bucket, from, to)
                .is_ok_and(|reach| reach.is_reachable())
        })
    }

    fn join_group(&mut self, leader: EntityId, soldiers: &[(EntityId, Resume)]) {
        self.wake_parked_formation(leader);
        let Some(mut group) = self.formations.remove(&leader) else {
            return;
        };
        let mut kept = true;
        for &(id, resume) in soldiers {
            let index = self.lookup[&id];
            self.stop_movement(index);
            self.pack_for_move(index);
            let unit = &mut self.units[index];
            unit.formation = Some(leader);
            unit.state.task = UnitTask::Moving;
            unit.state.moving = true;
            self.set_movement_error(index, None);
            self.active_movers.remove(id);
            self.refresh_spacing_order(id);
            self.share_legs(id, &mut group);
            group.continuing_after_building |= resume.after_building;
            let position = self.units[index].state.position;
            let (offset, goal) = group.open_slot(&resume).unwrap_or_else(|| {
                kept = false;
                (WorldPosition::new(0, 0), group.destination)
            });
            let mut member = Member::new(id, position, goal);
            member.offset = offset;
            member.start_offset = slots::start_offset(group.travel_heading, group.anchor, position);
            let at = group.members.partition_point(|m| m.id < id);
            group.members.insert(at, member);
            self.project_member(&mut group, at);
        }
        // The army may have been one soldier until now: its new members count
        // for the spacing of its files and for the width it narrows from.
        let ids: Vec<_> = group.members.iter().map(|m| m.id).collect();
        (group.gap, group.narrow_gap) = self.formation_gaps(&ids);
        if kept {
            group.forget_departures();
            group.measure_width();
        } else {
            self.reset_group_detours(&mut group);
            self.assign_group_slots(&mut group);
        }
        if group.column_since.is_some() {
            group.speed = self.group_speed(&group).0;
        }
        group.settled = false;
        self.formations.insert(leader, group);
        self.route_metrics.rejoined_units += soldiers.len() as u64;
    }

    /// Waypoints the soldier and the army both have ahead stay with the army.
    /// One the soldier was never given goes back to those who were: nobody
    /// follows an army on an order of someone else.
    fn share_legs(&mut self, id: EntityId, group: &mut Group) {
        let army = group.marker.order_id;
        let mut own = self.move_queues.remove(&id).unwrap_or_default();
        // Legs before the army's present one are behind it.
        if let Some(at) = own.pending.iter().position(|leg| leg.order_id == army) {
            own.pending.drain(..=at);
        }
        let (mut held, mut shared) = (0, 0);
        for leg in &group.queue {
            // A march stopped short adds a leg of its present order.
            if leg.order_id != army {
                if own.pending.get(held) != Some(leg) {
                    break;
                }
                held += 1;
            }
            shared += 1;
        }
        own.pending.drain(..held);
        if !own.pending.is_empty() {
            self.move_queues.insert(id, own);
        }
        let foreign = group.queue.split_off(shared);
        if !foreign.is_empty() {
            for member in &group.members {
                let pending = &mut self.move_queues.entry(member.id).or_default().pending;
                for &leg in foreign.iter().rev() {
                    pending.push_front(leg);
                }
            }
        }
    }
}

impl Group {
    /// One soldier alone walks to its own old slot, which is not the place
    /// of an army.
    pub(in crate::game_world::formation) fn marches_together(&self) -> bool {
        self.members.len() > 1 || self.destination == self.marker.position
    }

    pub(in crate::game_world::formation) fn takes_back_soldiers(&self) -> bool {
        self.attack_move && self.breach.is_none()
    }

    /// The soldier's own place, if the army still marches in the layout it
    /// left and nobody took it.
    fn open_slot(&self, resume: &Resume) -> Option<(WorldPosition, WorldPosition)> {
        /// A slot is laid out at most two tiles from its place in the shape.
        const SHIFT: i64 = 3 * 1024;
        let offset = resume.offset?;
        let place = layout::oriented(self.destination, offset, self.heading);
        (resume.form == self.form
            && path::distance(place, resume.slot) <= SHIFT
            && self
                .members
                .iter()
                .all(|m| m.offset != offset && m.goal != resume.slot))
        .then_some((offset, resume.slot))
    }
}
