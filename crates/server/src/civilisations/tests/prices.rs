use super::{
    imported::{row, unit},
    *,
};
use aoe_core::{EntityId, PlayerId, Seed, TileRect, WorldConfig};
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
    let catalog = catalog_for(vec![civ]);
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
        civilisations: None,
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
    let mut civ = with_castle_age(invented(1, "Northlanders", true));
    let mut archer = row(45);
    archer.unit_class = 18;
    archer.cost = prices(0, 25, 45, 0);
    archer.locations = archery_range();
    civ.tree.push(CivilisationTreeNode {
        kind: TreeKind::Building,
        node_type: None,
        ..unit(87, "Archery Range", 2, None, None)
    });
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
fn a_civilisations_own_technology_costs_by_its_age_and_says_what_it_does() {
    let mut civ = with_castle_age(invented(1, "Northlanders", true));
    civ.objects.insert(4, row(45));
    civ.tree.push(unit(4, "Archer", 2, None, None));
    research(&mut civ, vec![(4, 4, -1, 0, 10.0)]);
    civ.research.get_mut(&TECH).unwrap().cost = prices(50, 0, 0, 0);
    let (mut world, config, tech) = world(civ, &[(BuildingKind::Castle, 10, 10, 4)]);
    let rules = world.civilisation_rules(PLAYER).unwrap();
    assert_eq!(rules.research_effect(tech), "Archer: +10 HP");
    // A Castle Age technology costs four times the source's price.
    finish(&mut world, config, tech);
    assert_eq!(
        world.player_economy(PLAYER).unwrap().stockpile,
        prices(100, 300, 300, 300)
    );
}

/// The text of a technology made of `commands`, for one Archer.
fn text_of(commands: Vec<NativeEffectCommand>) -> String {
    let mut civ = with_castle_age(invented(1, "Northlanders", true));
    civ.objects.insert(4, row(45));
    civ.tree.push(unit(4, "Archer", 2, None, None));
    research(&mut civ, commands);
    let (world, _, tech) = world(civ, &[(BuildingKind::Castle, 10, 10, 4)]);
    world
        .civilisation_rules(PLAYER)
        .unwrap()
        .research_effect(tech)
}

#[test]
fn a_text_says_what_the_player_gets() {
    // Two changes to one stat are told as their sum.
    let netted = vec![
        (4, 4, -1, 0, 30.0),
        (4, 4, -1, 0, -30.0),
        (4, 4, -1, 1, 1.0),
        (4, 4, -1, 1, 1.0),
    ];
    assert_eq!(text_of(netted), "Archer: +2 sight");
    // An attack value names its class: class * 256 + amount.
    let share = vec![
        (5, 4, -1, 9, 892.0),
        (5, 4, -1, 9, 1149.0),
        (5, 4, -1, 9, 2173.0),
    ];
    assert_eq!(text_of(share), "Archer: +25% attack");
    // Flat bonuses stack; the Archer's own attack is its pierce class.
    let flat = vec![
        (4, 4, -1, 9, 770.0),
        (4, 4, -1, 9, 2050.0),
        (4, 4, -1, 9, 2820.0),
        (4, 4, -1, 9, 7682.0),
    ];
    assert_eq!(
        text_of(flat),
        "Archer: +2 attack, +2 more against cavalry and camels, +4 more against buildings"
    );
    let apart = vec![
        (4, 4, -1, 9, 770.0),
        (4, 4, -1, 12, 1.0),
        (4, 4, -1, 9, 2050.0),
    ];
    assert_eq!(
        text_of(apart),
        "Archer: +2 attack, +2 more against cavalry, +1 range"
    );
    let class_only = vec![(4, 4, -1, 9, 2050.0)];
    assert_eq!(text_of(class_only), "Archer: +2 attack against cavalry");
    let prices = vec![(4, 4, -1, 104, 50.0), (4, 4, -1, 106, -50.0)];
    assert_eq!(text_of(prices), "Archer: costs 50 more wood, 50 less stone");
    let fixed = vec![(0, 4, -1, 105, 0.0), (0, 4, -1, 103, 80.0)];
    assert_eq!(text_of(fixed), "Archer: costs 0 gold, 80 food");
    assert_eq!(text_of(vec![(5, 4, -1, 0, 1.2695)]), "Archer: +26.95% HP");
    let reload = vec![(5, 4, -1, 10, 0.8333)];
    assert_eq!(text_of(reload), "Archer: -16.67% time between attacks");
}

#[test]
fn a_technology_that_would_do_nothing_is_not_offered() {
    let mut civ = with_castle_age(invented(1, "Northlanders", true));
    let mut trader = row(70);
    trader.cost = prices(0, 100, 50, 0);
    civ.objects.insert(2999, trader);
    civ.tree.push(unit(2999, "Trader", 3, None, None));
    // It has a card, for an upgrade to a unit that does not exist.
    research(&mut civ, vec![(3, 2999, 8888, -1, 0.0)]);
    let catalog = catalog_for(vec![civ]);
    let rules = &catalog.civs[&1].1;
    let (tech, _) = rules
        .imported_technologies()
        .find(|(_, row)| row.native_id == TECH)
        .expect("the technology has a card");
    assert_eq!(rules.research_effect(tech), "");
    assert!(!rules.tech_available(tech));
}
