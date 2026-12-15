//! Field heroes (#1972): managers that lead a crew and do not fight.
use super::{DamageKind, UnitCombat, UnitCost, UnitKind, UnitTraining};

/// A manager that does not fight; `cost` is food, wood, gold, stone and seconds.
pub(super) const fn hero(
    kind: UnitKind,
    hp: u16,
    speed: u32,
    los: u8,
    cost: Option<(u32, u32, u32, u32, u32)>,
) -> UnitCombat {
    UnitCombat {
        kind,
        hp,
        attack: 0,
        attack_kind: DamageKind::Melee,
        melee_armour: 0,
        pierce_armour: 0,
        attack_period_centiseconds: 200,
        speed_hundredths: Some(speed),
        range: 0,
        min_range: 0,
        los,
        training: match cost {
            Some((food, wood, gold, stone, seconds)) => Some(UnitTraining {
                cost: UnitCost {
                    food,
                    wood,
                    gold,
                    stone,
                },
                seconds,
            }),
            None => None,
        },
    }
}
