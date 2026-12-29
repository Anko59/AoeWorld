use super::*;
use aoe_core::{DiplomaticStance, TileRect};
use aoe_map::ResourceKind;

#[test]
fn free_technologies_complete_when_eligible_without_using_a_production_queue() {
    let config = WorldConfig::new(192, 192, Seed(11)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    let [player, other] = [PlayerId(0), PlayerId(1)];
    let mut rules = CivilisationRules::new(8);
    for (tech, previous) in [
        (Tech::Loom, None),
        (Tech::HorseCollar, Some(Tech::FeudalAge)),
        (Tech::HeavyPlow, Some(Tech::HorseCollar)),
        (Tech::LightCavalry, Some(Tech::CastleAge)),
    ] {
        rules.set_tech(
            tech,
            ResearchBaseline {
                cost: Stockpile::default(),
                seconds: 0,
                requirement: previous.map(|tech| ResearchPrerequisites {
                    technologies: tech.bit(),
                    required: 1,
                }),
            },
        );
    }
    world.set_civilisation_rules(player, rules).unwrap();
    let scout = world
        .initialize_village(player, TileCoord::new(35, 40))
        .unwrap();
    world
        .initialize_village(other, TileCoord::new(130, 130))
        .unwrap();
    assert!(world.has_researched(player, Tech::Loom));
    assert!(!world.has_researched(other, Tech::Loom));
    assert!(!world.has_researched(player, Tech::HorseCollar));
    let stockpile = world.player_economy(player).unwrap().stockpile;
    world.complete_research(player, Tech::FeudalAge, &mut Vec::new());
    assert!(world.has_researched(player, Tech::HorseCollar));
    assert!(!world.has_researched(player, Tech::HeavyPlow));
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(config).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    restored.complete_research(player, Tech::CastleAge, &mut Vec::new());
    assert!(restored.has_researched(player, Tech::HeavyPlow));
    assert!(restored.has_researched(player, Tech::LightCavalry));
    assert_eq!(restored.unit(scout).unwrap().kind, UnitKind::LightCavalry);
    assert_eq!(
        restored.player_economy(player).unwrap().stockpile,
        stockpile
    );
    assert!(
        restored
            .player_buildings(player)
            .all(|site| site.production_queue.is_empty())
    );
}

#[test]
fn age_gated_civilisation_combat_updates_live_units_and_keeps_damage_taken() {
    let config = WorldConfig::new(192, 192, Seed(11)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    let player = PlayerId(0);
    let mut rules = CivilisationRules::new(8);
    rules.set_stock_unit_effects(
        UnitKind::Knight,
        vec![
            NativeUnitEffect {
                tech: Tech::FeudalAge,
                stat: NativeUnitStat::HitPoints,
                change: NativeStatChange::Multiply(12_000),
            },
            NativeUnitEffect {
                tech: Tech::CastleAge,
                stat: NativeUnitStat::Attack(4),
                change: NativeStatChange::Add(200),
            },
        ],
    );
    world.set_civilisation_rules(player, rules).unwrap();
    world
        .initialize_village(player, TileCoord::new(30, 30))
        .unwrap();
    let planning_stats = world.civilisation_rules(player).unwrap().passive_combat(
        UnitKind::Knight,
        Tech::FeudalAge.bit() | Tech::CastleAge.bit(),
    );
    let knight = world
        .spawn_kind(player, UnitKind::Knight, position(45, 45))
        .unwrap();
    let other_knights = 100..132;
    for x in other_knights.clone() {
        world
            .spawn_kind(PlayerId(1), UnitKind::Knight, position(x, 100))
            .unwrap();
    }
    let baseline = world.unit_stats(knight).unwrap();
    let index = world.lookup[&knight];
    world.units[index].state.hp -= 10;
    world.publish_unit_changes(&[]);
    let mut changed = Vec::new();
    world.units.reset_accesses();
    world.complete_research(player, Tech::FeudalAge, &mut changed);
    let accesses = world.units.accesses();
    world.publish_unit_changes(&[]);
    assert_eq!(world.unit_changes(), &[knight]);
    let upgraded = world.unit(knight).unwrap();
    assert_eq!(upgraded.max_hp, baseline.hp * 12 / 10);
    assert_eq!(upgraded.max_hp, planning_stats.hp);
    assert_eq!(upgraded.hp, upgraded.max_hp - 10);
    assert!(changed.contains(&knight));
    assert_eq!(world.unit_stats(knight).unwrap().attack, baseline.attack);
    let mut changed = Vec::new();
    world.complete_research(player, Tech::CastleAge, &mut changed);
    assert_eq!(
        world.unit_stats(knight).unwrap().attack,
        baseline.attack + 2
    );
    assert_eq!(
        world.unit_stats(knight).unwrap().attack,
        planning_stats.attack
    );
    assert!(changed.contains(&knight));
    assert!(
        accesses < other_knights.len(),
        "civilisation bonus completion made {accesses} unit accesses"
    );
}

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
    personal.set_gather_source_multiplier(GatherSource::Resource(ResourceKind::Wood), 12_500);
    let mut team = CivilisationRules::new(8);
    team.set_team_gather_source_multiplier(GatherSource::Resource(ResourceKind::Wood), 12_000);
    let gold = GatherSource::Resource(ResourceKind::Gold);
    team.set_team_gather_yield(gold, 11_500);
    team.set_team_sight(UnitKind::Knight, 2);
    assert_eq!(
        personal.own_gather_multiplier(GatherSource::Resource(ResourceKind::Wood)),
        12_500
    );
    assert_eq!(
        team.own_gather_multiplier(GatherSource::Resource(ResourceKind::Wood)),
        12_000
    );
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
    assert_eq!(world.civilisation_gather_yield(a, gold), 10_000);
    assert_eq!(world.civilisation_gather_yield(b, gold), 11_500);
    for ally in [b, c] {
        world
            .set_diplomatic_stance(a, ally, DiplomaticStance::Ally)
            .unwrap();
        rate(&world, a, 15_000);
        assert_eq!(world.civilisation_gather_yield(a, gold), 11_500);
        assert_eq!(world.unit_stats(knight).unwrap().los, base_sight + 2);
    }
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(config).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    rate(&restored, a, 15_000);
    assert_eq!(restored.civilisation_gather_yield(a, gold), 11_500);
    assert_eq!(restored.unit_stats(knight).unwrap().los, base_sight + 2);
    for ally in [b, c] {
        restored
            .set_diplomatic_stance(a, ally, DiplomaticStance::Neutral)
            .unwrap();
    }
    rate(&restored, a, 12_500);
    assert_eq!(restored.civilisation_gather_yield(a, gold), 10_000);
    assert_eq!(restored.unit_stats(knight).unwrap().los, base_sight);
}

#[test]
fn team_outpost_sight_refreshes_existing_buildings_and_restores() {
    let config = WorldConfig::new(192, 192, Seed(11)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    let [a, b] = [PlayerId(0), PlayerId(1)];
    let mut rules = CivilisationRules::new(8);
    rules.set_team_building_sight(BuildingKind::Outpost, 3);
    world.set_civilisation_rules(b, rules).unwrap();
    let test_tile = |world: &GameWorld, player, x| {
        world.building_visible_to(player, TileRect::from_xywh(x, 30, 1, 1))
    };
    for (player, x) in [(a, 30), (b, 100)] {
        let kind = BuildingKind::Outpost;
        world
            .insert_building(player, kind, TileRect::from_xywh(x, 30, 1, 1), true)
            .unwrap();
    }
    let distance = i32::from(BuildingKind::Outpost.rules().los) + 2;
    assert!(test_tile(&world, b, 100 + distance));
    assert!(!test_tile(&world, a, 30 + distance));
    world
        .set_diplomatic_stance(a, b, DiplomaticStance::Ally)
        .unwrap();
    assert!(test_tile(&world, a, 30 + distance));
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(config).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert!(test_tile(&restored, a, 30 + distance));
    restored
        .set_diplomatic_stance(a, b, DiplomaticStance::Neutral)
        .unwrap();
    assert!(!test_tile(&restored, a, 30 + distance));
}

#[test]
fn allied_range_follows_mutual_diplomacy_on_existing_units() {
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(18)).unwrap()).unwrap();
    let [a, b] = [PlayerId(0), PlayerId(1)];
    let mut provider = CivilisationRules::new(8);
    let kind = UnitKind::Archer;
    provider.set_team_unit_stats(
        kind,
        vec![(NativeUnitStat::Range, NativeStatChange::Add(200))],
    );
    world.set_civilisation_rules(b, provider).unwrap();
    for (player, x) in [(a, 20), (b, 70)] {
        world
            .insert_building(
                player,
                BuildingKind::TownCenter,
                TileRect::from_xywh(x, 30, 4, 4),
                true,
            )
            .unwrap();
    }
    let archer = world.spawn_kind(a, kind, position(40, 40)).unwrap();
    let base = world.unit_stats(archer).unwrap().range;
    world
        .set_diplomatic_stance(a, b, DiplomaticStance::Ally)
        .unwrap();
    world
        .set_diplomatic_stance(b, a, DiplomaticStance::Ally)
        .unwrap();
    assert_eq!(world.unit_stats(archer).unwrap().range, base + 2);
    world
        .set_diplomatic_stance(a, b, DiplomaticStance::Enemy)
        .unwrap();
    assert_eq!(world.unit_stats(archer).unwrap().range, base);
}
