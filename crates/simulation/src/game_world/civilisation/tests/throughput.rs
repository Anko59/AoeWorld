use super::*;

#[test]
fn team_research_time_composes_with_site_speed_except_for_age_upgrades() {
    let cfg = WorldConfig::new(100, 100, Seed(21)).unwrap();
    let mut world = GameWorld::new(cfg).unwrap();
    let player = PlayerId(0);
    let mut rules = CivilisationRules::new(1);
    rules.set_team_creation_factor(CreationTarget::Research, 8_000);
    rules.set_team_creation_factor(CreationTarget::Site(BuildingKind::TownCenter), 5_000);
    world.set_civilisation_rules(player, rules).unwrap();
    let team = &world.economy.team_bonuses[&player];
    assert_eq!(
        team.research_ticks(Tech::Loom, BuildingKind::TownCenter, 100),
        40
    );
    assert_eq!(
        team.research_ticks(Tech::FeudalAge, BuildingKind::TownCenter, 100),
        50
    );
}
