//! GeoNames region names for province labels. A province takes the first-level
//! administrative region (second level where many provinces share one) of the
//! cities inside it; the gazetteer and name files stay local, like the seats'.
use super::{ADMIN1, ADMIN2, City, EARTH_METERS, GAZETTEER, MapCoordinates, load};
use aoe_map::ProvinceView;
use std::{
    collections::{BTreeMap, BTreeSet},
    f64::consts::PI,
    path::Path,
};

#[cfg(test)]
mod tests;

/// More provinces than this in one first-level region switch to its districts.
const SHARED_REGION: usize = 3;
/// A province with no city inside reaches this many radii for its nearest city.
const REACH: f64 = 2.0;

type Names = BTreeMap<String, String>;

/// `code<TAB>name<TAB>ascii name<TAB>geoname id` lines, as in admin1CodesASCII.txt.
fn parse_names(text: &str) -> Names {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let (code, name) = (fields.next()?, fields.next()?);
            (code.contains('.') && !name.is_empty()).then(|| (code.to_owned(), name.to_owned()))
        })
        .collect()
}

fn read_names(path: &Path) -> Names {
    crate::map_store::read_bounded_file(path, 64 * 1024 * 1024, "region names")
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .map(|text| parse_names(&text))
        .unwrap_or_default()
}

/// Replace the invented label names of a geographic map with region names.
/// Provinces without a known region keep their invented name. Returns whether
/// any name changed.
pub(crate) fn name_provinces(
    view: &mut ProvinceView,
    map: &MapCoordinates,
    geodata: &Path,
) -> bool {
    let admin1 = read_names(&geodata.join(ADMIN1));
    if admin1.is_empty() {
        return false;
    }
    let Ok(cities) = load(&geodata.join(GAZETTEER)) else {
        return false;
    };
    let admin2 = read_names(&geodata.join(ADMIN2));
    let places: Vec<_> = view
        .labels
        .iter()
        .map(|label| (label.at.x, label.at.y, label.area))
        .collect();
    let names = region_names(&cities, &admin1, &admin2, map, &places);
    let mut changed = false;
    for (label, name) in view.labels.iter_mut().zip(names) {
        if let Some(name) = name {
            label.name = name;
            changed = true;
        }
    }
    changed
}

struct Region<'a> {
    admin1: String,
    first: &'a str,
    district: Option<&'a str>,
}

/// The region whose cities hold most people inside one province's disc.
fn region<'a>(
    cities: &'a [City],
    admin1: &'a Names,
    admin2: &'a Names,
    centre: [f64; 3],
    radius: f64,
) -> Option<Region<'a>> {
    let near = |reach: f64| {
        let limit = (radius * reach / EARTH_METERS).min(PI).cos();
        cities
            .iter()
            .filter(|city| !city.country.is_empty() && !city.admin1.is_empty())
            .map(|city| {
                let dot = (0..3).map(|i| centre[i] * city.direction[i]).sum::<f64>();
                (dot, city)
            })
            .filter(move |(dot, _)| *dot >= limit)
    };
    let key = |city: &City| format!("{}.{}", city.country, city.admin1);
    let mut inside: Vec<&City> = near(1.0)
        .map(|(_, city)| city)
        .filter(|city| admin1.contains_key(&key(city)))
        .collect();
    if inside.is_empty() {
        // The nearest city within reach; the lower GeoNames id breaks ties.
        inside.extend(
            near(REACH)
                .filter(|(_, city)| admin1.contains_key(&key(city)))
                .max_by(|(a, x), (b, y)| a.total_cmp(b).then_with(|| y.id.cmp(&x.id)))
                .map(|(_, city)| city),
        );
    }
    let mut people: BTreeMap<String, u64> = BTreeMap::new();
    for city in &inside {
        *people.entry(key(city)).or_default() += city.population.max(1);
    }
    let (first_key, _) = people
        .into_iter()
        .max_by_key(|(key, people)| (*people, std::cmp::Reverse(key.clone())))?;
    let mut districts: BTreeMap<String, u64> = BTreeMap::new();
    for city in inside.iter().filter(|city| key(city) == first_key) {
        let district = format!("{first_key}.{}", city.admin2);
        if !city.admin2.is_empty() && admin2.contains_key(&district) {
            *districts.entry(district).or_default() += city.population.max(1);
        }
    }
    let district = districts
        .into_iter()
        .max_by_key(|(key, people)| (*people, std::cmp::Reverse(key.clone())))
        .map(|(key, _)| key);
    Some(Region {
        first: &admin1[&first_key],
        district: district.as_ref().map(|key| admin2[key].as_str()),
        admin1: first_key,
    })
}

fn compass(dx: f64, dy: f64) -> &'static str {
    // Tile rows grow southward.
    const POINTS: [&str; 8] = [
        "East",
        "Northeast",
        "North",
        "Northwest",
        "West",
        "Southwest",
        "South",
        "Southeast",
    ];
    let angle = (-dy).atan2(dx).rem_euclid(2.0 * PI);
    POINTS[((angle / (PI / 4.0)).round() as usize) % 8]
}

/// One optional region name per `(x, y, area)` province label, unique across the map.
fn region_names(
    cities: &[City],
    admin1: &Names,
    admin2: &Names,
    map: &MapCoordinates,
    places: &[(i32, i32, u32)],
) -> Vec<Option<String>> {
    let regions: Vec<_> = places
        .iter()
        .map(|&(x, y, area)| {
            let radius = (f64::from(area) / PI).sqrt() * map.meters_per_tile();
            region(
                cities,
                admin1,
                admin2,
                map.location(f64::from(x), f64::from(y)),
                radius,
            )
        })
        .collect();
    let mut shared: BTreeMap<&str, usize> = BTreeMap::new();
    for region in regions.iter().flatten() {
        *shared.entry(region.admin1.as_str()).or_default() += 1;
    }
    let mut names: Vec<Option<String>> = regions
        .iter()
        .map(|region| {
            let region = region.as_ref()?;
            let districts = shared[region.admin1.as_str()] > SHARED_REGION;
            Some(match region.district.filter(|_| districts) {
                Some(district) => district.to_owned(),
                None => region.first.to_owned(),
            })
        })
        .collect();
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (index, name) in names.iter().enumerate() {
        if let Some(name) = name {
            groups.entry(name.clone()).or_default().push(index);
        }
    }
    for (name, members) in groups.iter().filter(|(_, members)| members.len() > 1) {
        let count = members.len() as f64;
        let mean = |pick: fn(&(i32, i32, u32)) -> i32| {
            members
                .iter()
                .map(|&i| f64::from(pick(&places[i])))
                .sum::<f64>()
                / count
        };
        let (cx, cy) = (mean(|p| p.0), mean(|p| p.1));
        for &index in members {
            let (x, y, _) = places[index];
            let (dx, dy) = (f64::from(x) - cx, f64::from(y) - cy);
            if dx != 0.0 || dy != 0.0 {
                names[index] = Some(format!("{} {name}", compass(dx, dy)));
            }
        }
    }
    // Provinces in the same direction of one region take numerals.
    let mut seen = BTreeSet::new();
    for name in names.iter_mut().flatten() {
        let base = name.clone();
        let mut number = 1;
        while !seen.insert(name.clone()) {
            number += 1;
            *name = format!("{base} {}", roman(number));
        }
    }
    names
}

fn roman(mut number: u32) -> String {
    let mut text = String::new();
    for (value, digits) in [(10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while number >= value {
            text.push_str(digits);
            number -= value;
        }
    }
    text
}
