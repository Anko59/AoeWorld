use super::*;

#[test]
fn an_extra_choice_can_break_a_cycle_between_required_cards() {
    use Tech::*;
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    for (tech, deps, count) in [
        (Gillnets, vec![Loom, TownWatch], 2),
        (Loom, vec![TownWatch, DoubleBitAxe], 1),
        (TownWatch, vec![Loom], 1),
    ] {
        let row = civ.research.get_mut(&id(tech)).unwrap();
        row.prerequisites = deps.into_iter().map(id).collect();
        row.required_count = count;
    }
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(rules.tech_available(Gillnets));
}

#[test]
fn hidden_rank_keeps_its_imported_payment_or_stays_unavailable() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let mut hidden = civ.research.remove(&id(Tech::Crossbowman)).unwrap();
    hidden.locations.clear();
    hidden.cost = Default::default();
    hidden.prerequisites = vec![id(Tech::Loom), 3001];
    hidden.required_count = 2;
    civ.research.insert(3000, hidden);
    civ.tree
        .iter_mut()
        .find(|r| r.kind == TreeKind::Unit && r.id == 24)
        .unwrap()
        .trigger_tech = Some(3000);
    let mut payment = civ.research[&id(Tech::TownWatch)].clone();
    payment.commands.clear();
    civ.research.insert(3001, payment);
    let mut node = civ
        .tree
        .iter()
        .find(|r| r.kind == TreeKind::Tech && r.id == id(Tech::TownWatch))
        .unwrap()
        .clone();
    node.id = 3001;
    civ.tree.push(node);
    let rules = civ.compiled(&Slots::default()).unwrap();
    let loom = Tech::Loom.bit();
    assert_eq!(rules.upgrade_unit(UnitKind::Archer, loom), UnitKind::Archer);
    assert_eq!(
        rules.upgrade_unit(
            UnitKind::Archer,
            loom | Tech::from_imported_slot(1).unwrap().bit()
        ),
        UnitKind::Crossbowman
    );
    civ.research.remove(&3001);
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert_eq!(rules.upgrade_unit(UnitKind::Archer, loom), UnitKind::Archer);
    assert!(!rules.unit_available(UnitKind::Crossbowman));
}

#[test]
fn an_unmapped_prerequisite_never_discounts_paid_research() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let row = civ.research.get_mut(&id(Tech::Gillnets)).unwrap();
    row.prerequisites = vec![id(Tech::Loom), 3001];
    row.required_count = 2;
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(!rules.tech_available(Tech::Gillnets));
}

#[test]
fn missing_hidden_trigger_does_not_grant_free_training() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.tree
        .iter_mut()
        .find(|r| r.kind == TreeKind::Unit && r.id == 24)
        .unwrap()
        .trigger_tech = Some(3000);
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(!rules.unit_available(UnitKind::Crossbowman));
}

#[test]
fn a_dock_replaced_by_a_mill_keeps_its_paid_fishing_order() {
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    let mut rules = CivilisationRules::new(1);
    rules.add_building_upgrade(BuildingUpgrade {
        from: BuildingKind::Dock,
        to: BuildingKind::Mill,
        tech: Tech::Loom,
    });
    world.set_civilisation_rules(owner, rules).unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    let site = world
        .insert_building(
            owner,
            BuildingKind::Dock,
            aoe_core::TileRect::from_xywh(50, 50, 3, 3),
            true,
        )
        .unwrap();
    world
        .economy
        .players
        .get_mut(&owner)
        .unwrap()
        .stockpile
        .wood = 500;
    world
        .issue_train(owner, site, UnitKind::FishingShip)
        .unwrap();
    world.complete_research(owner, Tech::Loom, &mut Vec::new());
    let saved = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(world.config()).unwrap();
    restored
        .restore_snapshot(&saved, [0; 32], &|| false)
        .unwrap();
    let dock = restored.building(site).unwrap();
    assert_eq!(dock.kind, BuildingKind::Dock);
    assert_eq!(
        dock.production_queue[0].kind.unit(),
        Some(UnitKind::FishingShip)
    );
}

#[test]
fn catalogue_refuses_more_than_ten_thousand_prerequisite_steps() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let choices: Vec<_> = bindings::TECHS
        .iter()
        .map(|&(_, key)| key)
        .filter(|&key| key != id(Tech::Gillnets) && civ.research.contains_key(&key))
        .take(18)
        .collect();
    for key in &choices {
        let row = civ.research.get_mut(key).unwrap();
        row.prerequisites.clear();
        row.required_count = 0;
    }
    let row = civ.research.get_mut(&id(Tech::Gillnets)).unwrap();
    row.prerequisites = choices;
    row.required_count = 9;
    let err = civ.compiled(&Slots::default()).unwrap_err();
    assert!(
        err.contains("prerequisite search exceeds 10000 steps"),
        "{err}"
    );
}

#[test]
fn rival_replacements_name_the_source_row() {
    for (from, to, name) in [(4, 7, "Archer"), (79, 235, "WatchTower")] {
        let mut pack = public();
        let civ = &mut pack.civilisations[0];
        civ.research
            .get_mut(&id(Tech::Loom))
            .unwrap()
            .commands
            .push((3, from, to, -1, 0.));
        let error = civ.compiled(&Slots::default()).unwrap_err();
        assert!(
            error.contains(name) && error.contains("rival replacements"),
            "{error}"
        );
    }
}

#[test]
fn a_mandatory_intermediate_rank_turns_a_repeated_source_into_a_chain() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.research
        .get_mut(&id(Tech::Arbalester))
        .unwrap()
        .commands = vec![(3, 4, 492, -1, 0.)];
    let rules = civ.compiled(&Slots::default()).unwrap();
    let first = Tech::Crossbowman.bit();
    assert_eq!(
        rules.upgrade_unit(UnitKind::Archer, first),
        UnitKind::Crossbowman
    );
    assert_eq!(
        rules.upgrade_unit(UnitKind::Archer, first | Tech::Arbalester.bit()),
        UnitKind::Arbalester
    );
}

#[test]
fn a_paid_unit_trigger_without_a_mapped_producer_is_not_a_hidden_upgrade() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let mut row = civ.research.remove(&id(Tech::Crossbowman)).unwrap();
    row.locations[0].building = 3000;
    row.prerequisites = vec![id(Tech::Loom)];
    row.required_count = 1;
    civ.research.insert(3001, row);
    civ.tree
        .iter_mut()
        .find(|r| r.kind == TreeKind::Unit && r.id == 24)
        .unwrap()
        .trigger_tech = Some(3001);
    let error = civ.compiled(&Slots::default()).unwrap_err();
    assert!(
        error.contains("row 24") && error.contains("paid trigger 3001"),
        "{error}"
    );
}

#[test]
fn off_tree_research_counts_and_only_an_explicit_tree_card_can_override_an_orphan() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let card = id(Tech::Gillnets);
    let site = civ
        .tree
        .iter_mut()
        .find(|n| n.kind == TreeKind::Tech && n.id == card)
        .unwrap()
        .building
        .take();
    let mut payment = civ.research[&id(Tech::Loom)].clone();
    payment.commands.clear();
    payment.cost.food = 37;
    let producer = payment.locations[0].building;
    payment.locations[0].building = -1;
    civ.research.insert(3100, payment);
    let dependent = civ.research.get_mut(&card).unwrap();
    dependent.prerequisites = vec![id(Tech::Loom), 3100];
    dependent.required_count = 2;
    let compile = |c: &crate::civilisations::Civilisation| c.compiled(&Slots::default()).unwrap();
    assert!(!compile(civ).tech_available(Tech::Gillnets));
    civ.research.get_mut(&card).unwrap().required_count = 1;
    let rules = compile(civ);
    assert!(rules.tech_available(Tech::Gillnets));
    assert!(
        rules
            .tech(Tech::Gillnets)
            .unwrap()
            .requirement
            .unwrap()
            .met(Tech::Loom.bit())
    );
    civ.research.get_mut(&card).unwrap().required_count = 2;
    civ.tree
        .iter_mut()
        .find(|n| n.kind == TreeKind::Tech && n.id == card)
        .unwrap()
        .building = site;
    let shown = compile(civ);
    assert!(shown.tech_available(Tech::Gillnets));
    assert!(
        !shown
            .tech(Tech::Gillnets)
            .unwrap()
            .requirement
            .unwrap()
            .met(0)
    );
    civ.research.get_mut(&3100).unwrap().locations[0].building = producer;
    let rules = compile(civ);
    let paid = rules
        .imported_technologies()
        .find(|(_, r)| r.native_id == 3100)
        .unwrap()
        .0;
    assert!(rules.tech_available(paid));
    let need = rules.tech(Tech::Gillnets).unwrap().requirement.unwrap();
    assert!(!need.met(Tech::Loom.bit()));
    assert!(need.met(Tech::Loom.bit() | paid.bit()));
    let mut dummy = civ.research[&3100].locations[0].clone();
    dummy.seconds = 0;
    dummy.button = 0;
    civ.research
        .get_mut(&id(Tech::Loom))
        .unwrap()
        .locations
        .insert(0, dummy);
    assert!(
        civ.compiled(&Slots::default())
            .unwrap_err()
            .contains("mixes automatic")
    );
}

#[test]
fn a_free_instant_button_waits_for_an_order_but_a_marker_does_not() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    for button in [1, 0] {
        let row = civ.research.get_mut(&id(Tech::Loom)).unwrap();
        row.cost = Default::default();
        row.locations[0].seconds = 0;
        row.locations[0].button = button;
        let rules = civ.compiled(&Slots::default()).unwrap();
        let card = rules.tech(Tech::Loom).unwrap();
        assert_eq!(card.is_automatic(), button == 0);
        assert_eq!(card.seconds, u32::from(button));
        assert!(rules.tech_available(Tech::Loom));
    }
}

#[test]
fn unrelated_research_does_not_repeat_an_old_promotion_on_a_convert() {
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    world.complete_research(owner, Tech::Crossbowman, &mut Vec::new());
    let archer = world
        .spawn_kind(PlayerId(1), UnitKind::Archer, position(45, 42))
        .unwrap();
    assert!(world.convert_unit(archer, owner, &mut Vec::new()));
    let converted = world
        .units()
        .find(|u| u.player == owner && u.kind == UnitKind::Archer)
        .unwrap()
        .id;
    let spear = world
        .spawn_kind(owner, UnitKind::Spearman, position(47, 42))
        .unwrap();
    world.complete_research(owner, Tech::Pikeman, &mut Vec::new());
    assert_eq!(world.unit(spear).unwrap().kind, UnitKind::Pikeman);
    assert_eq!(world.unit(converted).unwrap().kind, UnitKind::Archer);
}

#[test]
fn an_orphan_exception_counts_attainable_choices_only_for_explicit_tech_cards() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let mut orphan = civ.research[&id(Tech::Loom)].clone();
    orphan.locations[0].building = -1;
    civ.research.insert(3100, orphan);
    let hidden = id(Tech::TownWatch);
    let upgrade = id(Tech::Crossbowman);
    civ.tree
        .retain(|n| n.kind != TreeKind::Tech || n.id != upgrade);
    civ.tree
        .iter_mut()
        .find(|n| n.kind == TreeKind::Tech && n.id == hidden)
        .unwrap()
        .available = false;
    civ.tree
        .iter_mut()
        .find(|n| n.kind == TreeKind::Unit && n.trigger_tech == Some(upgrade))
        .unwrap()
        .building = Some(87);
    for key in [id(Tech::Gillnets), upgrade] {
        let row = civ.research.get_mut(&key).unwrap();
        row.prerequisites = vec![id(Tech::Loom), hidden, 3100];
        row.required_count = 2;
    }
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(!rules.tech_available(Tech::Crossbowman));
    assert!(rules.tech_available(Tech::Gillnets));
    let need = rules.tech(Tech::Gillnets).unwrap().requirement.unwrap();
    assert!(!need.met(0));
    assert!(need.met(Tech::Loom.bit()));
}
