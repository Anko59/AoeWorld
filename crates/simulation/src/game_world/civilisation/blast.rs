use super::{NativeUnitEffect, NativeUnitStat, native_stat_value};
use crate::{GameWorld, UnitKind};
use aoe_core::PlayerId;
use serde::{Deserialize, Serialize};

/// Native unit area attack and resistance data. Distance is in hundredths of
/// a tile. A negative damage value specifies fixed hit points and a positive
/// value scales attack. Both damage and friendly-fire rate use hundredths.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct NativeBlast {
    pub radius_hundredths: u16,
    pub damage_hundredths: i32,
    pub friendly_fire_hundredths: u16,
    pub attack_level: u8,
    pub defence_level: u8,
}

impl Default for NativeBlast {
    fn default() -> Self {
        Self {
            radius_hundredths: 0,
            damage_hundredths: 0,
            friendly_fire_hundredths: 100,
            attack_level: 3,
            defence_level: 3,
        }
    }
}

impl NativeBlast {
    pub fn supports_circular_area(self) -> bool {
        self.is_circular() && self.attack_level & 3 != 3
    }

    pub(crate) fn is_circular(self) -> bool {
        // The high bits encode distance falloff and a directed attack.
        self.attack_level & 0xc0 == 0
    }

    pub(crate) fn active(self) -> bool {
        self.radius_hundredths != 0 && self.damage_hundredths != 0 && self.supports_circular_area()
    }

    pub(crate) fn hits_defence(self, defence: u8) -> bool {
        (defence & 3) >= (self.attack_level & 3)
    }
}

impl GameWorld {
    pub(crate) fn native_blast_at(
        &self,
        player: PlayerId,
        kind: UnitKind,
        researched: u128,
    ) -> Option<NativeBlast> {
        let mut blast = self.unit_damage_profile(player, kind)?.blast;
        let (effects, researched, _) = self.damage_effects(player, kind, researched);
        let value = |stat, base| native_stat_value(effects, stat, researched, base);
        blast.radius_hundredths = value(
            NativeUnitStat::BlastRadius,
            i64::from(blast.radius_hundredths),
        )
        .clamp(0, i64::from(u16::MAX)) as u16;
        blast.attack_level = (value(
            NativeUnitStat::BlastAttackLevel,
            i64::from(blast.attack_level) * 100,
        ) / 100)
            .clamp(0, i64::from(u8::MAX)) as u8;
        blast.damage_hundredths = value(
            NativeUnitStat::BlastDamage,
            i64::from(blast.damage_hundredths),
        ) as i32;
        Some(blast)
    }

    pub(crate) fn native_accuracy_at(
        &self,
        player: PlayerId,
        kind: UnitKind,
        researched: u128,
        fallback: u64,
    ) -> u64 {
        let base = self
            .unit_damage_profile(player, kind)
            .and_then(|row| row.accuracy)
            .map_or(fallback, u64::from);
        let (effects, researched, _) = self.damage_effects(player, kind, researched);
        (native_stat_value(
            effects,
            NativeUnitStat::Accuracy,
            researched,
            base as i64 * 100,
        ) / 100)
            .clamp(0, 100) as u64
    }

    pub(crate) fn damage_effects(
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
