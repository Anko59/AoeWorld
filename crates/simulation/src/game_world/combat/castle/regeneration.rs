//! DAT regeneration (attribute 109): wounded units heal over time.
use crate::civilisation::{NativeUnitStat, native_stat_value};
use crate::{GameWorld, Tech};
use aoe_core::{EntityId, PlayerId};

impl GameWorld {
    /// Track a wounded unit of a seat that can regenerate. The pass drops
    /// it when it is healed, dead, sheltered or has no regeneration.
    pub(in crate::game_world) fn note_wounded(&mut self, player: PlayerId, id: EntityId) {
        if self.seat_has_trait(player, NativeUnitStat::Regeneration) {
            self.combat.regenerating.insert(id);
        }
    }

    /// Research that grants regeneration also heals units wounded before it.
    pub(crate) fn note_wounded_of(&mut self, player: PlayerId, tech: Tech) {
        let grants = self
            .civilisation_rules(player)
            .is_some_and(|rules| rules.grants_trait(tech, NativeUnitStat::Regeneration));
        if !grants {
            return;
        }
        let wounded = self.units.matching(player, |unit| {
            unit.hp > 0 && (unit.hp < unit.max_hp || self.ranks.injured(unit.id))
        });
        for at in wounded {
            let id = self.units[at].state.id;
            self.combat.regenerating.insert(id);
        }
    }

    /// Heal tracked units once a second: a rate of `n` HP per minute adds
    /// `n / 60` HP, carried in quarter points by the shared second count
    /// so no per-unit remainder is stored.
    pub(in crate::game_world::combat) fn advance_regeneration(
        &mut self,
        changed: &mut Vec<EntityId>,
    ) {
        let _span = self.part_span("combat_regeneration");
        let hz = u64::from(self.config.tick_hz).max(1);
        if !self.tick.0.is_multiple_of(hz) {
            return;
        }
        let second = self.tick.0 / hz;
        self.regenerate_buildings(second);
        if self.combat.regenerating.is_empty() {
            return;
        }
        let tracked: Vec<_> = self.combat.regenerating.iter().copied().collect();
        for id in tracked {
            let Some(&index) = self.lookup.get(&id) else {
                self.combat.regenerating.remove(&id);
                continue;
            };
            let unit = self.units[index].state;
            if unit.hp == 0
                || self.embarked(id)
                || (unit.hp >= unit.max_hp && !self.ranks.injured(id))
            {
                self.combat.regenerating.remove(&id);
                continue;
            }
            let per_minute =
                self.unit_trait(unit.player, unit.kind, NativeUnitStat::Regeneration) / 100;
            if per_minute <= 0 {
                self.combat.regenerating.remove(&id);
                continue;
            }
            let quarters = |second: u64| u64::try_from(per_minute).unwrap_or(0) * 4 * second / 60;
            let gain = quarters(second + 1) - quarters(second);
            if gain == 0 {
                continue;
            }
            let injured = self
                .ranks
                .regenerate(id, &mut self.combat.hp_quarters, gain);
            if unit.hp >= unit.max_hp {
                if !injured {
                    self.combat.regenerating.remove(&id);
                }
                continue;
            }
            let fraction = &mut self.combat.hp_quarters[id.0 as usize];
            let total = (u64::from(unit.hp) * 4 + u64::from(*fraction) + gain)
                .min(u64::from(unit.max_hp) * 4);
            *fraction = (total % 4) as u8;
            let state = &mut self.units.unreported(index).state;
            state.hp = (total / 4) as u16;
            if state.hp >= state.max_hp {
                self.combat.hp_quarters[id.0 as usize] = 0;
                if !injured {
                    self.combat.regenerating.remove(&id);
                }
            }
            self.units.report(id);
            changed.push(id);
        }
    }

    /// Researched structure regeneration (Fortified Bastions): finished,
    /// damaged buildings of the researched kinds heal like units do.
    fn regenerate_buildings(&mut self, second: u64) {
        let mut heal = Vec::new();
        for (index, seat) in self.economy.civilisations.iter().enumerate() {
            let Some(seat) = seat else { continue };
            let player = PlayerId(index as u16);
            let researched = self.player_economy(player).map_or(0, |p| p.researched);
            for (kind, effects) in seat.rules.regenerating_buildings(researched) {
                let per_minute =
                    native_stat_value(effects, NativeUnitStat::Regeneration, researched, 0) / 100;
                if per_minute <= 0 {
                    continue;
                }
                let quarters = |second: u64| per_minute as u64 * 4 * second / 60;
                let gain = quarters(second + 1) - quarters(second);
                heal.extend(
                    self.economy
                        .dropoffs
                        .get(&(player, kind))
                        .into_iter()
                        .flatten()
                        .map(|&id| (id, gain)),
                );
            }
        }
        for (id, gain) in heal {
            let Some(building) = self.economy.buildings.get(&id) else {
                continue;
            };
            if gain == 0 || building.hp == 0 || building.hp >= building.max_hp {
                continue;
            }
            if !self.building(id).is_some_and(|b| b.is_complete()) {
                continue;
            }
            let fraction = &mut self.combat.hp_quarters[id.0 as usize];
            let total = (u64::from(building.hp) * 4 + u64::from(*fraction) + gain)
                .min(u64::from(building.max_hp) * 4);
            *fraction = if total / 4 >= u64::from(building.max_hp) {
                0
            } else {
                (total % 4) as u8
            };
            if let Some(building) = self.building_mut(id) {
                building.hp = (total / 4) as u16;
            }
        }
    }
}
