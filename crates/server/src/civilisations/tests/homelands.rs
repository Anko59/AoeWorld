use super::super::homelands::{HOMELANDS, SeatCivilisations, homeland};
use aoe_simulation::civilisation::CivilisationRules;
use world_starts::WORLD_STARTS;

mod world_starts;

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
    let seats = SeatCivilisations {
        chosen: Vec::new(),
        roster,
    };
    let civ = |latitude, longitude| {
        let shared = seats.shared_out(&[at(latitude, longitude)]);
        let name = shared[0].as_ref()?.name()?;
        IMPORTED.into_iter().find(|known| *known == name)
    };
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
    let paris = at(48.86, 2.35);
    // Only the match's ruleset competes: Cairo is nearer Paris than Kyoto.
    let shared = seats.shared_out(&[paris, paris, at(30.04, 31.24)]);
    assert_eq!(names(&shared), ["Japanese", "Franks", "Franks"]);
    assert_eq!(
        SeatCivilisations::default().shared_out(&[paris]),
        vec![None]
    );
}

fn names(shared: &[Option<CivilisationRules>]) -> Vec<&str> {
    shared
        .iter()
        .map(|rules| rules.as_ref().unwrap().name().unwrap())
        .collect()
}

/// 200 seats on the real world: all 62 civilisations play, none more than six
/// seats, half of them within 400 km of home. A choice made by hand stands and
/// counts: nobody else is dealt that civilisation when it is far away.
#[test]
fn a_world_match_seats_every_civilisation_and_none_more_than_six_times() {
    let places: Vec<_> = WORLD_STARTS
        .iter()
        .map(|&(lat, lon)| at(lat, lon))
        .collect();
    let mut seats = SeatCivilisations {
        chosen: vec![None; places.len()],
        roster: roster(&IMPORTED),
    };
    let count = |shared: &[Option<CivilisationRules>]| {
        let mut counts = std::collections::BTreeMap::new();
        for name in names(shared) {
            *counts.entry(name.to_owned()).or_insert(0_usize) += 1;
        }
        counts
    };
    let shared = seats.shared_out(&places);
    let counts = count(&shared);
    assert_eq!(counts.len(), 62, "{counts:?}");
    assert!(counts.values().all(|&seats| seats <= 6), "{counts:?}");
    let mut nearest: Vec<_> = IMPORTED
        .iter()
        .map(|name| {
            let seats = names(&shared).into_iter().zip(&places);
            let distance = |place: &[f64; 3]| {
                homeland(name)
                    .unwrap()
                    .iter()
                    .map(|&(lat, lon)| {
                        let home = at(lat, lon);
                        let cos: f64 = home.iter().zip(place).map(|(a, b)| a * b).sum();
                        cos.clamp(-1.0, 1.0).acos() * 6_371.0
                    })
                    .fold(f64::INFINITY, f64::min)
            };
            seats
                .filter(|(civ, _)| civ == name)
                .map(|(_, place)| distance(place))
                .fold(f64::INFINITY, f64::min)
        })
        .collect();
    nearest.sort_by(f64::total_cmp);
    assert!(nearest[31] < 400.0, "median {} km", nearest[31]);
    // Europe is crowded, but nobody is sent across the Sahara for it.
    assert!(nearest[61] < 2_500.0, "farthest {} km", nearest[61]);

    // The first seat, in the far south, plays Vikings by choice.
    seats.chosen[0] = Some(seats.roster[10].clone());
    let chosen = seats.shared_out(&places);
    assert_eq!(names(&chosen)[0], "Vikings");
    let counts = count(&chosen);
    assert_eq!(counts.len(), 62, "{counts:?}");
    assert!(counts.values().all(|&seats| seats <= 6), "{counts:?}");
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
            names(&seats.shared_out(&[map.location(x, y)])),
            [expected],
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
