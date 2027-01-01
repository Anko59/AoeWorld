use super::imported::{row, unit};
use super::*;
use aoe_simulation::{UnitKind, civilisation::CivilisationRules};

fn technology(id: u16, name: &str) -> CivilisationTreeNode {
    CivilisationTreeNode {
        id,
        name: name.into(),
        kind: TreeKind::Tech,
        available: true,
        age: Some(3),
        building: Some(82),
        link: None,
        link_kind: None,
        trigger_tech: None,
        node_type: Some("Research".into()),
    }
}

/// A research card at the Castle with these effect commands.
fn research(commands: Vec<NativeEffectCommand>) -> NativeResearch {
    NativeResearch {
        commands,
        cost: Stockpile {
            gold: 100,
            ..Default::default()
        },
        locations: vec![NativeLocation {
            building: 82,
            seconds: 40,
            button: 6,
        }],
        prerequisites: vec![],
        required_count: 0,
    }
}

fn compiled(civ: Civilisation) -> CivilisationRules {
    let id = civ.id;
    catalog_for(vec![civ]).chosen(&[id]).remove(0)
}

fn cards(rules: &CivilisationRules) -> Vec<String> {
    rules
        .imported_technologies()
        .filter(|&(tech, _)| rules.tech_available(tech))
        .map(|(_, row)| row.name.clone())
        .collect()
}

#[test]
fn a_standard_unit_takes_its_swing_and_fall_from_the_import() {
    let mut civ = invented(1, "Northlanders", true);
    let mut record = row(40);
    record.death_millis = Some(1400);
    civ.objects.insert(74, record);
    assert_eq!(
        compiled(civ).unit_timing(UnitKind::Militia),
        Some(aoe_simulation::civilisation::UnitTiming {
            windup_millis: Some(380),
            death_millis: Some(1400),
        })
    );
}

#[test]
fn a_technology_for_a_standard_unit_alone_has_a_card() {
    let mut civ = invented(1, "Northlanders", true);
    civ.tree.push(unit(74, "Bog guard", 1, None, None));
    civ.objects.insert(74, row(40));
    civ.tree.push(technology(1500, "Peat drill"));
    // Ten more hit points for DAT object 74.
    civ.research
        .insert(1500, research(vec![(4, 74, -1, 0, 10.0)]));
    assert_eq!(cards(&compiled(civ)), ["Peat drill"]);
}

#[test]
fn researching_either_choice_closes_the_other() {
    let mut civ = invented(1, "Northlanders", true);
    civ.tree.push(unit(74, "Bog guard", 1, None, None));
    civ.objects.insert(74, row(40));
    for (id, other, name) in [(1500, 1501, "Peat drill"), (1501, 1500, "Reed drill")] {
        civ.tree.push(technology(id, name));
        civ.research.insert(
            id,
            research(vec![
                (4, 74, -1, 0, 10.0),
                (102, -1, -1, -1, f32::from(other as u16)),
            ]),
        );
    }
    let rules = compiled(civ);
    let cards: Vec<_> = rules
        .imported_technologies()
        .map(|(tech, _)| tech)
        .collect();
    assert_eq!(cards.len(), 2);
    assert!(cards.iter().all(|&tech| rules.tech_available(tech)));
    assert_eq!(rules.excludes(cards[0]), cards[1].bit());
    assert_eq!(rules.excludes(cards[1]), cards[0].bit());
}

#[test]
fn another_record_of_the_transport_ship_is_the_transport_ship() {
    let mut civ = invented(1, "Northlanders", true);
    civ.tree.push(unit(2148, "Bog barge", 2, None, None));
    civ.objects.insert(2148, row(90));
    let rules = compiled(civ);
    assert!(rules.unit_available(UnitKind::TransportShip));
    assert_eq!(
        rules.unit_binding(UnitKind::TransportShip).unwrap().name,
        "Bog barge"
    );
}

#[test]
fn a_tower_that_a_technology_builds_waits_for_it() {
    let mut civ = invented(1, "Northlanders", true);
    let mut tower = technology(2990, "Peat tower");
    tower.kind = TreeKind::Building;
    civ.tree.push(tower);
    let mut record = row(900);
    record.enabled = false;
    civ.objects.insert(2990, record);
    civ.tree.push(technology(1500, "Peat masonry"));
    // Command 2 makes DAT object 2990 available.
    civ.research
        .insert(1500, research(vec![(2, 2990, 1, -1, 0.0)]));
    let rules = compiled(civ);
    let (kind, tech) = (
        aoe_simulation::BuildingKind::from_imported_slot(0).unwrap(),
        rules.imported_technologies().next().unwrap().0,
    );
    assert_eq!(rules.imported_building(kind).unwrap().required, Some(tech));
    assert!(rules.tech_available(tech));
}

#[test]
fn a_hidden_follow_on_upgrades_a_standard_line() {
    let mut civ = invented(1, "Northlanders", true);
    civ.tree.push(unit(4, "Archer", 1, None, None));
    civ.objects.insert(4, row(30));
    civ.tree.push(unit(74, "Bog guard", 1, None, None));
    civ.tree
        .push(unit(75, "Marsh guard", 2, Some(74), Some(1500)));
    civ.objects.insert(74, row(40));
    civ.objects.insert(75, row(50));
    civ.research.insert(22, research(vec![]));
    let mut automatic = research(vec![(3, 4, 75, -1, 0.0), (3, 74, 75, -1, 0.0)]);
    automatic.locations.clear();
    automatic.prerequisites = vec![22];
    automatic.required_count = 1;
    civ.research.insert(1500, automatic);

    let rules = compiled(civ);
    let base = UnitKind::Militia;
    assert_eq!(
        rules.unit_binding(UnitKind::ManAtArms).unwrap().required,
        Some(Tech::Loom)
    );
    assert_eq!(rules.upgrade_unit(base, 0), base);
    assert_eq!(
        rules.upgrade_unit(base, Tech::Loom.bit()),
        UnitKind::ManAtArms
    );
    assert_eq!(rules.upgrade_line(base), vec![base, UnitKind::ManAtArms]);
}

#[test]
fn a_standard_card_can_replace_a_unit_without_a_tree_link() {
    let mut civ = invented(1, "Northlanders", true);
    civ.tree.push(unit(74, "Bog guard", 1, None, None));
    civ.tree.push(unit(75, "Marsh guard", 1, None, None));
    civ.objects.insert(74, row(40));
    let mut guard = row(50);
    guard.enabled = false;
    guard.locations[0].building = 109;
    guard.cost = Stockpile::default();
    civ.objects.insert(75, guard);
    let mut promote = research(vec![(3, 74, 75, -1, 0.0)]);
    promote.locations[0].building = 109;
    promote.locations[0].seconds = 1;
    promote.cost = Stockpile::default();
    civ.research.insert(22, promote);

    let rules = compiled(civ);
    assert_eq!(
        rules.upgrade_unit(UnitKind::Militia, Tech::Loom.bit()),
        UnitKind::ManAtArms
    );
    let owner = aoe_core::PlayerId(0);
    let mut world = aoe_simulation::GameWorld::new(Default::default()).unwrap();
    world.set_civilisation_rules(owner, rules).unwrap();
    world
        .initialize_village(owner, aoe_core::TileCoord::new(32, 32))
        .unwrap();
    let center = world.buildings().next().unwrap().id;
    assert_eq!(
        world.issue_train(owner, center, UnitKind::ManAtArms),
        Err(aoe_simulation::EconomyError::TechRequirementMissing)
    );
    world.issue_research(owner, center, Tech::Loom).unwrap();
    for _ in 0..world.config().tick_hz {
        world.advance();
    }
    world
        .issue_train(owner, center, UnitKind::ManAtArms)
        .unwrap();
}

#[test]
fn zero_delay_and_missing_death_time_leave_standard_timing_in_place() {
    let mut civ = invented(1, "Northlanders", true);
    let mut record = row(40);
    record.combat.as_mut().unwrap().windup_millis = Some(0);
    civ.objects.insert(74, record);
    assert_eq!(
        compiled(civ).unit_timing(UnitKind::Militia),
        Some(Default::default())
    );
}

#[test]
fn a_shared_card_uses_only_the_seat_command_and_reaches_the_selection_panel_once() {
    use aoe_simulation::{Tech, civilisation::Catalogue};
    let mut civ = invented(1, "Northlanders", true);
    civ.tree.push(unit(74, "Bog guard", 1, None, None));
    civ.objects.insert(74, row(40));
    let id = bindings::TECHS
        .iter()
        .find(|row| row.0 == Tech::Forging)
        .unwrap()
        .1;
    civ.tree.push(technology(id, "Quenching"));
    civ.research
        .insert(id, research(vec![(4, 74, -1, 9, 1027.0)]));
    let rules = compiled(civ);
    let kind = UnitKind::Militia;
    let entry = Catalogue(Some(&rules)).unit(kind).unwrap();
    let expected = entry.combat.attack + 3;
    assert_eq!(entry.combat_at(Tech::Forging.bit()).attack, expected);
    let mut world = aoe_simulation::GameWorld::new(Default::default()).unwrap();
    let owner = aoe_core::PlayerId(0);
    world.set_civilisation_rules(owner, rules).unwrap();
    let native = world.native_browser_content(owner).unwrap();
    assert_eq!(
        native
            .unit_combat(owner, kind, Tech::Forging.bit())
            .unwrap()
            .attack,
        expected
    );
}

#[test]
fn an_imported_card_keeps_all_economy_commands() {
    use aoe_simulation::{TechEffect, civilisation::Catalogue};
    let mut civ = invented(1, "Northlanders", true);
    civ.tree.push(unit(83, "Worker", 1, None, None));
    civ.tree.push(technology(1500, "Village stores"));
    civ.research.insert(
        1500,
        research(vec![
            (5, 123, -1, 13, 1.2),
            (5, 579, -1, 13, 1.1),
            (1, 69, 1, -1, 12.),
            (1, 69, 1, -1, 5.),
            (4, 214, -1, 14, 2.),
            (4, 214, -1, 14, 1.),
            (5, -1, 4, 14, 1.25),
            (5, -1, 4, 14, 1.2),
        ]),
    );
    let rules = compiled(civ);
    assert_eq!(cards(&rules), ["Village stores"]);
    let tech = rules.imported_technologies().next().unwrap().0;
    let description = rules.research_effect(tech);
    let view = BrowserContent::decode(&browser_content_for(Some(&rules))).unwrap();
    assert_eq!(
        view.carry_capacity(tech.bit(), true),
        view.carry_capacity(tech.bit(), false) + 3
    );
    assert!(description.contains("Wood gathering") && description.contains("Gold gathering"));
    let card = Catalogue(Some(&rules)).technology(tech).unwrap();
    assert_eq!(
        card.effect,
        TechEffect::VillagerEconomy {
            rates: [
                10_000, 12_000, 11_000, 10_000, 10_000, 10_000, 10_000, 10_000
            ],
            construction: 10_000,
            fishing: 10_000,
            fish_carry: 0,
            commission: None,
            tribute: None,
            food: 17,
            carry: 3,
            capacity_permyriad: 15_000,
            speed_percent: 100,
        }
    );
}

#[test]
fn a_shipwright_card_without_ship_changes_is_withheld() {
    let mut civ = invented(1, "Northlanders", true);
    let id = bindings::TECHS
        .iter()
        .find(|row| row.0 == Tech::Shipwright)
        .unwrap()
        .1;
    civ.tree.push(technology(id, "Empty shipyard"));
    civ.research.insert(id, research(vec![]));
    assert!(!compiled(civ).tech_available(Tech::Shipwright));
}

#[test]
fn a_missing_research_record_cannot_sell_a_public_card() {
    let mut civ = invented(1, "Northlanders", true);
    let id = bindings::TECHS
        .iter()
        .find(|row| row.0 == Tech::Forging)
        .unwrap()
        .1;
    civ.tree.push(technology(id, "Unbound"));
    civ.research.remove(&id);
    assert!(!compiled(civ).tech_available(Tech::Forging));
}

#[test]
fn a_disabled_standard_unit_waits_for_its_enable_command() {
    let mut civ = invented(1, "Northlanders", true);
    let mut guard = row(40);
    guard.enabled = false;
    civ.tree.push(unit(74, "Bog guard", 1, None, None));
    civ.objects.insert(74, guard);
    civ.tree.push(technology(1500, "Village levy"));
    civ.research
        .insert(1500, research(vec![(2, 74, 1, -1, 0.)]));
    let rules = compiled(civ);
    assert_eq!(cards(&rules), ["Village levy"]);
    let entry = aoe_simulation::civilisation::Catalogue(Some(&rules))
        .unit(UnitKind::Militia)
        .unwrap();
    let tech = rules.imported_technologies().next().unwrap().0;
    assert!(!entry.unlocked(entry.sites[0], 0));
    assert!(entry.unlocked(entry.sites[0], tech.bit()));
}

#[test]
fn a_paid_prerequisite_only_card_still_gates_its_dependent() {
    let mut civ = invented(1, "Northlanders", true);
    civ.tree.push(unit(83, "Worker", 1, None, None));
    civ.tree.push(technology(1500, "Sawmill"));
    civ.tree.push(technology(1501, "Sharper saws"));
    civ.research.insert(1500, research(vec![]));
    let mut dependent = research(vec![(5, 123, -1, 13, 1.2)]);
    dependent.prerequisites.push(1500);
    dependent.required_count = 1;
    civ.research.insert(1501, dependent);
    let rules = compiled(civ);
    assert_eq!(cards(&rules), ["Sawmill", "Sharper saws"]);
    let mut rows = rules.imported_technologies();
    let first = rows.next().unwrap().0;
    let requirement = rows.next().unwrap().1.baseline.requirement.unwrap();
    assert!(!requirement.met(0));
    assert!(requirement.met(first.bit()));
}

#[test]
fn a_loaded_scout_uses_only_the_seats_age_commands() {
    use aoe_simulation::civilisation::Catalogue;
    for increase in [0, 7] {
        let mut civ = invented(1, "Northlanders", true);
        civ.tree.push(unit(448, "Pathfinder", 1, None, None));
        civ.objects.insert(448, row(40));
        if increase != 0 {
            civ.age_passive[0].push((4, 448, -1, 5, 0.07));
        }
        let rules = compiled(civ);
        let scout = Catalogue(Some(&rules)).unit(UnitKind::Scout).unwrap();
        let after = scout.combat_at(Tech::FeudalAge.bit());
        assert_eq!(after.attack, scout.combat.attack);
        assert_eq!(after.los, scout.combat.los);
        assert_eq!(
            after.speed_hundredths,
            scout.combat.speed_hundredths.map(|speed| speed + increase)
        );
    }
}

#[test]
fn shared_economic_cards_use_only_supplied_commands() {
    for present in [true, false] {
        let mut civ = invented(1, "Northlanders", true);
        civ.tree.push(unit(83, "Worker", 1, None, None));
        civ.tree.push(unit(13, "Fishing ship", 1, None, None));
        let mut market = technology(84, "Market");
        market.kind = TreeKind::Building;
        civ.tree.push(market);
        let cards = [
            (Tech::TreadmillCrane, vec![(5, 118, -1, 13, 1.5)]),
            (Tech::Guilds, vec![(1, 78, 0, -1, 0.07)]),
            (
                Tech::FishingLines,
                vec![(5, 13, -1, 13, 1.25), (4, 13, -1, 14, 9.)],
            ),
        ];
        for (tech, commands) in cards {
            let id = bindings::TECHS.iter().find(|row| row.0 == tech).unwrap().1;
            civ.tree.push(technology(id, "Local craft"));
            civ.research
                .insert(id, research(if present { commands } else { vec![] }));
        }
        let rules = compiled(civ);
        let view = BrowserContent::decode(&browser_content_for(Some(&rules))).unwrap();
        for tech in [Tech::Guilds, Tech::FishingLines, Tech::TreadmillCrane] {
            assert_eq!(rules.tech_available(tech), present);
        }
        let mask = Tech::Guilds.bit() | Tech::TreadmillCrane.bit() | Tech::FishingLines.bit();
        assert_eq!(
            rules.construction_rate(mask),
            if present { 15_000 } else { 10_000 }
        );
        assert_eq!(
            rules.market_rules(mask).buy_cost(100),
            if present { 107 } else { 130 }
        );
        assert_eq!(view.market_rules(mask), rules.market_rules(mask));
        assert_eq!(view.fishing_capacity(mask), if present { 24 } else { 15 });
    }
}

#[test]
fn an_empty_ability_record_does_not_sell_a_named_effect() {
    let mut civ = invented(1, "Northlanders", true);
    let abilities = [
        Tech::MurderHoles,
        Tech::HerbalMedicine,
        Tech::Theocracy,
        Tech::Ballistics,
        Tech::Redemption,
    ];
    for tech in abilities {
        let id = bindings::TECHS.iter().find(|row| row.0 == tech).unwrap().1;
        civ.tree.push(technology(id, "Empty ability"));
        civ.research.insert(id, research(Vec::new()));
    }
    let rules = compiled(civ);
    for tech in abilities {
        assert!(!rules.tech_available(tech));
        assert!(rules.research_effect(tech).is_empty());
    }
}

#[test]
fn abilities_require_their_selector_and_compose_with_economic_commands() {
    let mut civ = invented(1, "Northlanders", true);
    civ.tree.push(unit(83, "Worker", 1, None, None));
    let wood = (5, 123, -1, 13, 1.2);
    for (tech, commands) in [
        (Tech::Redemption, vec![(1, 28, 0, -1, 1.), wood]),
        (Tech::FeudalAge, vec![wood]),
        (Tech::Ballistics, vec![(0, 74, -1, 0, 50.)]),
        (Tech::Illumination, vec![(5, 125, -1, 5, 1.3)]),
        (Tech::Theocracy, vec![(1, 78, 0, -1, 0.07)]),
    ] {
        let id = bindings::TECHS.iter().find(|row| row.0 == tech).unwrap().1;
        civ.tree.push(technology(id, "Local craft"));
        civ.research.insert(id, research(commands));
    }
    let rules = compiled(civ);
    for (tech, description) in [
        (Tech::Redemption, "Monks can convert"),
        (Tech::FeudalAge, "Advance to"),
    ] {
        let text = rules.research_effect(tech);
        assert!(text.contains(description) && text.contains("Wood gathering"));
    }
    assert!(
        !rules
            .research_effect(Tech::Ballistics)
            .contains("lead moving")
    );
    assert!(
        !rules
            .research_effect(Tech::Illumination)
            .contains("Monk recovery")
    );
    assert!(
        !rules
            .research_effect(Tech::Theocracy)
            .contains("successful Monk")
    );
}
