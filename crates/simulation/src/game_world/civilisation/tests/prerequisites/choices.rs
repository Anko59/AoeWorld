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
            loom | Tech::from_imported_slot(0).unwrap().bit()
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
fn simultaneous_upgrades_respect_the_original_branch_in_either_order() {
    use UnitKind::*;
    let player = PlayerId(0);
    for reverse in [false, true] {
        let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
        let mut pack = public();
        let civ = &mut pack.civilisations[0];
        civ.research.remove(&id(Tech::Crossbowman));
        civ.research.remove(&id(Tech::EliteSkirmisher));
        let mut rules = civ.compiled(&Slots::default()).unwrap();
        let mut edges = [(Skirmisher, EliteSkirmisher), (Archer, Crossbowman)];
        if reverse {
            edges.reverse();
        }
        for (tech, (from, to)) in edges
            .into_iter()
            .map(|edge| (Tech::TownWatch, edge))
            .chain([(Tech::Loom, (Archer, Skirmisher))])
        {
            rules.add_triggered_upgrade(TriggeredUpgrade {
                requirement: ResearchPrerequisites {
                    technologies: tech.bit(),
                    required: 1,
                },
                upgrade: UnitUpgrade { from, to },
            });
        }
        world.set_civilisation_rules(player, rules).unwrap();
        world
            .initialize_village(player, TileCoord::new(32, 32))
            .unwrap();
        let range = world
            .insert_building(
                player,
                BuildingKind::ArcheryRange,
                aoe_core::TileRect::from_xywh(50, 50, 3, 3),
                true,
            )
            .unwrap();
        world.complete_research(player, Tech::FeudalAge, &mut Vec::new());
        let state = world.economy.players.get_mut(&player).unwrap();
        state.stockpile.wood = 900;
        state.stockpile.gold = 900;
        let archer = world.spawn_kind(player, Archer, position(45, 42)).unwrap();
        let skirm = world
            .spawn_kind(player, Skirmisher, position(45, 43))
            .unwrap();
        world.issue_train(player, range, Archer).unwrap();
        world.complete_research(player, Tech::Loom, &mut Vec::new());
        assert_eq!(world.unit(archer).unwrap().kind, Skirmisher);
        world.complete_research(player, Tech::TownWatch, &mut Vec::new());
        assert_eq!(world.unit(archer).unwrap().kind, Crossbowman);
        assert_eq!(world.unit(skirm).unwrap().kind, EliteSkirmisher);
        assert_eq!(
            world.building(range).unwrap().production_queue[0]
                .kind
                .unit(),
            Some(Crossbowman)
        );
    }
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
fn losing_the_only_dependent_blocks_the_empty_card() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.research
        .get_mut(&id(Tech::Loom))
        .unwrap()
        .commands
        .clear();
    let row = civ.research.get_mut(&id(Tech::Gillnets)).unwrap();
    row.prerequisites = vec![id(Tech::Loom)];
    row.required_count = 1;
    row.commands
        .push((102, -1, -1, -1, f32::from(id(Tech::DoubleBitAxe))));
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(rules.tech_available(Tech::Loom));
    assert_ne!(
        rules.purchase_exclusions(Tech::Loom) & Tech::DoubleBitAxe.bit(),
        0
    );
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    world.set_civilisation_rules(owner, rules).unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    let center = world.player_buildings(owner).next().unwrap().id;
    world.complete_research(owner, Tech::FeudalAge, &mut Vec::new());
    world.complete_research(owner, Tech::DoubleBitAxe, &mut Vec::new());
    assert_eq!(
        world.issue_research(owner, center, Tech::Loom),
        Err(EconomyError::NotResearchable)
    );
}

#[test]
fn restore_rejects_competing_paid_choices() {
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    world
        .set_civilisation_rules(owner, CivilisationRules::new(1))
        .unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    let center = world.player_buildings(owner).next().unwrap().id;
    let state = world.economy.players.get_mut(&owner).unwrap();
    state.stockpile.food = 500;
    state.stockpile.gold = 500;
    world.complete_research(owner, Tech::FeudalAge, &mut Vec::new());
    world.issue_research(owner, center, Tech::Loom).unwrap();
    let mut both = world.snapshot([0; 32]).unwrap();
    both.civilisations[0]
        .1
        .exclude_pair(Tech::Loom, Tech::TownWatch);
    both.players[0].researched |= Tech::Loom.bit() | Tech::TownWatch.bit();
    for site in &mut both.buildings {
        site.production_queue.clear();
    }
    assert!(matches!(
        GameWorld::new(world.config())
            .unwrap()
            .restore_snapshot(&both, [0; 32], &|| false),
        Err(crate::SnapshotError::Production)
    ));
    for queued in [false, true] {
        if queued {
            world
                .issue_research(owner, center, Tech::TownWatch)
                .unwrap();
        }
        let mut save = world.snapshot([0; 32]).unwrap();
        save.civilisations[0]
            .1
            .exclude_pair(Tech::Loom, Tech::TownWatch);
        if !queued {
            save.players[0].researched |= Tech::TownWatch.bit();
        }
        assert!(matches!(
            GameWorld::new(world.config())
                .unwrap()
                .restore_snapshot(&save, [0; 32], &|| false),
            Err(crate::SnapshotError::Production)
        ));
    }
}

#[test]
fn a_queued_or_completed_alternative_makes_an_empty_prerequisite_redundant() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.research
        .get_mut(&id(Tech::Loom))
        .unwrap()
        .commands
        .clear();
    let row = civ.research.get_mut(&id(Tech::Gillnets)).unwrap();
    row.prerequisites = vec![id(Tech::Loom), id(Tech::TownWatch)];
    row.required_count = 1;
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(rules.tech_available(Tech::Loom));
    assert_ne!(
        rules.purchase_exclusions(Tech::Loom) & Tech::TownWatch.bit(),
        0
    );
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    world.set_civilisation_rules(owner, rules).unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    let center = world.player_buildings(owner).next().unwrap().id;
    world.complete_research(owner, Tech::FeudalAge, &mut Vec::new());
    world
        .economy
        .players
        .get_mut(&owner)
        .unwrap()
        .stockpile
        .food = 500;
    world
        .issue_research(owner, center, Tech::TownWatch)
        .unwrap();
    assert_eq!(
        world.issue_research(owner, center, Tech::Loom),
        Err(EconomyError::NotResearchable)
    );
    let ticks = world.building(center).unwrap().production_queue[0].total_ticks;
    for _ in 0..ticks {
        world.advance();
    }
    assert!(world.has_researched(owner, Tech::TownWatch));
    assert_eq!(
        world.issue_research(owner, center, Tech::Loom),
        Err(EconomyError::NotResearchable)
    );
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
fn the_only_unlock_cannot_require_an_excluded_age() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.research.remove(&id(Tech::Crossbowman));
    civ.research.get_mut(&id(Tech::Loom)).unwrap().commands =
        vec![(102, -1, -1, -1, f32::from(id(Tech::CastleAge)))];
    let unit = civ
        .tree
        .iter_mut()
        .find(|r| r.kind == TreeKind::Unit && r.id == 24)
        .unwrap();
    unit.age = Some(3);
    unit.trigger_tech = Some(id(Tech::Loom));
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(!rules.tech_available(Tech::Loom));
}

#[test]
fn browser_combines_the_queue_and_completed_alternatives() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.research
        .get_mut(&id(Tech::Loom))
        .unwrap()
        .commands
        .clear();
    let row = civ.research.get_mut(&id(Tech::Gillnets)).unwrap();
    row.prerequisites = vec![id(Tech::Loom), id(Tech::TownWatch), id(Tech::DoubleBitAxe)];
    row.required_count = 2;
    let rules = civ.compiled(&Slots::default()).unwrap();
    let menu = crate::BrowserContent::decode(&crate::browser_content_for(Some(&rules))).unwrap();
    let loom = menu
        .techs
        .iter()
        .find(|r| r.tech == Tech::Loom as u8)
        .unwrap();
    assert!(loom.available);
    let queued = Tech::TownWatch.bit();
    let done = Tech::DoubleBitAxe.bit();
    for mask in [queued, done, queued | done] {
        assert_eq!(menu.redundant_research(loom, mask), mask == queued | done);
        assert_eq!(
            rules.purchase_blocked(Tech::Loom, mask),
            mask == queued | done
        );
    }
}

#[test]
fn losing_a_terminal_card_also_blocks_its_grandparent() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.research
        .get_mut(&id(Tech::Loom))
        .unwrap()
        .commands
        .clear();
    let middle = civ.research.get_mut(&id(Tech::FishingLines)).unwrap();
    middle.commands.clear();
    middle.prerequisites = vec![id(Tech::Loom)];
    middle.required_count = 1;
    let row = civ.research.get_mut(&id(Tech::Gillnets)).unwrap();
    row.prerequisites = vec![id(Tech::FishingLines)];
    row.required_count = 1;
    row.commands
        .push((102, -1, -1, -1, f32::from(id(Tech::DoubleBitAxe))));
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(rules.tech_available(Tech::Loom));
    assert!(rules.purchase_blocked(Tech::Loom, Tech::DoubleBitAxe.bit()));
}

#[test]
fn hidden_counted_promotion_checks_both_choices_in_the_browser() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.research
        .get_mut(&id(Tech::Loom))
        .unwrap()
        .commands
        .clear();
    let mut hidden = civ.research.remove(&id(Tech::Crossbowman)).unwrap();
    hidden.locations.clear();
    hidden.prerequisites = vec![id(Tech::Loom), id(Tech::TownWatch), id(Tech::DoubleBitAxe)];
    hidden.required_count = 2;
    civ.research.insert(3000, hidden);
    civ.tree
        .iter_mut()
        .find(|r| r.kind == TreeKind::Unit && r.id == 24)
        .unwrap()
        .trigger_tech = Some(3000);
    let rules = civ.compiled(&Slots::default()).unwrap();
    let menu = crate::BrowserContent::decode(&crate::browser_content_for(Some(&rules))).unwrap();
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    world
        .set_civilisation_rules(PlayerId(0), rules.clone())
        .unwrap();
    let native = world.native_browser_content(PlayerId(0)).unwrap();
    let menu = menu.bind(native.owner().unwrap());
    let loom = menu
        .techs
        .iter()
        .find(|r| r.tech == Tech::Loom as u8)
        .unwrap();
    assert!(loom.available);
    let queued = Tech::TownWatch.bit();
    let done = Tech::DoubleBitAxe.bit();
    for mask in [queued, done, queued | done] {
        assert_eq!(menu.redundant_research(loom, mask), mask == queued | done);
        assert_eq!(
            rules.purchase_blocked(Tech::Loom, mask),
            mask == queued | done
        );
    }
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
