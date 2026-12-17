use super::{DamageKind, UnitCombat, UnitCost, UnitKind, UnitTraining};

pub const UNIT_COMBAT: [UnitCombat; UnitKind::ALL.len()] = aoe_core::unit_roster!(combat);

const fn record(
    kind: UnitKind,
    attack_kind: DamageKind,
    (hp, attack, melee_armour, pierce_armour): (u16, u16, i16, u16),
    (attack_period_centiseconds, speed_hundredths): (u32, Option<u32>),
    (range, min_range, los): (u8, u8, u8),
    price: Option<(u32, u32, u32, u32, u32)>,
) -> UnitCombat {
    UnitCombat {
        kind,
        hp,
        attack,
        attack_kind,
        melee_armour,
        pierce_armour,
        attack_period_centiseconds,
        speed_hundredths,
        range,
        min_range,
        los,
        training: match price {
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
