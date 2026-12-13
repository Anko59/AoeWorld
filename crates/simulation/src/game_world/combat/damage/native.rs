use super::{
    super::{DamageKind, classes::profiles},
    HitPower,
};
use crate::civilisation::{
    IGNORE_ARMOUR, NativeUnitEffect, NativeUnitStat, RESIST_IGNORE_ARMOUR, native_stat_value,
};
use crate::{BuildingKind, GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId};

const MELEE: i16 = 4;
const PIERCE: i16 = 3;
const BUILDING: i16 = 11;

#[derive(Clone, Copy)]
pub(super) enum Weapon {
    Unit(UnitKind, u128),
    Building(BuildingKind, bool),
}

#[derive(Clone, Copy)]
pub(super) enum TargetClasses<'a> {
    Unit(PlayerId, UnitKind),
    Building(PlayerId, BuildingKind, bool, &'a [NativeUnitEffect], u128),
}

impl GameWorld {
    pub(super) fn class_damage(
        &self,
        source: PlayerId,
        target: EntityId,
        power: &HitPower,
        victim: TargetClasses<'_>,
        melee: i16,
        pierce: u16,
    ) -> Option<u16> {
        let weapon = power.weapon?;
        let native_attack = match weapon {
            Weapon::Unit(kind, _) => self.unit_damage_profile(source, kind),
            Weapon::Building(kind, false) => self.building_damage_profile(source, kind),
            Weapon::Building(_, true) => None,
        };
        let (native_armour, masonry) = match victim {
            TargetClasses::Unit(player, kind) => (self.unit_damage_profile(player, kind), false),
            TargetClasses::Building(player, kind, masonry, _, _) => {
                (self.building_damage_profile(player, kind), masonry)
            }
        };
        let structure_effects = match victim {
            TargetClasses::Building(_, _, _, effects, _) => effects,
            _ => &[],
        };
        if native_attack.is_none() && native_armour.is_none() && structure_effects.is_empty() {
            return None;
        }
        let (defence_effects, defence_research, imported_defender) = match victim {
            TargetClasses::Unit(player, kind) => {
                let researched = self.player_economy(player).map_or(0, |p| p.researched);
                self.damage_effects(player, kind, researched)
            }
            TargetClasses::Building(_, _, _, effects, researched) => (effects, researched, false),
        };
        // Combat ability 1 (Wootz Steel) ignores melee and pierce armour
        // unless the defender has ability 2.
        let bypass = match weapon {
            Weapon::Unit(kind, _) => {
                self.unit_abilities(source, kind) & IGNORE_ARMOUR != 0
                    && match victim {
                        TargetClasses::Unit(player, kind) => {
                            self.unit_abilities(player, kind) & RESIST_IGNORE_ARMOUR == 0
                        }
                        TargetClasses::Building(..) => true,
                    }
            }
            Weapon::Building(..) => false,
        };
        let listed = |id| -> i32 {
            let modified = |base| {
                effective_class(
                    defence_effects,
                    NativeUnitStat::Armour(id),
                    defence_research,
                    base,
                )
            };
            let amount = if let Some(native) = native_armour {
                let listed = native.listed_armour(id);
                match (id, listed) {
                    (MELEE, Some(_)) if !imported_defender => i32::from(melee),
                    (PIERCE, Some(base)) if !imported_defender => {
                        i32::from(pierce) + i32::from(base.min(0))
                    }
                    (_, Some(base)) => modified(base),
                    (_, None) => return modified(native.base_armour),
                }
            } else {
                let generic = match victim {
                    TargetClasses::Unit(_, kind) => profiles::unit_armour(kind),
                    TargetClasses::Building(_, kind, _, _, _) => profiles::building_armour(kind),
                };
                match id {
                    MELEE => i32::from(melee),
                    PIERCE => i32::from(pierce),
                    _ => {
                        let base = generic
                            .iter()
                            .find_map(|&(class, value)| (id == class as i16).then_some(value))
                            .unwrap_or(1_000);
                        if structure_effects.is_empty() {
                            i32::from(base)
                        } else {
                            modified(base)
                        }
                    }
                }
            };
            amount + if id == BUILDING && masonry { 3 } else { 0 }
        };
        let armour = |id| {
            let amount = match victim {
                TargetClasses::Unit(player, kind) => {
                    self.team_stat(player, kind, NativeUnitStat::Armour(id), listed(id))
                }
                TargetClasses::Building(..) => listed(id),
            };
            if bypass && matches!(id, MELEE | PIERCE) {
                amount.min(0)
            } else {
                amount
            }
        };

        let primary = match power.kind {
            DamageKind::Melee => MELEE,
            DamageKind::Pierce => PIERCE,
        };
        let (effects, researched, imported_attacker) = match weapon {
            Weapon::Unit(kind, researched) => self.damage_effects(source, kind, researched),
            _ => (&[][..], 0, false),
        };
        let team_attack = |id, value| match weapon {
            Weapon::Unit(kind, _) => {
                self.team_stat(source, kind, NativeUnitStat::Attack(id), value)
            }
            Weapon::Building(..) => value,
        };
        let (base, bonuses) = if let Some(native) = native_attack {
            let mut base = 0_i32;
            let mut bonuses = 0_i32;
            for &(id, amount) in &native.attacks {
                // Stock principal attack already includes the research captured on launch.
                let effective = if id == primary && !imported_attacker {
                    i32::from(power.attack) + i32::from(amount.min(0))
                } else {
                    effective_class(effects, NativeUnitStat::Attack(id), researched, amount)
                };
                let effective = team_attack(id, effective);
                let damage = (effective - armour(id)).max(0);
                if id == primary {
                    base = base.saturating_add(damage);
                } else {
                    bonuses = bonuses.saturating_add(damage);
                }
            }
            for (index, effect) in effects.iter().enumerate() {
                let NativeUnitStat::Attack(id) = effect.stat else {
                    continue;
                };
                if researched & effect.tech.bit() != 0
                    && !native.attacks.iter().any(|&(class, _)| class == id)
                    && !effects[..index].iter().any(|prior| {
                        prior.stat == effect.stat && researched & prior.tech.bit() != 0
                    })
                {
                    let amount =
                        team_attack(id, effective_class(effects, effect.stat, researched, 0));
                    if amount > 0 {
                        bonuses = bonuses.saturating_add((amount - armour(id)).max(0));
                    }
                }
            }
            // A class only an ally's team bonus gives this unit.
            if let Weapon::Unit(kind, _) = weapon {
                for id in self.team_attack_classes(source, kind) {
                    let researched_class = effects.iter().any(|effect| {
                        effect.stat == NativeUnitStat::Attack(id)
                            && researched & effect.tech.bit() != 0
                    });
                    if !native.attacks.iter().any(|&(class, _)| class == id) && !researched_class {
                        let amount = team_attack(id, 0);
                        if amount > 0 {
                            bonuses = bonuses.saturating_add((amount - armour(id)).max(0));
                        }
                    }
                }
            }
            (base, bonuses)
        } else {
            let classes = match weapon {
                Weapon::Unit(kind, _) => profiles::unit_attacks(kind),
                Weapon::Building(kind, secondary) => profiles::building_attacks(kind, secondary),
            };
            (
                (i32::from(power.attack) - armour(primary)).max(0),
                classes
                    .iter()
                    .map(|&(id, n)| (i32::from(n) - armour(id as i16)).max(0))
                    .sum(),
            )
        };
        // Bonus damage resistance (attribute 24, Sicilian units) scales
        // every class but the primary one.
        let resistance = match victim {
            TargetClasses::Unit(player, kind) => self
                .unit_trait_if_any(player, kind, NativeUnitStat::BonusResistance)
                .min(100),
            TargetClasses::Building(..) => 0,
        };
        let bonuses = if resistance == 0 {
            bonuses
        } else {
            (i64::from(bonuses) * (100 - resistance) / 100).clamp(0, i64::from(i32::MAX)) as i32
        };
        let bonus = bonuses.min(i32::from(u16::MAX)) as u16;
        let extra = match weapon {
            Weapon::Unit(kind, _) => self.tech_attack_bonus(kind, source, target, bonus),
            Weapon::Building(kind, _) => self.heated_shot_bonus(source, kind, power.attack, target),
        };
        Some(
            base.saturating_add(bonuses)
                .saturating_add(i32::from(extra))
                .min(i32::from(u16::MAX)) as u16,
        )
    }
}

pub(super) fn effective_class(
    effects: &[NativeUnitEffect],
    stat: NativeUnitStat,
    researched: u128,
    base: i16,
) -> i32 {
    (native_stat_value(effects, stat, researched, i64::from(base) * 100) / 100) as i32
}
