use super::{Civilisation, CivilisationRules, CivilisationTreeNode, Slots, TreeKind, bindings};
use crate::civilisations::{NativeEffectCommand, NativeObject};
use aoe_core::ResourceKind;
use aoe_simulation::{
    BuildingKind, Tech,
    civilisation::{NativePriceEffect, NativeStatChange, PriceTarget},
};

pub(super) fn has_target(
    civ: &Civilisation,
    active: &[&CivilisationTreeNode],
    slots: &Slots,
    commands: &[NativeEffectCommand],
) -> bool {
    targets(civ, active, slots).any(|(_, id, row)| {
        commands
            .iter()
            .any(|&cmd| change(id, row.unit_class, cmd).is_some())
    })
}

pub(super) fn compile(
    civ: &Civilisation,
    active: &[&CivilisationTreeNode],
    slots: &Slots,
    rules: &mut CivilisationRules,
    technology: impl Fn(u16) -> Option<Tech>,
) {
    let mut factor = 1.0;
    let mut factors = [0; 4];
    for (slot, commands) in factors
        .iter_mut()
        .zip(std::iter::once(&civ.passive).chain(&civ.age_passive))
    {
        factor = research_cost_factor(commands, factor);
        *slot = (factor * 10_000.0).round() as u32;
    }
    rules.set_research_cost_factors(factors);

    let ages = [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge]
        .into_iter()
        .zip(&civ.age_passive);
    let research = civ
        .research
        .iter()
        .filter_map(|(&id, row)| Some((technology(id)?, &row.commands)));
    for (target, id, row) in targets(civ, active, slots) {
        let effects = ages
            .clone()
            .chain(research.clone())
            .flat_map(|(tech, commands)| {
                commands.iter().filter_map(move |&cmd| {
                    let (resource, change) = change(id, row.unit_class, cmd)?;
                    Some(NativePriceEffect {
                        tech,
                        resource,
                        change,
                    })
                })
            })
            .collect();
        rules.set_price_effects(target, effects);
    }
}

fn research_cost_factor(commands: &[NativeEffectCommand], initial: f64) -> f64 {
    // DAT player resource 85 is the whole technology cost factor.
    commands
        .iter()
        .fold(initial, |factor, &(op, id, mode, _, amount)| {
            if id != 85 || !amount.is_finite() {
                return factor;
            }
            let amount = f64::from(amount);
            match (op, mode) {
                (1, 0) => amount,
                (1, 1) => factor + amount,
                (6, _) => factor * amount,
                _ => factor,
            }
        })
}

fn targets<'a>(
    civ: &'a Civilisation,
    active: &'a [&CivilisationTreeNode],
    slots: &'a Slots,
) -> impl Iterator<Item = (PriceTarget, u16, &'a NativeObject)> + 'a {
    active.iter().filter_map(|node| {
        let id = node.id;
        match node.kind {
            TreeKind::Unit => {
                let kind = slots.unit(id)?;
                let row = civ.objects.get(&id)?;
                row.locations
                    .iter()
                    .any(|site| {
                        site.seconds > 0
                            && u16::try_from(site.building)
                                .ok()
                                .and_then(|id| slots.building(id))
                                .is_some()
                    })
                    .then_some((PriceTarget::Unit(kind), id, row))
            }
            TreeKind::Building => {
                let kind = slots.building(id)?;
                let id = if kind == BuildingKind::TownCenter {
                    bindings::TOWN_CENTER_CONSTRUCTION
                } else {
                    id
                };
                (kind.is_imported() || kind.rules().buildable)
                    .then(|| Some((PriceTarget::Building(kind), id, civ.objects.get(&id)?)))
                    .flatten()
            }
            TreeKind::Tech => None,
        }
    })
}

fn change(
    id: u16,
    unit_class: i16,
    (op, object, class, attribute, value): NativeEffectCommand,
) -> Option<(Option<ResourceKind>, NativeStatChange)> {
    if !super::super::passive::matches_object(id, unit_class, object, class) || !value.is_finite() {
        return None;
    }
    let resource = match attribute {
        100 if op == 5 => None,
        103 => Some(ResourceKind::Food),
        104 => Some(ResourceKind::Wood),
        105 => Some(ResourceKind::Gold),
        106 => Some(ResourceKind::Stone),
        _ => return None,
    };
    let amount = (f64::from(value) * if op == 5 { 10_000.0 } else { 100.0 }).round() as i32;
    let change = match op {
        0 => NativeStatChange::Set(amount),
        4 if amount != 0 => NativeStatChange::Add(amount),
        5 if value >= 0.0 && amount != 10_000 => NativeStatChange::Multiply(amount),
        _ => return None,
    };
    Some((resource, change))
}
