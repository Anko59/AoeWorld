//! Formation posture, diagnostics and pace orders.
use super::*;

impl GameWorld {
    /// Apply a posture now, retaining an existing group's route and FIFO.
    pub fn issue_formation(
        &mut self,
        player: PlayerId,
        ids: &[EntityId],
        form: Formation,
    ) -> Result<(), EconomyError> {
        let (ids, centroid) = self.formation_members(player, ids)?;
        let carrier = self.units[self.lookup[&ids[0]]].formation.unwrap_or(ids[0]);
        if self
            .formations
            .get(&carrier)
            .is_some_and(|group| group.members.iter().map(|m| m.id).eq(ids.iter().copied()))
        {
            self.wake_parked_formation(carrier);
            let Some(mut group) = self.formations.remove(&carrier) else {
                return Err(EconomyError::UnknownEntity);
            };
            group.form = form;
            self.reset_group_detours(&mut group);
            self.assign_group_slots(&mut group);
            group.settled = false;
            self.formations.insert(carrier, group);
            for &id in &ids {
                self.vassal_player_override(id);
            }
            return Ok(());
        }
        let at = self.formation_origin(&ids, centroid)?;
        self.issue_formation_move(player, &ids, form, at, false, false)
    }
}

/// Diagnostics for the real-match probe: where a formation order of the
/// given units starts, its members' nominal speeds and the farthest slot.
#[derive(Clone, Debug)]
pub struct GroupProbe {
    pub origin: WorldPosition,
    /// Kinds of the members with their speed (subunits per tick, as a ratio).
    pub speeds: Vec<(UnitKind, (u64, u64))>,
    /// The slowest member's kind and speed: the group's nominal pace.
    pub slowest: (UnitKind, (u64, u64)),
    /// Farthest slot from the formation centre at its destination (subunits).
    pub extent: i64,
}

impl GameWorld {
    /// Everybody in the formation of `id`.
    pub(crate) fn formation_group(&self, id: EntityId) -> Option<Vec<EntityId>> {
        let leader = self.units[*self.lookup.get(&id)?].formation?;
        let members = &self.formations.get(&leader)?.members;
        Some(members.iter().map(|m| m.id).collect())
    }

    pub(crate) fn group_size(&self, leader: EntityId) -> Option<usize> {
        self.formations
            .get(&leader)
            .map(|group| group.members.len())
    }

    /// Read-only: what `issue_formation_move` would start from. Never
    /// changes state or counters.
    pub fn probe_group(
        &self,
        player: PlayerId,
        ids: &[EntityId],
        form: Formation,
    ) -> Result<GroupProbe, EconomyError> {
        let (ids, centroid) = self.formation_members(player, ids)?;
        let origin = self.formation_origin(&ids, centroid)?;
        let mut speeds = Vec::<(UnitKind, (u64, u64))>::new();
        for id in &ids {
            let kind = self.units[self.lookup[id]].state.kind;
            if !speeds.iter().any(|(k, _)| *k == kind) {
                speeds.push((kind, self.movement_speed(kind, player)));
            }
        }
        let slowest = *speeds
            .iter()
            .min_by(|a, b| {
                (u128::from(a.1.0) * u128::from(b.1.1))
                    .cmp(&(u128::from(b.1.0) * u128::from(a.1.1)))
            })
            .ok_or(EconomyError::UnknownEntity)?;
        let extent = layout::slots(form, ids.len())
            .iter()
            .map(|p| (i64::from(p.x).pow(2) + i64::from(p.y).pow(2)).isqrt())
            .max()
            .unwrap_or(0);
        Ok(GroupProbe {
            origin,
            speeds,
            slowest,
            extent,
        })
    }
}

impl GameWorld {
    /// Coordinate any ordinary player formation at a common pace (subunits
    /// per tick, as a ratio). This does not replace its route, slots or FIFO.
    pub fn issue_formation_pace(
        &mut self,
        player: PlayerId,
        id: EntityId,
        pace: Option<(u64, u64)>,
    ) -> Result<(), EconomyError> {
        let unit = self.unit(id).ok_or(EconomyError::UnknownEntity)?;
        if unit.player != player {
            return Err(EconomyError::NotOwner);
        }
        let leader = self.units[self.lookup[&id]]
            .formation
            .ok_or(EconomyError::InvalidTarget)?;
        let group = self
            .formations
            .get_mut(&leader)
            .ok_or(EconomyError::InvalidTarget)?;
        // Q32 is the ordinary formation speed representation. None releases
        // the coordination without replacing the route, slots or FIFO.
        let normalized = if let Some((n, d)) = pace {
            if n == 0 || d == 0 {
                return Err(EconomyError::InvalidTarget);
            }
            let fixed = (u128::from(n) * u128::from(FRACTION) / u128::from(d))
                .min(u128::from(u64::MAX)) as u64;
            if fixed == 0 {
                return Err(EconomyError::InvalidTarget);
            }
            Some((fixed, FRACTION))
        } else {
            None
        };
        if group.speed_limit != normalized {
            group.speed_limit = normalized;
            self.wake_parked_formation(leader);
        }
        Ok(())
    }
}
