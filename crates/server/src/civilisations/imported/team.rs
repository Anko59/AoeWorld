use super::{Civilisation, CivilisationRules, Slots, bindings};
use aoe_simulation::civilisation::CreationTarget;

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
