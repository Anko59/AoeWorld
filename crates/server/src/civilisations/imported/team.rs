use super::{Civilisation, CivilisationRules, Slots, bindings};
use aoe_simulation::civilisation::CreationTarget;

/// Team attack, armour and range commands for every
/// bound unit, including units only an ally can train.
pub(super) fn compile_stats(civ: &Civilisation, slots: &Slots, rules: &mut CivilisationRules) {
    use aoe_simulation::civilisation::NativeUnitStat::{Armour, Attack, Range};
    if civ.team.iter().all(|&(op, _, _, attribute, _)| {
        !matches!(op, 0 | 4 | 5) || !matches!(attribute, 8 | 9 | 12)
    }) {
        return;
    }
    let units = bindings::UNITS
        .iter()
        .map(|&(kind, id)| (kind, bindings::unit_stats_id(kind, id)))
        .chain(slots.units.iter().map(|(&id, &kind)| (kind, id)));
    for (kind, id) in units {
        let classes: Vec<i16> = civ.objects.get(&id).map_or_else(
            || {
                slots
                    .object_classes
                    .get(&id)
                    .map_or_else(Vec::new, |set| set.iter().copied().collect())
            },
            |row| vec![row.unit_class],
        );
        let changes: Vec<_> = civ
            .team
            .iter()
            .filter(|command| matches!(command.3, 8 | 9 | 12))
            .filter_map(|&command| {
                classes
                    .iter()
                    .chain(classes.is_empty().then_some(&-1_i16))
                    .find_map(|&class| super::effects::attribute_change(id, class, command))
            })
            .filter(|(stat, _)| matches!(stat, Attack(_) | Armour(_) | Range))
            .collect();
        if !changes.is_empty() {
            rules.set_team_unit_stats(kind, changes);
        }
    }
}

pub(super) fn compile_creation(civ: &Civilisation, slots: &Slots, rules: &mut CivilisationRules) {
    // DAT player resource 86 scales all research time for the team's seats.
    let research = civ
        .team
        .iter()
        .fold(1.0, |factor, &(op, id, mode, _, amount)| {
            if id != 86 || !amount.is_finite() {
                return factor;
            }
            let amount = f64::from(amount);
            match (op, mode) {
                (1 | 11, 0) => amount,
                (1 | 11, 1) => factor + amount,
                (6 | 16, _) => factor * amount,
                _ => factor,
            }
        });
    let permyriad = (research * 10_000.0).round().max(1.0) as u32;
    if permyriad != 10_000 {
        rules.set_team_creation_factor(CreationTarget::Research, permyriad);
    }

    let effects: Vec<_> = civ
        .team
        .iter()
        .filter(|&&(op, _, _, attribute, value)| {
            matches!(op, 5 | 15)
                && matches!(attribute, 13 | 101)
                && value.is_finite()
                && value > 0.0
        })
        .collect();
    if effects.is_empty() {
        return;
    }

    // An ally can have a unit that the provider never trains.
    let units = bindings::UNITS
        .iter()
        .copied()
        .chain(slots.units.iter().map(|(&id, &kind)| (kind, id)))
        .map(|(kind, id)| (CreationTarget::Unit(kind), id));
    let buildings = bindings::BUILDINGS
        .iter()
        .copied()
        .chain(slots.buildings.iter().map(|(&id, &kind)| (kind, id)));
    let foundations = buildings
        .clone()
        .map(|(kind, id)| (CreationTarget::Building(kind), id));
    let sites = buildings.map(|(kind, id)| (CreationTarget::Site(kind), id));
    for (target, id) in units.chain(foundations).chain(sites) {
        let is_site = matches!(target, CreationTarget::Site(_));
        let attribute = if is_site { 13 } else { 101 };
        let factor = effects
            .iter()
            .filter(|&&&(_, object, class, stat, _)| {
                if stat != attribute {
                    return false;
                }
                if object >= 0 {
                    id == object as u16
                } else {
                    class >= 0
                        && slots
                            .object_classes
                            .get(&id)
                            .is_some_and(|c| c.contains(&class))
                }
            })
            .map(|row| f64::from(row.4))
            .product::<f64>();
        // A faster site work rate reduces time for both unit and technology orders.
        let factor = if is_site { factor.recip() } else { factor };
        let permyriad = (factor * 10_000.0).round().max(1.0) as u32;
        if permyriad != 10_000 {
            rules.set_team_creation_factor(target, permyriad);
        }
    }
}

/// A provider need not own the unit or building that gains sight.
pub(in crate::civilisations) fn compile_sight(
    civ: &Civilisation,
    slots: &Slots,
    rules: &mut CivilisationRules,
) {
    let sight = |id: u16| {
        civ.team
            .iter()
            .filter(|&&(op, object, group, attr, _)| {
                matches!(op, 4 | 14)
                    && attr == 1
                    && if object >= 0 {
                        object as u16 == id
                    } else {
                        group >= 0
                            && civ.objects.get(&id).map_or_else(
                                || {
                                    slots
                                        .object_classes
                                        .get(&id)
                                        .is_some_and(|classes| classes.contains(&group))
                                },
                                |row| row.unit_class == group,
                            )
                    }
            })
            .map(|row| row.4)
            .sum::<f32>()
            .round()
            .clamp(-64.0, 64.0) as i16
    };
    for (kind, id) in bindings::UNITS
        .iter()
        .copied()
        .chain(slots.units.iter().map(|(&id, &kind)| (kind, id)))
    {
        let tiles = sight(bindings::unit_stats_id(kind, id));
        if tiles != 0 {
            rules.set_team_sight(kind, tiles);
        }
    }
    for (kind, id) in bindings::BUILDINGS
        .iter()
        .copied()
        .chain(slots.buildings.iter().map(|(&id, &kind)| (kind, id)))
    {
        let tiles = sight(id);
        if tiles != 0 {
            rules.set_team_building_sight(kind, tiles);
        }
    }
}
