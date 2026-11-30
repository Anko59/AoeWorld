use super::{Civilisation, NativeObject, built_in_tech};
use aoe_simulation::civilisation::{NativeStatChange, NativeUnitEffect, NativeUnitStat};

pub(super) fn unit_effects(
    civ: &Civilisation,
    id: u16,
    unit: &NativeObject,
) -> Vec<NativeUnitEffect> {
    civ.research
        .iter()
        .filter_map(|(&id, row)| Some((built_in_tech(id)?, row)))
        .flat_map(|(tech, row)| {
            row.unit_attributes.iter().filter_map(move |command| {
                let (op, object, class, attribute, value) = *command;
                let matches = if object >= 0 {
                    object as u16 == id
                } else {
                    class >= 0 && class == unit.unit_class
                };
                if !matches || !value.is_finite() {
                    return None;
                }
                let packed = value as i32;
                let damage_class = (packed.unsigned_abs() >> 8) as i16;
                let stat = match attribute {
                    0 => NativeUnitStat::HitPoints,
                    1 => NativeUnitStat::LineOfSight,
                    5 => NativeUnitStat::Speed,
                    8 => NativeUnitStat::Armour(damage_class),
                    9 => NativeUnitStat::Attack(damage_class),
                    10 => NativeUnitStat::Reload,
                    12 => NativeUnitStat::Range,
                    23 => NativeUnitStat::DisplayedRange,
                    _ => return None,
                };
                let amount =
                    if matches!(stat, NativeUnitStat::Attack(_) | NativeUnitStat::Armour(_)) {
                        // The upper byte names the class. The low byte is the magnitude
                        // or a whole percentage, with the sign on the packed value.
                        (packed.unsigned_abs() & 255) as i32 * packed.signum() * 100
                    } else {
                        (value * if op == 5 { 10_000.0 } else { 100.0 }).round() as i32
                    };
                let change = match op {
                    0 => NativeStatChange::Set(amount),
                    4 if amount != 0 => NativeStatChange::Add(amount),
                    5 if amount != 10_000 => NativeStatChange::Multiply(amount),
                    _ => return None,
                };
                Some(NativeUnitEffect { tech, stat, change })
            })
        })
        .collect()
}
