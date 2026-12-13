//! DAT damage reflection (attribute 118): a share of the melee damage a
//! unit takes is dealt back to its attacker.
use super::{super::DamageKind, HitPower};
use crate::civilisation::NativeUnitStat;
use crate::{GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId};

impl GameWorld {
    /// The reflected share is fixed damage in quarter points: armour,
    /// elevation and the one-point minimum of an ordinary hit do not apply.
    pub(super) fn reflect_damage(
        &mut self,
        attacker: EntityId,
        (reflector, player, kind): (EntityId, PlayerId, UnitKind),
        dealt_quarters: u32,
        changed: &mut Vec<EntityId>,
    ) {
        if dealt_quarters == 0 || !self.lookup.contains_key(&attacker) {
            return;
        }
        let share = self.unit_trait_if_any(player, kind, NativeUnitStat::DamageReflection);
        let reflected = i64::from(dealt_quarters) * share.clamp(0, 100) / 100;
        if reflected <= 0 {
            return;
        }
        // Fixed area damage is in hundredths of a hit point.
        let fixed = -(reflected * 25).min(i64::from(i32::MAX)) as i32;
        self.resolve_damage(
            (reflector, player),
            attacker,
            HitPower {
                attack: 0,
                bonus: 0,
                kind: DamageKind::Melee,
                elevation: false,
                weapon: None,
                area_hundredths: Some(fixed),
                blows: 1,
                // The reflector keeps its own target choice.
                held: true,
            },
            changed,
        );
    }
}
