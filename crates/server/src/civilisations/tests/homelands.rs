use super::super::homelands::{SeatCivilisations, homeland};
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
