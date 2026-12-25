//! Blocked members leave their group's march for a way of their own. When the
//! carrier is one of them, the next member takes the group over.
use super::*;

/// Who carries a group while its blocked members leave one after the other.
struct Carrier {
    leader: EntityId,
    /// Members before this one have left: none returns while the others go.
    attached: usize,
}

impl GameWorld {
    /// Sends the blocked members `ids` of one group on their own ways, in this
    /// order. The group may pass through many hands; its members learn who
    /// carries it once, at the end. Nothing on the way asks a third member.
    pub(super) fn detach_members(&mut self, ids: &[EntityId]) {
        let Some(leader) = ids
            .first()
            .and_then(|id| self.units[self.lookup[id]].formation)
        else {
            return;
        };
        let mut carrier = Carrier {
            leader,
            attached: 0,
        };
        let mut handed_over = false;
        for &id in ids {
            handed_over |= self.detach_member(id, &mut carrier);
        }
        if handed_over {
            for member in &self.formations[&carrier.leader].members {
                #[cfg(test)]
                WORK.set(WORK.get() + 1);
                self.units[self.lookup[&member.id]].formation = Some(carrier.leader);
            }
        }
    }

    /// Returns whether the group went to another carrier.
    fn detach_member(&mut self, id: EntityId, carrier: &mut Carrier) -> bool {
        let index = self.lookup[&id];
        let leader = carrier.leader;
        let group = &self.formations[&leader];
        let Some(at) = group.member_index(id) else {
            return false;
        };
        let member = &group.members[at];
        let mut cursor = member.cursor;
        let goal = if self.units[self.lookup[&leader]].order.is_some() {
            group
                .path
                .point(
                    (member.progress + 8 * 1024).min(group.path.end()),
                    &mut cursor,
                )
                .0
        } else {
            member.goal
        };
        if let Some(group) = self.formations.get_mut(&leader) {
            group.members[at].blocked = 0;
        }
        let handed_over = id == leader;
        if handed_over {
            let Some(replacement) = self.next_carrier(carrier) else {
                return false;
            };
            let Some(group) = self.formations.remove(&leader) else {
                return false;
            };
            self.hand_over_route(leader, replacement);
            self.formations.insert(replacement, group);
            carrier.leader = replacement;
        }
        let origin = self.units[index].state.position;
        let fast_left = self.fast_route_allowance() > 0;
        let previous = self.take_planner(index);
        let previous_caller = self.units[index].route_caller;
        let Ok((waypoint, route, planner, planning, fast_tried)) =
            self.order_route(index, origin, goal, false, None)
        else {
            self.units[index].route_caller = previous_caller;
            self.store_planner(index, previous);
            return handed_over;
        };
        // A detour its fast attempt cannot settle and that gets no slot would
        // queue behind its player's two near searches: with no AI at all,
        // 8,288 such detours expired and stopped their members. It keeps
        // following its group instead and may detach again later.
        if planning && planner.is_none() {
            self.units[index].route_caller = previous_caller;
            self.store_planner(index, previous);
            let attribution = &mut self.route_metrics.attribution;
            attribution.detours_declined += 1;
            attribution.detours_without_fast += u64::from(!fast_left);
            if let Some(group) = self.formations.get_mut(&carrier.leader) {
                group.members[at].stalled = 0;
            }
            return handed_over;
        }
        self.install_formation_route(
            index, origin, goal, waypoint, route, planner, planning, fast_tried,
        );
        self.units[index].state.planning = planning;
        self.units[index].state.moving = !planning;
        self.units[index].state.task = UnitTask::Moving;
        // Recovery must retain the traffic wait already earned. Clearing it
        // here makes a member wait for friendly passing permission twice.
        if let Some(obstruction) = &mut self.units[index].obstruction {
            obstruction.goal = goal;
        }
        self.set_movement_error(index, None);
        if let Some(group) = self.formations.get_mut(&carrier.leader) {
            let member = &mut group.members[at];
            member.detached = true;
            member.following_corridor = true;
            member.remaining = i64::MAX;
        }
        handed_over
    }

    /// The first member still with the group, other than its carrier.
    fn next_carrier(&self, carrier: &mut Carrier) -> Option<EntityId> {
        let members = &self.formations[&carrier.leader].members;
        let gone = members[carrier.attached..]
            .iter()
            .take_while(|member| member.detached)
            .count();
        carrier.attached += gone;
        let left = &members[carrier.attached..];
        let found = left
            .iter()
            .position(|member| member.id != carrier.leader && !member.detached);
        #[cfg(test)]
        WORK.set(WORK.get() + (gone + found.map_or(left.len(), |at| at + 1)) as u64);
        found.map(|at| left[at].id)
    }
}

#[cfg(test)]
thread_local! {
    /// Members looked at for a carrier or told of a new one, on this thread.
    static WORK: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests;
