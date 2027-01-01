use super::{
    Civilisation, CivilisationRules, CivilisationTreeNode, Slots, Tech, TreeKind, effects,
};
use crate::civilisation::{NativeStatChange, NativeUnitEffect, NativeUnitStat};
use crate::civilisations::{NativeEffectCommand, NativeObject, compile::building_attack};

fn change(
    id: u16,
    row: Option<&NativeObject>,
    command: NativeEffectCommand,
) -> Option<(NativeUnitStat, NativeStatChange)> {
    let (op, target, class, attr, amount) = command;
    let minimum = attr == 20;
    let attribute = if minimum { 12 } else { attr };
    let (mut stat, value) = effects::attribute_change(
        id,
        row.map_or(-1, |r| r.unit_class),
        (op, target, class, attribute, amount),
    )?;
    if minimum {
        stat = NativeUnitStat::MinimumRange;
    }
    if matches!(
        stat,
        NativeUnitStat::Attack(3 | 16)
            | NativeUnitStat::Reload
            | NativeUnitStat::Range
            | NativeUnitStat::MinimumRange
    ) && row.is_some_and(|r| r.combat.as_ref().and_then(building_attack).is_none())
    {
        return None;
    }
    matches!(
        stat,
        NativeUnitStat::HitPoints
            | NativeUnitStat::Armour(_)
            | NativeUnitStat::LineOfSight
            | NativeUnitStat::Attack(3 | 16)
            | NativeUnitStat::Reload
            | NativeUnitStat::Range
            | NativeUnitStat::MinimumRange
            | NativeUnitStat::Projectiles
            | NativeUnitStat::Regeneration
    )
    .then_some((stat, value))
}

fn age_hp_factor(civ: &Civilisation, id: u16, class: i16) -> u32 {
    civ.passive
        .iter()
        .filter_map(
            |&command| match effects::attribute_change(id, class, command)? {
                (NativeUnitStat::HitPoints, change) => Some(change),
                _ => None,
            },
        )
        .fold(10_000, |factor, change| match change {
            // A fixed HP override also replaces the generic age increase.
            NativeStatChange::Set(_) => 0,
            NativeStatChange::Add(_) => factor,
            NativeStatChange::Multiply(multiplier) => {
                (i64::from(factor) * i64::from(multiplier) / 10_000).clamp(0, i64::from(u32::MAX))
                    as u32
            }
        })
}

pub(super) fn has_target(
    civ: &Civilisation,
    active: &[&CivilisationTreeNode],
    slots: &Slots,
    commands: &[NativeEffectCommand],
) -> bool {
    active.iter().any(|node| {
        node.kind == TreeKind::Building
            && slots.building(node.id).is_some()
            && civ.objects.get(&node.id).is_some_and(|row| {
                commands
                    .iter()
                    .any(|&cmd| change(node.id, Some(row), cmd).is_some())
            })
    })
}

pub(super) fn compile(
    civ: &Civilisation,
    active: &[&CivilisationTreeNode],
    slots: &Slots,
    rules: &mut CivilisationRules,
    technology: impl Fn(u16) -> Option<Tech>,
) {
    for node in active.iter().filter(|node| node.kind == TreeKind::Building) {
        let Some(kind) = slots.building(node.id) else {
            continue;
        };
        let row = civ.objects.get(&node.id);
        if !kind.is_imported()
            && let Some(row) = row
        {
            rules.set_building_age_hp_factor(kind, age_hp_factor(civ, node.id, row.unit_class));
        }
        let age_commands = [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge]
            .into_iter()
            .zip(&civ.age_passive);
        let research_commands = civ
            .research
            .iter()
            .filter_map(|(&id, row)| Some((technology(id)?, &row.commands)));
        let mut effects: Vec<_> = age_commands
            .chain(research_commands)
            .flat_map(|(tech, commands)| {
                commands.iter().filter_map(move |&cmd| {
                    let (stat, change) = change(node.id, row, cmd)?;
                    Some(NativeUnitEffect { tech, stat, change })
                })
            })
            .collect();
        // Age records establish the base before individual research bonuses.
        effects.sort_by_key(|row| row.tech.advances_to().map_or(4, |age| age as u8));
        rules.set_building_durability(kind, effects);
    }
}
