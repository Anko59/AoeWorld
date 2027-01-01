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
    hidden.prerequisites = vec![id(Tech::BodkinArrow), 3001];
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
    let bodkin = Tech::BodkinArrow.bit();
    assert_eq!(
        rules.upgrade_unit(UnitKind::Archer, bodkin),
        UnitKind::Archer
    );
    assert_eq!(
        rules.upgrade_unit(
            UnitKind::Archer,
            bodkin | Tech::from_imported_slot(1).unwrap().bit()
        ),
        UnitKind::Crossbowman
    );
    civ.research.remove(&3001);
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert_eq!(
        rules.upgrade_unit(UnitKind::Archer, bodkin),
        UnitKind::Archer
    );
    assert!(!rules.unit_available(UnitKind::Crossbowman));
}

#[test]
fn an_unmapped_prerequisite_does_not_hide_the_card() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let row = civ.research.get_mut(&id(Tech::Gillnets)).unwrap();
    row.prerequisites = vec![id(Tech::Loom), 3001];
    row.required_count = 2;
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(rules.tech_available(Tech::Gillnets));
    let need = rules.tech(Tech::Gillnets).unwrap().requirement.unwrap();
    assert_eq!(need.technologies, Tech::Loom.bit());
    assert_eq!(need.required, 1);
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
fn mixed_producer_types_are_refused() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let mut dummy = civ.research[&id(Tech::Loom)].locations[0].clone();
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
fn projected_tree_cards_keep_their_dependencies_in_both_orders() {
    for reverse in [false, true] {
        let mut pack = public();
        let civ = &mut pack.civilisations[0];
        let (first, last) = if reverse {
            (Tech::TownWatch, Tech::Loom)
        } else {
            (Tech::Loom, Tech::TownWatch)
        };
        let mut orphan = civ.research[&id(first)].clone();
        orphan.locations[0].building = -1;
        civ.research.insert(3100, orphan);
        let mut unlisted = civ.research[&id(first)].clone();
        unlisted.commands.clear();
        civ.research.insert(3101, unlisted);
        for (t, reqs) in [(first, vec![3100]), (last, vec![id(first), 3100, 3101])] {
            let row = civ.research.get_mut(&id(t)).unwrap();
            row.prerequisites = reqs;
            row.required_count = 1;
        }
        if reverse {
            civ.tree.reverse();
        }
        let rules = civ.compiled(&Slots::default()).unwrap();
        assert!(rules.tech_available(first) && rules.tech_available(last));
        assert!(rules.tech(first).unwrap().requirement.is_none());
        let need = rules.tech(last).unwrap().requirement.unwrap();
        assert_eq!(need.technologies, first.bit());
        assert_eq!(need.required, 1);
        assert!(
            rules
                .imported_technologies()
                .all(|(_, r)| r.native_id != 3101)
        );
    }
}

#[test]
fn a_hidden_trigger_and_direct_training_share_the_free_marker() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let mut hidden = civ.research.remove(&id(Tech::Crossbowman)).unwrap();
    hidden.locations.clear();
    hidden.cost = Default::default();
    let mut marker = hidden.clone();
    marker.commands.clear();
    marker.prerequisites.clear();
    marker.required_count = 0;
    hidden.prerequisites = vec![id(Tech::BodkinArrow), 3101];
    hidden.required_count = 2;
    civ.research.insert(3100, hidden);
    civ.research.insert(3101, marker);
    civ.tree
        .iter_mut()
        .find(|r| r.kind == TreeKind::Unit && r.id == 24)
        .unwrap()
        .trigger_tech = Some(3100);
    let rules = civ.compiled(&Slots::default()).unwrap();
    let rank = Catalogue(Some(&rules)).unit(UnitKind::Crossbowman).unwrap();
    assert!(!rank.unlocked(rank.sites[0], 0));
    assert!(rank.unlocked(rank.sites[0], Tech::BodkinArrow.bit()));
    assert_eq!(rules.upgrade_unit(UnitKind::Archer, 0), UnitKind::Archer);
    assert_eq!(
        rules.upgrade_unit(UnitKind::Archer, Tech::BodkinArrow.bit()),
        UnitKind::Crossbowman
    );
}

#[test]
fn a_rank_card_replaces_units_and_buildings_even_without_a_tech_node() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let key = id(Tech::Crossbowman);
    civ.tree.retain(|n| n.kind != TreeKind::Tech || n.id != key);
    civ.research
        .get_mut(&key)
        .unwrap()
        .commands
        .push((3, 79, 234, -1, 0.));
    let rules = civ.compiled(&Slots::default()).unwrap();
    let mask = Tech::Crossbowman.bit();
    assert_eq!(
        rules.upgrade_unit(UnitKind::Archer, mask),
        UnitKind::Crossbowman
    );
    assert_eq!(
        rules.current_building(BuildingKind::WatchTower, mask),
        BuildingKind::GuardTower
    );
}

#[test]
fn a_producerless_builtin_trigger_uses_its_projected_gate() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let key = id(Tech::Crossbowman);
    civ.tree.retain(|n| n.kind != TreeKind::Tech || n.id != key);
    let hidden = civ.research.get_mut(&key).unwrap();
    hidden.locations.clear();
    hidden.cost = Default::default();
    hidden.prerequisites = vec![id(Tech::BodkinArrow)];
    hidden.required_count = 1;
    let rules = civ.compiled(&Slots::default()).unwrap();
    let rank = Catalogue(Some(&rules)).unit(UnitKind::Crossbowman).unwrap();
    assert!(!rank.unlocked(rank.sites[0], 0));
    assert!(rank.unlocked(rank.sites[0], Tech::BodkinArrow.bit()));
    assert_eq!(
        rules.upgrade_unit(UnitKind::Archer, Tech::BodkinArrow.bit()),
        UnitKind::Crossbowman
    );
}

#[test]
fn unconditional_hidden_replacements_are_refused_at_load() {
    for (from, to) in [(4, 24), (79, 234)] {
        let mut pack = public();
        let civ = &mut pack.civilisations[0];
        let mut hidden = civ.research.remove(&id(Tech::Crossbowman)).unwrap();
        hidden.locations.clear();
        hidden.cost = Default::default();
        hidden.commands = vec![(3, from, to, -1, 0.)];
        civ.research.insert(3000, hidden);
        civ.tree
            .iter_mut()
            .find(|r| r.kind == TreeKind::Unit && r.id == 24)
            .unwrap()
            .trigger_tech = Some(3000);
        let err = civ.compiled(&Slots::default()).unwrap_err();
        assert!(
            err.contains("row 3000: unconditional hidden replacement"),
            "{err}"
        );
    }
}

#[test]
fn an_unavailable_branch_only_contributes_markers_shared_with_a_live_card() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let marker = id(Tech::TownWatch);
    civ.tree
        .iter_mut()
        .find(|n| n.kind == TreeKind::Tech && n.id == marker)
        .unwrap()
        .available = false;
    for row in civ.research.values_mut() {
        row.prerequisites.retain(|&t| t != marker);
    }
    let hidden = civ.research.get_mut(&marker).unwrap();
    hidden.locations.clear();
    hidden.cost = Default::default();
    hidden.prerequisites = vec![id(Tech::Loom)];
    hidden.required_count = 1;
    hidden.commands = vec![(4, 4, -1, 0, 9.)];
    for shared in [false, true] {
        if shared {
            let card = civ.research.get_mut(&id(Tech::Gillnets)).unwrap();
            card.prerequisites = vec![marker];
            card.required_count = 1;
        }
        let rules = civ.compiled(&Slots::default()).unwrap();
        let unit = Catalogue(Some(&rules)).unit(UnitKind::Archer).unwrap();
        assert_eq!(
            unit.combat_at(Tech::Loom.bit()).hp,
            unit.combat_at(0).hp + if shared { 9 } else { 0 }
        );
    }
}
