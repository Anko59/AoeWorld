use super::{
    imported::{row, unit},
    *,
};
use aoe_core::{
    DiplomaticStance, EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition,
};
use aoe_simulation::{
    Age, GameWorld, STAGE_VERSION, StageBuilding, StageList, StagePlayer, StageUnit, UnitKind,
};

#[test]
fn allied_creation_times_match_recipient_classes_once_per_civilisation() {
    let mut receiver = invented(1, "Northlanders", true);
    let mut provider = invented(2, "Riverfolk", true);
    provider.team = vec![(5, -1, 36, 101, 0.8), (5, 70, -1, 101, 0.5)];
    let mut archer = row(45);
    archer.unit_class = 36;
    archer.cost = Stockpile::default();
    archer.locations = vec![NativeLocation {
        building: 87,
        seconds: 30,
        button: 1,
    }];
    receiver.objects.insert(4, archer);
    receiver.tree.push(unit(4, "Archer", 2, None, None));
    let mut house = row(550);
    house.unit_class = 3;
    house.cost = Stockpile::default();
    house.locations = vec![NativeLocation {
        building: 118,
        seconds: 24,
        button: 1,
    }];
    receiver.objects.insert(70, house);
    receiver.tree.push(CivilisationTreeNode {
        kind: TreeKind::Building,
        node_type: None,
        ..unit(70, "House", 1, None, None)
    });
    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![receiver, provider],
        },
        Default::default(),
    )
    .unwrap();
    let [player, first, second] = [PlayerId(0), PlayerId(1), PlayerId(2)];
    let config = WorldConfig::new(100, 100, Seed(19)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    world.set_fog_disabled(true);
    for (player, id) in [(player, 1), (first, 2), (second, 2)] {
        world
            .set_civilisation_rules(player, catalog.civs[&id].1.clone())
            .unwrap();
    }
    let buildings = [
        (player, BuildingKind::ArcheryRange, 30, 30, 3),
        (player, BuildingKind::House, 35, 30, 2),
        (first, BuildingKind::House, 65, 65, 2),
        (second, BuildingKind::House, 85, 85, 2),
    ]
    .into_iter()
    .map(|(player, kind, x, y, side)| StageBuilding {
        player,
        kind,
        footprint: TileRect::from_xywh(x, y, side, side),
    })
    .collect();
    let applied = world.apply_stage_list(&StageList {
        version: STAGE_VERSION,
        tick: 0,
        resources: None,
        players: [player, first, second]
            .into_iter()
            .map(|player| StagePlayer {
                player,
                age: Age::Feudal,
                stockpile: Stockpile::default(),
            })
            .collect(),
        buildings,
        units: vec![StageUnit {
            player,
            kind: UnitKind::Villager,
            position: WorldPosition::from_tile_center(TileCoord::new(39, 39)).unwrap(),
        }],
    });
    assert_eq!((applied.buildings_placed, applied.units_placed), (4, 1));
    let range = world
        .buildings()
        .find(|building| building.kind == BuildingKind::ArcheryRange)
        .unwrap()
        .id;
    let villager = world.units().next().unwrap().id;
    let training_ticks = |world: &mut GameWorld, site: EntityId| {
        world.issue_train(player, site, UnitKind::Archer).unwrap();
        let entry = world.building(site).unwrap().production_queue[0];
        world
            .issue_cancel_production(player, site, entry.id, false)
            .unwrap();
        entry.total_ticks
    };
    let build_work = |world: &mut GameWorld, tile| {
        let site = world
            .issue_build(player, &[villager], BuildingKind::House, tile, false)
            .unwrap();
        world.building(site).unwrap().work_total
    };
    let ticks = u64::from(config.tick_hz);
    let base_work = build_work(&mut world, TileCoord::new(40, 40));
    assert_eq!(training_ticks(&mut world, range), 30 * ticks);
    for (ally, tile) in [(first, 43), (second, 46)] {
        world.introduce(player, ally);
        world.offer_alliance(player, ally).unwrap();
        if ally == first {
            assert_eq!(training_ticks(&mut world, range), 30 * ticks);
        }
        world.offer_alliance(ally, player).unwrap();
        assert_eq!(training_ticks(&mut world, range), 24 * ticks);
        assert_eq!(
            build_work(&mut world, TileCoord::new(tile, 40)),
            base_work / 2
        );
    }
    world.issue_train(player, range, UnitKind::Archer).unwrap();
    let snapshot = world.snapshot([0; 32]).unwrap();
    let bytes = postcard::to_allocvec(&snapshot).unwrap();
    let mut restored = GameWorld::new(config).unwrap();
    restored
        .restore_snapshot(&postcard::from_bytes(&bytes).unwrap(), [0; 32], &|| false)
        .unwrap();
    let restored_entry = restored.building(range).unwrap().production_queue[0];
    assert_eq!(restored_entry.total_ticks, 24 * ticks);
    restored
        .issue_cancel_production(player, range, restored_entry.id, false)
        .unwrap();
    assert_eq!(training_ticks(&mut restored, range), 24 * ticks);
    world
        .issue_cancel_production(player, range, restored_entry.id, false)
        .unwrap();
    for ally in [first, second] {
        world
            .set_diplomatic_stance(player, ally, DiplomaticStance::Neutral)
            .unwrap();
    }
    assert_eq!(training_ticks(&mut world, range), 30 * ticks);
}

#[test]
fn team_site_work_rate_scales_research_training_and_queued_upgrades() {
    let mut civ = invented(1, "Northlanders", true);
    civ.team = vec![(5, 87, -1, 13, 1.25), (5, 24, -1, 101, 0.8)];
    for (id, name, seconds) in [(4, "Archer", 30), (24, "Crossbowman", 40)] {
        let mut unit_row = row(45);
        unit_row.cost = Stockpile::default();
        unit_row.locations = vec![NativeLocation {
            building: 87,
            seconds,
            button: 1,
        }];
        civ.objects.insert(id, unit_row);
        civ.tree.push(unit(id, name, 2, None, None));
    }
    civ.tree.push(CivilisationTreeNode {
        kind: TreeKind::Tech,
        ..unit(100, "Crossbowman upgrade", 3, None, None)
    });
    civ.research.insert(
        100,
        NativeResearch {
            cost: Stockpile::default(),
            locations: vec![NativeLocation {
                building: 87,
                seconds: 10,
                button: 1,
            }],
            prerequisites: vec![],
            required_count: 0,
            commands: vec![],
        },
    );
    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![civ],
        },
        Default::default(),
    )
    .unwrap();
    let player = PlayerId(0);
    let config = WorldConfig::new(100, 100, Seed(19)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    world
        .set_civilisation_rules(player, catalog.civs[&1].1.clone())
        .unwrap();
    world.apply_stage_list(&StageList {
        version: STAGE_VERSION,
        tick: 0,
        resources: None,
        players: vec![StagePlayer {
            player,
            age: Age::Castle,
            stockpile: Stockpile::default(),
        }],
        buildings: vec![StageBuilding {
            player,
            kind: BuildingKind::ArcheryRange,
            footprint: TileRect::from_xywh(30, 30, 3, 3),
        }],
        units: Vec::new(),
    });
    let range = world.buildings().next().unwrap().id;
    world
        .issue_research(player, range, Tech::Crossbowman)
        .unwrap();
    world.issue_train(player, range, UnitKind::Archer).unwrap();
    let ticks = u64::from(config.tick_hz);
    let queue = &world.building(range).unwrap().production_queue;
    assert_eq!(queue[0].total_ticks, 8 * ticks);
    assert_eq!(queue[1].total_ticks, 24 * ticks);
    for _ in 0..8 * ticks {
        world.advance();
    }
    assert!(world.has_researched(player, Tech::Crossbowman));
    let entry = world.building(range).unwrap().production_queue[0];
    assert_eq!(entry.kind.unit(), Some(UnitKind::Crossbowman));
    assert_eq!(entry.total_ticks, 512);
}
