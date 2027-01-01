//! Exercise the path from every available tree node
//! to the same seat view used by the two production menus.
use super::*;
use aoe_core::{PlayerId, Seed, WorldConfig};
use aoe_simulation::{
    GameWorld, SelectedCombatRecord,
    civilisation::{Catalogue, CivilisationRules, NativeBrowserContent},
};
use std::collections::BTreeSet;

fn walk(civ: &Civilisation, rules: &CivilisationRules) {
    let owner = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(72, 72, Seed(19)).unwrap()).unwrap();
    world.set_civilisation_rules(owner, rules.clone()).unwrap();
    let data = world.native_browser_content(owner).unwrap().encode();
    let native = NativeBrowserContent::decode(&data).unwrap();
    let seat = native.owner().unwrap();
    let words = browser_content_for(Some(rules));
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    let sdk = aoe_sdk::rules::Catalogue::decode(&bytes, &data).unwrap();
    let bot = aoe_sdk::rules::Civilisation::from_rules(rules.clone());
    let menu = BrowserContent::decode(&words).unwrap().bind(seat);
    let catalogue = Catalogue(Some(rules));
    check_catalogue(rules, &menu, &native, &bot);
    let lines = rules.production_lines();
    let far: BTreeSet<_> = menu.training_kinds().collect();
    // Different lines must never land in the same slot at the same producer.
    // Successive ranks occupy the same cell even if their DAT buttons differ.
    let mut occupied = std::collections::BTreeMap::new();
    for &kind in &far {
        let unit = menu.unit(kind).unwrap();
        for site in &unit.sites {
            let at = menu.train_place(site.building, kind).unwrap();
            assert_ne!(at % 15, 14, "back button in {} for {kind:?}", civ.name);
            if let Some(other) = occupied.insert((site.building, at), unit.line) {
                assert_eq!(
                    other, unit.line,
                    "overlapping unit lines at {:?} in {}",
                    site.building, civ.name
                );
            }
        }
    }
    let mut places = BTreeSet::new();
    for site in menu.buildings.iter().filter(|row| row.buildable) {
        let kind = BuildingKind::CODES[site.kind as usize];
        let at = menu.build_place(kind).unwrap();
        assert!(
            at % 15 < 13 && places.insert(at),
            "occupied construction button {at} for {kind:?} in {}",
            civ.name
        );
    }
    // Check the source commands too. Looking only at the projection would
    // let the import silently drop both a technology and its replacement.
    let bound = |id| {
        BuildingKind::CODES.into_iter().find(|&kind| {
            rules
                .building_binding(kind)
                .is_some_and(|row| row.native_id == id)
        })
    };
    let technology = |id| {
        bindings::TECHS
            .iter()
            .find_map(|&(tech, native)| (native == id).then_some(tech))
            .or_else(|| {
                rules
                    .imported_technologies()
                    .find_map(|(tech, row)| (row.native_id == id).then_some(tech))
            })
    };
    for card in civ
        .tree
        .iter()
        .filter(|n| n.available && n.kind == TreeKind::Tech)
    {
        let Some(research) = civ.research.get(&card.id) else {
            continue;
        };
        for (from, to) in research.upgrades() {
            let (Some(from), Some(to)) = (bound(from), bound(to)) else {
                continue;
            };
            let tech = technology(card.id)
                .unwrap_or_else(|| panic!("no card for {} {}", civ.name, card.name));
            let mask = research
                .prerequisites
                .iter()
                .filter_map(|&id| technology(id))
                .fold(tech.bit(), |bits, prerequisite| bits | prerequisite.bit());
            assert_eq!(
                rules.current_building(from, mask),
                to,
                "{} {}",
                civ.name,
                card.name
            );
            assert_eq!(
                menu.current_building(from, mask),
                to,
                "{} {}",
                civ.name,
                card.name
            );
        }
    }
    for step in rules.building_upgrades() {
        let mask = step.tech.bit();
        assert_eq!(
            rules.current_building(step.from, 0),
            step.from,
            "{}",
            civ.name
        );
        assert_eq!(
            rules.current_building(step.from, mask),
            step.to,
            "{}",
            civ.name
        );
        assert_eq!(
            menu.current_building(step.from, mask),
            step.to,
            "{}",
            civ.name
        );
        // An intermediate rank has an outgoing upgrade but is never
        // offered for free. Only the root has a construction button.
        let root = !rules
            .building_upgrades()
            .iter()
            .any(|edge| edge.to == step.from);
        assert_eq!(menu.build_place(step.from).is_some(), root);
        assert_eq!(
            menu.build_place(step.to),
            None,
            "free construction of a rank in {}",
            civ.name
        );
        let tech = aoe_sdk::Tech::from_code(step.tech as u8).unwrap();
        let kind = aoe_sdk::BuildingKind::from_code(step.from as u8).unwrap();
        assert_eq!(
            sdk.current_building(kind, &[tech]).unwrap() as u8,
            step.to as u8
        );
    }
    let mut kills = SelectedCombatRecord::new(UnitKind::Militia.actor_key());
    let mut expected = BTreeSet::new();
    for node in civ.tree.iter().filter(|n| n.available) {
        let id = node.id;
        let label = format!("{} {} ({id})", civ.name, node.name);
        match node.kind {
            TreeKind::Tech => continue,
            TreeKind::Building => {
                if id == bindings::TOWN_CENTER_CONSTRUCTION {
                    assert!(
                        catalogue
                            .building(BuildingKind::TownCenter)
                            .unwrap()
                            .buildable
                    );
                    continue;
                }
                let row = catalogue
                    .buildings()
                    .find(|row| {
                        rules
                            .building_binding(row.kind)
                            .is_some_and(|b| b.native_id == id)
                    })
                    .unwrap_or_else(|| panic!("no building for {label}"));
                let ui = menu.building(row.kind).unwrap();
                let code = aoe_sdk::BuildingKind::from_code(row.kind as u8).unwrap();
                assert_eq!(sdk.building(code), Some((row.name, row.portrait)));
                assert_eq!(sdk.buildings().contains(&code), row.buildable);
                assert_eq!(sdk.build_place(code), menu.build_place(row.kind), "{label}");
                assert_eq!(
                    sdk.building_cost(code, &[]),
                    Some(bot.building_cost(code, &[]))
                );
                assert_eq!(row.name, node.name, "{label}");
                assert_eq!(row.portrait, Some(id), "{label}");
                assert_eq!(ui.cost, row.cost, "{label}");
                assert_eq!(ui.buildable, row.buildable, "{label}");
                assert_eq!(ui.shoreline, row.shoreline, "{label}");
                assert_eq!(ui.garrison, row.garrison, "{label}");
                assert_eq!(ui.attack, row.attack, "{label}");
                assert_eq!(
                    seat.building(row.kind).unwrap().button,
                    row.button,
                    "{label}"
                );
                assert_eq!(seat.building(row.kind).unwrap().name, node.name);
                if row.buildable {
                    assert!(menu.build_place(row.kind).is_some(), "{label}");
                }
            }
            TreeKind::Unit => {
                let row = catalogue
                    .units()
                    // The Captain borrows a hero's picture; he is not the hero.
                    .find(|row| {
                        row.kind != aoe_simulation::UnitKind::Captain
                            && rules
                                .unit_binding(row.kind)
                                .is_some_and(|b| b.native_id == id)
                    })
                    .unwrap_or_else(|| panic!("no unit for {label}"));
                let kind = row.kind;
                let unit = menu.unit(kind).unwrap();
                let code = aoe_sdk::UnitKind::from_code(kind as u16).unwrap();
                let (name, portrait, profile) = sdk.unit(code).unwrap();
                assert_eq!((name, portrait), (row.name, row.portrait));
                assert_eq!(profile.class, row.class, "{label}");
                assert_eq!(
                    profile.strength,
                    row.combat.strength_at(row.combat.hp),
                    "{label}"
                );
                assert_eq!(profile.line as u16, lines[kind as usize] as u16, "{label}");
                let native = bot.unit_profile(code).unwrap();
                assert_eq!(native.class, row.class, "{label}");
                assert_eq!(native.line, profile.line, "{label}");
                assert_eq!(sdk.unit_cost(code, &[]), Some(bot.unit_cost(code, &[])));
                assert_eq!(row.name, node.name, "{label}");
                assert_eq!(row.portrait, Some(id), "{label}");
                assert_eq!(seat.unit(kind).unwrap().name, node.name);
                assert_eq!(unit.class, row.class, "{label}");
                assert_eq!(world.unit_class(owner, kind), row.class, "{label}");
                assert_eq!(
                    unit.class,
                    kind.class(Some(civ.objects[&id].unit_class)),
                    "{label}"
                );
                assert!(!unit.class.label().is_empty());
                assert_ne!(
                    unit.class,
                    aoe_core::UnitClass::Other,
                    "unclassified {label}"
                );
                assert_eq!(unit.combat, *row.combat, "{label}");
                assert!(far.contains(&kind), "far menu missing {label}");
                assert!(row.combat.training.is_some(), "unpriced {label}");
                assert!(!row.sites.is_empty(), "no producer for {label}");
                if let Some(trigger_id) = node.trigger_tech
                    && matches!(
                        node.link_kind.as_deref(),
                        Some("Unit" | "UnitUpgrade" | "UniqueUnit" | "RegionalUnit")
                    )
                    && let Some(previous) = node.link
                {
                    let before = catalogue
                        .units()
                        .find(|from| {
                            rules
                                .unit_binding(from.kind)
                                .is_some_and(|binding| binding.native_id == previous)
                        })
                        .unwrap_or_else(|| panic!("no predecessor {previous} for {label}"));
                    // An automatic rank (e.g. naval) names its public card
                    // through a sole prerequisite. Never use the projected
                    // row to predict its own unlock.
                    let trigger = technology(trigger_id)
                        .or_else(|| {
                            let card = civ.research.get(&trigger_id)?;
                            let [first] = card.prerequisites.as_slice() else {
                                return None;
                            };
                            technology(*first)
                        })
                        .unwrap_or_else(|| panic!("no research for {label}"));
                    assert_eq!(row.required, Some(trigger), "{label}");
                    // A later card may repeat the base actor of a required
                    // earlier promotion instead of naming the intermediate.
                    let research = &civ.research[&trigger_id];
                    let replaces = research.upgrades().any(|(source, target)| {
                        target == node.id
                            && (source == previous
                                || (usize::from(research.required_count)
                                    == research.prerequisites.len()
                                    && research.prerequisites.iter().any(|key| {
                                        civ.research.get(key).is_some_and(|prior| {
                                            prior.upgrades().any(|pair| pair == (source, previous))
                                        })
                                    })))
                    });
                    check_rank_card(
                        &bot,
                        trigger,
                        code,
                        replaces.then_some(profile.line),
                        &label,
                    );
                    let mask = trigger.bit();
                    for site in row.sites {
                        let gate = site.required.map_or(0, |tech| tech.bit());
                        assert!(
                            !menu.offered(site.building, kind, gate & !mask),
                            "early {label}"
                        );
                        if let Some(choice) = row.counted {
                            // A secondary producer has a separate unlock from the rank.
                            assert_eq!(choice.required, 1, "{label}");
                            assert_ne!(site.building, BuildingKind::Castle, "{label}");
                            assert!(
                                !menu.offered(site.building, kind, gate | mask),
                                "ungated site {label}"
                            );
                            let mut options = choice.technologies;
                            while options != 0 {
                                let option = 1u128 << options.trailing_zeros();
                                assert!(
                                    !menu.offered(site.building, kind, gate | option),
                                    "early rank {label}"
                                );
                                assert!(
                                    menu.offered(site.building, kind, gate | option | mask),
                                    "locked choice {label}"
                                );
                                options &= options - 1;
                            }
                        } else {
                            assert!(
                                menu.offered(site.building, kind, gate | mask),
                                "locked {label}"
                            );
                        }
                    }
                    // A tree link may only unlock a neighbour. The command
                    // determines whether existing troops change identity.
                    let current = rules.upgrade_unit(before.kind, mask);
                    assert_eq!(menu.current(before.kind, mask), current, "{label}");
                    if replaces {
                        assert_eq!(current, kind, "{label}");
                        assert_eq!(menu.line(before.kind), menu.line(kind), "{label}");
                        for prior in before.sites {
                            assert!(!menu.offered(prior.building, before.kind, mask), "{label}");
                            if row.site(prior.building).is_some() {
                                assert_eq!(
                                    menu.train_place(prior.building, before.kind),
                                    menu.train_place(prior.building, kind),
                                    "{label}"
                                );
                            }
                        }
                    } else {
                        assert_ne!(current, kind, "tree link alone replaced {label}");
                    }
                }
                let producer = node.building.expect("tree unit without a producer");
                assert!(
                    row.sites.iter().any(|site| rules
                        .building_binding(site.building)
                        .is_some_and(|binding| binding.native_id == producer)),
                    "producer {producer} missing for {label}"
                );
                for site in row.sites {
                    let producer = site.building;
                    let public = aoe_sdk::BuildingKind::from_code(producer as u8).unwrap();
                    assert!(sdk.trainable(public).contains(&code), "{label}");
                    assert_eq!(
                        sdk.train_place(public, code),
                        menu.train_place(producer, kind),
                        "{label}"
                    );
                    assert_eq!(
                        sdk.training_options(public, aoe_sdk::Age::Imperial, &[])
                            .contains(&code),
                        menu.offered(producer, kind, 0),
                        "{label}"
                    );
                    assert!(
                        world.training_queue(owner, producer).contains(&kind),
                        "{label}"
                    );
                    assert!(
                        menu.building(producer).unwrap().trains(kind as u16),
                        "{label}"
                    );
                    assert!(menu.train_place(producer, kind).is_some(), "{label}");
                    for mask in [0, u128::MAX] {
                        assert_eq!(
                            rules.upgrade_unit(kind, mask),
                            menu.current(kind, mask),
                            "{label}"
                        );
                        assert_eq!(
                            row.unlocked(*site, mask),
                            unit.trainable_at(producer, mask),
                            "{label}"
                        );
                        assert_eq!(
                            menu.offered(producer, kind, mask),
                            rules.upgrade_unit(kind, mask) == kind && row.unlocked(*site, mask),
                            "{label}"
                        );
                    }
                }
                if expected.insert(kind.actor_key()) {
                    kills.add_kills(kind, 1);
                }
            }
        }
    }
    assert_eq!(expected.len(), kills.kills_by.len());
    for key in expected {
        assert_eq!(kills.kills_by.get(&key), Some(&1));
    }
    for step in rules.replacements() {
        let (from, to) = (step.upgrade.from, step.upgrade.to);
        let mask = step.requirement.technologies;
        let queued = rules.upgrade_unit(from, mask);
        assert_eq!(menu.current(from, mask), queued);
        assert_ne!(queued, from, "{}: {from:?} stayed after {to:?}", civ.name);
        for site in menu.unit(from).into_iter().flat_map(|r| &r.sites) {
            assert!(!menu.offered(site.building, from, mask));
        }
    }
}

// Each era also has to fit through the real bounded roster endpoint in a
// mixed match. A single-seat fixture would miss a roster that grew too big.
pub(super) fn walk_eras(catalog: &Catalog) {
    let eras: BTreeSet<_> = catalog.civs.values().map(|(c, _)| c.era.as_str()).collect();
    for era in eras {
        let mut world = GameWorld::new(WorldConfig::new(72, 72, Seed(23)).unwrap()).unwrap();
        let seats: Vec<_> = catalog
            .civs
            .values()
            .filter(|(c, _)| c.era == era)
            .collect();
        for (seat, (civ, rules)) in seats.iter().copied().enumerate() {
            walk(civ, rules);
            world
                .set_civilisation_rules(PlayerId(seat as u16), rules.clone())
                .unwrap();
        }
        let bytes = world.native_browser_content(PlayerId(0)).unwrap().encode();
        assert!(
            bytes.len() <= aoe_simulation::civilisation::MAX_NATIVE_ROSTER_BYTES,
            "{era}: {} bytes",
            bytes.len()
        );
        let content = NativeBrowserContent::decode(&bytes).unwrap();
        assert_eq!(content.civilisations().count(), seats.len());
        for (seat, (_, rules)) in seats.into_iter().enumerate() {
            let player = PlayerId(seat as u16);
            assert_eq!(content.player_civilisation(player), Some(rules.id()));
            for unit in Catalogue(Some(rules))
                .units()
                .filter(|r| rules.unit_binding(r.kind).is_some())
            {
                let actual = content.unit(player, unit.kind).unwrap();
                assert_eq!(actual.name, unit.name);
                assert_eq!(Some(actual.native_id), unit.portrait);
                assert_eq!(actual.combat, *unit.combat);
            }
        }
    }
}

#[test]
fn every_civilisation_unit_and_building_reaches_the_player() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../local-assets/civilisations.json");
    if !path.is_file() {
        eprintln!(
            "local civilisation catalogue not installed, running the generated tree separately"
        );
        return;
    }
    let catalog = Catalog::load(&path).unwrap();
    assert!(!catalog.civs.is_empty());
    walk_eras(&catalog);
}
