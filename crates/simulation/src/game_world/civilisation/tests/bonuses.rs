use super::*;
use aoe_core::{DiplomaticStance, TileRect};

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
    let scout = world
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
    assert_eq!(world.unit_changes(), &[scout, knight]);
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
