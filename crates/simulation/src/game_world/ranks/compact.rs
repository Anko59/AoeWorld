//! Re-form marching files before a scenario starts. Preserve every soldier,
//! commander, wound, population, queue, formation route and destination.
//! A soldier on another assignment or guarding a different captain cannot
//! join the file. Keep active projectile endpoints and combat targets indexed.
use super::Soldier;
use crate::game_world::snapshot::{Management, SavedWork, WorldSnapshot};
use aoe_core::EntityId;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Free,
    Head,
    Separate,
}

impl WorldSnapshot {
    fn close_campaign_files(&mut self, world: &crate::GameWorld) {
        let limit = 60;
        let mut offsets = vec![u32::MAX; self.next_entity_id as usize];
        let mut places = vec![Place::Free; offsets.len()];
        let mut pin = |id: EntityId| {
            if let Some(slot) = places.get_mut(id.0 as usize) {
                *slot = Place::Head;
            }
        };
        for &id in &world.ranks.primary {
            pin(id);
        }
        for projectile in &self.projectiles {
            pin(projectile.attacker);
            pin(projectile.target);
        }
        for (i, u) in self.units.iter().enumerate() {
            if let Some(target) = u.unit.attack_target {
                pin(target);
            }
            if let Some(slot) = offsets.get_mut(u.unit.id.0 as usize) {
                *slot = i as u32;
            }
        }
        // A guard cannot follow anyone else or carry unrelated followers
        // into the Castle roster. Keep individual flags separate too.
        for &id in self
            .vassal_released
            .iter()
            .chain(self.castle_guards.iter().map(|(id, _, _)| id))
        {
            if let Some(slot) = places.get_mut(id.0 as usize) {
                *slot = Place::Separate;
            }
        }
        let mut joined = vec![false; self.units.len()];
        let mut heads: Vec<usize> = Vec::new();
        for group in &mut self.formations {
            heads.clear();
            group.members.retain(|id| {
                let Some(&j) = offsets.get(id.0 as usize) else {
                    return true;
                };
                let j = j as usize;
                let Some(record) = self.units.get(j) else {
                    return true;
                };
                let unit = record.unit;
                let limit = if unit.kind.is_siege() && unit.kind != crate::UnitKind::Petard {
                    limit.min(12)
                } else {
                    limit
                };
                let Some(Management::Ranks { soldiers, .. }) = &record.management else {
                    return true;
                };
                if joined[j]
                    || places[id.0 as usize] == Place::Separate
                    || unit.attack_target.is_some()
                    || record.garrison_in.is_some()
                    || record.embarked_in.is_some()
                    || record.garrison_order.is_some()
                    || !record.queue.is_empty()
                    || unit.auto_scout
                    || unit.hp == 0
                    || record.patrol.is_some()
                    || record.swing_started.is_some()
                    || soldiers.len() + 1 >= limit
                {
                    return true;
                }
                let candidate = heads.iter().rev().copied().find(|&h| {
                    let lead = &self.units[h];
                    let Some(Management::Ranks { soldiers: file, .. }) = &lead.management else {
                        return false;
                    };
                    let leader = lead.unit;
                    file.len() + 2 + soldiers.len() <= limit
                        && unit.kind == leader.kind
                        && unit.upgrade_origin == leader.upgrade_origin
                        && unit.player == leader.player
                        && unit.stance == leader.stance
                        && unit.max_hp == leader.max_hp
                        && lead.captain_controller == record.captain_controller
                        && unit.position.x.abs_diff(leader.position.x) <= 6 * 1024
                        && unit.position.y.abs_diff(leader.position.y) <= 6 * 1024
                });
                let Some(h) =
                    candidate.filter(|_| !unit.sergeant && places[id.0 as usize] == Place::Free)
                else {
                    heads.push(j);
                    return true;
                };
                let Some(Management::Ranks { soldiers, .. }) = self.units[j].management.take()
                else {
                    return true;
                };
                let next_hit = self.units[j].next_hit_tick;
                let lead = &mut self.units[h];
                let Some(Management::Ranks { soldiers: file, .. }) = &mut lead.management else {
                    unreachable!()
                };
                lead.next_hit_tick = lead.next_hit_tick.max(next_hit);
                for (id, wounds) in std::iter::once((unit.id, unit.max_hp.saturating_sub(unit.hp)))
                    .chain(soldiers.into_iter().map(|s| (s.id, s.wounds)))
                {
                    file.push(Soldier {
                        wounds,
                        ..Soldier::new(id, file.len() as i32 + 1)
                    });
                }
                joined[j] = true;
                false
            });
        }
        {
            // Different wings of the same march may have slightly different
            // layout destinations. Group only adjacent soldiers whose goals
            // occupy the same sector. Preserve the command of the head.
            let mut wings = vec![None; self.units.len()];
            for g in &self.formations {
                for &id in &g.members {
                    if let Some(&j) = offsets.get(id.0 as usize)
                        && let Some(slot) = wings.get_mut(j as usize)
                    {
                        *slot = Some((
                            g.form as u8,
                            g.attack_move,
                            g.destination,
                            g.queue.is_empty(),
                            g.pace_limit,
                        ));
                    }
                }
            }
            // Only indexed by key, never iterated. Look on both sides of
            // cell edges so crossing one doesn't split a column of soldiers.
            let mut files = std::collections::HashMap::<_, (usize, usize)>::new();
            for j in 0..self.units.len() {
                let r = &self.units[j];
                let u = r.unit;
                if joined[j] || places[u.id.0 as usize] == Place::Separate {
                    continue;
                }
                let Some(Management::Ranks { soldiers, .. }) = &r.management else {
                    continue;
                };
                if u.hp == 0
                    || u.auto_scout
                    || !r.queue.is_empty()
                    || r.patrol.is_some()
                    || r.garrison_in.is_some()
                    || r.embarked_in.is_some()
                    || r.garrison_order.is_some()
                    || r.build.is_some()
                    || r.hunt.is_some()
                    || !matches!(&r.gather, SavedWork::Idle)
                    || r.transform_until.is_some()
                {
                    continue;
                }
                let limit = if u.kind.is_siege() && u.kind != crate::UnitKind::Petard {
                    limit.min(12)
                } else {
                    limit
                };
                if soldiers.len() + 1 >= limit {
                    continue;
                }
                // Only on a load, before any client has selections. Preserve
                // exact destinations for people. New player orders never fold.
                let human = world.vision.human_seats.contains(&u.player);
                let sector = if human { 1 } else { 16384 };
                let order = match wings[j] {
                    Some((form, attack, goal, true, pace)) => {
                        (form, attack, goal.x / sector, goal.y / sector, pace)
                    }
                    Some(_) => {
                        continue;
                    }
                    None if u.attack_target.is_some() => (u8::MAX - 1, true, 0, 0, None),
                    None => match (r.scalar_attack_move, r.move_to) {
                        (Some(at), _) => (u8::MAX, true, at.x, at.y, None),
                        (_, Some(at)) => (u8::MAX, false, at.x, at.y, None),
                        _ => (u8::MAX - 1, false, 0, 0, None),
                    },
                };
                let radius = if u.attack_target.is_some() {
                    2048
                } else if human {
                    6144
                } else {
                    10240
                };
                let cell = (u.position.x / radius, u.position.y / radius);
                let key = (
                    u.player,
                    (u.kind as usize, u.upgrade_origin.map(|root| root as u16)),
                    u.stance as u8,
                    u.max_hp,
                    r.captain_controller,
                    order,
                    u.attack_target,
                    r.swing_started,
                    r.scalar_attack_move.map(|p| (p.x, p.y)),
                );
                let next = soldiers.len() + 1;
                let pinned = u.sergeant || places[u.id.0 as usize] == Place::Head;
                let slot = if pinned {
                    None
                } else {
                    [
                        (0, 0),
                        (0, 1),
                        (0, -1),
                        (-1, 0),
                        (1, 0),
                        (-1, -1),
                        (1, -1),
                        (-1, 1),
                        (1, 1),
                    ]
                    .into_iter()
                    .map(|(x, y)| (cell.0 + x, cell.1 + y))
                    .find(|&at| {
                        let Some(&(h, used)) = files.get(&(key, at)) else {
                            return false;
                        };
                        let head = self.units[h].unit;
                        used + next <= limit
                            && u.position.x.abs_diff(head.position.x) <= radius as u32
                            && u.position.y.abs_diff(head.position.y) <= radius as u32
                    })
                };
                let Some((h, used)) = slot.and_then(|slot| files.get_mut(&(key, slot))) else {
                    files.insert((key, cell), (j, next));
                    continue;
                };
                let Some(Management::Ranks { soldiers, .. }) = self.units[j].management.take()
                else {
                    unreachable!()
                };
                let hit = self.units[j].next_hit_tick;
                let lead = &mut self.units[*h];
                let Some(Management::Ranks { soldiers: file, .. }) = &mut lead.management else {
                    unreachable!()
                };
                lead.next_hit_tick = lead.next_hit_tick.max(hit);
                for (id, wounds) in std::iter::once((u.id, u.max_hp.saturating_sub(u.hp)))
                    .chain(soldiers.into_iter().map(|s| (s.id, s.wounds)))
                {
                    file.push(Soldier {
                        wounds,
                        ..Soldier::new(id, file.len() as i32 + 1)
                    });
                }
                joined[j] = true;
                *used += next;
            }
            for group in &mut self.formations {
                group.members.retain(|id| {
                    offsets
                        .get(id.0 as usize)
                        .and_then(|&j| joined.get(j as usize))
                        .is_none_or(|&b| !b)
                });
            }
            self.formations.retain(|g| !g.members.is_empty());
        }
        self.units
            .retain(|r| !joined[offsets[r.unit.id.0 as usize] as usize]);
    }
}

impl WorldSnapshot {
    /// A large campaign can form files out of the people already enlisted.
    /// No new soldiers, changes of ownership, grants or population changes.
    pub(crate) fn assemble_campaign(&mut self, world: &crate::GameWorld) {
        if self.units.len() < 450_000 || world.vision.human_seats.is_empty() {
            return;
        }
        self.assemble_marching_files(world);
    }

    pub(in crate::game_world) fn assemble_marching_files(&mut self, world: &crate::GameWorld) {
        let size = self
            .units
            .iter()
            .find_map(|r| match &r.management {
                Some(Management::Ranks { size, .. }) => Some(*size),
                _ => None,
            })
            .unwrap_or(10);
        let before = self.all_unit_count();
        for r in &mut self.units {
            let u = r.unit;
            if r.management.is_none()
                && r.garrison_in.is_none()
                && r.embarked_in.is_none()
                && r.garrison_order.is_none()
                && r.hunt.is_none()
                && r.build.is_none()
                && matches!(&r.gather, SavedWork::Idle)
                && r.transform_until.is_none()
                && (r.captain_order_tick.is_none() || !world.vision.human_seats.contains(&u.player))
                && world.ranks_eligible(&u)
            {
                r.management = Some(Management::Ranks {
                    size,
                    soldiers: Vec::new(),
                });
            }
        }
        self.close_campaign_files(world);
        for r in &mut self.units {
            if matches!(&r.management,Some(Management::Ranks {soldiers,..}) if soldiers.is_empty())
            {
                r.management = None;
            }
        }
        assert_eq!(before, self.all_unit_count());
    }
}
