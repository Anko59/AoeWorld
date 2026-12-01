use crate::{Age, BuildingKind, rules};

#[test]
fn town_center_construction_rules_are_exposed_to_bots() {
    assert!(rules::building_buildable(BuildingKind::TownCenter));
    assert_eq!(
        rules::building_required_age(BuildingKind::TownCenter),
        Age::Castle
    );
    let cost = rules::building_cost(BuildingKind::TownCenter);
    assert_eq!(
        (cost.food, cost.wood, cost.gold, cost.stone),
        (0, 275, 0, 100)
    );
    assert_eq!(rules::building_build_seconds(BuildingKind::TownCenter), 150);
    assert_eq!(rules::building_requires(BuildingKind::TownCenter), None);
}

#[test]
fn road_rules_expose_the_dark_age_route_improvement() {
    use crate::{Age, BuildingKind};
    assert!(crate::rules::building_buildable(BuildingKind::Road));
    assert_eq!(crate::rules::building_cost(BuildingKind::Road).wood, 1);
    assert_eq!(crate::rules::building_build_seconds(BuildingKind::Road), 2);
    assert_eq!(
        crate::rules::building_required_age(BuildingKind::Road),
        Age::Dark
    );
}

#[test]
fn a_missing_upgrade_does_not_remove_the_trainable_base_unit() {
    use crate::{Tech, UnitKind};
    use aoe_simulation::civilisation::CivilisationRules;

    let mut native = CivilisationRules::new(1);
    native.set_unit_available(aoe_simulation::UnitKind::Crossbowman, false);
    native.set_tech_available(aoe_simulation::Tech::Crossbowman, false);
    let civ = rules::Civilisation::from_rules(native);
    let options = civ.training_options(
        BuildingKind::ArcheryRange,
        Age::Castle,
        &[Tech::Crossbowman],
    );
    assert!(options.contains(&UnitKind::Archer));
    assert!(!options.contains(&UnitKind::Crossbowman));
    assert!(
        !civ.technologies()
            .iter()
            .any(|row| row.tech == Tech::Crossbowman)
    );
}
