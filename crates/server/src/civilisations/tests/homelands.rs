use super::super::homelands::{HOMELANDS, SeatCivilisations, homeland, nearest};
use aoe_simulation::civilisation::CivilisationRules;

/// Every civilisation the DE import yields today (`make assets-de-civilisations`).
const IMPORTED: [&str; 62] = [
    "Britons",
    "Franks",
    "Goths",
    "Teutons",
    "Japanese",
    "Chinese",
    "Byzantines",
    "Persians",
    "Saracens",
    "Turks",
    "Vikings",
    "Mongols",
    "Celts",
    "Spanish",
    "Aztecs",
    "Maya",
    "Huns",
    "Koreans",
    "Italians",
    "Hindustanis",
    "Inca",
    "Magyars",
    "Slavs",
    "Portuguese",
    "Ethiopians",
    "Malians",
    "Berbers",
    "Khmer",
    "Malay",
    "Burmese",
    "Vietnamese",
    "Bulgarians",
    "Tatars",
    "Cumans",
    "Lithuanians",
    "Burgundians",
    "Sicilians",
    "Poles",
    "Bohemians",
    "Dravidians",
    "Bengalis",
    "Gurjaras",
    "Romans",
    "Armenians",
    "Georgians",
    "Achaemenids",
    "Athenians",
    "Spartans",
    "Shu",
    "Wu",
    "Wei",
    "Jurchens",
    "Khitans",
    "Macedonians",
    "Thracians",
    "Puru",
    "Muisca",
    "Mapuche",
    "Tupi",
    "Saxons",
    "Varangians",
    "Danes",
];

fn roster(names: &[&str]) -> Vec<CivilisationRules> {
    names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let mut rules = CivilisationRules::new(index as u16 + 1);
            rules.set_name((*name).to_owned());
            rules
        })
        .collect()
}

fn at(latitude: f64, longitude: f64) -> [f64; 3] {
    let (lat, lon) = (latitude.to_radians(), longitude.to_radians());
    [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()]
}

#[test]
fn every_imported_civilisation_has_one_valid_homeland() {
    for name in IMPORTED {
        let anchors = homeland(name).unwrap_or_else(|| panic!("{name} has no homeland"));
        assert!(!anchors.is_empty(), "{name}");
        for (latitude, longitude) in anchors {
            assert!((-90.0..=90.0).contains(latitude), "{name}");
            assert!((-180.0..=180.0).contains(longitude), "{name}");
        }
    }
    assert_eq!(
        HOMELANDS.len(),
        IMPORTED.len(),
        "a homeland of no civilisation"
    );
}

#[test]
fn a_start_takes_the_civilisation_of_the_nearest_homeland() {
    let base: Vec<_> = IMPORTED
        .iter()
        .copied()
        .filter(|name| {
            !matches!(
                *name,
                "Achaemenids" | "Athenians" | "Spartans" | "Macedonians" | "Thracians" | "Puru"
            )
        })
        .collect();
    let roster = roster(&base);
    let civ =
        |latitude, longitude| nearest(&roster, at(latitude, longitude)).and_then(|c| c.name());
    assert_eq!(civ(35.68, 139.69), Some("Japanese")); // Tokyo
    assert_eq!(civ(47.92, 106.92), Some("Mongols")); // Ulaanbaatar
    assert_eq!(civ(28.61, 77.21), Some("Hindustanis")); // Delhi
    assert_eq!(civ(13.08, 80.27), Some("Dravidians")); // Chennai
    assert_eq!(civ(22.57, 88.36), Some("Bengalis")); // Kolkata
    assert_eq!(civ(39.90, 116.40), Some("Chinese")); // Beijing
    assert_eq!(civ(30.66, 104.07), Some("Shu")); // Chengdu
    assert_eq!(civ(37.57, 126.98), Some("Koreans")); // Seoul
    assert_eq!(civ(48.86, 2.35), Some("Franks")); // Paris
    assert_eq!(civ(41.01, 28.98), Some("Byzantines")); // Istanbul
    assert_eq!(civ(19.43, -99.13), Some("Aztecs")); // Mexico City
    assert_eq!(civ(9.03, 38.74), Some("Ethiopians")); // Addis Ababa
}

#[test]
fn an_explicit_choice_wins_and_the_ruleset_limits_the_homelands() {
    let roster = roster(&["Franks", "Japanese"]);
    let seats = SeatCivilisations {
        chosen: vec![Some(roster[1].clone()), None],
        roster: roster.clone(),
    };
    let paris = || at(48.86, 2.35);
    assert_eq!(seats.for_seat(0, paris).unwrap().name(), Some("Japanese"));
    assert_eq!(seats.for_seat(1, paris).unwrap().name(), Some("Franks"));
    // Only the match's ruleset competes: Cairo is nearer Paris than Kyoto.
    assert_eq!(
        seats.for_seat(2, || at(30.04, 31.24)).unwrap().name(),
        Some("Franks")
    );
    let unset = SeatCivilisations::default();
    assert!(unset.for_seat(0, paris).is_none());
}

#[test]
fn whole_world_tiles_select_regional_homelands() {
    let request = aoe_map::MapRequest {
        requested_side_meters: 20_000_000,
        compression: aoe_map::Ratio::new(1500, 1).unwrap(),
        ..Default::default()
    };
    let estimate = request.estimate().unwrap();
    let side = estimate.tiles_per_side as f64;
    let map = crate::gameplay_match::MapCoordinates::new(request, estimate);
    let seats = SeatCivilisations {
        roster: roster(&IMPORTED),
        chosen: vec![],
    };
    for (place, lat, lon, expected) in [
        ("Addis Ababa", 9.03_f64, 38.74_f64, "Ethiopians"),
        ("Timbuktu", 16.77, -3.0, "Malians"),
        ("Paris", 48.86, 2.35, "Franks"),
        ("Delhi", 28.61, 77.21, "Hindustanis"),
        ("Jakarta", -6.21, 106.85, "Malay"),
        ("Sydney", -33.87, 151.21, "Malay"),
        ("Lima", -12.05, -77.04, "Inca"),
    ] {
        let x = (side * (lon + 180.) / 360.).round();
        let y = (side * (1. - lat.to_radians().sin()) / (1. + 60_f64.to_radians().sin())).round();
        assert_eq!(
            seats.for_seat(0, || map.location(x, y)).unwrap().name(),
            Some(expected),
            "{place}"
        );
    }
}

#[test]
fn a_deal_repeats_for_a_seed_and_reaches_every_civilisation() {
    let seats = SeatCivilisations {
        chosen: vec![None; 20],
        roster: roster(&["Franks", "Japanese", "Britons"]),
    };
    let deal = |seed| seats.clone().dealt(seed).chosen;
    assert_eq!(deal(7), deal(7));
    assert_ne!(deal(7), deal(8));
    for civilisation in &seats.roster {
        assert!(deal(7).contains(&Some(civilisation.clone())));
    }
}
