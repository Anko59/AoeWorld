//! When an army finishes a fight, nearby soldiers who
//! still have the same march need only one carrier. The order id is the
//! original player's selection. It is never enough on its own, since the
//! same selection can have acquired personal orders in the meantime.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct March {
    player: PlayerId,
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
        if unit.kind.is_naval()
            || matches!(
                unit.kind,
                UnitKind::Villager
                    | UnitKind::Steward
                    | UnitKind::Vassal
                    | UnitKind::Governor
                    | UnitKind::Abbot
                    | UnitKind::Ranger
                    | UnitKind::Captain
                    | UnitKind::Merchant
                    | UnitKind::Pioneer
                    | UnitKind::Chancellor
                    | UnitKind::Marshal
                    | UnitKind::Admiral
                    | UnitKind::Spymaster
                    | UnitKind::HighChaplain
                    | UnitKind::MasterOfCoin
            )
        {
            return None;
        }
        // Keep close final approaches and far-flung outliers on their own
        // slots. A common march lays out fresh slots about the shared marker.
        let at = unit.position.tile_floor();
        let goal = marker.position.tile_floor();
        let slot = resume.slot.tile_floor();
        let reach = |p: TileCoord| p.x.abs_diff(goal.x).max(p.y.abs_diff(goal.y));
        let distant = !self.vision.human_seats.is_empty()
            && !self.vision.human_seats.contains(&unit.player)
            && !self.watched_tile(at)
            && !self.watched_tile(goal);
        // Soldiers whose own order still marches rejoin its slots, never a
        // second group laid out about the same marker.
        // Regrouped marches carry order 0, which never names a live march.
        let live = marker.order_id != 0 && marching.contains(&marker.order_id);
        if live || (!distant && (marker.order_id == 0 || reach(at) < 16 || reach(slot) > 16)) {
            return None;
        }
        Some(March {
            player: unit.player,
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
        let marching: BTreeSet<u32> = self
            .formations
            .iter()
            .map(|(_, group)| group.marker.order_id)
            .collect();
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
                Formation::Box,
                resume.marker.position,
                false,
                true,
            )
            .is_ok();
        if formed {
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
}

#[cfg(test)]
mod tests;
