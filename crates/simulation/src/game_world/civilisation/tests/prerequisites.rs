use super::*;
use crate::civilisations::{CivilisationPack, TreeKind, bindings, imported::Slots};

fn public() -> CivilisationPack {
    serde_json::from_str(include_str!("../../../civilisations/default.json")).unwrap()
}

fn id(tech: Tech) -> u16 {
    bindings::TECHS.iter().find(|row| row.0 == tech).unwrap().1
}

#[test]
fn advances_require_the_previous_age_even_without_reliable_tree_metadata() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    for (tech, minimum) in [
        (Tech::FeudalAge, Age::Dark),
        (Tech::CastleAge, Age::Feudal),
        (Tech::ImperialAge, Age::Castle),
    ] {
        for age in [None, Some(1), Some(4)] {
            civ.tree
                .iter_mut()
                .find(|n| n.kind == TreeKind::Tech && n.id == id(tech))
                .unwrap()
                .age = age;
            let rules = civ.compiled(&Slots::default()).unwrap();
            assert_eq!(rules.card(tech).unwrap().age, minimum);
            if minimum == Age::Dark {
                continue;
            }
            let owner = PlayerId(0);
            let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
            world.set_civilisation_rules(owner, rules).unwrap();
            world
                .initialize_village(owner, TileCoord::new(32, 32))
                .unwrap();
            let town = world
                .player_buildings(owner)
                .find(|b| b.kind == BuildingKind::TownCenter)
                .unwrap()
                .id;
            assert_eq!(
                world.issue_research(owner, town, tech),
                world.require_age(owner, minimum)
            );
        }
    }
}

#[test]
fn a_fee_assignment_can_restore_the_default_in_either_code_order() {
    for (first, last) in [
        (Tech::FishingLines, Tech::Gillnets),
        (Tech::Coinage, Tech::Banking),
    ] {
        let mut pack = public();
        let civ = &mut pack.civilisations[0];
        for (tech, rate) in [(first, 0.15), (last, 0.30)] {
            civ.research.get_mut(&id(tech)).unwrap().commands =
                vec![(1, 78, 0, -1, rate), (1, 46, 0, -1, rate)];
        }
        let rules = civ.compiled(&Slots::default()).unwrap();
        assert!(rules.tech_available(last));
        let menu =
            crate::BrowserContent::decode(&crate::browser_content_for(Some(&rules))).unwrap();
        for (bits, rate) in [(first.bit(), 1500), (first.bit() | last.bit(), 3000)] {
            assert_eq!(rules.market_rules(bits).commission_permyriad, rate);
            assert_eq!(menu.market_rules(bits).commission_permyriad, rate);
            assert_eq!(rules.tribute_rate(bits), rate);
        }
    }
}

#[test]
fn a_hidden_two_part_rank_gates_direct_orders_and_field_replacements() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let mut hidden = civ.research.remove(&id(Tech::Crossbowman)).unwrap();
    hidden.locations.clear();
    hidden.prerequisites = vec![id(Tech::Loom), id(Tech::TownWatch)];
    hidden.required_count = 2;
    civ.research.insert(3000, hidden);
    civ.tree
        .iter_mut()
        .find(|row| row.name == "Crossbowman" && row.kind == TreeKind::Unit)
        .unwrap()
        .trigger_tech = Some(3000);
    let player = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    world
        .set_civilisation_rules(player, civ.compiled(&Slots::default()).unwrap())
        .unwrap();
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
    let state = world.economy.players.get_mut(&player).unwrap();
    state.age = Age::Castle;
    state.stockpile.wood = 900;
    state.stockpile.gold = 900;
    let soldier = world
        .spawn_kind(player, UnitKind::Archer, position(45, 42))
        .unwrap();
    for tech in [Tech::Loom, Tech::TownWatch] {
        assert_eq!(world.unit(soldier).unwrap().kind, UnitKind::Archer);
        assert_eq!(
            world.issue_train(player, range, UnitKind::Crossbowman),
            Err(EconomyError::TechRequirementMissing)
        );
        world.complete_research(player, tech, &mut Vec::new());
    }
    assert_eq!(world.unit(soldier).unwrap().kind, UnitKind::Crossbowman);
    world
        .issue_train(player, range, UnitKind::Crossbowman)
        .unwrap();
}

#[test]
fn a_prepaid_order_survives_a_change_of_producer() {
    for fork in [false, true] {
        check_prepaid_order(fork);
    }
}
fn check_prepaid_order(fork: bool) {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.objects.get_mut(&24).unwrap().locations[0].building = 82;
    let player = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    let rules = civ.compiled(&Slots::default()).unwrap();
    let mut rules = rules;
    if fork {
        rules.add_triggered_upgrade(TriggeredUpgrade {
            requirement: ResearchPrerequisites {
                technologies: Tech::Loom.bit(),
                required: 1,
            },
            upgrade: UnitUpgrade {
                from: UnitKind::Archer,
                to: UnitKind::Skirmisher,
            },
        });
    }
    assert!(
        Catalogue(Some(&rules))
            .unit(UnitKind::Crossbowman)
            .unwrap()
            .site(BuildingKind::ArcheryRange)
            .is_none()
    );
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
    world.complete_research(player, Tech::CastleAge, &mut Vec::new());
    let state = world.economy.players.get_mut(&player).unwrap();
    state.stockpile.wood = 900;
    state.stockpile.gold = 900;
    world.issue_train(player, range, UnitKind::Archer).unwrap();
    if fork {
        world.complete_research(player, Tech::Loom, &mut Vec::new());
        assert_eq!(
            world.building(range).unwrap().production_queue[0]
                .kind
                .unit(),
            Some(UnitKind::Skirmisher)
        );
    }
    let paid = world.building(range).unwrap().production_queue[0];
    world.complete_research(player, Tech::Crossbowman, &mut Vec::new());
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(world.config()).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(restored.building(range).unwrap().production_queue[0], paid);
    for _ in 0..paid.total_ticks {
        restored.advance();
    }
    assert!(
        restored
            .units()
            .any(|u| u.player == player && u.kind == UnitKind::Crossbowman)
    );
}

#[test]
fn repeated_rank_is_available_until_its_prerequisite_is_missing() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let repeat = civ.research.get_mut(&id(Tech::Gillnets)).unwrap();
    repeat.prerequisites = vec![id(Tech::Crossbowman)];
    repeat.commands = vec![(3, 4, 24, -1, 0.)];
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(rules.tech_available(Tech::Crossbowman));
    assert!(rules.tech_available(Tech::Gillnets));
    civ.research.remove(&id(Tech::Crossbowman));
    civ.research.get_mut(&id(Tech::Gillnets)).unwrap().commands = vec![(4, 4, -1, 0, 10.)];
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(!rules.tech_available(Tech::Gillnets));
}

#[test]
fn an_already_researched_fork_survives_a_later_link_and_reload() {
    let player = PlayerId(0);
    for order in [[Tech::Loom, Tech::TownWatch], [Tech::TownWatch, Tech::Loom]] {
        let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
        let mut pack = public();
        let civ = &mut pack.civilisations[0];
        civ.research.remove(&id(Tech::EliteSkirmisher));
        let mut rules = civ.compiled(&Slots::default()).unwrap();
        for (tech, from, to) in [
            (Tech::TownWatch, UnitKind::Skirmisher, UnitKind::Archer),
            (Tech::Loom, UnitKind::Archer, UnitKind::EliteSkirmisher),
        ] {
            rules.add_triggered_upgrade(TriggeredUpgrade {
                requirement: ResearchPrerequisites {
                    technologies: tech.bit(),
                    required: 1,
                },
                upgrade: UnitUpgrade { from, to },
            });
        }
        assert!(!rules.has_fork(UnitKind::Skirmisher));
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
        world.complete_research(player, Tech::CastleAge, &mut Vec::new());
        let state = world.economy.players.get_mut(&player).unwrap();
        state.stockpile.wood = 900;
        state.stockpile.food = 900;
        let base = UnitKind::Skirmisher;
        let unit = world.spawn_kind(player, base, position(45, 42)).unwrap();
        world.issue_train(player, range, base).unwrap();
        for tech in order {
            world.complete_research(player, tech, &mut Vec::new());
        }
        assert_eq!(world.unit(unit).unwrap().kind, UnitKind::EliteSkirmisher);
        let snapshot = world.snapshot([0; 32]).unwrap();
        let mut restored = GameWorld::new(world.config()).unwrap();
        restored
            .restore_snapshot(&snapshot, [0; 32], &|| false)
            .unwrap();
        restored.complete_research(player, Tech::Crossbowman, &mut Vec::new());
        assert_eq!(restored.unit(unit).unwrap().kind, UnitKind::Crossbowman);
        assert_eq!(
            restored.building(range).unwrap().production_queue[0]
                .kind
                .unit(),
            Some(UnitKind::Crossbowman)
        );
    }
}

#[test]
fn age_card_does_not_promise_absent_site_changes() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.research
        .get_mut(&id(Tech::FeudalAge))
        .unwrap()
        .commands
        .clear();
    let rules = civ.compiled(&Slots::default()).unwrap();
    let text = rules.research_effect(Tech::FeudalAge);
    assert!(
        text.split(" · ")
            .any(|part| part
                == "Advance to the Feudal Age and unlock its buildings, units and research"),
        "{text}"
    );
}

mod choices;

#[test]
fn gated_menu_orders_remember_the_fork_even_when_submitted_as_the_rank() {
    let player = PlayerId(0);
    let mut rules = CivilisationRules::new(1);
    let rank = UnitKind::Skirmisher;
    let mut binding = rules.unit_binding(rank).unwrap().clone();
    binding.required = Some(Tech::Loom);
    rules.bind_unit(rank, binding);
    rules.add_triggered_upgrade(TriggeredUpgrade {
        requirement: ResearchPrerequisites {
            technologies: Tech::Loom.bit(),
            required: 1,
        },
        upgrade: UnitUpgrade {
            from: UnitKind::Archer,
            to: rank,
        },
    });
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    world.set_civilisation_rules(player, rules.clone()).unwrap();
    let menu = crate::BrowserContent::decode(&crate::browser_content_for(Some(&rules))).unwrap();
    let native = world.native_browser_content(player).unwrap();
    let menu = menu.bind(native.owner().unwrap());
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
    for tech in [Tech::FeudalAge, Tech::CastleAge, Tech::Loom] {
        world.complete_research(player, tech, &mut Vec::new());
    }
    let state = world.economy.players.get_mut(&player).unwrap();
    state.stockpile.food = 900;
    state.stockpile.wood = 900;
    let bits = state.researched;
    let command = menu.current(UnitKind::Archer, bits);
    assert_eq!(command, rank);
    world.issue_train(player, range, command).unwrap();
    world.complete_research(player, Tech::Crossbowman, &mut Vec::new());
    assert_eq!(
        world.building(range).unwrap().production_queue[0]
            .kind
            .unit(),
        Some(UnitKind::Crossbowman)
    );
    assert!(!menu.offered(
        BuildingKind::ArcheryRange,
        rank,
        bits | Tech::Crossbowman.bit()
    ));
}

#[test]
fn an_empty_tree_card_can_be_bought_once() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let row = civ.research.get_mut(&id(Tech::Loom)).unwrap();
    row.commands.clear();
    row.cost.gold = 40;
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(100, 100, Seed(21)).unwrap()).unwrap();
    world
        .set_civilisation_rules(owner, civ.compiled(&Slots::default()).unwrap())
        .unwrap();
    world
        .initialize_village(owner, TileCoord::new(32, 32))
        .unwrap();
    let center = world.player_buildings(owner).next().unwrap().id;
    world
        .economy
        .players
        .get_mut(&owner)
        .unwrap()
        .stockpile
        .gold = 100;
    world.issue_research(owner, center, Tech::Loom).unwrap();
    assert_eq!(world.player_economy(owner).unwrap().stockpile.gold, 60);
    assert_eq!(
        world.issue_research(owner, center, Tech::Loom),
        Err(EconomyError::ResearchBusy)
    );
    for _ in 0..world.building(center).unwrap().production_queue[0].total_ticks {
        world.advance();
    }
    assert_eq!(
        world.issue_research(owner, center, Tech::Loom),
        Err(EconomyError::AlreadyResearched)
    );
}
