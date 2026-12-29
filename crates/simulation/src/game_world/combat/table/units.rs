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

/// Identity is never borrowed from another unit. A command without a
/// public definition has no weapon or production terms until a seat
/// supplies them. The world rejects spawning an unbound code.
impl UnitCombat {
    pub const fn unbound(kind: UnitKind) -> Self {
        record(
            kind,
            DamageKind::Melee,
            (0, 0, 0, 0),
            (0, None),
            (0, 0, 0),
            None,
        )
    }
}

pub(super) const fn public_units() -> [UnitCombat; UnitKind::COUNT] {
    let empty = UnitCombat::unbound(UnitKind::Villager);
    let mut rows = [empty; UnitKind::COUNT];
    let mut i = 0;
    while i < rows.len() {
        rows[i] = if i < UNIT_COMBAT.len() {
            UNIT_COMBAT[i]
        } else {
            UnitCombat::unbound(UnitKind::CODES[i])
        };
        i += 1;
    }
    rows
}
