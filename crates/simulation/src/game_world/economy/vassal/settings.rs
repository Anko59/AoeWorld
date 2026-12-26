use super::*;
use crate::Stockpile;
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

    pub(super) fn reserve(self, income: [u64; 4]) -> Stockpile {
        // Shift the fixed reserve by the same percentage of local deliveries
        // and twice the base. At 50% the reserve is exactly the existing fixed
        // amount. At 100% all available stock can fund construction.
        let protect = |base: u32, income: u64| {
            let scale = i128::from(50 - i32::from(self.speed));
            let reserve =
                i128::from(base) + (2 * i128::from(base) + i128::from(income)) * scale / 100;
            reserve.clamp(0, i128::from(u32::MAX)) as u32
        };
        let [food, wood, gold, stone] = income;
        Stockpile {
            food: protect(200, food),
            wood: protect(200, wood),
            gold: protect(100, gold),
            stone: protect(200, stone),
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
    /// The soldiers their owner took from a Vassal, for a save.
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
