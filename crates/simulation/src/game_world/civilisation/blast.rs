use super::{NativeUnitStat, native_stat_value};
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
    pub(super) fn project(self, effects: &[super::NativeUnitEffect], researched: u128) -> Self {
        let mut blast = self;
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
        blast
    }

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
        let blast = self.unit_damage_profile(player, kind)?.blast;
        let terms = self.damage_effects(player, kind, researched);
        Some(blast.project(terms.changes, terms.researched))
    }

    pub(crate) fn native_accuracy_at(
        &self,
        player: PlayerId,
        kind: UnitKind,
        researched: u128,
    ) -> u64 {
        let terms = self.damage_effects(player, kind, researched);
        accuracy(
            kind,
            self.unit_damage_profile(player, kind),
            terms.changes,
            terms.researched,
        )
    }
}

/// DE accuracy against units. Older roster units keep the historical
/// always-hit rule; the new missile units use their DAT accuracy.
const fn accuracy_percent(kind: UnitKind) -> u64 {
    match kind {
        UnitKind::CavalryArcher => 50,
        UnitKind::HeavyCavalryArcher => 80,
        UnitKind::HandCannoneer => 75,
        UnitKind::TrebuchetUnpacked => 15,
        _ => 100,
    }
}

pub(super) fn accuracy(
    kind: UnitKind,
    damage: Option<&super::NativeDamage>,
    effects: &[super::NativeUnitEffect],
    researched: u128,
) -> u64 {
    let base = damage
        .and_then(|row| row.accuracy)
        .map_or_else(|| accuracy_percent(kind), u64::from);
    (native_stat_value(
        effects,
        NativeUnitStat::Accuracy,
        researched,
        base as i64 * 100,
    ) / 100)
        .clamp(0, 100) as u64
}
