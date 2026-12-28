use super::*;
use crate::civilisations::SeatCivilisations;
use aoe_map::{MAP_GENERATOR_VERSION, MapRequest, Ratio};
use aoe_simulation::civilisation::CivilisationRules;

fn civilisation(id: u16, name: &str) -> CivilisationRules {
    let mut rules = CivilisationRules::new(id);
    rules.set_name(name.to_owned());
    rules
}

fn city(id: u32, name: &str, latitude: f64, longitude: f64, population: u64) -> String {
    format!(
        "{id}\t{name}\t{name}\t\t{latitude}\t{longitude}\tP\tPPL\tFR\t\t\t\t\t\t{population}\t\t0\tEurope/Paris\t2026-01-01\n"
    )
}

/// A new match near Paris: seats keep an explicit civilisation, the others
/// take the nearest homelands', and every seat is named after a real city.
#[test]
fn a_new_match_gives_seats_their_homeland_civilisation_and_a_real_city() {
    let geodata = tempfile::tempdir().unwrap();
    let gazetteer = [
        city(1, "Paris", 48.8566, 2.3522, 2_100_000),
        city(2, "Boulogne-Billancourt", 48.835, 2.24, 120_000),
        city(3, "Saint-Denis", 48.936, 2.357, 110_000),
        city(4, "Tokyo", 35.68, 139.69, 9_000_000),
    ]
    .concat();
    std::fs::write(geodata.path().join("cities15000.txt"), gazetteer).unwrap();
    // The default request is centred on Paris.
    let request = MapRequest {
        requested_side_meters: 1_000,
        compression: Ratio::new(1, 1).unwrap(),
        ..MapRequest::default()
    };
    let package = MapPackage::new(MAP_GENERATOR_VERSION, request, Vec::new()).unwrap();
    let roster = vec![
        civilisation(1, "Britons"),
        civilisation(2, "Franks"),
        civilisation(5, "Japanese"),
    ];
    let rules = MatchRules {
        seed: Some(41),
        civilisations: SeatCivilisations {
            chosen: vec![Some(roster[2].clone()), None, None],
            roster,
        },
        ..MatchRules::default()
    };
    let paths = MatchPaths {
        packages: None,
        geodata: geodata.path().to_owned(),
    };
    let (service, _) = GameplayService::from_match_rules_stored(
        package.clone(),
        None,
        &[true, false, false],
        &rules,
        &AtomicUsize::new(0),
        &|| false,
        &paths,
    )
    .unwrap();
    let world = service.world.try_read().unwrap();
    let empty = tempfile::tempdir().unwrap();
    let (offline, _) = GameplayService::from_match_rules_stored(
        package.clone(),
        None,
        &[true, false, false],
        &rules,
        &AtomicUsize::new(0),
        &|| false,
        &MatchPaths {
            packages: None,
            geodata: empty.path().to_owned(),
        },
    )
    .unwrap();
    assert_ne!(service.seat_names(), offline.seat_names());
    assert_eq!(
        world.canonical_hash(),
        offline.world.try_read().unwrap().canonical_hash()
    );
    // A spectator can recover the same labels from a recording made offline.
    let mut seats: Vec<crate::gameplay_match::saves::SaveSeat> = offline
        .slots
        .iter()
        .map(|slot| {
            serde_json::from_value(serde_json::json!({
                "primary_unit_id": slot.primary_unit_id.0,
                "human": slot.human,
                "name": slot.name,
            }))
            .unwrap()
        })
        .collect();
    let snapshot = offline
        .world
        .try_read()
        .unwrap()
        .snapshot(package.content_hash)
        .unwrap();
    places::recorded(&package, None, &snapshot, &mut seats, geodata.path());
    for (saved, live) in seats.iter().zip(service.slots.iter()) {
        assert_eq!(saved.name, live.name);
    }
    let civ = |seat: u16| world.civilisation_rules(PlayerId(seat)).unwrap().name();
    assert_eq!(civ(0), Some("Japanese"));
    let mut others = [civ(1), civ(2)];
    others.sort_unstable();
    assert_eq!(others, [Some("Britons"), Some("Franks")]);
    let names: Vec<_> = service
        .slots
        .iter()
        .map(|slot| slot.name.as_deref().unwrap())
        .collect();
    // AI seats choose first: the most populous city within 250 km.
    assert!(names[1..].contains(&"Paris"), "{names:?}");
    for name in names {
        assert!(
            ["Paris", "Boulogne-Billancourt", "Saint-Denis"].contains(&name),
            "{name}"
        );
    }
}

/// A wrong number of start tiles is refused at once, before the seats share out
/// their civilisations over them.
#[test]
fn a_wrong_number_of_start_tiles_is_refused_before_the_civilisations() {
    let request = MapRequest {
        requested_side_meters: 1_000,
        compression: Ratio::new(1, 1).unwrap(),
        ..MapRequest::default()
    };
    for tiles in [1, 200_000] {
        let package = MapPackage::new(MAP_GENERATOR_VERSION, request, Vec::new()).unwrap();
        let rules = MatchRules {
            start_tiles: Some(vec![TileCoord::new(500, 500); tiles]),
            civilisations: SeatCivilisations {
                chosen: vec![None; 2],
                roster: vec![civilisation(1, "Britons")],
            },
            ..MatchRules::default()
        };
        let paths = MatchPaths {
            packages: None,
            geodata: std::path::PathBuf::new(),
        };
        let placed = AtomicUsize::new(0);
        let result = GameplayService::from_match_rules_stored(
            package,
            None,
            &[true, false],
            &rules,
            &placed,
            &|| false,
            &paths,
        );
        assert!(matches!(result, Err(MatchError::SlotCount)));
    }
}

#[tokio::test]
async fn a_missing_gazetteer_without_a_worker_is_reported() {
    let geodata = tempfile::tempdir().unwrap();
    let error = places::ensure_gazetteer(None, geodata.path().to_owned())
        .await
        .unwrap_err();
    assert!(error.contains("make geodata-cities"), "{error}");
    std::fs::write(geodata.path().join("cities15000.txt"), "1\tParis\n").unwrap();
    places::ensure_gazetteer(None, geodata.path().to_owned())
        .await
        .unwrap();
}
