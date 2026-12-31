//! A close-order file shares its orders, route, weapon clock, and fog reveal.
//! Each soldier has an independent id, formation place and health. Entering a
//! detailed view breaks the file out into the ordinary spatial and order indices.
mod compact;
#[cfg(test)]
mod tests;
use super::{GameUnit, GameWorld, UnitKind, UnitTask};
use aoe_core::{EntityId, Formation, TileRect, WorldPosition};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Soldier {
    pub id: EntityId,
    pub wounds: u16,
    pub dx: i16,
    pub dy: i16,
}

impl Soldier {
    fn new(id: EntityId, slot: i32) -> Self {
        // Square spiral, starting to the east. Do not shift the file when
        // casualties open a hole. Reserve the middle for the commander.
        let r = ((slot as u32).isqrt() as i32 + 1) / 2;
        let edge = 2 * r;
        let k = slot - (edge - 1).pow(2);
        let t = (k % edge) + 1 - r;
        let (x, y) = match k / edge {
            0 => (r, t),
            1 => (-t, r),
            2 => (-r, -t),
            _ => (t, -r),
        };
        Self {
            id,
            wounds: 0,
            dx: (x * 540) as i16,
            dy: (y * 540) as i16,
        }
    }
    fn in_file(self, head: GameUnit) -> GameUnit {
        GameUnit {
            id: self.id,
            hp: head.max_hp.saturating_sub(self.wounds).max(1),
            sergeant: false,
            auto_scout: false,
            ..head
        }
    }

    pub(super) fn project(self, head: GameUnit) -> GameUnit {
        let offset = |p: WorldPosition| {
            WorldPosition::new(
                p.x.saturating_add(i32::from(self.dx)),
                p.y.saturating_add(i32::from(self.dy)),
            )
        };
        GameUnit {
            position: offset(head.position),
            previous_position: offset(head.previous_position),
            ..self.in_file(head)
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Ranks {
    slots: Vec<u32>,
    primary: std::collections::BTreeSet<EntityId>,
    files: Vec<Vec<Soldier>>,
    free: Vec<usize>,
    pub(super) size: u16,
    pub(super) alive: usize,
    /// Sum of followers sharing their leader's position at movement start.
    pub(super) soldier_ticks: u64,
}

impl Ranks {
    #[inline]
    fn index(&self, id: EntityId) -> Option<usize> {
        self.slots
            .get(id.0 as usize)?
            .checked_sub(1)
            .map(|v| v as usize)
    }
    #[inline]
    pub(super) fn get(&self, id: EntityId) -> &[Soldier] {
        self.index(id).map_or(&[], |i| self.files[i].as_slice())
    }
    #[inline]
    pub(super) fn count(&self, id: EntityId) -> u32 {
        self.get(id).len() as u32
    }
    pub(super) fn wound(&mut self, id: EntityId, slot: usize, wounds: u16, dead: bool) {
        let Some(i) = self.index(id) else { return };
        if dead {
            self.files[i].swap_remove(slot);
            self.alive -= 1;
            if self.files[i].is_empty() {
                self.take(id);
            }
        } else {
            self.files[i][slot].wounds = wounds;
        }
    }
    pub(super) fn put(&mut self, id: EntityId, file: Vec<Soldier>) {
        if file.is_empty() {
            return;
        }
        if self.slots.len() <= id.0 as usize {
            self.slots.resize(id.0 as usize + 1, 0);
        }
        let i = self.free.pop().unwrap_or_else(|| {
            self.files.push(Vec::new());
            self.files.len() - 1
        });
        self.alive += file.len();
        self.files[i] = file;
        self.slots[id.0 as usize] = i as u32 + 1;
    }
    pub(super) fn injured(&self, id: EntityId) -> bool {
        self.get(id).iter().any(|s| s.wounds > 0)
    }
    /// Regeneration follows the soldier, including fractional HP carried
    /// across folding into a file, an upgrade, saving and deployment.
    pub(super) fn regenerate(&mut self, head: EntityId, quarters: &mut [u8], gain: u64) -> bool {
        let Some(i) = self.index(head) else {
            return false;
        };
        let mut injured = false;
        for soldier in self.files[i].iter_mut().filter(|s| s.wounds > 0) {
            let fraction = &mut quarters[soldier.id.0 as usize];
            let missing = u64::from(soldier.wounds) * 4 - u64::from(*fraction);
            let left = missing.saturating_sub(gain);
            soldier.wounds = left.div_ceil(4) as u16;
            *fraction = (u64::from(soldier.wounds) * 4 - left) as u8;
            injured |= left != 0;
        }
        injured
    }
    pub(super) fn tend(&mut self, id: EntityId) -> Option<Soldier> {
        let i = self.index(id)?;
        let patient = self.files[i]
            .iter_mut()
            .filter(|s| s.wounds > 0)
            .max_by_key(|s| (s.wounds, std::cmp::Reverse(s.id)))?;
        patient.wounds -= 1;
        Some(*patient)
    }

    pub(super) fn take(&mut self, id: EntityId) -> Vec<Soldier> {
        let Some(i) = self.index(id) else {
            return Vec::new();
        };
        self.slots[id.0 as usize] = 0;
        self.free.push(i);
        self.alive -= self.files[i].len();
        std::mem::take(&mut self.files[i])
    }
    pub(super) fn hash_file(&self, id: EntityId, hash: &mut crate::game_world::hash::Stream<'_>) {
        let file = self.get(id);
        if file.is_empty() {
            return;
        }
        hash.update(b"ranks");
        hash.update(&self.size.to_le_bytes());
        hash.update(&(file.len() as u32).to_le_bytes());
        for soldier in file {
            hash.update(&soldier.id.0.to_le_bytes());
            hash.update(&soldier.wounds.to_le_bytes());
            hash.update(&soldier.dx.to_le_bytes());
            hash.update(&soldier.dy.to_le_bytes());
        }
    }
}

impl GameWorld {
    /// Units on the field. Closing or deploying a marching file changes the
    /// number of spatial records, never the number of soldiers.
    pub fn unit_count(&self) -> usize {
        self.units.len() + self.ranks.alive
    }

    /// Number of bodies represented by this spatial record, including the head.
    pub fn file_size(&self, head: EntityId) -> usize {
        1 + self.ranks.get(head).len()
    }

    pub(super) fn file_followers(&self, head: GameUnit) -> impl Iterator<Item = GameUnit> + '_ {
        self.ranks
            .get(head.id)
            .iter()
            .map(move |soldier| soldier.in_file(head))
    }

    /// The field roster for reports. Followers share their head's position and
    /// orders until deployment but keep their own identity and remaining health.
    pub fn field_units(&self) -> impl Iterator<Item = GameUnit> + '_ {
        self.units()
            .flat_map(|head| std::iter::once(head).chain(self.file_followers(head)))
    }

    /// Camera and selection anchors on resume must keep a spatial identity.
    pub fn preserve_campaign_primaries(&mut self, ids: impl Iterator<Item = EntityId>) {
        self.ranks.primary = ids.collect();
    }

    pub(super) fn ranks_eligible(&self, unit: &GameUnit) -> bool {
        let k = unit.kind;
        unit.hp > 0
            && k.needs_food_upkeep()
            && !k.is_naval()
            && !k.is_trader()
            && !k.is_councillor()
            && !unit.holds_relic
            && unit.task != crate::UnitTask::Deserting
            && !self.is_deserter(unit.id)
            && !matches!(
                k,
                UnitKind::Spy
                    | UnitKind::Monk
                    | UnitKind::General
                    | UnitKind::Captain
                    | UnitKind::Vassal
            )
            && !self.embarked(unit.id)
            && (k.is_trebuchet() || self.unit_state_stats(unit).attack > 0)
    }

    /// Deploy the marching files in a rectangle without advancing time or changing visibility.
    /// A replay can start both sides of a comparison with the same individual soldiers.
    pub fn deploy_view(&mut self, rect: TileRect) {
        if self.ranks.alive == 0 {
            return;
        }
        let mut heads = Vec::new();
        self.visit_units_in_rect(rect, |u| {
            if self.ranks.count(u.id) > 0 {
                heads.push(u.id)
            }
        });
        heads.sort_unstable();
        for id in heads {
            self.deploy_file(id);
        }
    }

    pub(super) fn deploy_file(&mut self, id: EntityId) {
        self.deploy_followers(id, usize::MAX, true);
    }

    /// Opens at most `limit` places of a file, the last ones first to leave
    /// it, and returns the soldiers who now stand on the map. They take up
    /// the file's orders only with `march`.
    pub(super) fn deploy_followers(
        &mut self,
        id: EntityId,
        limit: usize,
        march: bool,
    ) -> Vec<EntityId> {
        let mut file = self.ranks.take(id);
        let kept = file.len().saturating_sub(limit);
        let opened = file.split_off(kept);
        self.ranks.put(id, file);
        let file = opened;
        let mut deployed = Vec::with_capacity(file.len());
        if file.is_empty() {
            return deployed;
        }
        let index = self.lookup[&id];
        let head = self.units[index].state;
        let next_hit = self.units[index].next_hit_tick;
        let transform = self.trebuchet_transform_until(id);
        // The carrier owns the physical route. Read the player's markers
        // even for a member who has no route in its own dense slot.
        let form = self.formation(id).unwrap_or(Formation::Box);
        let pace = self.file_pace(id);
        let resume = self.offensive_resume(id);
        let mut legs = self.movement_waypoints(id);
        if legs.is_empty()
            && head.attack_target.is_none()
            && self.formation(id).is_none()
            && let Some(order) = self.movement_order(id)
        {
            legs.push(crate::MovementWaypoint::individual(
                order.destination,
                false,
            ));
        }
        let captain = self.captain_of(id);
        let detached = self.economy.captains.manual.get(&id).copied();
        let mut moving = Vec::new();
        // A blocked place stays blocked throughout deployment. Each member
        // tries its own place, then takes the next opening in a shared spiral.
        // Leave the actual diameter of a ram between adjacent places.
        let pitch = (2 * head.kind.collision_radius() + 16).max(540);
        let place = |soldier: Soldier| {
            WorldPosition::new(
                head.position
                    .x
                    .saturating_add(i32::from(soldier.dx) * pitch / 540),
                head.position
                    .y
                    .saturating_add(i32::from(soldier.dy) * pitch / 540),
            )
        };
        let mut alternatives = (1..=288).map(|k| place(Soldier::new(id, k)));
        let mut fallback = None;
        for soldier in file {
            let mut u = soldier.project(head);
            let desired = place(soldier);
            let mut own = None;
            let position = std::iter::once(desired)
                .chain(alternatives.by_ref())
                .find(|&at| {
                    let free = !self.local_position_occupied(index, at);
                    if !free && at != desired && fallback.is_some() {
                        return false;
                    }
                    if !self.interaction_static_clear(u.kind, at)
                        || !self.straight_walk_clear(u.kind, head.position, at, 12).0
                    {
                        return false;
                    }
                    fallback.get_or_insert(at);
                    if at == desired {
                        own = Some(at);
                    }
                    free
                });
            // A siege train caught between walls may still need to overlap
            // until the movers separate, just like a crowded garrison exit.
            u.position = position.or(own).or(fallback).unwrap_or(head.position);
            u.previous_position = u.position;
            u.last_hit = None;
            u.attack_target = None;
            u.task = UnitTask::Idle;
            u.moving = false;
            u.planning = false;
            self.insert_map_unit(u, next_hit);
            deployed.push(u.id);
            if let Some(until) = transform {
                self.combat.trebuchets_transforming.insert(u.id, until.0);
            }
            if let Some(g) = captain {
                self.claim_captain_unit(g, u);
            }
            if let Some(tick) = detached {
                // A manual order follows each soldier when the file opens,
                // including after restoring the order from its head.
                self.economy.captains.manual.insert(u.id, tick);
            }
            if !march {
                continue;
            }
            if let Some(target) = head.attack_target
                && self
                    .issue_attack_in_combat_phase(u.player, u.id, target)
                    .is_ok()
            {
                if let Some(attack) = self.combat.attackers.get_mut(&u.id) {
                    attack.resume = resume;
                }
                if legs.len() > 1 {
                    let queue = self.detached_waypoints(id);
                    self.move_queues.insert(u.id, queue);
                }
            } else if !legs.is_empty() {
                moving.push(u.id);
            }
        }
        if let Some(&first) = moving.first() {
            for (n, marker) in legs.into_iter().enumerate() {
                if self
                    .issue_formation_move(
                        head.player,
                        &moving,
                        form,
                        marker.position,
                        n > 0,
                        marker.attack_move,
                    )
                    .is_err()
                {
                    break;
                }
                if n == 0 {
                    self.set_formation_marker(first, marker);
                    if pace.is_some() {
                        let _ = self.issue_formation_pace(head.player, first, pace);
                    }
                }
            }
        }
        deployed
    }
}

impl Ranks {
    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{set, vector};
        vector(&self.slots)
            + set(&self.primary)
            + vector(&self.files)
            + self.files.iter().map(vector).sum::<usize>()
            + vector(&self.free)
    }
}
