//! When an army finishes a fight, nearby soldiers who
//! still have the same march need only one carrier. The order id is the
//! original player's selection. It is never enough on its own, since the
//! same selection can have acquired personal orders in the meantime.
use super::rejoin::Marches;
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

/// Soldiers of one march, or a single soldier with none.
type Batch = (Option<March>, Vec<(EntityId, Resume)>);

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
        // Keep close final approaches on their own slots. A common march
        // lays out fresh slots about the shared marker.
        let at = unit.position.tile_floor();
        let goal = marker.position.tile_floor();
        let reach = |p: TileCoord| p.x.abs_diff(goal.x).max(p.y.abs_diff(goal.y));
        let distant = !self.vision.human_seats.is_empty()
            && !self.vision.human_seats.contains(&unit.player)
            && !self.watched_tile(at)
            && !self.watched_tile(goal);
        // Soldiers whose own order still marches, too far ahead to rejoin,
        // walk to its slots: never a second group laid out about the marker.
        // Regrouped marches carry order 0, which never names a live march.
        let live = marker.order_id != 0 && marching.contains(&marker.order_id);
        if live || (!distant && (marker.order_id == 0 || reach(at) < 16)) {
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
        if ready.is_empty() {
            return;
        }
        self.route_metrics.resuming_units += ready.len() as u64;
        // Which of the orders asked about still march. Order 0 never does.
        let mut asked: Vec<u32> = ready
            .iter()
            .flat_map(|(id, resume)| {
                let queue = self.move_queues.get(id).into_iter();
                let later = queue.flat_map(|queue| queue.pending.iter().map(|leg| leg.order_id));
                std::iter::once(resume.marker.order_id).chain(later)
            })
            .filter(|&id| id != 0)
            .collect();
        asked.sort_unstable();
        asked.dedup();
        let found = if asked.is_empty() {
            BTreeMap::new()
        } else {
            self.formations.marching_orders(&asked)
        };
        let marching: BTreeSet<u32> = found.keys().map(|&(order, _)| order).collect();
        let mut marches = Marches::new();
        for ((order, leader), joinable) in found {
            if joinable {
                marches.entry(order).or_default().push(leader);
            }
        }
        let ready = self.rejoin_marches(ready, &marches, changed);
        let mut batches: Vec<Batch> = Vec::new();
        let mut last = BTreeMap::new();
        for (id, resume) in ready {
            let key = self.returning_march(id, resume, &marching);
            let at = match key {
                Some(key) => {
                    let i = last.entry(key).or_insert(batches.len());
                    if *i < batches.len()
                        && Self::validate_group_order_size(batches[*i].1.len() + 1).is_err()
                    {
                        *i = batches.len();
                    }
                    *i
                }
                None => batches.len(),
            };
            if at == batches.len() {
                batches.push((key, Vec::new()));
            }
            batches[at].1.push((id, resume));
        }
        let mut formed = false;
        for (key, mut batch) in batches {
            // A batch before this one may have just formed the same march up.
            if formed {
                batch = self.rejoin_marches(batch, &marches, changed);
            }
            changed.extend(batch.iter().map(|(id, _)| *id));
            // The first soldier ready starts the march its comrades join.
            let shared = key.is_some_and(|march| march.order_id != 0);
            if (batch.len() > 1 || (shared && !batch.is_empty())) && self.reform_march(&batch) {
                let (leader, resume) = batch[0];
                formed = true;
                if resume.marker.order_id != 0 {
                    let leaders = marches.entry(resume.marker.order_id).or_default();
                    leaders.push(leader);
                }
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
        let mut tails: Vec<_> = ids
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
            self.set_formation_marker(leader, resume.marker);
            if tails.len() == ids.len() {
                self.share_tail(leader, &mut tails);
            }
            if resume.after_building {
                self.continue_formation_after_building(leader);
            }
            self.route_metrics.reformed_units += ids.len() as u64;
            self.route_metrics.reformed_groups += 1;
        }
        // Each member still owns the original continuation. A refused
        // shared leg leaves the tails intact for individual admission.
        for (id, mut queue) in tails {
            if queue.pending.is_empty() && !queue.continuing_after_building {
                continue;
            }
            queue.continuing_after_building |= formed && resume.after_building;
            self.move_queues.insert(id, queue);
        }
        formed
    }

    /// Waypoints every soldier still has from the same orders are the
    /// army's: it goes on to them together, not one by one.
    fn share_tail(&mut self, leader: EntityId, tails: &mut [(EntityId, PlayerMoveQueue)]) {
        let Some(group) = self.formations.get_mut(&leader) else {
            return;
        };
        while let Some(leg) = tails[0].1.pending.front().copied()
            && leg.order_id != 0
            && tails
                .iter()
                .all(|(_, queue)| queue.pending.front() == Some(&leg))
        {
            group.queue.push_back(leg);
            group.direct = false;
            for (_, queue) in tails.iter_mut() {
                queue.pending.pop_front();
            }
        }
    }
}

#[cfg(test)]
mod tests;
