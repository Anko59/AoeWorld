//! Per-unit tallies behind the bottom panel's record. Owner-only: the server
//! sums them for a selection. Each counter is bumped where the hit or kill
//! already happens; nothing scans the world per tick.
use crate::{GameWorld, UnitKind};
use aoe_core::EntityId;
use std::collections::BTreeMap;

/// What one unit has dealt and suffered, and whom it has killed. Kills and
/// razes already have observed totals in `CombatRecord`; these add the
/// damage and the kill's victim kind.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub(crate) struct UnitTally {
    /// Damage dealt and taken, in quarters of a hit point.
    pub(crate) dealt: u64,
    pub(crate) taken: u64,
    /// Units killed, by victim kind code (`UnitKind as u16`).
    pub(crate) kills: BTreeMap<u16, u32>,
}

/// The name a selection reports for a victim kind code.
pub(super) fn unit_kind_name(code: u16) -> String {
    UnitKind::ALL
        .iter()
        .find(|kind| **kind as u16 == code)
        .map_or_else(|| code.to_string(), |kind| format!("{kind:?}"))
}

impl GameWorld {
    /// Quarters of hit points one hit took from `target` and gave to `attacker`.
    pub(crate) fn tally_damage(&mut self, attacker: EntityId, target: EntityId, quarters: u32) {
        if quarters == 0 {
            return;
        }
        let tallies = &mut self.combat.records.tallies;
        if self.lookup.contains_key(&attacker) {
            tallies.entry(attacker).or_default().dealt += u64::from(quarters);
        }
        if self.lookup.contains_key(&target) {
            tallies.entry(target).or_default().taken += u64::from(quarters);
        }
    }

    /// A unit's death: its killer's tally takes the victim's kind, and the
    /// victim's own tally ends with it.
    pub(crate) fn tally_unit_death(
        &mut self,
        killer: Option<EntityId>,
        victim: EntityId,
        victim_kind: UnitKind,
    ) {
        self.combat.records.tallies.remove(&victim);
        if let Some(killer) = killer.filter(|id| self.lookup.contains_key(id)) {
            *self
                .combat
                .records
                .tallies
                .entry(killer)
                .or_default()
                .kills
                .entry(victim_kind as u16)
                .or_default() += 1;
        }
    }

    /// Ticks a unit has lived since its identity was made or loaded.
    pub(crate) fn unit_alive_ticks(&self, id: EntityId) -> u64 {
        let now = self.tick.0 as u32;
        let born = self
            .combat
            .records
            .born
            .get(id.0 as usize)
            .copied()
            .unwrap_or(now);
        u64::from(now.saturating_sub(born))
    }

    #[cfg(test)]
    pub(crate) fn unit_tally(&self, id: EntityId) -> Option<&UnitTally> {
        self.combat.records.tallies.get(&id)
    }
}

#[cfg(test)]
mod tests {
    use crate::{DamageKind, GameWorld, UnitKind};
    use aoe_core::{PlayerId, WorldPosition};

    #[test]
    fn a_fight_tallies_damage_both_ways_and_kills_by_victim_kind() {
        let mut w = GameWorld::new(Default::default()).unwrap();
        let (own, enemy) = (PlayerId(0), PlayerId(1));
        let pos = WorldPosition::new(512, 512);
        let winner = w.spawn_kind(own, UnitKind::Militia, pos).unwrap();
        let loser = w.spawn_kind(enemy, UnitKind::Militia, pos).unwrap();
        w.set_fog_disabled(true);
        let quarters = |w: &GameWorld, id| {
            u64::from(w.unit(id).unwrap().hp) * 4 + u64::from(w.combat.hp_quarters[id.0 as usize])
        };

        let start = quarters(&w, loser);
        w.resolve_hit((winner, own), loser, 3, 0, DamageKind::Melee, &mut vec![]);
        let dealt = start - quarters(&w, loser);
        assert!(dealt > 0);
        assert_eq!(w.unit_tally(winner).map(|t| t.dealt), Some(dealt));
        assert_eq!(w.unit_tally(loser).map(|t| t.taken), Some(dealt));

        while w.unit(loser).is_some_and(|u| u.hp > 0) {
            w.resolve_hit(
                (winner, own),
                loser,
                10_000,
                0,
                DamageKind::Melee,
                &mut vec![],
            );
        }
        // The victim's tally ends with its death; the killer keeps the kind.
        assert!(w.unit_tally(loser).is_none());
        let tally = w.unit_tally(winner).unwrap();
        assert!(tally.dealt > dealt);
        assert_eq!(tally.kills.get(&(UnitKind::Militia as u16)), Some(&1));
        let rows = w.selected_combat_records(own, &[winner]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].dealt_quarters, tally.dealt);
        assert_eq!(rows[0].count, 1);
        assert_eq!(rows[0].kills_by.get("Militia"), Some(&1));
        assert_eq!(rows[0].alive_ticks, 0);
    }
}
