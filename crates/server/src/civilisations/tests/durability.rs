use super::{
    imported::{row, unit},
    *,
};
use aoe_core::{PlayerId, Seed, TileRect, WorldConfig};
use aoe_simulation::{Age, STAGE_VERSION, StageBuilding, StageList, StagePlayer};

#[test]
fn native_starting_hp_scaling_applies_to_the_new_age_base() {
    let mut civ = invented(1, "Northlanders", true);
    let mut house = unit(70, "House", 1, None, None);
    house.kind = TreeKind::Building;
    civ.tree.push(house);
    civ.objects.insert(
        70,
        NativeObject {
            unit_class: 3,
            ..row(550)
        },
    );
    let mut age = unit(101, "Feudal Age", 1, None, None);
    age.kind = TreeKind::Tech;
    age.building = Some(109);
    civ.tree.push(age);
    civ.research.insert(
        101,
        NativeResearch {
            commands: vec![],
            cost: Stockpile::default(),
            locations: vec![NativeLocation {
                building: 109,
                seconds: 1,
                button: 1,
            }],
            prerequisites: vec![],
            required_count: 0,
        },
    );
    civ.passive = vec![(5, 70, -1, 0, 1.1)];
    civ.age_passive[0] = vec![(5, 70, -1, 0, 1.0909)];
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
        (BuildingKind::House, 45, 2),
    ];
    let applied = world.apply_stage_list(&StageList {
        version: STAGE_VERSION,
        tick: 0,
        resources: None,
        players: vec![StagePlayer {
            player,
            stockpile: Stockpile::default(),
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
    assert_eq!(applied.buildings_placed, 4);
    let house = world
        .buildings()
        .find(|building| building.kind == BuildingKind::House)
        .unwrap()
        .id;
    assert_eq!(world.building(house).unwrap().max_hp, 605);
    let center = world
        .buildings()
        .find(|center| center.kind == BuildingKind::TownCenter)
        .unwrap()
        .id;
    world
        .issue_research(player, center, Tech::FeudalAge)
        .unwrap();
    for _ in 0..config.tick_hz * 2 {
        world.advance();
    }
    assert!(world.has_researched(player, Tech::FeudalAge));
    assert_eq!(world.building(house).unwrap().max_hp, 900);
}
