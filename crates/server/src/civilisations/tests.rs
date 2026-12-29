use super::*;
use crate::civilisations::imported::{built_in_tech, prerequisites};
use aoe_simulation::{BrowserContent, BuildingKind, Stockpile, Tech, browser_content_for};
use std::collections::BTreeMap;

mod blast;
mod missiles;
mod passive;
mod traits;

fn catalog_for(civilisations: Vec<Civilisation>) -> Catalog {
    Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations,
        },
        Default::default(),
    )
    .unwrap()
}

fn invented(id: u16, name: &str, can_research: bool) -> Civilisation {
    Civilisation {
        id,
        name: name.into(),
        era: "base".into(),
        emblem: format!("{}.png", "a".repeat(64)),
        description: "Team Bonus:\nFaster trading".into(),
        starting_scout_id: None,
        tree: vec![CivilisationTreeNode {
            id: 22,
            name: "Spinning".into(),
            kind: TreeKind::Tech,
            available: can_research,
            age: Some(1),
            building: Some(109),
            link: None,
            link_kind: None,
            trigger_tech: None,
            node_type: Some("Research".into()),
        }],
        objects: BTreeMap::new(),
        research: BTreeMap::new(),
        passive: Vec::new(),
        team: Vec::new(),
        age_passive: Default::default(),
    }
}

#[test]
fn named_seats_keep_their_choice_and_the_others_take_a_homeland() {
    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "b".repeat(64),
            civilisations: vec![
                invented(8, "Riverfolk", false),
                invented(3, "Northlanders", true),
            ],
        },
        std::path::PathBuf::new(),
    )
    .unwrap();
    let choices = [Some(8), Some(3), None, None];
    catalog.validate(Some(&choices), 4).unwrap();
    let seats = catalog.seats(Some(&choices), 4);
    assert_eq!(seats, catalog.seats(Some(&choices), 4));
    let selected: Vec<_> = seats
        .shared_out(&[[1.0, 0.0, 0.0]; 4])
        .into_iter()
        .map(Option::unwrap)
        .collect();
    assert_eq!(selected[0].id(), 8);
    assert_eq!(selected[1].id(), 3);
    assert!(!selected[0].tech_available(Tech::Loom));
    assert!(selected[1].tech_available(Tech::Loom));
    // Invented civilisations have no homeland: seats are dealt the roster.
    assert_eq!(selected[2].id(), 3);
    assert_eq!(selected[3].id(), 8);
    assert!(catalog.validate(Some(&[Some(9)]), 1).is_err());
    assert!(catalog.validate(Some(&choices), 3).is_err());
}

#[test]
fn projects_counted_native_prerequisites_onto_supported_techs() {
    let row = NativeResearch {
        commands: vec![],
        cost: Default::default(),
        locations: vec![],
        prerequisites: vec![101, 202, 9000],
        required_count: 2,
    };
    let requirement = prerequisites(&row, built_in_tech).unwrap();
    assert_eq!(
        requirement.technologies,
        Tech::FeudalAge.bit() | Tech::DoubleBitAxe.bit()
    );
    assert_eq!(requirement.required, 2);

    let row = NativeResearch {
        commands: vec![],
        required_count: 1,
        ..row
    };
    assert_eq!(prerequisites(&row, built_in_tech).unwrap().required, 1);
}

#[test]
fn hidden_alternatives_do_not_skip_hand_cart_or_champion_predecessors() {
    for (age_id, prior_id, age, prior) in [
        (102, 213, Tech::CastleAge, Tech::Wheelbarrow),
        (103, 217, Tech::ImperialAge, Tech::TwoHandedSwordsman),
    ] {
        let row = NativeResearch {
            commands: vec![],
            cost: Default::default(),
            locations: vec![],
            prerequisites: vec![age_id, prior_id, 9000],
            required_count: 2,
        };
        let requirement = prerequisites(&row, built_in_tech).unwrap();
        assert_eq!(requirement.technologies, age.bit() | prior.bit());
        assert_eq!(requirement.required, 2);
    }
}

#[test]
fn town_center_uses_construction_cost_and_operating_stats() {
    let mut civ = invented(8, "Riverfolk", false);
    let build_cost = Stockpile {
        wood: 220,
        stone: 75,
        ..Stockpile::default()
    };
    for (id, hp, cost, seconds) in [
        (109, 2100, Stockpile::default(), 95),
        (621, 1800, build_cost, 140),
    ] {
        civ.tree.push(CivilisationTreeNode {
            id,
            name: "Meeting house".into(),
            kind: TreeKind::Building,
            available: true,
            age: None,
            building: None,
            link: None,
            link_kind: None,
            trigger_tech: None,
            node_type: None,
        });
        civ.objects.insert(
            id,
            NativeObject {
                unit_class: 0,
                hp,
                los_hundredths: 600,
                footprint_hundredths: [400, 400],
                garrison: 0,
                housing: 0,
                enabled: true,
                death_millis: None,
                speed_hundredths: None,
                cost,
                locations: vec![NativeLocation {
                    building: 118,
                    seconds,
                    button: 11,
                }],
                required_tech: None,
                combat: None,
            },
        );
    }
    let rules = civ
        .compiled(&crate::civilisations::imported::Slots::default())
        .unwrap();
    let content = BrowserContent::decode(&browser_content_for(Some(&rules))).unwrap();
    let town_center = &content.buildings[BuildingKind::TownCenter as usize];
    assert_eq!(town_center.cost, build_cost);
    assert_eq!(town_center.max_hp, 2100);
}

mod durability;
mod homelands;
mod imported;
mod manager_titles;
mod prices;
mod production;
mod research;
mod rewards;
mod team;
mod throughput;

#[test]
fn roster_identity_projects_the_first_nonempty_description_line() {
    let mut civilisation = invented(3, "Northlanders", true);
    civilisation.description = "\n  Infantry civilisation  \n\nTeam Bonus:\nFaster trade".into();
    let identity = routes::identity(&civilisation);
    assert_eq!(identity["summary"], "Infantry civilisation");
    assert_eq!(identity["emblem"], "/civilisations/3/emblem");
    assert!(identity.get("tree").is_none());
}

#[test]
fn roster_distinguishes_tree_ids_from_stats_and_project_portraits() {
    use aoe_simulation::UnitKind;
    let bindings: BTreeMap<_, _> = bindings::UNITS.iter().copied().collect();
    assert_eq!(bindings.len(), 57);
    assert_eq!(bindings[&UnitKind::BatteringRam], 1258);
    assert_eq!(bindings[&UnitKind::TrebuchetUnpacked], 331);
    assert_eq!(
        bindings::unit_stats_id(UnitKind::TrebuchetUnpacked, 331),
        42
    );
    assert_eq!(bindings::unit_stats_id(UnitKind::Trebuchet, 331), 331);
    for kind in [UnitKind::Spy, UnitKind::Ranger, UnitKind::Steward] {
        assert!(!bindings.contains_key(&kind));
    }
}

#[test]
fn native_farm_uses_game_dimensions_and_starting_food() {
    use aoe_core::{PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};
    use aoe_simulation::{
        Age, STAGE_VERSION, StageBuilding, StageList, StagePlayer, StageUnit, UnitKind,
    };

    let mut civ = invented(1, "Northlanders", true);
    let mut row = imported::row(490);
    row.cost = BuildingKind::Farm.rules().cost;
    row.unit_class = 3;
    row.footprint_hundredths = [300; 2];
    civ.objects.insert(50, row);
    let mut node = imported::unit(50, "Farm", 1, None, None);
    node.kind = TreeKind::Building;
    civ.tree.push(node);
    let rules = civ
        .compiled(&crate::civilisations::imported::Slots::default())
        .unwrap();
    let kind = BuildingKind::Farm;
    let baseline = rules.building(kind).unwrap();
    assert_eq!(baseline.footprint, [5, 5]);
    assert_eq!(baseline.hp, 490);
    let menu = BrowserContent::decode(&browser_content_for(Some(&rules))).unwrap();
    let preview = menu.buildings[kind as usize];
    assert_eq!((preview.side, preview.depth), (5, 5));

    let player = PlayerId(0);
    let config = WorldConfig::new(100, 100, Seed(11)).unwrap();
    let mut world = aoe_simulation::GameWorld::new(config).unwrap();
    world.set_fog_disabled(true);
    world.set_civilisation_rules(player, rules).unwrap();
    let stage = world.apply_stage_list(&StageList {
        version: STAGE_VERSION,
        tick: 0,
        resources: None,
        players: vec![StagePlayer {
            player,
            stockpile: kind.rules().cost,
            age: Age::Dark,
        }],
        buildings: vec![StageBuilding {
            player,
            kind: BuildingKind::Mill,
            footprint: TileRect::from_xywh(32, 32, 2, 2),
        }],
        units: vec![StageUnit {
            player,
            kind: UnitKind::Villager,
            position: WorldPosition::from_tile_center(TileCoord::new(49, 50)).unwrap(),
        }],
    });
    assert_eq!((stage.buildings_placed, stage.units_placed), (1, 1));
    assert!(
        world
            .validate_building_placement(player, kind, TileCoord::new(97, 50))
            .is_err()
    );
    let id = world
        .issue_build(player, &[], kind, TileCoord::new(50, 50), false)
        .unwrap();
    let farm = world.building(id).unwrap();
    assert_eq!(farm.footprint, TileRect::from_xywh(50, 50, 5, 5));
    assert_eq!(farm.food_remaining, Some(140));
}

#[test]
fn study_material_excludes_private_catalogue_fields() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pack.json");
    let pack = CivilisationPack {
        dat_blake3: "b".repeat(64),
        civilisations: vec![
            invented(8, "Riverfolk", false),
            invented(3, "Northlanders", true),
        ],
    };
    std::fs::write(&path, serde_json::to_vec(&pack).unwrap()).unwrap();
    let trees = study_trees(&path).unwrap();
    assert_eq!(trees.len(), 2);
    assert!(trees["Riverfolk"].starts_with("8 base"));
    assert!(trees["Northlanders"].contains("Loom"));
    for tree in trees.values() {
        assert!(!tree.contains(&pack.dat_blake3));
        assert!(!tree.contains(".png"));
        assert!(!tree.contains("Faster trading"));
    }
}
