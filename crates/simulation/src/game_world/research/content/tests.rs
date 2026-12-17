use super::*;

#[test]
fn browser_content_rejects_truncated_extra_and_invalid_records() {
    let data = browser_content();
    for end in 0..data.len() {
        assert!(
            BrowserContent::decode(&data[..end]).is_err(),
            "prefix {end}"
        );
    }
    let mut extra = data.clone();
    extra.push(0);
    assert!(BrowserContent::decode(&extra).is_err());
    for index in [0, 1, 2, 3, 4] {
        let mut bad = data.clone();
        bad[index] = -1;
        assert!(BrowserContent::decode(&bad).is_err(), "header {index}");
    }
    for index in [9, 10] {
        let mut bad = data.clone();
        bad[index] = 1_000_000;
        assert!(
            BrowserContent::decode(&bad).is_err(),
            "unbounded footprint {index}"
        );
    }
}

#[test]
fn browser_research_tooltips_cover_the_entire_research_catalog() {
    let tooltips = crate::browser_research_tooltips();
    assert_eq!(tooltips.len(), crate::TECH_RULES.len());
    for (tooltip, rule) in tooltips.iter().zip(crate::TECH_RULES) {
        assert!(
            !tooltip.trim().is_empty(),
            "missing tooltip for {:?}",
            rule.tech
        );
        assert!(
            tooltip.ends_with(&format!("{} s", rule.seconds)),
            "{tooltip}"
        );
    }
    for (tech, effect) in [
        (crate::Tech::Loom, "Villagers: +15 HP"),
        (crate::Tech::Husbandry, "Mounted units: +10% movement speed"),
        (crate::Tech::HeavyScorpion, "Scorpion → Heavy Scorpion"),
    ] {
        assert!(tooltips[tech as usize].contains(effect), "{:?}", tech);
    }
}

#[test]
fn browser_roster_round_trips_base_training_for_every_unit() {
    let rules = BrowserContent::decode(&browser_content()).unwrap();
    for row in crate::UNIT_COMBAT {
        assert_eq!(rules.units[row.kind as usize].combat.training, row.training);
    }
    let villager = rules.units[UnitKind::Villager as usize]
        .combat
        .training
        .unwrap();
    assert_eq!((villager.cost.food, villager.seconds), (50, 25));
}
