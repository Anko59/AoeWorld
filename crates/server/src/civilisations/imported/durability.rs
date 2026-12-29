use super::{
    Civilisation, CivilisationRules, CivilisationTreeNode, Slots, Tech, TreeKind, effects,
};
use crate::civilisations::{NativeEffectCommand, NativeObject, compile::building_attack};
use aoe_simulation::civilisation::{NativeStatChange, NativeUnitEffect, NativeUnitStat};

fn change(
    id: u16,
    row: &NativeObject,
    command: NativeEffectCommand,
) -> Option<(NativeUnitStat, NativeStatChange)> {
    let (stat, value) = effects::attribute_change(id, row.unit_class, command)?;
    if matches!(
        stat,
        NativeUnitStat::Attack(3) | NativeUnitStat::Reload | NativeUnitStat::Range
    ) && row.combat.as_ref().and_then(building_attack).is_none()
    {
        return None;
    }
    matches!(
        stat,
        NativeUnitStat::HitPoints
            | NativeUnitStat::Armour(_)
            | NativeUnitStat::LineOfSight
            | NativeUnitStat::Attack(3)
            | NativeUnitStat::Reload
            | NativeUnitStat::Range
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
                    .any(|&cmd| change(node.id, row, cmd).is_some())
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
        let Some(row) = civ.objects.get(&node.id) else {
            continue;
        };
        if !kind.is_imported() {
            rules.set_building_age_hp_factor(kind, age_hp_factor(civ, node.id, row.unit_class));
        }
        let age_commands = [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge]
            .into_iter()
            .zip(&civ.age_passive);
        let research_commands = civ
            .research
            .iter()
            .filter_map(|(&id, row)| Some((technology(id)?, &row.commands)));
        let effects = age_commands
            .chain(research_commands)
            .flat_map(|(tech, commands)| {
                commands.iter().filter_map(move |&cmd| {
                    let (stat, change) = change(node.id, row, cmd)?;
                    Some(NativeUnitEffect { tech, stat, change })
                })
            })
            .collect();
        rules.set_building_durability(kind, effects);
    }
}
