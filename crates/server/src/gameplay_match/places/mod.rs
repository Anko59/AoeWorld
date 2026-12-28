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

/// The source projection survives a cut. Only displayed labels use the cache.
pub(super) struct Places<'a> {
    pub map: MapCoordinates,
    pub origin: aoe_core::TileCoord,
    cache: &'a Path,
    shuffle: u64,
}

impl<'a> Places<'a> {
    pub(super) fn new(
        package: &aoe_map::MapPackage,
        cut: Option<aoe_core::TileRect>,
        seed: u64,
        cache: &'a Path,
    ) -> Self {
        let origin = cut.map_or(aoe_core::TileCoord::new(0, 0), |rect| rect.min);
        let mut hash = blake3::Hasher::new();
        hash.update(&package.content_hash);
        hash.update(&seed.to_le_bytes());
        hash.update(&origin.x.to_le_bytes());
        hash.update(&origin.y.to_le_bytes());
        Self {
            map: MapCoordinates::new(package.request, package.estimate),
            origin,
            cache,
            shuffle: u64::from_le_bytes(hash.finalize().as_bytes()[..8].try_into().unwrap()),
        }
    }

    pub(super) fn names(
        &self,
        world: &GameWorld,
        setups: &[crate::gameplay::SlotSetup],
    ) -> BTreeMap<PlayerId, String> {
        let mut starts = town_centres(world, &self.map, self.origin);
        // A stage may have lost its Town Center. Use its first surviving unit.
        for setup in setups {
            if let Some(unit) = world.unit(setup.primary_unit_id) {
                let tile = unit.position.tile_floor();
                starts.entry(setup.player).or_insert_with(|| {
                    self.map.location(
                        f64::from(tile.x + self.origin.x),
                        f64::from(tile.y + self.origin.y),
                    )
                });
            }
        }
        let seats = setups.iter().map(|s| (s.player, s.human)).collect();
        self.assign(starts, seats)
    }

    pub(super) fn assign(
        &self,
        starts: BTreeMap<PlayerId, [f64; 3]>,
        seats: BTreeMap<PlayerId, bool>,
    ) -> BTreeMap<PlayerId, String> {
        let atlas = load(&self.cache.join(GAZETTEER)).unwrap_or_default();
        let mut order: Vec<_> = (0..1024).map(PlayerId).collect();
        let mut rng = super::seats::Rng::new(self.shuffle);
        for i in (1..order.len()).rev() {
            order.swap(i, rng.below(i + 1));
        }
        let fallback = |id: PlayerId| fallback_name(order[usize::from(id.0) % order.len()]);
        assign_cities(&atlas, starts, seats, fallback)
    }
}

fn assign_cities(
    atlas: &[City],
    starts: BTreeMap<PlayerId, [f64; 3]>,
    seats: BTreeMap<PlayerId, bool>,
    fallback: impl Fn(PlayerId) -> String,
) -> BTreeMap<PlayerId, String> {
    let mut names: BTreeMap<_, _> = seats.keys().map(|&id| (id, fallback(id))).collect();
    let reserved: BTreeSet<_> = names.values().cloned().collect();
    let mut order: Vec<_> = seats.into_iter().collect();
    order.sort_by_key(|&(id, human)| (human, id));
    let mut taken = BTreeSet::new();
    for (player, _) in order {
        if let Some(&at) = starts.get(&player)
            && let Some(name) = preferred_city(atlas, at, |name| {
                !taken.contains(name) && (!reserved.contains(name) || name == names[&player])
            })
        {
            taken.insert(name.to_owned());
            names.insert(player, name.to_owned());
        }
    }
    names
}

/// Each seat's first Town Center as a unit direction on the Earth sphere.
pub(super) fn town_centres(
    world: &GameWorld,
    map: &MapCoordinates,
    origin: aoe_core::TileCoord,
) -> BTreeMap<PlayerId, [f64; 3]> {
    let mut starts = BTreeMap::new();
    for building in world
        .buildings()
        .filter(|b| b.kind == BuildingKind::TownCenter && b.is_complete())
    {
        starts
            .entry(building.player)
            .or_insert_with(|| centre(map, origin, building.footprint));
    }
    starts
}

fn centre(map: &MapCoordinates, origin: aoe_core::TileCoord, rect: aoe_core::TileRect) -> [f64; 3] {
    let x = f64::from(rect.min.x + rect.max.x) / 2.0;
    let y = f64::from(rect.min.y + rect.max.y) / 2.0;
    map.location(x + f64::from(origin.x), y + f64::from(origin.y))
}

/// A film can acquire labels after the fact. A later save may already have
/// lost a capital, so always use the recording's opening positions.
pub(super) fn recorded(
    package: &aoe_map::MapPackage,
    cut: Option<aoe_core::TileRect>,
    snapshot: &aoe_simulation::WorldSnapshot,
    seats: &mut [super::saves::SaveSeat],
    cache: &Path,
) {
    let Ok(atlas) = load(&cache.join(GAZETTEER)) else {
        return;
    };
    let place = Places::new(package, cut, 0, cache);
    let mut starts = BTreeMap::new();
    for b in &snapshot.buildings {
        if b.kind == BuildingKind::TownCenter
            && b.state == aoe_simulation::ConstructionState::Complete
        {
            starts
                .entry(b.player)
                .or_insert_with(|| centre(&place.map, place.origin, b.footprint));
        }
    }
    let players = seats
        .iter()
        .enumerate()
        .map(|(i, s)| (PlayerId(i as u16), s.human))
        .collect();
    let names = assign_cities(&atlas, starts, players, |id| {
        seats[usize::from(id.0)]
            .name
            .clone()
            .unwrap_or_else(|| fallback_name(id))
    });
    for (player, name) in names {
        seats[usize::from(player.0)].name = Some(name);
    }
}

pub(super) fn invented<'a>(names: impl Iterator<Item = Option<&'a str>>) -> bool {
    let pool: BTreeSet<_> = (0..1024).map(|id| fallback_name(PlayerId(id))).collect();
    names.flatten().all(|name| pool.contains(name))
}

/// Fetch the gazetteer through the map worker when the cache lacks it, so
/// seats are named after real cities. The error says why they will not be.
pub(super) async fn ensure_gazetteer(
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
    // A complete set (including a shuffled fallback or a save) needs no repairs.
    if geographic.len() == fallbacks.len()
        && fallbacks.keys().all(|id| {
            geographic
                .get(id)
                .is_some_and(|s| aoe_protocol::valid_diplomacy_name(s))
        })
        && geographic.values().collect::<BTreeSet<_>>().len() == geographic.len()
    {
        return geographic;
    }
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
