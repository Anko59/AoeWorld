//! GeoNames place names for geographic starts. The gazetteer stays local;
//! the selected label travels with the seat through the match and its save.
use aoe_core::PlayerId;
use aoe_map::{MapEstimate, MapRequest};
use aoe_simulation::{BuildingKind, GameWorld};
use std::{
    collections::{BTreeMap, BTreeSet},
    f64::consts::{PI, TAU},
    io::BufRead,
    path::Path,
    sync::OnceLock,
};

#[cfg(test)]
mod tests;

const EARTH_METERS: f64 = 6_371_008.8;

struct City {
    id: u32,
    name: String,
    direction: [f64; 3],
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
        if let (Some(id), Some(lat), Some(lon), Some("P"), Some(code)) = (id, lat, lon, class, code)
            && (-90.0..=90.0).contains(&lat)
            && (-180.0..=180.0).contains(&lon)
            && !matches!(code, "PPLH" | "PPLQ" | "PPLW")
            && aoe_protocol::valid_diplomacy_name(name)
        {
            cities.push(City {
                id,
                name: name.to_owned(),
                direction: direction(lat.to_radians(), lon.to_radians()),
            });
        }
    }
    Ok(cities)
}

fn load(path: &Path) -> Result<Vec<City>, crate::map_store::MapStoreError> {
    let bytes = crate::map_store::read_bounded_file(path, 64 * 1024 * 1024, "city gazetteer")?;
    Ok(read(bytes.as_slice())?)
}

struct MapCoordinates {
    request: MapRequest,
    side_meters: f64,
    side_tiles: f64,
}

impl MapCoordinates {
    /// Convert a starting tile to a unit direction for great-circle ranking.
    fn location(&self, x: f64, y: f64) -> [f64; 3] {
        let east_fraction = x / self.side_tiles - 0.5;
        let north_fraction = 0.5 - y / self.side_tiles;
        // The global equirectangular square spans 360° east and 180° north.
        if self.request.is_whole_world() {
            return direction(north_fraction * PI, east_fraction * TAU);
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

fn nearest(atlas: &[City], at: [f64; 3]) -> Option<&str> {
    let score = |city: &City| {
        at[0] * city.direction[0] + at[1] * city.direction[1] + at[2] * city.direction[2]
    };
    atlas
        .iter()
        .map(|city| (score(city), city))
        .max_by(|(a, left), (b, right)| a.total_cmp(b).then_with(|| right.id.cmp(&left.id)))
        .map(|(_, city)| city.name.as_str())
}

pub(in crate::gameplay_match) fn names(
    world: &GameWorld,
    request: MapRequest,
    estimate: MapEstimate,
    seats: usize,
) -> BTreeMap<PlayerId, String> {
    static ATLAS: OnceLock<Vec<City>> = OnceLock::new();
    let atlas = ATLAS.get_or_init(
        || match load(Path::new("local-assets/geodata/cities.txt")) {
            Ok(cities) => cities,
            Err(error) => {
                tracing::warn!(%error, "city gazetteer unavailable; using fallback realm names");
                Vec::new()
            }
        },
    );
    if atlas.is_empty() {
        return BTreeMap::new();
    }
    let map = MapCoordinates {
        request,
        side_meters: estimate.effective_side_meters as f64,
        side_tiles: estimate.tiles_per_side as f64,
    };
    let mut names = BTreeMap::new();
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
        if let Some(name) = nearest(atlas, map.location(x, y)) {
            names
                .entry(building.player)
                .or_insert_with(|| name.to_owned());
        }
    }
    names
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
