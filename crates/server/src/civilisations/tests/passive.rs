use super::*;
use aoe_simulation::UnitKind;

#[test]
fn native_passive_effects_change_recipe_cost_live_attack_hp_and_research_availability() {
    let mut civ = invented(8, "Riverfolk", true);
    civ.tree.push(CivilisationTreeNode {
        id: 448,
        name: "Scout".into(),
        kind: TreeKind::Unit,
        available: true,
        age: None,
        building: None,
        link: None,
        link_kind: None,
        trigger_tech: None,
        node_type: None,
    });
    civ.objects.insert(
        448,
        NativeObject {
            unit_class: 12,
            hp: 40,
            los_hundredths: 600,
            footprint_hundredths: [50; 2],
            garrison: 0,
            housing: 0,
            enabled: true,
            death_millis: None,
            speed_hundredths: Some(134),
            cost: Stockpile {
                food: 80,
                ..Stockpile::default()
            },
            locations: vec![NativeLocation {
                building: 101,
                seconds: 30,
                button: 1,
            }],
            required_tech: None,
            combat: Some(NativeCombat {
                base_armour: 0,
                attacks: vec![(4, 3)],
                armours: vec![],
                reload_centiseconds: 200,
                range_hundredths: 0,
                min_range_hundredths: 0,
                blast: Default::default(),
                accuracy: 100,
                projectile: None,
                windup_millis: None,
            }),
        },
    );
    civ.passive = vec![
        (5, 448, -1, 0, 1.25),
        (4, -1, 12, 9, 1026.0),
        (4, 448, -1, 5, 0.2),
        (5, 448, -1, 10, 0.75),
        (5, 448, -1, 103, 0.5),
        (5, -1, 12, 101, 0.8695652),
        (1, 1, 1, -1, 50.0),
        (102, -1, -1, -1, 22.0),
    ];
    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "b".repeat(64),
            civilisations: vec![civ],
        },
        std::path::PathBuf::new(),
    )
    .unwrap();
    let rules = &catalog.civs[&8].1;
    let browser = BrowserContent::decode(&browser_content_for(Some(rules))).unwrap();
    let scout = &browser.units[UnitKind::Scout as usize].combat;
    assert_eq!(scout.hp, 50);
    assert_eq!(scout.attack, 5);
    assert_eq!(scout.training.unwrap().cost.food, 40);
    assert_eq!(scout.training.unwrap().seconds, 26);
    assert_eq!(scout.speed_hundredths, Some(154));
    assert_eq!(scout.attack_period_centiseconds, 150);
    assert_eq!(
        rules.unit_damage(UnitKind::Scout).unwrap().attacks,
        [(4, 5)]
    );
    assert!(!rules.tech_available(Tech::Loom));
    assert!(!browser.techs[Tech::Loom as usize].available);
    let player = aoe_core::PlayerId(0);
    let mut world = aoe_simulation::GameWorld::new(
        aoe_core::WorldConfig::new(64, 64, aoe_core::Seed(1)).unwrap(),
    )
    .unwrap();
    world.set_civilisation_rules(player, rules.clone()).unwrap();
    let id = world
        .initialize_village(player, aoe_core::TileCoord::new(20, 20))
        .unwrap();
    let stats = world.unit_stats(id).unwrap();
    assert_eq!(stats.speed_hundredths, Some(154));
    assert_eq!(stats.attack_period_centiseconds, 150);
}

#[test]
fn native_team_sight_compiles_for_stock_buildings() {
    use aoe_core::{PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};
    use aoe_simulation::{BuildingKind, GameWorld};
    let mut civ = invented(8, "Riverfolk", true);
    civ.team = vec![(4, 598, -1, 1, 3.0)];
    let mut rules = aoe_simulation::civilisation::CivilisationRules::new(8);
    crate::civilisations::imported::compile_sight(&civ, &Default::default(), &mut rules);
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(11)).unwrap()).unwrap();
    let player = PlayerId(0);
    world.set_civilisation_rules(player, rules).unwrap();
    world
        .initialize_village(player, TileCoord::new(20, 20))
        .unwrap();
    let position = WorldPosition::from_tile_center(TileCoord::new(29, 30)).unwrap();
    let builder = world.spawn_villager(player, position).unwrap();
    let kind = BuildingKind::Outpost;
    let site = world
        .issue_build(player, &[builder], kind, TileCoord::new(30, 30), false)
        .unwrap();
    for _ in 0..650 {
        if world.building(site).unwrap().is_complete() {
            break;
        }
        world.advance();
    }
    assert!(world.building(site).unwrap().is_complete());
    let observed = TileRect::from_xywh(30 + i32::from(kind.rules().los) + 2, 30, 1, 1);
    assert!(world.building_visible_to(player, observed));
}

#[test]
fn transport_capacity_uses_the_native_garrison_and_saracen_multiplier() {
    let mut civ = invented(8, "Riverfolk", true);
    let mut transport = super::imported::row(70);
    transport.unit_class = 20;
    transport.garrison = 20;
    civ.objects.insert(545, transport);
    assert_eq!(
        civ.compiled(&crate::civilisations::imported::Slots::default())
            .unwrap()
            .transport_capacity,
        Some(20)
    );
    civ.passive = vec![(5, 545, -1, 2, 2.0)];
    civ.apply_passive_objects().unwrap();
    assert_eq!(
        civ.compiled(&crate::civilisations::imported::Slots::default())
            .unwrap()
            .transport_capacity,
        Some(40)
    );
}

#[test]
fn starting_balances_follow_stockpile_order_and_compose_with_direct_grants() {
    use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};
    use aoe_simulation::GameWorld;

    let mut civ = invented(8, "Riverfolk", true);
    civ.passive = vec![
        (1, 91, 0, -1, 57.0),
        (1, 0, 1, -1, 3.0),
        (1, 92, 0, -1, 38.0),
        (1, 93, 0, -1, 17.0),
        (1, 94, 0, -1, 61.0),
        (1, 94, 1, -1, -3.0),
    ];
    let rules = civ.compiled(&Default::default()).unwrap();
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(11)).unwrap()).unwrap();
    let player = PlayerId(0);
    world.set_civilisation_rules(player, rules).unwrap();
    world
        .initialize_village(player, TileCoord::new(20, 20))
        .unwrap();
    assert_eq!(
        world.player_economy(player).unwrap().stockpile,
        Stockpile {
            food: 60,
            wood: 38,
            stone: 17,
            gold: 58
        }
    );
}

#[test]
fn assigned_yield_and_scaled_carry_compose_in_profession_order() {
    use aoe_core::ResourceKind;
    use aoe_simulation::civilisation::{CivilisationRules, GatherSource};
    let mut civ = invented(8, "Riverfolk", true);
    civ.passive = vec![
        (1, 190, 0, -1, 1.25),
        (6, 190, 0, -1, 1.2),
        (4, 122, -1, 14, 5.0),
        (5, 122, -1, 14, 1.5),
        (5, 216, -1, 14, 1.5),
        (5, 13, -1, 14, 2.0),
    ];
    let mut expected = CivilisationRules::new(8);
    for source in [
        GatherSource::Resource(ResourceKind::Food),
        GatherSource::Farm,
        GatherSource::Hunt,
        GatherSource::Herd,
        GatherSource::ShoreFish,
        GatherSource::FishingShip,
    ] {
        expected.set_gather_yield(source, 15_000);
        expected.set_gather_source_multiplier(source, 15_000);
    }
    expected.set_gather_carry(GatherSource::Hunt, 25);
    expected.set_gather_carry(GatherSource::FishingShip, 15);
    let mut rules = CivilisationRules::new(8);
    civ.apply_passive_economy(&mut rules);
    assert_eq!(rules, expected);
}
