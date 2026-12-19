//! GeoNames place names for geographic starts. The gazetteer stays local;
//! the selected label travels with the seat through the match and its save.
use aoe_core::PlayerId;
use aoe_map::{MapEstimate, MapRequest};
use aoe_simulation::{BuildingKind, GameWorld};
use std::{
    collections::{BTreeMap, BTreeSet},
    f64::consts::TAU,
    io::BufRead,
    path::Path,
};

mod regions;
pub(crate) use regions::name_provinces;
#[cfg(test)]
mod tests;

const EARTH_METERS: f64 = 6_371_008.8;
const NEARBY_METERS: f64 = 250_000.0;
const GAZETTEER: &str = "cities15000.txt";
const ADMIN1: &str = "admin1CodesASCII.txt";
const ADMIN2: &str = "admin2Codes.txt";

struct City {
    id: u32,
    name: String,
    population: u64,
    direction: [f64; 3],
    /// GeoNames country, first- and second-level administrative codes; empty when unknown.
    country: String,
    admin1: String,
    admin2: String,
}

fn direction(lat: f64, lon: f64) -> [f64; 3] {
    [lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()]
}

fn read(input: impl BufRead) -> std::io::Result<Vec<City>> {
    let mut cities = Vec::new();
    for line in input.lines() {
        let line = line?;
        let mut fields = line.split('\t');
        let id = fields.next().and_then(|text| text.parse().ok());
        let name = fields.next().unwrap_or_default();
        // Skip ASCII name and alternate names, then read WGS84 coordinates.
        let lat = fields.nth(2).and_then(|text| text.parse::<f64>().ok());
        let lon = fields.next().and_then(|text| text.parse::<f64>().ok());
        let class = fields.next();
        let code = fields.next();
        // Country, alternate countries, admin1 and admin2 precede admin3, admin4 and population.
        let country = fields.next().unwrap_or_default();
        let admin1 = fields.nth(1).unwrap_or_default();
        let admin2 = fields.next().unwrap_or_default();
        let population = fields.nth(2).and_then(|text| text.parse().ok());
        if let (Some(id), Some(lat), Some(lon), Some("P"), Some(code), Some(population)) =
            (id, lat, lon, class, code, population)
            && (-90.0..=90.0).contains(&lat)
            && (-180.0..=180.0).contains(&lon)
            && !matches!(code, "PPLH" | "PPLQ" | "PPLW")
            && aoe_protocol::valid_diplomacy_name(name)
        {
            cities.push(City {
                id,
                name: name.to_owned(),
                population,
                direction: direction(lat.to_radians(), lon.to_radians()),
                country: country.to_owned(),
                admin1: admin1.to_owned(),
                admin2: admin2.to_owned(),
            });
        }
    }
    Ok(cities)
}

fn load(path: &Path) -> Result<Vec<City>, crate::map_store::MapStoreError> {
    let bytes = crate::map_store::read_bounded_file(path, 64 * 1024 * 1024, "city gazetteer")?;
    Ok(read(bytes.as_slice())?)
}

pub(crate) struct MapCoordinates {
    request: MapRequest,
    side_meters: f64,
    side_tiles: f64,
}

impl MapCoordinates {
    pub(crate) fn new(request: MapRequest, estimate: MapEstimate) -> Self {
        Self {
            request,
            side_meters: estimate.effective_side_meters as f64,
            side_tiles: estimate.tiles_per_side as f64,
        }
    }

    fn meters_per_tile(&self) -> f64 {
        self.side_meters / self.side_tiles
    }

    /// Convert a starting tile to a unit direction for great-circle ranking.
    pub(crate) fn location(&self, x: f64, y: f64) -> [f64; 3] {
        let east_fraction = x / self.side_tiles - 0.5;
        let north_fraction = 0.5 - y / self.side_tiles;
        // Invert the same cylindrical equal-area grid as terrain preparation.
        if self.request.is_whole_world() {
            return direction(
                MapRequest::world_latitude(y / self.side_tiles),
                east_fraction * TAU,
            );
        }
        // Invert the regional azimuthal equidistant grid on the mean Earth sphere.
        let lat = (f64::from(self.request.center_latitude_e7) / 1e7).to_radians();
        let lon = (f64::from(self.request.center_longitude_e7) / 1e7).to_radians();
        let east = east_fraction * self.side_meters;
        let north = north_fraction * self.side_meters;
        let distance = east.hypot(north) / EARTH_METERS;
        let bearing = east.atan2(north);
        let (sin_distance, cos_distance) = distance.sin_cos();
        let latitude = (lat.sin() * cos_distance + lat.cos() * sin_distance * bearing.cos())
            .clamp(-1.0, 1.0)
            .asin();
        let longitude = lon
            + (bearing.sin() * sin_distance * lat.cos())
                .atan2(cos_distance - lat.sin() * latitude.sin());
        direction(latitude, longitude)
    }
}

fn preferred_city(atlas: &[City], at: [f64; 3], available: impl Fn(&str) -> bool) -> Option<&str> {
    let nearby = (NEARBY_METERS / EARTH_METERS).cos();
    let distance_score = |city: &City| {
        at[0] * city.direction[0] + at[1] * city.direction[1] + at[2] * city.direction[2]
    };
    atlas
        .iter()
        .filter(|city| available(&city.name))
        .map(|city| {
            let score = distance_score(city);
            let in_radius = score >= nearby;
            let population = if in_radius { city.population } else { 0 };
            (in_radius, population, score, city)
        })
        .max_by(|(a_near, a_pop, a_score, a), (b_near, b_pop, b_score, b)| {
            a_near
                .cmp(b_near)
                .then_with(|| a_pop.cmp(b_pop))
                .then_with(|| a_score.total_cmp(b_score))
                .then_with(|| b.id.cmp(&a.id))
        })
        .map(|(_, _, _, city)| city.name.as_str())
}

fn assign_cities(
    atlas: &[City],
    starts: BTreeMap<PlayerId, [f64; 3]>,
    humans: &[bool],
) -> BTreeMap<PlayerId, String> {
    let reserved = (0..humans.len())
        .map(|index| fallback_name(PlayerId(index as u16)))
        .collect::<BTreeSet<_>>();
    let mut starts = starts.into_iter().collect::<Vec<_>>();
    starts.sort_by_key(|(player, _)| (humans[usize::from(player.0)], *player));
    let mut names = BTreeMap::new();
    let mut taken = BTreeSet::new();
    for (player, at) in starts {
        let fallback = fallback_name(player);
        if let Some(name) = preferred_city(atlas, at, |name| {
            !taken.contains(name) && (!reserved.contains(name) || name == fallback)
        }) {
            taken.insert(name.to_owned());
            names.insert(player, name.to_owned());
        }
    }
    names
}

pub(in crate::gameplay_match) fn names(
    world: &GameWorld,
    request: MapRequest,
    estimate: MapEstimate,
    humans: &[bool],
    geodata_cache: &Path,
    origin: aoe_core::TileCoord,
) -> BTreeMap<PlayerId, String> {
    let atlas = match load(&geodata_cache.join(GAZETTEER)) {
        Ok(cities) if !cities.is_empty() => cities,
        Ok(_) => {
            tracing::error!("city gazetteer has no cities; seats get fallback realm names");
            return BTreeMap::new();
        }
        Err(error) => {
            tracing::error!(%error, "city gazetteer unavailable; seats get fallback realm names");
            return BTreeMap::new();
        }
    };
    let starts = town_centres(
        world,
        &MapCoordinates::new(request, estimate),
        humans.len(),
        origin,
    );
    assign_cities(&atlas, starts, humans)
}

/// Each seat's first Town Center as a unit direction on the Earth sphere.
pub(in crate::gameplay_match) fn town_centres(
    world: &GameWorld,
    map: &MapCoordinates,
    seats: usize,
    origin: aoe_core::TileCoord,
) -> BTreeMap<PlayerId, [f64; 3]> {
    let mut starts = BTreeMap::new();
    for building in world
        .buildings()
        .filter(|b| b.kind == BuildingKind::TownCenter && b.is_complete())
    {
        if usize::from(building.player.0) >= seats {
            continue;
        }
        let rect = building.footprint;
        let x = f64::from(rect.min.x + rect.max.x) / 2.0;
        let y = f64::from(rect.min.y + rect.max.y) / 2.0;
        starts
            .entry(building.player)
            .or_insert_with(|| map.location(x + f64::from(origin.x), y + f64::from(origin.y)));
    }
    starts
}

/// Fetch the gazetteer through the map worker when the cache lacks it, so
/// seats are named after real cities. The error says why they will not be.
pub(in crate::gameplay_match) async fn ensure_gazetteer(
    worker: Option<std::path::PathBuf>,
    geodata_cache: std::path::PathBuf,
) -> Result<(), String> {
    let path = geodata_cache.join(GAZETTEER);
    let present = |name: &str| {
        std::fs::metadata(geodata_cache.join(name))
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0)
    };
    // Region names are optional: without them provinces keep invented names.
    if [GAZETTEER, ADMIN1, ADMIN2].into_iter().all(present)
        || (worker.is_none() && present(GAZETTEER))
    {
        return Ok(());
    }
    let Some(worker) = worker else {
        return Err(format!(
            "{} is missing and no map worker can fetch it; run `make geodata-cities`",
            path.display()
        ));
    };
    tokio::task::spawn_blocking(move || {
        crate::map_worker::acquire_city_gazetteer(&worker, &geodata_cache)
    })
    .await
    .map_err(|_| "the gazetteer download task failed".to_owned())?
    .map(|path| tracing::info!(path = %path.display(), "cached GeoNames city gazetteer"))
    .map_err(|error| format!("could not fetch the GeoNames city gazetteer: {error}"))
}

/// Stable place names for seats without geographic data, including synthetic
/// maps. Sixteen first elements and 64 endings cover the full match capacity.
fn fallback_name(player: PlayerId) -> String {
    const FIRST: [&str; 16] = [
        "Alder", "Ash", "Birch", "Briar", "Cedar", "Elder", "Elm", "Fern", "Hawthorn", "Hazel",
        "Holly", "Ivy", "Linden", "Oak", "Rowan", "Willow",
    ];
    const LAST: [&str; 64] = [
        "ford", "haven", "bridge", "moor", "wick", "gate", "field", "brook", "ridge", "crest",
        "mere", "wood", "wall", "march", "holt", "dale", "glen", "bank", "hill", "ton", "bury",
        "worth", "well", "ley", "combe", "stead", "burn", "side", "port", "ham", "stow", "thorpe",
        "cliff", "vale", "holm", "shore", "ness", "reach", "watch", "fall", "cairn", "heath",
        "down", "wold", "rock", "court", "end", "by", "sedge", "fen", "point", "rest", "keep",
        "hall", "bend", "mead", "mill", "walk", "grove", "dean", "marsh", "head", "spring",
        "water",
    ];
    let id = usize::from(player.0);
    format!(
        "{}{}",
        FIRST[id % FIRST.len()],
        LAST[(id / FIRST.len()) % LAST.len()]
    )
}

/// Reserve each seat's fallback so a real city can never displace another
/// player's only name. Use player order to disambiguate shared nearest cities.
pub(crate) fn unique_names(
    players: impl Iterator<Item = PlayerId>,
    mut geographic: BTreeMap<PlayerId, String>,
) -> BTreeMap<PlayerId, String> {
    let fallbacks: BTreeMap<_, _> = players
        .map(|player| (player, fallback_name(player)))
        .collect();
    let reserved: BTreeSet<_> = fallbacks.values().map(String::as_str).collect();
    let mut assigned = BTreeSet::new();
    fallbacks
        .iter()
        .map(|(&player, fallback)| {
            let eligible = |name: &str| {
                aoe_protocol::valid_diplomacy_name(name)
                    && !assigned.contains(name)
                    && (!reserved.contains(name) || name == fallback)
            };
            let name = match geographic.remove(&player) {
                Some(city) if eligible(&city) => city,
                Some(city) => {
                    let district = format!("{city} · {fallback}");
                    if eligible(&district) {
                        district
                    } else {
                        fallback.clone()
                    }
                }
                None => fallback.clone(),
            };
            assigned.insert(name.clone());
            (player, name)
        })
        .collect()
}
