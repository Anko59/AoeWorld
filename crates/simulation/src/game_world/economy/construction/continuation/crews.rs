//! Split a player's repeated placements. The ordinary task and its queue
//! remain the complete order, including across a save or a cancelled site.
use super::*;
use crate::game_world::movement_step::slots::footprint_distance_squared as gap;

struct Site {
    id: EntityId,
    rect: TileRect,
    left: u64,
    hands: usize,
    room: usize,
    need: usize,
}

impl Site {
    // A staffed site earns hands + 2 each tick. Start empty sites first,
    // then shorten the longest projected job. Compare fractions exactly.
    fn before(&self, other: &Self) -> bool {
        if (self.hands == 0) != (other.hands == 0) {
            return self.hands == 0;
        }
        let a = u128::from(self.left) * (other.hands + 2) as u128;
        let b = u128::from(other.left) * (self.hands + 2) as u128;
        a > b || (a == b && self.id < other.id)
    }
}

fn ordinary(kind: BuildingKind) -> bool {
    !kind.is_barrier()
        && !matches!(
            kind,
            BuildingKind::Farm | BuildingKind::FishTrap | BuildingKind::Bridge | BuildingKind::Road
        )
}

impl GameWorld {
    fn crew_order(&self, worker: EntityId) -> Option<Vec<EntityId>> {
        let task = self.economy.builders.get(&worker)?;
        if task.works_repair || self.unit(worker)?.kind != UnitKind::Villager {
            return None;
        }
        let mut ids = task.queue.clone();
        ids.push(task.building);
        ids.sort_unstable();
        ids.retain(|id| {
            self.economy
                .buildings
                .get(id)
                .is_some_and(|b| !b.is_complete())
        });
        Some(ids)
    }

    pub(in super::super) fn spread_crew(&mut self, builders: &[EntityId]) {
        let Some(ids) = self.crew_order(builders[0]) else {
            return;
        };
        // A changed selection may include villagers with private orders.
        // Never borrow a foundation from somebody else's queue.
        if ids.len() < 2
            || builders[1..]
                .iter()
                .any(|&id| self.crew_order(id).as_ref() != Some(&ids))
        {
            return;
        }
        let mut sites = Vec::with_capacity(ids.len());
        for id in ids {
            let Some(b) = self.building(id) else { return };
            if !ordinary(b.kind) {
                return;
            }
            sites.push(Site {
                id,
                rect: b.footprint,
                left: b.work_total.saturating_sub(b.work_done),
                hands: self.economy.builders.assigned_count(id),
                need: 0,
                room: self.site_room(UnitKind::Villager, b.footprint),
            });
        }
        let mut free = Vec::with_capacity(builders.len());
        for &worker in builders {
            let old = self.economy.builders[&worker].building;
            let Ok(index) = sites.binary_search_by_key(&old, |s| s.id) else {
                return;
            };
            sites[index].hands -= 1;
            let Some(unit) = self.unit(worker) else {
                return;
            };
            free.push((worker, unit.position));
        }
        for _ in builders {
            let Some(site) = sites
                .iter_mut()
                .filter(|s| s.hands < s.room)
                .reduce(|a, b| if a.before(b) { a } else { b })
            else {
                break;
            };
            site.hands += 1;
            site.need += 1;
        }
        // Small crews pick their nearest hands first. Partition once per
        // site instead of comparing every villager with every other one.
        sites.sort_unstable_by_key(|s| (s.need, s.id));
        for site in sites.into_iter().filter(|s| s.need > 0) {
            if site.need < free.len() {
                free.select_nth_unstable_by_key(site.need, |&(id, at)| (gap(at, site.rect), id));
            }
            for (worker, _) in free.drain(..site.need) {
                let task = &self.economy.builders[&worker];
                if task.building == site.id {
                    continue;
                }
                let mut queue = task.queue.clone();
                let Some(slot) = queue.iter().position(|&id| id == site.id) else {
                    continue;
                };
                queue[slot] = task.building;
                // Refused approaches leave the original job intact.
                if self.assign_builders(&[worker], |_| site.id)
                    && let Some(task) = self.economy.builders.get_mut(&worker)
                {
                    task.queue = queue;
                }
            }
        }
    }

    // Workers on different sites of a split order each have the other's
    // site queued. A lone builder still follows its explicit click order.
    pub(super) fn nearest_shared(&self, worker: EntityId, old: EntityId, queue: &mut [EntityId]) {
        if queue.len() < 2 {
            return;
        }
        let Some(unit) = self.unit(worker) else {
            return;
        };
        if !self.vision.human_seats.contains(&unit.player)
            || unit.kind != UnitKind::Villager
            || !self
                .economy
                .buildings
                .get(&old)
                .is_some_and(|b| ordinary(b.kind))
        {
            return;
        }
        let Some(peer) = queue
            .iter()
            .filter_map(|site| self.economy.builders.members.get(site))
            .flat_map(|ids| ids.iter())
            .map(|id| &self.economy.builders[id])
            .find(|task| task.queue.contains(&old))
        else {
            return;
        };
        // A later click by this worker alone stays behind the shared order.
        let mut common = peer
            .queue
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        common.insert(peer.building);
        let count = queue
            .iter()
            .take_while(|id| {
                common.contains(*id)
                    && self
                        .economy
                        .buildings
                        .get(id)
                        .is_none_or(|b| ordinary(b.kind))
            })
            .count();
        let shared = &mut queue[..count];
        shared.sort_by_cached_key(|&id| {
            self.economy
                .buildings
                .get(&id)
                .filter(|b| !b.is_complete())
                .map(|b| {
                    let full = self.economy.builders.assigned_count(id)
                        >= self.site_room(unit.kind, b.footprint);
                    (full, gap(unit.position, b.footprint), id)
                })
        });
    }
}
