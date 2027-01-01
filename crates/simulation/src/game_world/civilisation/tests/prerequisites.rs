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
    hidden.cost = Default::default();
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
fn a_replacement_cannot_strand_a_prepaid_order() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.objects.get_mut(&24).unwrap().locations[0].building = 82;
    let error = civ.compiled(&Slots::default()).unwrap_err();
    assert!(
        error.contains("Archer") && error.contains("training site"),
        "{error}"
    );
}

#[test]
fn a_tree_card_stays_available_when_a_prerequisite_disappears() {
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
    assert!(rules.tech_available(Tech::Gillnets));
    assert!(rules.tech(Tech::Gillnets).unwrap().requirement.is_none());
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

#[test]
fn a_hidden_promotion_applies_its_stat_command_on_the_same_trigger() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let mut row = civ.research.remove(&id(Tech::Crossbowman)).unwrap();
    row.cost = Default::default();
    row.locations.clear();
    row.prerequisites = vec![id(Tech::Loom)];
    row.required_count = 1;
    row.commands.push((4, 24, -1, 0, 9.));
    row.commands.push((5, -1, 4, 14, 1.5));
    row.commands.push((250, -1, -1, -1, 1.));
    civ.research.insert(3000, row);
    civ.tree
        .iter_mut()
        .find(|n| n.kind == TreeKind::Unit && n.id == 24)
        .unwrap()
        .trigger_tech = Some(3000);
    let rules = civ.compiled(&Slots::default()).unwrap();
    let unit = Catalogue(Some(&rules)).unit(UnitKind::Crossbowman).unwrap();
    let bit = Tech::Loom.bit();
    assert_eq!(
        rules.upgrade_unit(UnitKind::Archer, bit),
        UnitKind::Crossbowman
    );
    assert_eq!(unit.combat_at(bit).hp, unit.combat_at(0).hp + 9);
    assert!(matches!(
        rules.economy_cards(bit).next(),
        Some((
            _,
            crate::TechEffect::VillagerEconomy {
                capacity_permyriad: 15000,
                ..
            }
        ))
    ));
    civ.research
        .get_mut(&3000)
        .unwrap()
        .commands
        .retain(|c| c.0 == 3);
    let row = civ.research.get_mut(&3000).unwrap();
    row.prerequisites.push(id(Tech::TownWatch));
    row.required_count = 2;
    civ.research
        .get_mut(&id(Tech::EliteSkirmisher))
        .unwrap()
        .commands = vec![(3, 7, 24, -1, 0.)];
    let err = civ.compiled(&Slots::default()).unwrap_err();
    assert!(err.contains("alternative counted promotions"), "{err}");
}

#[test]
fn an_intermediate_marker_supplies_effects_but_cannot_duplicate_an_age_passive() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let mut marker = civ.research[&id(Tech::Loom)].clone();
    marker.locations.clear();
    marker.cost = Default::default();
    marker.prerequisites = vec![id(Tech::Loom)];
    marker.required_count = 1;
    let bonus = (4, 24, -1, 0, 9.);
    marker.commands = vec![bonus];
    civ.research.insert(3000, marker);
    let card = civ.research.get_mut(&id(Tech::TownWatch)).unwrap();
    card.prerequisites = vec![3000];
    card.required_count = 1;
    let rules = civ.compiled(&Slots::default()).unwrap();
    let unit = Catalogue(Some(&rules)).unit(UnitKind::Crossbowman).unwrap();
    assert_eq!(
        unit.combat_at(Tech::Loom.bit()).hp,
        unit.combat_at(0).hp + 9
    );
    civ.research.get_mut(&3000).unwrap().prerequisites = vec![id(Tech::FeudalAge)];
    civ.age_passive[0].push(bonus);
    assert!(
        civ.compiled(&Slots::default())
            .unwrap_err()
            .contains("ambiguous age passive")
    );
}

#[test]
fn an_unlabelled_disabled_rank_still_requires_the_full_promotion() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let mut hidden = civ.research.remove(&id(Tech::Crossbowman)).unwrap();
    hidden.locations.clear();
    hidden.cost = Default::default();
    hidden.prerequisites = vec![id(Tech::Loom), id(Tech::TownWatch)];
    hidden.required_count = 2;
    hidden.commands = vec![(3, 4, 24, -1, 0.)];
    civ.research.insert(3000, hidden);
    civ.objects.get_mut(&24).unwrap().enabled = false;
    civ.tree
        .iter_mut()
        .find(|n| n.kind == TreeKind::Unit && n.id == 24)
        .unwrap()
        .trigger_tech = None;
    let rules = civ.compiled(&Slots::default()).unwrap();
    let unit = Catalogue(Some(&rules)).unit(UnitKind::Crossbowman).unwrap();
    let site = unit.sites[0];
    assert!(!unit.unlocked(site, Tech::Loom.bit()));
    assert!(unit.unlocked(site, Tech::Loom.bit() | Tech::TownWatch.bit()));
}

#[test]
fn either_independent_enable_command_unlocks_a_disabled_unit() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.objects.get_mut(&4).unwrap().enabled = false;
    civ.tree
        .iter_mut()
        .find(|n| n.kind == TreeKind::Unit && n.id == 4)
        .unwrap()
        .trigger_tech = None;
    for tech in [Tech::Loom, Tech::TownWatch] {
        civ.research
            .get_mut(&id(tech))
            .unwrap()
            .commands
            .push((2, 4, 1, -1, 0.));
    }
    let rules = civ.compiled(&Slots::default()).unwrap();
    let unit = Catalogue(Some(&rules)).unit(UnitKind::Archer).unwrap();
    let site = unit.sites[0];
    assert!(!unit.unlocked(site, 0));
    for tech in [Tech::Loom, Tech::TownWatch] {
        assert!(unit.unlocked(site, tech.bit()));
    }
}

#[test]
fn a_counted_building_unlock_is_rejected_at_import() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    civ.objects.insert(82, civ.objects[&4].clone());
    civ.objects.get_mut(&82).unwrap().enabled = false;
    for tech in [Tech::Loom, Tech::TownWatch] {
        civ.research
            .get_mut(&id(tech))
            .unwrap()
            .commands
            .push((2, 82, 1, -1, 0.));
    }
    assert!(
        civ.compiled(&Slots::default())
            .unwrap_err()
            .contains("counted building unlock")
    );
}

#[test]
fn commands_follow_their_source_instead_of_the_ability_name() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let mut castle = civ.objects[&4].clone();
    castle.enabled = false;
    civ.objects.insert(82, castle);
    civ.research
        .get_mut(&id(Tech::Loom))
        .unwrap()
        .commands
        .extend([(2, 82, 1, -1, 0.), (0, 4, -1, 19, 1.), (1, 178, 1, -1, 1.)]);
    let rules = civ.compiled(&Slots::default()).unwrap();
    let site = Catalogue(Some(&rules))
        .building(BuildingKind::Castle)
        .unwrap();
    assert_eq!(site.required, Some(Tech::Loom));
    let lead = |bits| rules.targeted_ability(Tech::Ballistics, bits, Some(UnitKind::Archer), None);
    assert_eq!(lead(0), None);
    assert!(lead(Tech::Loom.bit()).is_some());
    assert!(rules.ability(Tech::Devotion, Tech::Loom.bit()).is_some());
}

#[test]
fn unsupported_catalogue_shapes_name_the_row_at_load() {
    for reason in [
        "unattainable enable command",
        "multiple selectable producers",
        "unsupported ability source",
        "separate technology trigger",
        "unit object prerequisite outside tree",
        "buildable site tree trigger",
        "passive building replacement",
        "alternative counted promotions",
    ] {
        let mut pack = public();
        let civ = &mut pack.civilisations[0];
        let key = id(Tech::Loom);
        let row = civ.research.get_mut(&key).unwrap();
        match reason {
            "unattainable enable command" => {
                civ.objects.get_mut(&4).unwrap().enabled = false;
                row.locations[0].building = 3000;
                row.commands.push((2, 4, 1, -1, 0.));
            }
            "multiple selectable producers" => {
                let mut other = row.locations[0].clone();
                other.building = 82;
                row.locations.push(other);
            }
            "unsupported ability source" => row.commands.push((1, 27, 0, -1, 1.)),
            "separate technology trigger" => {
                civ.tree
                    .iter_mut()
                    .find(|n| n.kind == TreeKind::Tech && n.id == key)
                    .unwrap()
                    .trigger_tech = Some(id(Tech::TownWatch))
            }
            "unit object prerequisite outside tree" => {
                civ.objects.get_mut(&4).unwrap().required_tech = Some(key)
            }
            "buildable site tree trigger" => {
                civ.tree
                    .iter_mut()
                    .find(|n| n.kind == TreeKind::Building && n.id == 82)
                    .unwrap()
                    .trigger_tech = Some(key)
            }
            "passive building replacement" => civ.age_passive[0].push((3, 79, 234, -1, 0.)),
            "alternative counted promotions" => {
                civ.tree
                    .iter_mut()
                    .find(|n| n.kind == TreeKind::Unit && n.id == 24)
                    .unwrap()
                    .trigger_tech = None;
                let mut rank = civ.research.remove(&id(Tech::Crossbowman)).unwrap();
                rank.locations.clear();
                rank.cost = Default::default();
                rank.required_count = 1;
                for (i, pair) in [
                    [Tech::Loom, Tech::TownWatch],
                    [Tech::Forging, Tech::Fletching],
                ]
                .into_iter()
                .enumerate()
                {
                    rank.prerequisites = pair.into_iter().map(id).collect();
                    civ.research.insert(3100 + i as u16, rank.clone());
                }
            }
            _ => unreachable!(),
        }
        let error = civ.compiled(&Slots::default()).unwrap_err();
        assert!(
            error.contains("row") && error.contains(reason),
            "{reason}: {error}"
        );
    }
}

#[test]
fn a_construction_grant_cannot_lock_its_own_building() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let mut castle = civ.objects[&4].clone();
    castle.enabled = false;
    for grant in [id(Tech::Loom), 3100] {
        castle.required_tech = Some(grant);
        civ.objects.insert(82, castle.clone());
        let rules = civ.compiled(&Slots::default()).unwrap();
        let site = Catalogue(Some(&rules))
            .building(BuildingKind::Castle)
            .unwrap();
        assert!(site.buildable && site.required.is_none());
    }
}
