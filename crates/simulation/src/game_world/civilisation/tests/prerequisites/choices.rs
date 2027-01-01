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
