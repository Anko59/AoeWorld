use super::{
    super::{DamageKind, classes::profiles},
    HitPower,
};
use crate::{BuildingKind, GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId};

const MELEE: i16 = 4;
const PIERCE: i16 = 3;
const BUILDING: i16 = 11;

#[derive(Clone, Copy)]
pub(super) enum Weapon {
    Unit(UnitKind),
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
            Weapon::Unit(kind) => self.unit_damage_profile(source, kind),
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

        let armour = |id| -> i32 {
            let amount = if let Some(native) = native_armour {
                match (id, native.listed_armour(id)) {
                    (MELEE, Some(_)) => i32::from(melee),
                    (PIERCE, Some(base)) => i32::from(pierce) + i32::from(base.min(0)),
                    (_, Some(base)) => i32::from(base),
                    _ => return i32::from(native.base_armour),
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
        let (base, bonuses) = if let Some(native) = native_attack {
            // The normal research system supplies the effective principal attack.
            // Keep the other entries signed, including a zero base attack.
            let (base, bonus) =
                native
                    .attacks
                    .iter()
                    .fold((0, 0), |(base, bonus), &(id, value)| {
                        if id == primary {
                            let effective = i32::from(power.attack) + i32::from(value.min(0));
                            (base + (effective - armour(id)).max(0), bonus)
                        } else {
                            (base, bonus + (i32::from(value) - armour(id)).max(0))
                        }
                    });
            (base, bonus)
        } else {
            let classes = match weapon {
                Weapon::Unit(kind) => profiles::unit_attacks(kind),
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
            Weapon::Unit(kind) => self.tech_attack_bonus(kind, source, target, bonus),
            Weapon::Building(kind, _) => self.heated_shot_bonus(source, kind, power.attack, target),
        };
        Some(
            base.saturating_add(bonuses)
                .saturating_add(i32::from(extra))
                .min(i32::from(u16::MAX)) as u16,
        )
    }
}
