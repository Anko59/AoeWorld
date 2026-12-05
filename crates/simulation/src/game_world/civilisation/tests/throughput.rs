use super::*;

#[test]
fn timed_site_work_scales_training_and_research_and_keeps_queue_progress() {
    let cfg = WorldConfig::new(100, 100, Seed(21)).unwrap();
    let mut world = GameWorld::new(cfg).unwrap();
    let player = PlayerId(0);
    let mut rules = CivilisationRules::new(1);
    rules.set_creation_effects(
        CreationTarget::Site(BuildingKind::TownCenter),
        vec![(None, 7_500), (Some(Tech::FeudalAge), 8_000)],
    );
    world.set_civilisation_rules(player, rules).unwrap();
    world
        .initialize_village(player, TileCoord::new(30, 30))
        .unwrap();
    let center = world.player_buildings(player).next().unwrap().id;
    world
        .issue_train(player, center, UnitKind::Villager)
        .unwrap();
    world.issue_research(player, center, Tech::Loom).unwrap();
    for _ in 0..10 {
        world.advance();
    }
    let before = world.building(center).unwrap().production_queue.clone();
    let default =
        u64::from(cfg.tick_hz) * u64::from(crate::VILLAGE_RULES.villager_training_seconds);
    assert_eq!(before[0].total_ticks, scale_creation_time(default, 7_500));
    assert!(before[0].progress_ticks > 0);
    let balance = world.player_economy(player).unwrap().stockpile;
    world.complete_research(player, Tech::FeudalAge, &mut Vec::new());
    world
        .issue_train(player, center, UnitKind::Villager)
        .unwrap();
    let after = &world.building(center).unwrap().production_queue;
    assert_eq!(after[0].total_ticks, scale_creation_time(default, 6_000));
    assert_eq!(
        after[1].total_ticks,
        scale_creation_time(before[1].total_ticks, 8_000)
    );
    assert_eq!(after[2].total_ticks, after[0].total_ticks);
    assert_eq!(
        after[0].progress_ticks,
        before[0].progress_ticks * after[0].total_ticks / before[0].total_ticks
    );
    assert_eq!(after[0].paid, before[0].paid);
    assert_eq!(after[1].paid, before[1].paid);
    assert_eq!(
        world.player_economy(player).unwrap().stockpile.food,
        balance.food - crate::VILLAGE_RULES.villager_food_cost
    );
}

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
