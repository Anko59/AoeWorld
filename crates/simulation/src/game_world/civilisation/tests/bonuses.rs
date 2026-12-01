use super::*;
use aoe_core::{DiplomaticStance, TileRect};
use aoe_map::ResourceKind;

#[test]
fn civilisation_grants_starting_and_age_resources_once() {
    let config = WorldConfig::new(192, 192, Seed(11)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    let player = PlayerId(0);
    let mut rules = CivilisationRules::new(8);
    let mut starting = crate::VILLAGE_RULES.starting_stockpile;
    starting.wood += 50;
    rules.set_starting_stockpile(starting);
    rules.set_age_resources(Age::Feudal, [0, 200, 0, 0]);
    world.set_civilisation_rules(player, rules).unwrap();
    world
        .initialize_village(player, TileCoord::new(40, 40))
        .unwrap();
    assert_eq!(world.player_economy(player).unwrap().stockpile, starting);
    world.complete_research(player, Tech::FeudalAge, &mut Vec::new());
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(config).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    restored.complete_research(player, Tech::FeudalAge, &mut Vec::new());
    starting.wood += 200;
    assert_eq!(restored.player_economy(player).unwrap().stockpile, starting);
}

#[test]
fn gathering_uses_personal_and_distinct_allied_civilisation_bonuses() {
    let config = WorldConfig::new(192, 192, Seed(11)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    let [a, b, c] = [PlayerId(0), PlayerId(1), PlayerId(2)];
    let mut personal = CivilisationRules::new(4);
    personal.set_gather_multiplier(ResourceKind::Wood, 12_500);
    let mut team = CivilisationRules::new(8);
    team.set_team_gather_multiplier(ResourceKind::Wood, 12_000);
    team.set_team_sight(UnitKind::Knight, 2);
    for (index, (player, rules)) in [(a, personal), (b, team.clone()), (c, team)]
        .into_iter()
        .enumerate()
    {
        world.set_civilisation_rules(player, rules).unwrap();
        world
            .insert_building(
                player,
                BuildingKind::TownCenter,
                TileRect::from_xywh(30 + index as i32 * 50, 30, 4, 4),
                true,
            )
            .unwrap();
    }
    let base =
        u32::from(crate::VILLAGE_RULES.gather_hundredths_per_second[ResourceKind::Wood as usize]);
    let knight = world
        .spawn_kind(a, UnitKind::Knight, position(40, 40))
        .unwrap();
    let base_sight = world.unit_stats(knight).unwrap().los;
    let rate = |world: &GameWorld, player, percent: u32| {
        let (numerator, denominator) = world.gather_rate(player, ResourceKind::Wood);
        assert_eq!(
            u64::from(numerator) * 10_000,
            u64::from(base) * u64::from(percent) * u64::from(denominator),
        );
    };
    rate(&world, a, 12_500);
    rate(&world, b, 12_000);
    for ally in [b, c] {
        world
            .set_diplomatic_stance(a, ally, DiplomaticStance::Ally)
            .unwrap();
        rate(&world, a, 15_000);
        assert_eq!(world.unit_stats(knight).unwrap().los, base_sight + 2);
    }
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(config).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    rate(&restored, a, 15_000);
    assert_eq!(restored.unit_stats(knight).unwrap().los, base_sight + 2);
    for ally in [b, c] {
        restored
            .set_diplomatic_stance(a, ally, DiplomaticStance::Neutral)
            .unwrap();
    }
    rate(&restored, a, 12_500);
    assert_eq!(restored.unit_stats(knight).unwrap().los, base_sight);
}
