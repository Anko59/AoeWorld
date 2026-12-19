//! Observational counters: no clock, entity history, or idle-tick work.
//! Excluded from the gameplay hash: these never influence future simulation.
mod observation;
use crate::GameWorld;
use aoe_core::PlayerId;
pub use observation::DamageObservation;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CombatTelemetry {
    pub melee_hits: u64,
    pub ranged_hits: u64,
    pub deaths: u64,
}

#[derive(Debug, Default)]
pub(super) struct Telemetry {
    /// Damaging naval weapon impacts on player units and buildings since load.
    pub(super) naval_weapon_hits: u64,
    observed: Option<Vec<DamageObservation>>,
    events: VecDeque<(u64, CombatTelemetry)>,
    owners: Owners,
}

/// Cumulative diagnostics since world creation or load. Compare hits with
/// the sum of combat steps. Wildlife and stale targets have no receiving seat.
/// Value is the lost unit's resource price, counted once in each direction.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct OwnerLoad {
    pub route_searches: u64,
    pub route_work: u64,
    pub hits: u64,
    pub hits_taken: u64,
    pub kills: u64,
    pub losses: u64,
    pub value_destroyed: u64,
    pub value_lost: u64,
}

#[derive(Debug)]
struct Owners(Vec<OwnerLoad>);

impl Default for Owners {
    fn default() -> Self {
        Self(vec![
            OwnerLoad::default();
            crate::WorldLimits::default().players
        ])
    }
}

impl GameWorld {
    /// Grow only during placement or restore, never while charging work.
    pub(in crate::game_world) fn register_load_owner(&mut self, player: PlayerId) {
        let owners = &mut self.combat.telemetry.owners.0;
        let size = usize::from(player.0) + 1;
        if owners.len() < size {
            owners.resize(size, OwnerLoad::default());
        }
    }

    pub(in crate::game_world) fn register_saved_owners(&mut self, saved: &crate::WorldSnapshot) {
        // A projectile can outlive its shooter and the shooter's economy row.
        let owners = saved
            .units
            .iter()
            .map(|u| u.unit.player)
            .chain(saved.buildings.iter().map(|b| b.player))
            .chain(saved.projectiles.iter().map(|p| p.player));
        if let Some(last) = owners.max() {
            self.register_load_owner(last);
        }
    }

    pub(in crate::game_world) fn update_load(
        &mut self,
        player: PlayerId,
        charge: impl FnOnce(&mut OwnerLoad),
    ) {
        if let Some(row) = self
            .combat
            .telemetry
            .owners
            .0
            .get_mut(usize::from(player.0))
        {
            charge(row);
        }
    }

    pub fn owner_load(&self, player: PlayerId) -> OwnerLoad {
        self.combat
            .telemetry
            .owners
            .0
            .get(usize::from(player.0))
            .copied()
            .unwrap_or_default()
    }

    pub(in crate::game_world) fn naval_weapon_hits(&self) -> u64 {
        self.combat.telemetry.naval_weapon_hits
    }

    /// Resolved hits and deaths of player units/buildings over the last sixty
    /// simulation seconds. Wildlife targets are excluded. Read cost is at most one
    /// small counter per tick in that minute, independent of entity count.
    pub fn combat_telemetry(&self) -> CombatTelemetry {
        let mut total = CombatTelemetry::default();
        let span = u64::from(self.config.tick_hz) * 60;
        for (tick, counts) in &self.combat.telemetry.events {
            if self.tick.0.saturating_sub(*tick) < span {
                total.melee_hits += counts.melee_hits;
                total.ranged_hits += counts.ranged_hits;
                total.deaths += counts.deaths;
            }
        }
        total
    }

    /// Match lifetime kills/losses; they survive corpse and building removal.
    pub fn player_combat_totals(&self, player: PlayerId) -> (u64, u64) {
        let owner = self.owner_load(player);
        (owner.kills, owner.losses)
    }

    pub(in crate::game_world) fn record_combat_hit(
        &mut self,
        attacker: Option<PlayerId>,
        victim: PlayerId,
        ranged: bool,
        killed: bool,
    ) {
        let now = self.tick.0;
        let span = u64::from(self.config.tick_hz) * 60;
        let telemetry = &mut self.combat.telemetry;
        while telemetry
            .events
            .front()
            .is_some_and(|(tick, _)| now.saturating_sub(*tick) >= span)
        {
            telemetry.events.pop_front();
        }
        if telemetry.events.back().is_none_or(|(tick, _)| *tick != now) {
            telemetry
                .events
                .push_back((now, CombatTelemetry::default()));
        }
        if let Some((_, counts)) = telemetry.events.back_mut() {
            counts.melee_hits += u64::from(!ranged);
            counts.ranged_hits += u64::from(ranged);
            counts.deaths += u64::from(killed);
        }
        self.update_load(victim, |row| row.hits_taken += 1);
        if killed {
            self.update_load(victim, |row| row.losses += 1);
            if let Some(attacker) = attacker.filter(|player| *player != victim) {
                self.update_load(attacker, |row| row.kills += 1);
            }
        }
    }
}
