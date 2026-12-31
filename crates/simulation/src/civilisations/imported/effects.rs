use super::{Civilisation, NativeObject};
use crate::civilisations::NativeEffectCommand;
use crate::{
    Tech,
    civilisation::{NativeStatChange, NativeTraits, NativeUnitEffect, NativeUnitStat},
};

pub(super) fn unit_effects(
    civ: &Civilisation,
    id: u16,
    unit: &NativeObject,
    technology: impl Fn(u16) -> Option<Tech>,
) -> Vec<NativeUnitEffect> {
    let mut effects: Vec<_> = civ
        .research
        .iter()
        .filter_map(|(&id, row)| Some((technology(id)?, row)))
        .flat_map(|(tech, row)| {
            row.commands
                .iter()
                .filter_map(move |&command| attribute_effect(tech, id, unit.unit_class, command))
        })
        .chain(age_unit_effects(civ, id, unit))
        .collect();
    // Age changes establish the base for research multipliers. Keep the
    // catalogue's order within each stage, including repeated commands.
    effects.sort_by_key(|effect| match effect.tech {
        Tech::FeudalAge => 0,
        Tech::CastleAge => 1,
        Tech::ImperialAge => 2,
        _ => 3,
    });
    effects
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
    // Monk recovery is consumed by conversion, never by weapon cooldown.
    if tech == Tech::Illumination && id == 125 && command.0 == 5 && command.3 == 10 {
        return None;
    }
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
        // Only ability flags 1 and 2 have a runtime; adding another flag
        // (Bessian Metalworking's armour damage, 4) is not applied.
        63 if op == 4 && (value as i32) & 3 == 0 => return None,
        _ => trait_stat(attribute)?,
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

/// DAT attributes of traits a unit has no field for: regeneration (109),
/// combat ability flags (63), damage reflection (118) and bonus damage
/// resistance (24).
fn trait_stat(attribute: i16) -> Option<NativeUnitStat> {
    Some(match attribute {
        109 => NativeUnitStat::Regeneration,
        63 => NativeUnitStat::CombatAbility,
        118 => NativeUnitStat::DamageReflection,
        24 => NativeUnitStat::BonusResistance,
        _ => return None,
    })
}

/// Match-start traits of DAT object `id`: the civilisation's own bonus
/// commands folded over a zero base, in the hundredths research uses.
pub(super) fn unit_traits(civ: &Civilisation, id: u16, unit: &NativeObject) -> NativeTraits {
    let mut traits = NativeTraits::default();
    for &(op, object, class, attribute, value) in &civ.passive {
        if !matches!(op, 0 | 4 | 5)
            || !value.is_finite()
            || !super::super::passive::matches_object(id, unit.unit_class, object, class)
        {
            continue;
        }
        let Some(stat) = trait_stat(attribute) else {
            continue;
        };
        let slot = match stat {
            NativeUnitStat::Regeneration => &mut traits.regeneration,
            NativeUnitStat::CombatAbility => &mut traits.ability,
            NativeUnitStat::DamageReflection => &mut traits.reflection,
            _ => &mut traits.bonus_resistance,
        };
        let hundredths = f64::from(value) * 100.0;
        let next = match op {
            0 => hundredths,
            4 => f64::from(*slot) + hundredths,
            _ => f64::from(*slot) * f64::from(value),
        };
        *slot = next.round().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32;
    }
    traits.regeneration = traits.regeneration.clamp(0, 1_000_000);
    traits.ability = traits.ability.clamp(0, 25_500);
    traits.reflection = traits.reflection.clamp(0, 10_000);
    traits.bonus_resistance = traits.bonus_resistance.clamp(-10_000, 10_000);
    traits
}
