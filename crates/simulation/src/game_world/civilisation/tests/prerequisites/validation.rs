use super::*;

#[test]
fn unsupported_catalogue_shapes_name_the_row_at_load() {
    for reason in [
        "promotion shadows enable",
        "gated construction prerequisite",
        "promotion before site unlock",
        "unreachable dependency cycle on unavailable producer age",
        "conflicting trigger and enable",
        "automatic card at gated producer",
        "cyclic automatic chain on unavailable seed",
        "built-in secondary gate",
        "built-in secondary gate on unavailable single path",
        "promotion before training unlock",
        "unreachable dependency cycle on unavailable producer",
        "unreachable dependency cycle on unavailable indirect producer",
        "promotion before destination age on unavailable advance",
        "cyclic automatic chain",
        "promotion before destination age",
        "unreachable dependency cycle",
        "hidden rank with counted secondary site",
        "forced selectable grant",
        "missing unit object",
        "missing gated building object",
        "rival replacements",
        "different triggers on one unit",
        "unattainable enable command on unavailable card",
        "extra training at replacement building",
        "research at replacement building",
        "training at replacement building",
        "automatic card duplicates passive",
        "repeatable service has no completion bit",
        "conditional and unconditional enables",
        "ambiguous age passive",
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
            "promotion shadows enable" => {
                civ.objects.get_mut(&24).unwrap().enabled = false;
                civ.tree
                    .iter_mut()
                    .find(|n| n.kind == TreeKind::Unit && n.id == 24)
                    .unwrap()
                    .trigger_tech = None;
                row.commands.push((2, 24, 1, -1, 0.));
            }
            "gated construction prerequisite"
            | "unreachable dependency cycle on unavailable producer age" => {
                let tech = if reason.starts_with("gated") {
                    let mut site = civ.objects[&4].clone();
                    site.enabled = false;
                    civ.objects.insert(12, site);
                    row.commands.push((2, 12, 1, -1, 0.));
                    key
                } else {
                    id(Tech::FeudalAge)
                };
                civ.research.get_mut(&tech).unwrap().locations[0].building = 101;
                civ.tree
                    .iter_mut()
                    .find(|n| n.kind == TreeKind::Tech && n.id == tech)
                    .unwrap()
                    .building = Some(101);
            }
            "promotion before site unlock" => {
                row.commands.push((3, 2900, 2901, -1, 0.));
                civ.research
                    .get_mut(&id(Tech::TownWatch))
                    .unwrap()
                    .commands
                    .push((2, 2901, 1, -1, 0.));
                for (id, site, name) in [
                    (2900, 12, "Recruit"),
                    (2901, 12, "Guard"),
                    (2902, 82, "Guard"),
                ] {
                    let mut n = civ
                        .tree
                        .iter()
                        .find(|n| n.kind == TreeKind::Unit && n.id == 4)
                        .unwrap()
                        .clone();
                    n.id = id;
                    n.name = name.into();
                    n.building = Some(site);
                    n.age = Some(1);
                    n.link = None;
                    n.trigger_tech = None;
                    civ.tree.push(n);
                    let mut unit = civ.objects[&4].clone();
                    unit.locations[0].building = site as i16;
                    civ.objects.insert(id, unit);
                }
            }
            "conflicting trigger and enable" => {
                civ.objects.get_mut(&4).unwrap().enabled = false;
                civ.tree
                    .iter_mut()
                    .find(|n| n.kind == TreeKind::Unit && n.id == 4)
                    .unwrap()
                    .trigger_tech = Some(key);
                civ.research
                    .get_mut(&id(Tech::TownWatch))
                    .unwrap()
                    .commands
                    .push((2, 4, 1, -1, 0.));
            }
            "automatic card at gated producer" => {
                let mut site = civ.objects[&4].clone();
                site.enabled = false;
                civ.objects.insert(82, site);
                row.cost = Default::default();
                row.locations[0].seconds = 0;
                row.locations[0].button = 0;
                row.locations[0].building = 82;
                row.commands = vec![(3, 74, 75, -1, 0.)];
                civ.tree
                    .iter_mut()
                    .find(|n| n.kind == TreeKind::Tech && n.id == key)
                    .unwrap()
                    .building = Some(82);
                civ.research
                    .get_mut(&id(Tech::FeudalAge))
                    .unwrap()
                    .commands
                    .push((2, 82, 1, -1, 0.));
            }
            "promotion before training unlock" => {
                civ.tree
                    .iter_mut()
                    .find(|n| n.kind == TreeKind::Unit && n.id == 24)
                    .unwrap()
                    .trigger_tech = Some(key);
            }
            "unreachable dependency cycle on unavailable producer"
            | "unreachable dependency cycle on unavailable indirect producer" => {
                let mut site = civ.objects[&4].clone();
                site.enabled = false;
                civ.objects.insert(109, site);
                row.commands.push((2, 109, 1, -1, 0.));
                if reason.contains("indirect") {
                    row.locations[0].building = 82;
                    civ.tree
                        .iter_mut()
                        .find(|n| n.kind == TreeKind::Tech && n.id == key)
                        .unwrap()
                        .building = Some(82);
                    row.prerequisites = vec![id(Tech::TownWatch)];
                    row.required_count = 1;
                }
            }
            "promotion before destination age on unavailable advance" => {
                civ.tree
                    .iter_mut()
                    .find(|n| n.kind == TreeKind::Tech && n.id == id(Tech::CastleAge))
                    .unwrap()
                    .available = false;
            }
            "cyclic automatic chain" | "cyclic automatic chain on unavailable seed" => {
                let mut marker = row.clone();
                marker.locations.clear();
                marker.commands.clear();
                marker.cost = Default::default();
                marker.required_count = 1;
                marker.prerequisites = if reason.ends_with("seed") {
                    vec![3101]
                } else {
                    vec![key, 3101]
                };
                civ.research.insert(3100, marker.clone());
                marker.prerequisites = vec![3100];
                civ.research.insert(3101, marker);
                let card = civ.research.get_mut(&id(Tech::TownWatch)).unwrap();
                card.prerequisites = vec![3100];
                card.required_count = 1;
            }
            "promotion before destination age" => {
                let mut rank = civ.research.remove(&id(Tech::Crossbowman)).unwrap();
                rank.locations.clear();
                rank.cost = Default::default();
                rank.prerequisites = vec![id(Tech::Loom), id(Tech::TownWatch)];
                rank.required_count = 2;
                civ.research.insert(3100, rank);
                civ.tree
                    .iter_mut()
                    .find(|n| n.kind == TreeKind::Unit && n.id == 24)
                    .unwrap()
                    .trigger_tech = Some(3100);
            }
            "unreachable dependency cycle" => {
                for (tech, deps) in [
                    (Tech::Loom, vec![Tech::TownWatch]),
                    (Tech::TownWatch, vec![Tech::Loom]),
                    (Tech::Gillnets, vec![Tech::Loom, Tech::Forging]),
                ] {
                    let card = civ.research.get_mut(&id(tech)).unwrap();
                    card.required_count = deps.len() as u16;
                    card.prerequisites = deps.into_iter().map(id).collect();
                }
            }
            "built-in secondary gate"
            | "built-in secondary gate on unavailable single path"
            | "hidden rank with counted secondary site" => {
                let mut hidden = row.clone();
                hidden.locations.clear();
                hidden.cost = Default::default();
                hidden.prerequisites = vec![id(Tech::Forging)];
                hidden.required_count = 1;
                hidden.commands.clear();
                civ.research.insert(3100, hidden);
                for tech in [Tech::Loom, Tech::TownWatch] {
                    if reason.ends_with("single path") && tech == Tech::TownWatch {
                        continue;
                    }
                    civ.research
                        .get_mut(&id(tech))
                        .unwrap()
                        .commands
                        .push((2, 4, 1, -1, 0.));
                }
                for (unit, site) in [(4, 82), (74, 12)] {
                    let n = civ
                        .tree
                        .iter_mut()
                        .find(|n| n.kind == TreeKind::Unit && n.id == unit)
                        .unwrap();
                    n.trigger_tech = reason.starts_with("hidden").then_some(3100);
                    n.name = "Guard".into();
                    n.building = Some(site);
                    n.link = None;
                }
            }
            "forced selectable grant" => {
                let bonus = (4, 4, -1, 0, 9.);
                row.commands.push(bonus);
                civ.passive.extend([(8, key as i16, 12, 0, 2.), bonus]);
            }
            "missing unit object" => {
                civ.objects.remove(&24);
            }
            "missing gated building object" => {
                row.commands.push((2, 82, 1, 0, 0.));
            }

            "rival replacements" => {
                let keep = civ.research.get_mut(&id(Tech::Keep)).unwrap();
                keep.prerequisites = vec![id(Tech::GuardTower)];
                keep.required_count = 1;
                keep.commands = vec![(3, 79, 235, -1, 0.)];
            }
            "different triggers on one unit" => {
                let mut other = civ
                    .tree
                    .iter()
                    .find(|n| n.kind == TreeKind::Unit && n.id == 4)
                    .unwrap()
                    .clone();
                other.building = Some(82);
                other.trigger_tech = Some(3100);
                civ.tree.push(other);
            }
            "unattainable enable command on unavailable card" => {
                civ.objects.get_mut(&4).unwrap().enabled = false;
                row.commands.push((2, 4, 1, -1, 0.));
                civ.tree
                    .iter_mut()
                    .find(|n| n.kind == TreeKind::Tech && n.id == key)
                    .unwrap()
                    .available = false;
            }
            "extra training at replacement building" => {
                let object = civ.objects.get_mut(&4).unwrap();
                let mut other = object.locations[0].clone();
                other.building = 234;
                object.locations.push(other);
            }
            "research at replacement building" => row.locations[0].building = 234,
            "training at replacement building" => {
                civ.tree
                    .iter_mut()
                    .find(|n| n.kind == TreeKind::Unit && n.id == 4)
                    .unwrap()
                    .building = Some(234)
            }
            "automatic card duplicates passive" => {
                row.cost = Default::default();
                row.locations[0].seconds = 0;
                row.locations[0].button = 0;
                row.prerequisites = vec![id(Tech::FeudalAge)];
                row.required_count = 1;
                let bonus = (4, 4, -1, 0, 9.);
                row.commands = vec![bonus];
                civ.age_passive[0].push(bonus);
            }
            "repeatable service has no completion bit" => {
                row.prerequisites = vec![id(Tech::Spies)];
                row.required_count = 1;
            }
            "conditional and unconditional enables" | "ambiguous age passive" => {
                let mut automatic = row.clone();
                automatic.cost = Default::default();
                automatic.locations.clear();
                automatic.prerequisites.clear();
                automatic.required_count = 0;
                if reason == "ambiguous age passive" {
                    let rate = (15, 123, -1, 13, 1.2);
                    automatic.prerequisites.push(id(Tech::FeudalAge));
                    automatic.required_count = 1;
                    automatic.commands = vec![rate];
                    civ.age_passive[0].push(rate);
                } else {
                    civ.objects.get_mut(&4).unwrap().enabled = false;
                    let enable = (2, 4, 1, -1, 0.);
                    automatic.commands = vec![enable];
                    row.commands.push(enable);
                }
                civ.research.insert(3100, automatic);
            }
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
        let slots = if reason == "promotion before site unlock" {
            Slots::by_era(std::slice::from_ref(civ))
                .unwrap()
                .remove(civ.era.as_str())
                .unwrap()
        } else {
            Slots::default()
        };
        let error = civ.compiled(&slots).unwrap_err();
        assert!(
            error.contains("row")
                && error.contains(reason.split(" on unavailable").next().unwrap()),
            "{reason}: {error}"
        );
    }
}

#[test]
fn one_time_spies_research_can_still_be_a_prerequisite() {
    let mut pack = public();
    let civ = &mut pack.civilisations[0];
    let row = civ.research.get_mut(&id(Tech::Gillnets)).unwrap();
    row.prerequisites = vec![id(Tech::Spies)];
    row.required_count = 1;
    civ.research
        .get_mut(&id(Tech::Spies))
        .unwrap()
        .commands
        .clear();
    let rules = civ.compiled(&Slots::default()).unwrap();
    assert!(!rules.spies_service());
    assert_eq!(
        rules
            .tech(Tech::Gillnets)
            .unwrap()
            .requirement
            .unwrap()
            .technologies,
        Tech::Spies.bit()
    );
}
