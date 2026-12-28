use super::{
    imported::{row, unit},
    *,
};
use aoe_simulation::UnitKind;

#[test]
fn creation_time_effects_compose_for_imported_training_sites() {
    let mut civ = invented(1, "Northlanders", true);
    let id = 2999;
    let mut object = row(65);
    object.locations.extend([
        NativeLocation {
            building: 12,
            seconds: -1,
            button: 3,
        },
        NativeLocation {
            building: 49,
            seconds: 0,
            button: 4,
        },
    ]);
    civ.tree.push(unit(id, "Bog hunter", 3, None, None));
    civ.objects.insert(id, object);
    civ.passive = vec![(5, -1, 0, 101, 0.9), (4, id as i16, -1, 101, 0.4)];

    let catalog = Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![civ],
        },
        Default::default(),
    )
    .unwrap();
    let (civ, profile) = &catalog.civs[&1];
    let times: Vec<_> = civ.objects[&id]
        .locations
        .iter()
        .map(|site| site.seconds)
        .collect();
    assert_eq!(times, [16, 19, -1, 0]);
    let kind = UnitKind::from_imported_land(0).unwrap();
    let training = &profile.imported_unit(kind).unwrap().training_sites;
    assert_eq!(training[0].seconds, 16);
    assert_eq!(training[1].seconds, 19);
}

fn builder_work_rate_catalog(annex: Option<f32>) -> Catalog {
    let mut civ = invented(1, "Northlanders", true);
    civ.passive = vec![
        (5, 118, -1, 13, 1.3),
        (5, 212, -1, 13, 1.3),
        (5, 621, -1, 101, 1.3),
    ];
    if let Some(factor) = annex {
        civ.passive.push((5, 621, -1, 101, factor));
    }
    for (id, name, seconds, builder) in [
        (70, "House", 25, 118),
        (109, "Town Center", 150, 118),
        (621, "Town Center foundation", 150, 212),
        (199, "Fish Trap", 40, 13),
        (3000, "Hall", 65, 118),
    ] {
        let mut object = row(800);
        object.unit_class = 3;
        object.locations = vec![NativeLocation {
            building: builder,
            seconds,
            button: 1,
        }];
        civ.objects.insert(id, object);
        if id != 621 {
            civ.tree.push(CivilisationTreeNode {
                id,
                name: name.into(),
                kind: TreeKind::Building,
                available: true,
                age: Some(1),
                building: None,
                link: None,
                link_kind: None,
                trigger_tech: None,
                node_type: (id == 3000).then(|| "UniqueBuilding".into()),
            });
        }
    }
    Catalog::from_pack(
        CivilisationPack {
            dat_blake3: "a".repeat(64),
            civilisations: vec![civ],
        },
        Default::default(),
    )
    .unwrap()
}

#[test]
fn builder_work_rate_combines_with_native_construction_times() {
    for (annex, town_center_seconds) in [(None, 150), (Some(0.769231), 115)] {
        let catalog = builder_work_rate_catalog(annex);
        let rules = &catalog.civs[&1].1;
        assert_eq!(rules.building(BuildingKind::House).unwrap().seconds, 19);
        assert_eq!(
            rules.building(BuildingKind::TownCenter).unwrap().seconds,
            town_center_seconds
        );
        assert_eq!(rules.building(BuildingKind::FishTrap).unwrap().seconds, 40);
        let (_, hall) = rules.imported_buildings().next().unwrap();
        assert_eq!(hall.baseline.seconds, 50);
    }
}

#[test]
fn creation_time_effect_changes_the_live_production_queue() {
    use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};
    let mut civ = invented(1, "Northlanders", true);
    let mut villager = row(25);
    villager.locations = vec![NativeLocation {
        building: 109,
        seconds: 25,
        button: 1,
    }];
    villager.cost.gold = 0;
    civ.tree.push(unit(83, "Villager", 1, None, None));
    civ.objects.insert(83, villager);
    civ.passive = vec![(0, 83, -1, 101, 2.0)];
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
    let center = world
        .buildings()
        .find(|building| building.player == player && building.kind == BuildingKind::TownCenter)
        .unwrap()
        .id;
    world
        .issue_train(player, center, UnitKind::Villager)
        .unwrap();
    let building = world.building(center).unwrap();
    assert_eq!(
        building.production_queue[0].total_ticks,
        2 * u64::from(config.tick_hz)
    );
}

mod catalogue;

#[test]
fn the_same_command_code_can_have_a_different_research_in_another_era() {
    // An alternative last rank bypasses the project's penultimate rank.
    let mut civ = invented(1, "Highlanders", true);
    civ.era = "antiquity".into();
    let mut barracks = unit(12, "Drill hall", 1, None, None);
    barracks.kind = TreeKind::Building;
    barracks.building = None;
    civ.tree.push(barracks);
    let mut hall = row(1200);
    hall.unit_class = 3;
    hall.locations.truncate(1);
    hall.locations[0].building = 118;
    civ.objects.insert(12, hall);
    for mut node in [
        unit(77, "Blade", 3, None, None),
        unit(567, "Veteran blade", 4, Some(77), Some(1401)),
    ] {
        node.building = Some(12);
        let mut soldier = row(70);
        soldier.unit_class = 6;
        soldier.locations.retain(|l| l.building == 12);
        civ.objects.insert(node.id, soldier);
        civ.tree.push(node);
    }
    civ.research.insert(
        1401,
        NativeResearch {
            cost: Stockpile::default(),
            locations: vec![NativeLocation {
                building: 12,
                seconds: 25,
                button: 6,
            }],
            prerequisites: vec![],
            required_count: 0,
            commands: vec![(3, 77, 567, -1, 0.0)],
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
    catalogue::walk_eras(&catalog);
}

fn check_rank_card(
    bot: &aoe_sdk::rules::Civilisation,
    trigger: Tech,
    code: aoe_sdk::UnitKind,
    line: aoe_sdk::UnitKind,
    label: &str,
) {
    let card = bot
        .technologies()
        .iter()
        .find(|card| card.tech as u8 == trigger as u8)
        .unwrap_or_else(|| panic!("no SDK research for {label}"));
    assert!(
        card.unlocks.contains(&code),
        "SDK unlock missing for {label}"
    );
    assert!(
        card.upgrades.contains(&line),
        "SDK upgrade missing for {label}"
    );
    assert_eq!(
        card.upgrades.iter().filter(|&&kind| kind == line).count(),
        1,
        "duplicate SDK line for {label}"
    );
}

fn check_catalogue(
    rules: &aoe_simulation::civilisation::CivilisationRules,
    menu: &BrowserContent,
    native: &aoe_simulation::civilisation::NativeBrowserContent,
    bot: &aoe_sdk::rules::Civilisation,
) {
    use aoe_simulation::civilisation::Catalogue;
    let catalogue = Catalogue(Some(rules));
    for row in catalogue
        .technologies()
        .filter(|row| rules.tech_available(row.tech))
    {
        let code = row.tech as u8;
        let card = menu.techs.iter().find(|t| t.tech == code).unwrap();
        assert!(card.available);
        assert_eq!(
            (card.building, card.cost, card.seconds),
            (row.building as u8, row.cost, row.seconds)
        );
        let plan = bot
            .technologies()
            .iter()
            .find(|t| t.tech as u8 == code)
            .unwrap();
        assert_eq!(
            (plan.building as u8, plan.seconds),
            (card.building, card.seconds)
        );
        let cost = bot.tech_cost(plan.tech, &[]);
        let expected = rules.prices().research_price(row.tech, 0, row.cost);
        assert_eq!(
            (cost.food, cost.wood, cost.gold, cost.stone),
            (expected.food, expected.wood, expected.gold, expected.stone)
        );
    }
    for row in catalogue.buildings() {
        let actor = native.building_actor(aoe_core::PlayerId(0), row.kind);
        assert_eq!(
            actor,
            if row.kind.identity().is_some() {
                None
            } else {
                row.portrait
            }
        );
    }
}

#[test]
fn an_unbound_research_code_has_no_card() {
    use aoe_simulation::civilisation::Catalogue;
    let unbound = Tech::from_code(Tech::ALL.len() as u8).unwrap();
    assert!(Catalogue(None).technology(unbound).is_none());
    assert_eq!(Catalogue(None).technologies().count(), Tech::ALL.len());
}
