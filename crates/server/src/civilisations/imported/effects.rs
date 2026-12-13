use super::{Civilisation, NativeObject};
use crate::civilisations::NativeEffectCommand;
use aoe_simulation::{
    Tech,
    civilisation::{NativeStatChange, NativeUnitEffect, NativeUnitStat},
};

pub(super) fn unit_effects(
    civ: &Civilisation,
    id: u16,
    unit: &NativeObject,
    technology: impl Fn(u16) -> Option<Tech>,
) -> Vec<NativeUnitEffect> {
    civ.research
        .iter()
        .filter_map(|(&id, row)| Some((technology(id)?, row)))
        .flat_map(|(tech, row)| {
            row.commands
                .iter()
                .filter_map(move |&command| attribute_effect(tech, id, unit.unit_class, command))
        })
        .chain(age_unit_effects(civ, id, unit))
        .collect()
}

fn age_unit_effects(
    civ: &Civilisation,
    id: u16,
    unit: &NativeObject,
) -> impl Iterator<Item = NativeUnitEffect> {
    [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge]
        .into_iter()
        .zip(&civ.age_passive)
        .flat_map(move |(tech, commands)| {
            commands
                .iter()
                .filter_map(move |&command| attribute_effect(tech, id, unit.unit_class, command))
        })
}

fn attribute_effect(
    tech: Tech,
    id: u16,
    unit_class: i16,
    command: NativeEffectCommand,
) -> Option<NativeUnitEffect> {
    let (stat, change) = attribute_change(id, unit_class, command)
        .or_else(|| blast_change(id, unit_class, command))?;
    Some(NativeUnitEffect { tech, stat, change })
}

pub(in crate::civilisations) fn attribute_change(
    id: u16,
    unit_class: i16,
    (op, object, class, attribute, value): NativeEffectCommand,
) -> Option<(NativeUnitStat, NativeStatChange)> {
    if !super::super::passive::matches_object(id, unit_class, object, class) || !value.is_finite() {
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
        // Total missiles; attribute 107 only raises its cap, which this honours.
        102 if op == 4 => NativeUnitStat::Projectiles,
        _ => return None,
    };
    let amount = if matches!(stat, NativeUnitStat::Attack(_) | NativeUnitStat::Armour(_)) {
        // The upper byte names the class. The low byte is the magnitude
        // or a whole percentage, with the sign on the packed value.
        (packed.unsigned_abs() & 255) as i32 * packed.signum() * 100
    } else {
        (value * if op == 5 { 10_000.0 } else { 100.0 }).round() as i32
    };
    Some((stat, stat_change(op, amount)?))
}

pub(super) fn blast_change(
    id: u16,
    unit_class: i16,
    (op, object, class, attribute, value): NativeEffectCommand,
) -> Option<(NativeUnitStat, NativeStatChange)> {
    if !super::super::passive::matches_object(id, unit_class, object, class) || !value.is_finite() {
        return None;
    }
    let stat = match attribute {
        11 => NativeUnitStat::Accuracy,
        22 => NativeUnitStat::BlastRadius,
        44 => NativeUnitStat::BlastAttackLevel,
        115 => NativeUnitStat::BlastDamage,
        _ => return None,
    };
    let amount = (f64::from(value) * if op == 5 { 10_000.0 } else { 100.0 }).round() as i32;
    Some((stat, stat_change(op, amount)?))
}

fn stat_change(op: u8, amount: i32) -> Option<NativeStatChange> {
    Some(match op {
        0 => NativeStatChange::Set(amount),
        4 if amount != 0 => NativeStatChange::Add(amount),
        5 if amount != 10_000 => NativeStatChange::Multiply(amount),
        _ => return None,
    })
}
