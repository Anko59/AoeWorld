use super::{
    imported::{row, unit},
    *,
};
use aoe_simulation::UnitKind;

#[test]
fn operating_site_work_rate_keeps_native_training_and_research_in_step() {
    use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};

    let mut civ = invented(1, "Northlanders", true);
    let mut center = row(1850);
    center.unit_class = 3;
    center.footprint_hundredths = [400; 2];
    civ.objects.insert(109, center);
    civ.tree.push(CivilisationTreeNode {
        id: 109,
        name: "Town Center".into(),
        kind: TreeKind::Building,
        available: true,
        age: Some(1),
        building: None,
        link: None,
        link_kind: None,
        trigger_tech: None,
        node_type: None,
    });
    civ.tree.push(unit(83, "Villager", 1, None, None));
    civ.passive = vec![(5, 109, -1, 13, 2.0)];
    let pack = CivilisationPack {
        dat_blake3: "a".repeat(64),
        civilisations: vec![civ],
    };
    let catalog = Catalog::from_pack(pack, Default::default()).unwrap();
    let player = PlayerId(0);
    let config = WorldConfig::new(64, 64, Seed(1)).unwrap();
    let mut world = aoe_simulation::GameWorld::new(config).unwrap();
    world
        .set_civilisation_rules(player, catalog.civs[&1].1.clone())
        .unwrap();
    world
        .initialize_village(player, TileCoord::new(20, 20))
        .unwrap();
    let center = world
        .buildings()
        .find(|center| center.kind == BuildingKind::TownCenter)
        .unwrap()
        .id;
    world
        .issue_train(player, center, UnitKind::Villager)
        .unwrap();
    world.issue_research(player, center, Tech::Loom).unwrap();
    let queue = &world.building(center).unwrap().production_queue;
    let hz = u64::from(config.tick_hz);
    let villager_ticks = hz * u64::from(aoe_simulation::VILLAGE_RULES.villager_training_seconds);
    let research_ticks = hz * u64::from(aoe_simulation::TECH_RULES[Tech::Loom as usize].seconds);
    assert_eq!(queue[0].total_ticks, villager_ticks.div_ceil(2));
    assert_eq!(queue[1].total_ticks, research_ticks.div_ceil(2));
}

#[test]
fn unique_research_with_only_a_unit_creation_effect_changes_the_native_queue() {
    use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};

    let mut civ = invented(1, "Northlanders", true);
    let mut villager = row(25);
    villager.locations = vec![NativeLocation {
        building: 109,
        seconds: 24,
        button: 1,
    }];
    civ.objects.insert(83, villager);
    civ.tree.push(unit(83, "Villager", 1, None, None));
    let id = 1401;
    let mut tech = unit(id, "Swift Training", 1, None, None);
    tech.kind = TreeKind::Tech;
    tech.building = Some(109);
    tech.node_type = Some("UniqueTech".into());
    civ.tree.push(tech);
    civ.research.insert(
        id,
        NativeResearch {
            commands: vec![(5, 83, -1, 101, 0.75)],
            cost: Stockpile::default(),
            locations: vec![NativeLocation {
                building: 109,
                seconds: 1,
                button: 6,
            }],
            prerequisites: vec![],
            required_count: 0,
        },
    );
    let pack = CivilisationPack {
        dat_blake3: "a".repeat(64),
        civilisations: vec![civ],
    };
    let catalog = Catalog::from_pack(pack, Default::default()).unwrap();
    let rules = &catalog.civs[&1].1;
    let (tech, _) = rules
        .imported_technologies()
        .find(|(_, row)| row.native_id == id)
        .unwrap();
    let config = WorldConfig::new(64, 64, Seed(1)).unwrap();
    let player = PlayerId(0);
    let mut world = aoe_simulation::GameWorld::new(config).unwrap();
    world.set_civilisation_rules(player, rules.clone()).unwrap();
    world
        .initialize_village(player, TileCoord::new(20, 20))
        .unwrap();
    let center = world
        .buildings()
        .find(|center| center.kind == BuildingKind::TownCenter)
        .unwrap()
        .id;
    world.issue_research(player, center, tech).unwrap();
    world
        .issue_train(player, center, UnitKind::Villager)
        .unwrap();
    let hz = u64::from(config.tick_hz);
    assert_eq!(
        world.building(center).unwrap().production_queue[1].total_ticks,
        24 * hz
    );
    for _ in 0..config.tick_hz {
        world.advance();
    }
    assert!(world.has_researched(player, tech));
    assert_eq!(
        world.building(center).unwrap().production_queue[0].total_ticks,
        18 * hz
    );
}

#[test]
fn the_team_research_timer_applies_to_mutual_allies_without_speeding_up_training() {
    use aoe_core::{DiplomaticStance, PlayerId, Seed, TileCoord, WorldConfig};

    let mut civ = invented(1, "Northlanders", true);
    civ.tree.push(unit(83, "Villager", 1, None, None));
    civ.team = vec![(1, 86, 0, -1, 0.8)];
    let pack = CivilisationPack {
        dat_blake3: "a".repeat(64),
        civilisations: vec![civ],
    };
    let catalog = Catalog::from_pack(pack, Default::default()).unwrap();
    let config = WorldConfig::new(100, 100, Seed(1)).unwrap();
    let mut world = aoe_simulation::GameWorld::new(config).unwrap();
    let [owner, ally, stranger] = [PlayerId(0), PlayerId(1), PlayerId(2)];
    world
        .set_civilisation_rules(owner, catalog.civs[&1].1.clone())
        .unwrap();
    for (player, start) in [
        (owner, TileCoord::new(20, 20)),
        (ally, TileCoord::new(60, 20)),
        (stranger, TileCoord::new(20, 60)),
    ] {
        world.initialize_village(player, start).unwrap();
    }
    world
        .set_diplomatic_stance(owner, ally, DiplomaticStance::Ally)
        .unwrap();
    world.introduce(stranger, owner);
    world.offer_alliance(stranger, owner).unwrap();
    assert!(world.offered_alliance(stranger, owner));

    let hz = u64::from(config.tick_hz);
    for (player, rate) in [(owner, 80), (ally, 80), (stranger, 100)] {
        let center = world
            .buildings()
            .find(|center| center.player == player && center.kind == BuildingKind::TownCenter)
            .unwrap()
            .id;
        world
            .issue_train(player, center, UnitKind::Villager)
            .unwrap();
        world.issue_research(player, center, Tech::Loom).unwrap();
        let town = world.building(center).unwrap();
        let queue = &town.production_queue;
        assert_eq!(
            queue[0].total_ticks,
            hz * u64::from(aoe_simulation::VILLAGE_RULES.villager_training_seconds)
        );
        assert_eq!(
            queue[1].total_ticks,
            hz * u64::from(aoe_simulation::TECH_RULES[Tech::Loom as usize].seconds) * rate / 100
        );
    }
}

#[test]
fn the_operating_site_uses_the_native_building_record_for_its_current_age() {
    use aoe_core::{PlayerId, Seed, TileRect, WorldConfig};
    use aoe_simulation::{Age, STAGE_VERSION, StageBuilding, StageList, StagePlayer};

    let mut civ = invented(1, "Northlanders", true);
    let mut center = unit(109, "Town Center", 1, None, None);
    center.kind = TreeKind::Building;
    civ.tree.push(center);
    civ.tree.push(unit(83, "Villager", 1, None, None));
    let mut age = unit(101, "Feudal Age", 1, None, None);
    age.kind = TreeKind::Tech;
    age.building = Some(109);
    civ.tree.push(age);
    civ.objects.insert(
        109,
        NativeObject {
            unit_class: 3,
            footprint_hundredths: [400; 2],
            ..row(1850)
        },
    );
    civ.research.insert(
        101,
        NativeResearch {
            commands: vec![],
            cost: Stockpile::default(),
            locations: vec![NativeLocation {
                building: 109,
                seconds: 2,
                button: 1,
            }],
            prerequisites: vec![],
            required_count: 0,
        },
    );
    civ.passive = vec![(5, 109, -1, 13, 2.0), (5, 71, -1, 13, 4.0)];
    let pack = CivilisationPack {
        dat_blake3: "a".repeat(64),
        civilisations: vec![civ],
    };
    let catalog = Catalog::from_pack(pack, Default::default()).unwrap();
    let config = WorldConfig::new(100, 100, Seed(1)).unwrap();
    let mut world = aoe_simulation::GameWorld::new(config).unwrap();
    let player = PlayerId(0);
    world
        .set_civilisation_rules(player, catalog.civs[&1].1.clone())
        .unwrap();
    let sites = [
        (BuildingKind::TownCenter, 20, 4),
        (BuildingKind::Mill, 31, 2),
        (BuildingKind::Barracks, 38, 3),
    ];
    let applied = world.apply_stage_list(&StageList {
        version: STAGE_VERSION,
        tick: 0,
        resources: None,
        players: vec![StagePlayer {
            player,
            stockpile: Stockpile {
                food: 200,
                ..Stockpile::default()
            },
            age: Age::Dark,
        }],
        buildings: sites
            .into_iter()
            .map(|(kind, x, side)| StageBuilding {
                player,
                kind,
                footprint: TileRect::from_xywh(x, 20, side, side),
            })
            .collect(),
        units: Vec::new(),
    });
    assert_eq!(applied.buildings_placed, 3);
    let center = world
        .buildings()
        .find(|center| center.kind == BuildingKind::TownCenter)
        .unwrap()
        .id;
    world
        .issue_research(player, center, Tech::FeudalAge)
        .unwrap();
    world
        .issue_train(player, center, UnitKind::Villager)
        .unwrap();
    let base = u64::from(config.tick_hz)
        * u64::from(aoe_simulation::VILLAGE_RULES.villager_training_seconds);
    assert_eq!(
        world.building(center).unwrap().production_queue[1].total_ticks,
        base.div_ceil(2)
    );
    while !world.has_researched(player, Tech::FeudalAge) && world.tick().0 < 60 {
        world.advance();
    }
    assert!(world.has_researched(player, Tech::FeudalAge));
    assert_eq!(
        world.building(center).unwrap().production_queue[0].total_ticks,
        base.div_ceil(4)
    );
}
