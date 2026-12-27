//! When an army finishes a fight, nearby soldiers who
//! still have the same march need only one carrier. The order id is the
//! original player's selection. It is never enough on its own, since the
//! same selection can have acquired personal orders in the meantime.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct March {
    player: PlayerId,
    form: u8,
    general: Option<EntityId>,
    marker: WorldPosition,
    order_id: u32,
    after_building: bool,
    cell: (i32, i32),
}

impl GameWorld {
    fn returning_march(
        &self,
        id: EntityId,
        resume: Resume,
        marching: &BTreeSet<u32>,
    ) -> Option<March> {
        let marker = resume.marker;
        if !marker.attack_move
            || self.combat.patrols.contains_key(&id)
            || self.economy.generals.armies.contains_key(&id)
        {
            return None;
        }
        let unit = self.unit(id)?;
        if !selection::takes_a_slot(unit.kind) {
            return None;
        }
        // Close final approaches and far-flung outliers go one by one.
        let at = unit.position.tile_floor();
        let goal = marker.position.tile_floor();
        let slot = resume.slot.tile_floor();
        let reach = |p: TileCoord| p.x.abs_diff(goal.x).max(p.y.abs_diff(goal.y));
        let distant = !self.vision.human_seats.is_empty()
            && !self.vision.human_seats.contains(&unit.player)
            && !self.watched_tile(at)
            && !self.watched_tile(goal);
        // Soldiers whose own order still marches rejoin its slots, never a
        // second group about the same marker.
        let live = marker.order_id != 0 && marching.contains(&marker.order_id);
        if live || (!distant && (marker.order_id == 0 || reach(at) < 16 || reach(slot) > 16)) {
            return None;
        }
        Some(March {
            player: unit.player,
            form: resume.form as u8,
            general: self.general_controller(id),
            marker: marker.position,
            order_id: if distant { 0 } else { marker.order_id },
            after_building: resume.after_building,
            cell: (at.x.div_euclid(16), at.y.div_euclid(16)),
        })
    }

    /// Issue batches in first member order, including private continuations.
    /// A soldier with another target never enters this list.
    pub(super) fn resume_marches(
        &mut self,
        ready: Vec<(EntityId, Resume)>,
        changed: &mut Vec<EntityId>,
    ) {
        self.route_metrics.resuming_units += ready.len() as u64;
        let mut batches: Vec<Vec<(EntityId, Resume)>> = Vec::new();
        // Which of the orders asked about still march. Order 0 never does.
        let mut asked: Vec<u32> = ready
            .iter()
            .map(|(_, resume)| resume.marker.order_id)
            .filter(|&id| id != 0)
            .collect();
        asked.sort_unstable();
        asked.dedup();
        let marching: BTreeSet<u32> = if asked.is_empty() {
            BTreeSet::new()
        } else {
            self.formations.marching_orders(&asked)
        };
        let mut last = BTreeMap::new();
        for (id, resume) in ready {
            let at = match self.returning_march(id, resume, &marching) {
                Some(key) => {
                    let i = last.entry(key).or_insert(batches.len());
                    if *i < batches.len()
                        && Self::validate_group_order_size(batches[*i].len() + 1).is_err()
                    {
                        *i = batches.len();
                    }
                    *i
                }
                None => batches.len(),
            };
            if at == batches.len() {
                batches.push(Vec::new());
            }
            batches[at].push((id, resume));
        }
        for batch in batches {
            changed.extend(batch.iter().map(|(id, _)| *id));
            if batch.len() > 1 && self.reform_march(&batch) {
                continue;
            }
            for (id, resume) in batch {
                self.resume_one(id, resume);
            }
        }
    }

    fn reform_march(&mut self, batch: &[(EntityId, Resume)]) -> bool {
        let (leader, resume) = batch[0];
        let player = self.units[self.lookup[&leader]].state.player;
        let ids = batch.iter().map(|(id, _)| *id).collect::<Vec<_>>();
        let tails: Vec<_> = ids
            .iter()
            .filter_map(|id| Some((*id, self.move_queues.remove(id)?)))
            .collect();
        let formed = self
            .issue_formation_move(
                player,
                &ids,
                resume.form,
                resume.marker.position,
                false,
                true,
            )
            .is_ok();
        if formed {
            if let Some(order) = Self::one_order(batch) {
                self.keep_places(batch, order);
            }
            self.set_formation_marker(leader, resume.marker);
            if resume.after_building {
                self.continue_formation_after_building(leader);
            }
            self.route_metrics.reformed_units += ids.len() as u64;
            self.route_metrics.reformed_groups += 1;
        }
        // Each member still owns the original continuation. A refused
        // shared leg leaves the tails intact for individual admission.
        for (id, mut queue) in tails {
            queue.continuing_after_building |= formed && resume.after_building;
            self.move_queues.insert(id, queue);
        }
        formed
    }

    /// The order all `men` march under, if it is one. Places of two orders
    /// may lie on the same ground.
    pub(in crate::game_world::formation) fn one_order(
        men: &[(EntityId, Resume)],
    ) -> Option<MovementWaypoint> {
        let marker = men.first()?.1.marker;
        (marker.order_id != 0 && men.iter().all(|(_, r)| r.marker == marker)).then_some(marker)
    }

    /// The men of `order`, just made one group: everyone goes to the place he
    /// had, as he does alone (`resume_one`). An army that comes back in parts
    /// would otherwise lay out each about its marker, one on top of the other.
    pub(in crate::game_world::formation) fn keep_places(
        &mut self,
        men: &[(EntityId, Resume)],
        order: MovementWaypoint,
    ) {
        // Men who broke a wall on the way all come back to the marker itself:
        // they have no places yet and form up afresh.
        let places: BTreeSet<_> = men.iter().map(|(_, r)| (r.slot.x, r.slot.y)).collect();
        if places.len() < men.len() {
            return;
        }
        let Some(leader) = self.units[self.lookup[&men[0].0]].formation else {
            return;
        };
        // On the way to a wall it has to break, it forms up before the wall.
        let whole_way = |group: &Group| group.destination == order.position;
        if !self.formations.get(&leader).is_some_and(whole_way) {
            return;
        }
        let Some(mut group) = self.formations.remove(&leader) else {
            return;
        };
        for (id, resume) in men {
            let kind = self.units[self.lookup[id]].state.kind;
            if let Some(at) = group.member_index(*id)
                && self.body_position_clear(kind, resume.slot)
            {
                let about = slots::start_offset(group.heading, group.destination, resume.slot);
                group.members[at].goal = resume.slot;
                group.members[at].offset = about;
            }
        }
        group.laid_out();
        group.direct = self.direct_order(group.anchor, group.destination, &group);
        self.formations.insert(leader, group);
    }
}

#[cfg(test)]
mod tests;
