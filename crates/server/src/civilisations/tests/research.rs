use super::{
    imported::{row, unit},
    *,
};
use aoe_core::{PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};
use aoe_simulation::{
    Age, GameWorld, STAGE_VERSION, StageBuilding, StageList, StagePlayer, StageUnit, UnitKind,
    civilisation::CivilisationRules, research_cells, research_shares_line,
};

/// Every technology the civilisation can research is in the one list with its
/// site, has a place on that card and, when imported, a name and art. Two that
/// can be offered together never share a site and a cell.
fn assert_every_technology_has_a_card(civ: &Civilisation, rules: &CivilisationRules) {
    let content = BrowserContent::decode(&browser_content_for(Some(rules))).unwrap();
    let buttons = super::super::routes::research_buttons(civ, rules);
    let cells = research_cells(&content.techs, |code| {
        buttons
            .iter()
            .find(|(tech, _)| *tech as u8 == code)
            .map_or(0, |row| row.1)
    });
    let offered: Vec<_> = content.techs.iter().filter(|row| row.available).collect();
    for tech in Tech::ALL.into_iter().filter(|&t| rules.tech_available(t)) {
        assert!(offered.iter().any(|row| row.tech == tech as u8), "{tech:?}");
    }
    for (tech, imported) in rules.imported_technologies() {
        assert!(
            offered
                .iter()
                .any(|row| row.tech == tech as u8 && row.building == imported.site as u8),
            "{}: {}",
            civ.name,
            imported.name
        );
        assert!(!imported.name.is_empty() && imported.native_id != 0);
    }
    for a in &offered {
        for b in offered.iter().filter(|b| b.tech > a.tech) {
            assert!(
                a.building != b.building
                    || cells[usize::from(a.tech)] != cells[usize::from(b.tech)]
                    || research_shares_line(&content.techs, a.tech, b.tech),
                "{}: technologies {} and {} share a cell",
                civ.name,
                a.tech,
                b.tech
            );
        }
    }
}

/// Skipped without the local catalogue, as in CI.
#[test]
fn every_real_technology_has_its_own_card_place() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../local-assets/civilisations.json");
    if !path.is_file() {
        eprintln!("local civilisation catalogue not present: skipped");
        return;
    }
    let catalogue = Catalog::load(&path).unwrap();
    for (civ, rules) in catalogue.civs.values() {
        assert_every_technology_has_a_card(civ, rules);
    }
}

#[test]
fn stock_unit_effects_unlock_native_research_and_apply_after_completion() {
    let mut civ = invented(1, "Northlanders", true);
    let mut archer = row(45);
    archer.combat.as_mut().unwrap().attacks = vec![(3, 4)];
    archer.combat.as_mut().unwrap().armours = vec![(3, 0), (4, 0)];
    civ.objects.insert(4, archer);
    civ.tree.push(unit(4, "Archer", 2, None, None));
    let id = 1401;
    civ.tree.push(CivilisationTreeNode {
        id,
        name: "Keen Arrows".into(),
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
        id,
        NativeResearch {
            cost: Stockpile::default(),
            locations: vec![NativeLocation {
                building: 82,
                seconds: 1,
                button: 6,
            }],
            prerequisites: vec![102],
            required_count: 1,
            commands: vec![
                (4, 4, -1, 0, 10.0),
                (4, 4, -1, 1, 2.0),
                (5, 4, -1, 5, 1.2),
                (4, 4, -1, 8, 769.0),
                (4, 4, -1, 9, 770.0),
                (5, 4, -1, 10, 0.75),
                (4, 4, -1, 12, 1.0),
                (4, 4, -1, 23, 1.0),
            ],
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
    let rules = &catalog.civs[&1].1;
    let (tech, _) = rules
        .imported_technologies()
        .find(|(_, row)| row.native_id == id)
        .unwrap();
    let (compiled, _) = &catalog.civs[&1];
    assert_every_technology_has_a_card(compiled, rules);
    assert!(
        super::super::routes::research_buttons(compiled, rules).contains(&(tech, 6)),
        "the DAT button reaches the card"
    );
    let player = PlayerId(0);
    let kind = UnitKind::Archer;
    let config = WorldConfig::new(64, 64, Seed(19)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    world.set_civilisation_rules(player, rules.clone()).unwrap();
    let applied = world.apply_stage_list(&StageList {
        version: STAGE_VERSION,
        tick: 0,
        resources: None,
        players: vec![StagePlayer {
            player,
            stockpile: Stockpile::default(),
            age: Age::Castle,
        }],
        buildings: vec![StageBuilding {
            player,
            kind: BuildingKind::Castle,
            footprint: TileRect::from_xywh(16, 16, 4, 4),
        }],
        units: vec![StageUnit {
            player,
            kind,
            position: WorldPosition::from_tile_center(TileCoord::new(42, 42)).unwrap(),
        }],
    });
    assert_eq!((applied.buildings_placed, applied.units_placed), (1, 1));
    let castle = world.buildings().next().unwrap().id;
    let archer = world.units().next().unwrap().id;
    let before = world.unit_stats(archer).unwrap();
    let (old_speed, old_denominator) = world.movement_speed(kind, player);
    let outskirts = TileRect::from_xywh(48, 42, 1, 1);
    assert!(!world.building_visible_to(player, outskirts));
    assert_eq!((before.hp, before.attack, before.range), (45, 4, 3));
    world.issue_research(player, castle, tech).unwrap();
    for _ in 0..config.tick_hz {
        world.advance();
    }
    let after = world.unit_stats(archer).unwrap();
    assert_eq!(after.hp, 55);
    assert_eq!(world.unit(archer).unwrap().hp, 55);
    assert_eq!(after.los, 7);
    assert_eq!(after.speed_hundredths, Some(144));
    assert_eq!(after.pierce_armour, 1);
    assert_eq!(after.attack, 6);
    assert_eq!(after.attack_period_centiseconds, 120);
    assert_eq!(after.range, 4);
    let (speed, denominator) = world.movement_speed(kind, player);
    assert_eq!(speed * old_denominator * 5, old_speed * denominator * 6);
    assert!(world.building_visible_to(player, outskirts));
}
