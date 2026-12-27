use super::{
    imported::{row, unit},
    *,
};
use aoe_simulation::UnitKind;

#[test]
fn the_land_refund_task_uses_the_imported_class_and_cost() {
    use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};

    let mut civ = invented(1, "Northlanders", true);
    let mut villager = row(25);
    villager.unit_class = 4;
    villager.cost = Stockpile {
        food: 50,
        ..Stockpile::default()
    };
    villager.locations = vec![NativeLocation {
        building: 109,
        seconds: 25,
        button: 1,
    }];
    civ.tree.push(unit(83, "Villager", 1, None, None));
    civ.objects.insert(83, villager);
    civ.passive = vec![(1, 295, 0, -1, 0.15)];

    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![civ],
        },
        Default::default(),
    )
    .unwrap();
    let player = PlayerId(0);
    let config = WorldConfig::new(64, 64, Seed(1)).unwrap();
    let mut world = aoe_simulation::GameWorld::new(config).unwrap();
    world
        .set_civilisation_rules(player, catalog.civs[&1].1.clone())
        .unwrap();
    world
        .initialize_village(player, TileCoord::new(20, 20))
        .unwrap();
    let villager = world
        .units()
        .find(|unit| unit.kind == UnitKind::Villager)
        .unwrap()
        .id;
    let before = world.player_economy(player).unwrap().stockpile.food;
    world.issue_delete(player, &[villager]).unwrap();
    assert_eq!(
        world.player_economy(player).unwrap().stockpile.food,
        before + 7
    );
}

#[test]
fn the_raze_task_uses_the_class_and_price_of_the_defenders_building() {
    use aoe_core::{PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};
    use aoe_simulation::{Age, STAGE_VERSION, StageBuilding, StageList, StagePlayer};

    let mut attacker = invented(1, "Raiders", true);
    attacker.passive = vec![(1, 291, 0, -1, 250.0)];
    let mut defender = invented(2, "Settlers", true);
    let mut house = unit(70, "House", 1, None, None);
    house.kind = TreeKind::Building;
    defender.tree.push(house);
    defender.objects.insert(
        70,
        NativeObject {
            unit_class: 3,
            cost: Stockpile {
                wood: 30,
                ..Stockpile::default()
            },
            footprint_hundredths: [200; 2],
            ..row(1)
        },
    );
    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![attacker, defender],
        },
        Default::default(),
    )
    .unwrap();
    let players = [PlayerId(0), PlayerId(1)];
    let config = WorldConfig::new(100, 100, Seed(1)).unwrap();
    let mut world = aoe_simulation::GameWorld::new(config).unwrap();
    world.set_fog_disabled(true);
    for (player, civ) in players.into_iter().zip([1, 2]) {
        world
            .set_civilisation_rules(player, catalog.civs[&civ].1.clone())
            .unwrap();
    }
    let applied = world.apply_stage_list(&StageList {
        version: STAGE_VERSION,
        tick: 0,
        resources: None,
        players: players
            .into_iter()
            .map(|player| StagePlayer {
                player,
                stockpile: Stockpile::default(),
                age: Age::Dark,
            })
            .collect(),
        buildings: vec![
            StageBuilding {
                player: players[0],
                kind: BuildingKind::TownCenter,
                footprint: TileRect::from_xywh(20, 32, 4, 4),
            },
            StageBuilding {
                player: players[1],
                kind: BuildingKind::House,
                footprint: TileRect::from_xywh(45, 32, 2, 2),
            },
        ],
        units: Vec::new(),
    });
    assert_eq!(applied.buildings_placed, 2);
    let house = world
        .buildings()
        .find(|building| building.kind == BuildingKind::House)
        .unwrap()
        .id;
    let position = WorldPosition::from_tile_center(TileCoord::new(44, 32)).unwrap();
    let militia = world.spawn_militia(players[0], position).unwrap();
    world.issue_attack(players[0], militia, house).unwrap();
    for _ in 0..120 {
        world.advance();
        if world.building(house).is_none() {
            break;
        }
    }
    assert!(world.building(house).is_none());
    assert_eq!(world.player_economy(players[0]).unwrap().stockpile.wood, 7);
}
