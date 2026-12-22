//! A soldier back from a fight takes its place in its own army again, in the
//! shape the player chose. The army never turns back for it: the soldier is
//! added where it stands and closes up along the army's path like any member
//! that trails its slot.
use super::*;

/// A soldier further behind than this marches with the others left behind
/// (`regroup`): an unseen army's arrival sets all its members on their slots.
const REACH: i64 = 24 * 1024;

/// Marches a returning soldier can join, by the order they carry out.
pub(super) type Marches = BTreeMap<u32, Vec<EntityId>>;

impl GameWorld {
    pub(super) fn marches_by_order(&self) -> Marches {
        let mut marches = Marches::new();
        for (&leader, group) in self.formations.iter() {
            if group.marker.order_id != 0
                && group.attack_move
                && group.breach.is_none()
                && group.marches_together()
            {
                let leaders = marches.entry(group.marker.order_id).or_default();
                leaders.push(leader);
            }
        }
        marches
    }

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
    /// the army has begun meanwhile.
    fn march_to_rejoin(
        &self,
        id: EntityId,
        resume: Resume,
        marches: &Marches,
        joining: &BTreeMap<EntityId, Vec<(EntityId, Resume)>>,
    ) -> Option<EntityId> {
        if !resume.marker.attack_move || self.combat.patrols.contains_key(&id) {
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
        std::iter::once(&resume.marker)
            .chain(pending)
            .find_map(|leg| marches.get(&leg.order_id))?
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
            .min()
            .map(|(_, leader)| leader)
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
        if kept {
            group.forget_departures();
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
    pub(super) fn marches_together(&self) -> bool {
        self.members.len() > 1 || self.destination == self.marker.position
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
