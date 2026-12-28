use super::{
    imported::{row, unit},
    *,
};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};
use aoe_simulation::{
    Age, GameWorld, STAGE_VERSION, StageBuilding, StageList, StagePlayer, UnitKind,
};

const PLAYER: PlayerId = PlayerId(0);
const TECH: u16 = 1401;

fn prices(food: u32, wood: u32, gold: u32, stone: u32) -> Stockpile {
    Stockpile {
        food,
        wood,
        gold,
        stone,
    }
}

fn research(civ: &mut Civilisation, commands: Vec<NativeEffectCommand>) {
    civ.tree.push(CivilisationTreeNode {
        id: TECH,
        name: "Repriced recipes".into(),
        kind: TreeKind::Tech,
        available: true,
        age: Some(3),
        building: Some(82),
        link: None,
        link_kind: None,
        trigger_tech: None,
        node_type: Some("UniqueTech".into()),
    });
    civ.research.insert(
        TECH,
        NativeResearch {
            cost: Stockpile::default(),
            locations: vec![NativeLocation {
                building: 82,
                seconds: 1,
                button: 6,
            }],
            prerequisites: vec![102],
            required_count: 1,
            commands,
        },
    );
}

fn world(
    civ: Civilisation,
    sites: &[(BuildingKind, i32, i32, i32)],
) -> (GameWorld, WorldConfig, Tech) {
    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![civ],
        },
        Default::default(),
    )
    .unwrap();
    let rules = &catalog.civs[&1].1;
    let (tech, _) = rules
        .imported_technologies()
        .find(|(_, row)| row.native_id == TECH)
        .expect("research with a supported price effect has a command card");
    let config = WorldConfig::new(72, 72, Seed(19)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    world.set_fog_disabled(true);
    world.set_civilisation_rules(PLAYER, rules.clone()).unwrap();
    let applied = world.apply_stage_list(&StageList {
        version: STAGE_VERSION,
        tick: 0,
        resources: None,
        players: vec![StagePlayer {
            player: PLAYER,
            stockpile: prices(300, 300, 300, 300),
            age: Age::Castle,
        }],
        buildings: sites
            .iter()
            .map(|&(kind, x, y, side)| StageBuilding {
                player: PLAYER,
                kind,
                footprint: TileRect::from_xywh(x, y, side, side),
            })
            .collect(),
        units: Vec::new(),
    });
    assert_eq!(applied.buildings_placed, sites.len());
    (world, config, tech)
}

fn site(world: &GameWorld, kind: BuildingKind) -> EntityId {
    world.buildings().find(|b| b.kind == kind).unwrap().id
}

fn finish(world: &mut GameWorld, config: WorldConfig, tech: Tech) {
    world
        .issue_research(PLAYER, site(world, BuildingKind::Castle), tech)
        .unwrap();
    for _ in 0..config.tick_hz {
        world.advance();
    }
    assert!(world.has_researched(PLAYER, tech));
}

#[test]
fn native_research_discount_uses_the_players_current_age_and_refunds_the_paid_price() {
    let mut civ = invented(1, "Northlanders", true);
    civ.tree.push(CivilisationTreeNode {
        kind: TreeKind::Tech,
        building: Some(109),
        node_type: None,
        ..unit(102, "Castle Age", 2, None, None)
    });
    civ.passive = vec![(1, 85, 0, -1, 1.0)];
    civ.age_passive = [0.95, 0.90, 0.85].map(|factor| vec![(1, 85, 0, -1, factor)]);
    civ.research.insert(
        22,
        NativeResearch {
            cost: prices(0, 0, 100, 0),
            locations: vec![NativeLocation {
                building: 109,
                seconds: 25,
                button: 6,
            }],
            prerequisites: vec![],
            required_count: 0,
            commands: vec![],
        },
    );
    let pack = CivilisationPack {
        dat_blake3: "a".repeat(64),
        civilisations: vec![civ],
    };
    let catalog = Catalog::from_pack(pack, Default::default()).unwrap();
    let config = WorldConfig::new(72, 72, Seed(19)).unwrap();
    let initial = prices(1000, 0, 300, 0);
    for (age, gold) in [
        (Age::Dark, 100),
        (Age::Feudal, 95),
        (Age::Castle, 90),
        (Age::Imperial, 85),
    ] {
        let mut world = GameWorld::new(config).unwrap();
        world
            .set_civilisation_rules(PLAYER, catalog.civs[&1].1.clone())
            .unwrap();
        let buildings = [
            (BuildingKind::TownCenter, 10),
            (BuildingKind::ArcheryRange, 20),
            (BuildingKind::Market, 30),
        ]
        .map(|(kind, x)| StageBuilding {
            player: PLAYER,
            kind,
            footprint: TileRect::from_xywh(x, 10, kind.rules().side, kind.rules().depth),
        })
        .to_vec();
        let applied = world.apply_stage_list(&StageList {
            version: STAGE_VERSION,
            tick: 0,
            resources: None,
            players: vec![StagePlayer {
                player: PLAYER,
                stockpile: initial,
                age,
            }],
            buildings,
            units: Vec::new(),
        });
        assert_eq!(applied.buildings_placed, 3);
        let center = site(&world, BuildingKind::TownCenter);
        world.issue_research(PLAYER, center, Tech::Loom).unwrap();
        let entry = world.building(center).unwrap().production_queue[0];
        assert_eq!(entry.paid.gold, gold, "{age:?}");
        assert_eq!(
            world.player_economy(PLAYER).unwrap().stockpile.gold,
            300 - gold
        );
        world
            .issue_cancel_production(PLAYER, center, entry.id, false)
            .unwrap();
        assert_eq!(world.player_economy(PLAYER).unwrap().stockpile, initial);
        if age == Age::Feudal {
            world
                .issue_research(PLAYER, center, Tech::CastleAge)
                .unwrap();
            let entry = world.building(center).unwrap().production_queue[0];
            assert_eq!(
                Stockpile::from(entry.paid),
                aoe_simulation::TECH_RULES[Tech::CastleAge as usize].cost
            );
        }
    }
}

// The imported object names its own training building, as the DAT does.
fn archery_range() -> Vec<NativeLocation> {
    vec![NativeLocation {
        building: 87,
        seconds: 17,
        button: 1,
    }]
}

#[test]
fn native_research_price_changes_apply_to_new_training_and_cancel_refunds_original_price() {
    let mut civ = invented(1, "Northlanders", true);
    let mut archer = row(45);
    archer.unit_class = 18;
    archer.cost = prices(0, 25, 45, 0);
    archer.locations = archery_range();
    civ.objects.insert(4, archer);
    civ.tree.push(unit(4, "Archer", 2, None, None));
    let mut trader = row(70);
    trader.cost = prices(0, 100, 50, 0);
    civ.objects.insert(2999, trader);
    civ.tree.push(unit(2999, "Trader", 3, None, None));
    research(
        &mut civ,
        vec![
            (4, -1, 18, 104, 25.0),
            (4, -1, 18, 105, -45.0),
            (5, 2999, -1, 100, 0.5),
        ],
    );
    let (mut world, config, tech) = world(
        civ,
        &[
            (BuildingKind::Castle, 10, 10, 4),
            (BuildingKind::ArcheryRange, 18, 10, 3),
        ],
    );
    let archery = site(&world, BuildingKind::ArcheryRange);
    let castle = site(&world, BuildingKind::Castle);
    world
        .issue_train(PLAYER, archery, UnitKind::Archer)
        .unwrap();
    let old = world.building(archery).unwrap().production_queue[0];
    finish(&mut world, config, tech);
    world
        .issue_cancel_production(PLAYER, archery, old.id, false)
        .unwrap();
    assert_eq!(
        world.player_economy(PLAYER).unwrap().stockpile,
        prices(300, 300, 300, 300)
    );
    world
        .issue_train(PLAYER, archery, UnitKind::Archer)
        .unwrap();
    let trader = world
        .civilisation_rules(PLAYER)
        .unwrap()
        .imported_units()
        .find(|row| row.native_id == 2999)
        .unwrap()
        .combat
        .kind;
    world.issue_train(PLAYER, castle, trader).unwrap();
    assert_eq!(
        world.player_economy(PLAYER).unwrap().stockpile,
        prices(300, 200, 275, 300)
    );
}

#[test]
fn native_research_price_changes_apply_to_construction_and_restore_prepaid_refunds() {
    let mut civ = invented(1, "Northlanders", true);
    let mut tower = row(700);
    tower.cost = prices(0, 35, 0, 125);
    civ.objects.insert(79, tower);
    civ.tree.push(CivilisationTreeNode {
        kind: TreeKind::Building,
        node_type: None,
        ..unit(79, "Watch tower", 2, None, None)
    });
    research(
        &mut civ,
        vec![(4, 79, -1, 104, 50.0), (4, 79, -1, 106, -50.0)],
    );
    let (mut world, config, tech) = world(civ, &[(BuildingKind::Castle, 10, 10, 4)]);
    world
        .spawn_kind(
            PLAYER,
            UnitKind::Villager,
            WorldPosition::from_tile_center(TileCoord::new(25, 30)).unwrap(),
        )
        .unwrap();
    let tower = BuildingKind::WatchTower;
    let old = world
        .issue_build(PLAYER, &[], tower, TileCoord::new(31, 31), false)
        .unwrap();
    assert_eq!(
        world.player_economy(PLAYER).unwrap().stockpile,
        prices(300, 265, 300, 175)
    );
    finish(&mut world, config, tech);
    let saved = world.snapshot([0; 32]).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    world.restore_snapshot(&saved, [0; 32], &|| false).unwrap();
    world.issue_cancel_construction(PLAYER, old).unwrap();
    assert_eq!(
        world.player_economy(PLAYER).unwrap().stockpile,
        prices(300, 300, 300, 300)
    );
    world.set_fog_disabled(true);
    world
        .issue_build(PLAYER, &[], tower, TileCoord::new(33, 31), false)
        .unwrap();
    assert_eq!(
        world.player_economy(PLAYER).unwrap().stockpile,
        prices(300, 215, 300, 225)
    );
}

#[test]
fn native_research_price_changes_compose_match_start_and_age_multipliers() {
    let mut civ = invented(1, "Northlanders", true);
    let mut archer = row(45);
    archer.cost = prices(0, 100, 50, 0);
    archer.locations = archery_range();
    civ.objects.insert(4, archer);
    civ.tree.push(unit(4, "Archer", 2, None, None));
    civ.passive = vec![(5, 4, -1, 100, 0.8)];
    civ.age_passive[0] = vec![(5, 4, -1, 100, 0.5)];
    civ.age_passive[1] = vec![(5, 4, -1, 100, 1.25)];
    research(&mut civ, vec![(4, 4, -1, 0, 1.0)]);
    let (mut world, _, _) = world(
        civ,
        &[
            (BuildingKind::Castle, 10, 10, 4),
            (BuildingKind::ArcheryRange, 18, 10, 3),
        ],
    );
    world
        .issue_train(
            PLAYER,
            site(&world, BuildingKind::ArcheryRange),
            UnitKind::Archer,
        )
        .unwrap();
    assert_eq!(
        world.player_economy(PLAYER).unwrap().stockpile,
        prices(300, 250, 275, 300)
    );
}
