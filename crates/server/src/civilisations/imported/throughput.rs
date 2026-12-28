use super::{
    Civilisation, CivilisationRules, CivilisationTreeNode, Slots, Tech, TreeKind, bindings,
};
use crate::civilisations::NativeEffectCommand;
use aoe_simulation::civilisation::CreationTarget;

fn targets<'a>(
    civ: &'a Civilisation,
    active: &'a [&CivilisationTreeNode],
    slots: &'a Slots,
) -> impl Iterator<Item = (CreationTarget, u16, i16)> + 'a {
    active.iter().filter_map(|node| {
        let row = civ.objects.get(&node.id)?;
        let target = match node.kind {
            TreeKind::Building => {
                let site = slots.building(node.id)?;
                // Farms produce food using a separate clock.
                if site == aoe_simulation::BuildingKind::Farm {
                    return None;
                }
                CreationTarget::Site(site)
            }
            TreeKind::Unit if row.locations.iter().any(|site| site.seconds > 0) => {
                CreationTarget::Unit(slots.unit(node.id)?)
            }
            _ => return None,
        };
        Some((target, node.id, row.unit_class))
    })
}

fn multiplier(
    target: CreationTarget,
    id: u16,
    unit_class: i16,
    command: NativeEffectCommand,
) -> Option<f64> {
    let (op, object, class, stat, value) = command;
    if op != 5
        || !value.is_finite()
        || value <= 0.0
        || !super::super::passive::matches_object(id, unit_class, object, class)
    {
        return None;
    }
    match (target, stat) {
        (CreationTarget::Site(_), 13) => Some(f64::from(value).recip()),
        (CreationTarget::Unit(_), 101) => Some(f64::from(value)),
        _ => None,
    }
}

fn permyriad(factor: f64) -> Option<u32> {
    let factor = (factor * 10_000.0).round().max(1.0) as u32;
    (factor != 10_000).then_some(factor)
}

fn with_ages(id: u16, [feudal, castle, imperial]: [u16; 3]) -> [Option<u16>; 4] {
    [id, feudal, castle, imperial].map(Some)
}

fn starting_site_factors(
    civ: &Civilisation,
    target: CreationTarget,
    id: u16,
    class: i16,
) -> impl Iterator<Item = (Option<Tech>, u32)> + '_ {
    use aoe_simulation::BuildingKind::{Dock, TownCenter};

    // The DAT uses age-specific records for these operating buildings.
    // The simulation keeps one building identity across ages.
    let records = match target {
        CreationTarget::Site(TownCenter) => with_ages(id, bindings::TOWN_CENTER_AGES),
        CreationTarget::Site(Dock) => with_ages(id, bindings::DOCK_AGES),
        CreationTarget::Site(_) => [Some(id); 4],
        _ => [None; 4],
    };
    let stages = [
        None,
        Some(Tech::FeudalAge),
        Some(Tech::CastleAge),
        Some(Tech::ImperialAge),
    ];
    let mut previous = 1.0;
    stages
        .into_iter()
        .zip(records)
        .filter_map(move |(trigger, record)| {
            let record = record?;
            let absolute = civ
                .passive
                .iter()
                .filter_map(|&command| multiplier(target, record, class, command))
                .product::<f64>();
            let stage = absolute / previous;
            previous = absolute;
            Some((trigger, permyriad(stage)?))
        })
}

pub(super) fn has_target(
    civ: &Civilisation,
    active: &[&CivilisationTreeNode],
    slots: &Slots,
    commands: &[NativeEffectCommand],
) -> bool {
    targets(civ, active, slots).any(|(target, id, class)| {
        commands.iter().any(|&command| {
            multiplier(target, id, class, command)
                .and_then(permyriad)
                .is_some()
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
    for (target, id, class) in targets(civ, active, slots) {
        let starting = starting_site_factors(civ, target, id, class);
        let age = [Tech::FeudalAge, Tech::CastleAge, Tech::ImperialAge]
            .map(Some)
            .into_iter()
            .zip(&civ.age_passive);
        let research = civ.research.iter().filter_map(|(&id, row)| {
            let tech = technology(id)?;
            tech.is_imported().then_some((Some(tech), &row.commands))
        });
        let researched = age.chain(research).flat_map(|(tech, commands)| {
            commands.iter().filter_map(move |&cmd| {
                Some((tech, permyriad(multiplier(target, id, class, cmd)?)?))
            })
        });
        let effects = starting.chain(researched).collect();
        rules.set_creation_effects(target, effects);
    }
}
