//! The seats of a 100-seat match on the owner's Asia map: start, city name and
//! civilisation. Runs only where the temporary directory holds
//! `homeland-report/` with `map-packages/` (the Asia package),
//! `civilisations.json` and `geodata/cities15000.txt`; writes `seats.md` there.
use super::super::*;
use crate::map_store::PageResidency;
use std::fmt::Write as _;

const ASIA: &str = "2d91b52a60d955aac986026f00a02127e8294ae6ea2f0d4f27651ecead6765b2";
const EARTH_KM: f64 = 6_371.008_8;

fn degrees(at: [f64; 3]) -> (f64, f64) {
    (at[2].asin().to_degrees(), at[1].atan2(at[0]).to_degrees())
}

fn kilometres((a_lat, a_lon): (f64, f64), (b_lat, b_lon): (f64, f64)) -> f64 {
    let (a, b) = (a_lat.to_radians(), b_lat.to_radians());
    let cos = a.sin() * b.sin() + a.cos() * b.cos() * (b_lon - a_lon).to_radians().cos();
    cos.clamp(-1.0, 1.0).acos() * EARTH_KM
}

/// Every gazetteer place of `name`, as (latitude, longitude).
fn places(gazetteer: &str, name: &str) -> Vec<(f64, f64)> {
    gazetteer
        .lines()
        .filter_map(|line| {
            let fields: Vec<_> = line.split('\t').collect();
            (fields.get(1) == Some(&name)).then(|| {
                let parse = |index: usize| fields.get(index)?.parse::<f64>().ok();
                Some((parse(4)?, parse(5)?))
            })?
        })
        .collect()
}

#[test]
fn asia_hundred_seats_report_homeland_civilisations_and_city_names() {
    let report = std::env::temp_dir().join("homeland-report");
    let packages = report.join("map-packages");
    let geodata = report.join("geodata");
    if !report.is_dir() {
        eprintln!("no homeland-report in the temporary directory: skipped");
        return;
    }
    let catalog = crate::civilisations::Catalog::load(&report.join("civilisations.json"))
        .expect("the local civilisation catalogue loads");
    let gazetteer = std::fs::read_to_string(geodata.join("cities15000.txt"))
        .expect("the GeoNames gazetteer is cached");
    let package = map_store::load(Some(&packages)).unwrap()[ASIA].clone();
    let provider = PageResidency::open(&packages, &package, &|| false).unwrap();
    let (request, estimate) = (package.request, package.estimate);
    let mut humans = vec![false; 100];
    humans[0] = true;
    let mut rules = MatchRules::default().with_seed(1213);
    rules.civilisations = catalog.seats(None, humans.len());
    let (service, _) = GameplayService::from_match_rules_stored(
        package,
        Some(provider),
        &humans,
        &rules,
        &AtomicUsize::new(0),
        &|| false,
        &MatchPaths::local(packages, geodata),
    )
    .expect("the Asia match is made");
    let world = service.world.try_read().unwrap();
    let map = seats::cities::MapCoordinates::new(request, estimate);
    let starts =
        seats::cities::town_centres(&world, &map, humans.len(), aoe_core::TileCoord::new(0, 0));
    let mut table = String::from(
        "| seat | start lat | start lon | city | city km | civilisation | homeland km |\n\
         |---:|---:|---:|---|---:|---|---:|\n",
    );
    let mut cities = 0;
    for slot in service.slots.iter() {
        let start = degrees(starts[&slot.player]);
        let name = slot.name.as_deref().unwrap_or("");
        let city_km = places(&gazetteer, name)
            .into_iter()
            .map(|place| kilometres(start, place))
            .fold(f64::INFINITY, f64::min);
        cities += usize::from(city_km.is_finite());
        let civ = world
            .civilisation_rules(slot.player)
            .and_then(|rules| rules.name())
            .unwrap_or("none");
        let homeland_km = crate::civilisations::homeland(civ)
            .unwrap_or_default()
            .iter()
            .map(|anchor| kilometres(start, *anchor))
            .fold(f64::INFINITY, f64::min);
        let seat = if slot.human {
            format!("{} (you)", slot.player.0)
        } else {
            slot.player.0.to_string()
        };
        writeln!(
            table,
            "| {seat} | {:.2} | {:.2} | {name} | {city_km:.0} | {civ} | {homeland_km:.0} |",
            start.0, start.1
        )
        .unwrap();
    }
    std::fs::write(report.join("seats.md"), &table).unwrap();
    eprintln!("{table}");
    assert_eq!(
        cities,
        humans.len(),
        "every seat is named after a real city"
    );
}
