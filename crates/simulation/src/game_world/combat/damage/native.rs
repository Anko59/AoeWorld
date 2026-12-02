use super::{
    super::{DamageKind, classes::profiles},
    HitPower,
};
use crate::civilisation::{NativeUnitEffect, NativeUnitStat, native_stat_value};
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
pub(super) enum TargetClasses {
    Unit(PlayerId, UnitKind),
    Building(PlayerId, BuildingKind, bool),
}

impl GameWorld {
    pub(super) fn class_damage(
        &self,
        source: PlayerId,
        target: EntityId,
        power: &HitPower,
        victim: TargetClasses,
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
            TargetClasses::Building(player, kind, masonry) => {
                (self.building_damage_profile(player, kind), masonry)
            }
        };
        if native_attack.is_none() && native_armour.is_none() {
            return None;
        }

        let (defence_effects, defence_research, imported_defender) = match victim {
            TargetClasses::Unit(player, kind) => {
                let researched = self.player_economy(player).map_or(0, |p| p.researched);
                self.damage_effects(player, kind, researched)
            }
            _ => (&[][..], 0, false),
        };
        let armour = |id| -> i32 {
            let amount = if let Some(native) = native_armour {
                let listed = native.listed_armour(id);
                let modified = |base| {
                    effective_class(
                        defence_effects,
                        NativeUnitStat::Armour(id),
                        defence_research,
                        base,
                    )
                };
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
                    TargetClasses::Building(_, kind, _) => profiles::building_armour(kind),
                };
                match id {
                    MELEE => i32::from(melee),
                    PIERCE => i32::from(pierce),
                    _ => generic
                        .iter()
                        .find_map(|&(class, value)| {
                            (id == class as i16).then_some(i32::from(value))
                        })
                        .unwrap_or(1_000),
                }
            };
            amount + if id == BUILDING && masonry { 3 } else { 0 }
        };

        let primary = match power.kind {
            DamageKind::Melee => MELEE,
            DamageKind::Pierce => PIERCE,
        };
        let (effects, researched, imported_attacker) = match weapon {
            Weapon::Unit(kind, researched) => self.damage_effects(source, kind, researched),
            _ => (&[][..], 0, false),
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
                    let amount = effective_class(effects, effect.stat, researched, 0);
                    if amount > 0 {
                        bonuses = bonuses.saturating_add((amount - armour(id)).max(0));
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

    fn damage_effects(
        &self,
        player: PlayerId,
        kind: UnitKind,
        researched: u128,
    ) -> (&[NativeUnitEffect], u128, bool) {
        if kind.is_imported() {
            self.imported_unit_with_research(player, kind, researched)
                .map_or((&[], 0, false), |(row, known)| {
                    (&row.stat_effects, known, true)
                })
        } else {
            (self.stock_unit_effects(player, kind), researched, false)
        }
    }
}

fn effective_class(
    effects: &[NativeUnitEffect],
    stat: NativeUnitStat,
    researched: u128,
    base: i16,
) -> i32 {
    (native_stat_value(effects, stat, researched, i64::from(base) * 100) / 100) as i32
}
