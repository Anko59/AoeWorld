use super::*;
use serde::{Deserialize, Serialize};

/// Percentages for an active Vassal. All three retain the standard plan at 50%.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct VassalSettings {
    pub fortification: u8,
    pub roads: u8,
    pub speed: u8,
}

impl Default for VassalSettings {
    fn default() -> Self {
        Self::new(50, 50, 50)
    }
}

impl VassalSettings {
    pub const fn new(fortification: u8, roads: u8, speed: u8) -> Self {
        Self {
            fortification,
            roads,
            speed,
        }
    }

    pub const fn percentages(self) -> [u8; 3] {
        [self.fortification, self.roads, self.speed]
    }

    pub(super) fn foundation_limit(self) -> usize {
        (48 * usize::from(self.speed)).div_ceil(100)
    }

    pub(super) fn ring_radius(self) -> i32 {
        let value = i32::from(self.fortification);
        let standard = super::ring::RING;
        match value {
            0 => 0,
            1..=50 => 12 + (standard - 12) * value / 50,
            _ => standard + (VASSAL_RADIUS - standard) * (value - 50) / 100,
        }
    }

    pub(in super::super) fn crew_limits(self, villagers: usize) -> (usize, usize) {
        // Keep at least a quarter gathering. At the default the shared
        // allocator can use half the villagers, of whom up to a quarter of
        // all villagers may come from live gathering jobs.
        if villagers == 0 {
            return (0, 0);
        }
        let speed = usize::from(self.speed);
        let share = if speed <= 50 { speed } else { (speed + 50) / 2 };
        let capacity = |share: usize| (villagers * share / 100).max(1);
        (capacity(share), capacity(speed / 2))
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct VassalEffects {
    pub fortifications: [[u16; 2]; 3],
    pub ring_radius: u16,
    pub road_tiles_left: u16,
    pub surveying_roads: bool,
    pub builders: u16,
    pub builder_limit: u16,
    pub foundation_limit: u16,
}

impl GameWorld {
    pub(super) fn owned_vassal(
        &mut self,
        player: PlayerId,
        id: EntityId,
    ) -> Result<&mut Domain, EconomyError> {
        let d = self
            .economy
            .vassals
            .domains
            .get_mut(&id)
            .ok_or(EconomyError::UnknownEntity)?;
        if d.player != player {
            return Err(EconomyError::NotOwner);
        }
        Ok(d)
    }

    pub fn issue_vassal_settings(
        &mut self,
        player: PlayerId,
        id: EntityId,
        settings: VassalSettings,
    ) -> Result<(), EconomyError> {
        self.owned_vassal(player, id)?;
        if settings.percentages().into_iter().any(|value| value > 100) {
            return Err(EconomyError::InvalidVassalSettings);
        }
        self.set_castellan_intent(player, id, settings);
        self.apply_castellan_settings(id, settings);
        Ok(())
    }

    pub(super) fn apply_castellan_settings(&mut self, id: EntityId, settings: VassalSettings) {
        let tick = self.tick.0;
        let Some(d) = self.economy.vassals.domains.get_mut(&id) else {
            return;
        };
        let old = d.status.settings;
        if old != settings {
            d.inspection = 0;
        }
        d.status.settings = settings;
        if (old.fortification, old.roads) != (settings.fortification, settings.roads) {
            d.network_dirty = true;
            d.request_replan(tick);
            d.pending = None;
            self.economy.vassals.planning.remove(&id);
        }
    }
}

impl Domain {
    pub(super) fn request_replan(&mut self, at: u64) {
        self.replan_at = Some(self.replan_at.map_or(at, |earlier| earlier.min(at)));
    }
}

impl GameWorld {
    pub(in crate::game_world::economy) fn on_personal_guard(
        &self,
        player: PlayerId,
        id: EntityId,
    ) -> bool {
        self.economy.vassals.manual.contains(&id) && self.vision.human_seats.contains(&player)
    }

    /// Soldiers kept under their owner's command, for a save.
    pub(crate) fn vassal_releases(&self) -> Vec<EntityId> {
        self.economy.vassals.manual.iter().copied().collect()
    }

    /// After a load. The orders put back before this can have claimed them.
    pub(crate) fn restore_vassal_releases(&mut self, released: &[EntityId]) {
        for &id in released {
            self.release_vassal_unit(id);
            self.economy.vassals.manual.insert(id);
        }
    }
}

impl GameWorld {
    pub(in crate::game_world::economy) fn give_castle_guard(
        &mut self,
        castle: EntityId,
        soldier: EntityId,
    ) -> bool {
        let Some(vassal) = self.building(castle).and_then(|b| {
            b.garrison
                .iter()
                .find(|g| {
                    g.unit.kind == UnitKind::Vassal
                        && g.unit.hp > 0
                        && self
                            .economy
                            .vassals
                            .domains
                            .get(&g.unit.id)
                            .is_some_and(Domain::has_guard_room)
                })
                .map(|g| g.unit.id)
        }) else {
            return false;
        };
        self.assign_castle_guard(vassal, soldier)
    }

    pub(crate) fn assign_castle_guard(&mut self, vassal: EntityId, soldier: EntityId) -> bool {
        let Some(u) = self.unit(soldier) else {
            return false;
        };
        if u.hp == 0
            || self.embarked(soldier)
            || self.soldier_role(u.player, u.kind).is_none()
            || self.captain_of(soldier).is_some()
            || self.awaiting_captain(soldier)
            || self.ranger_of(soldier).is_some()
            || self.vassal_controller(soldier).is_some()
        {
            return false;
        }
        self.enlist_guard(vassal, soldier, u.player)
    }

    pub(crate) fn restore_castle_guard(&mut self, vassal: EntityId, soldier: EntityId, out: bool) {
        if self.assign_castle_guard(vassal, soldier)
            && out
            && let Some(domain) = self.economy.vassals.domains.get_mut(&vassal)
        {
            domain.sortie.insert(soldier);
        }
    }

    pub(crate) fn castle_guards(&self) -> Vec<(EntityId, EntityId, bool)> {
        self.economy
            .vassals
            .controlled
            .iter()
            .filter_map(|(&soldier, &vassal)| {
                let domain = self.economy.vassals.domains.get(&vassal)?;
                self.vision
                    .human_seats
                    .contains(&domain.player)
                    .then(|| (soldier, vassal, domain.sortie.contains(&soldier)))
            })
            .collect()
    }
}
