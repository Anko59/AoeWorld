use super::*;
use crate::SourceCache;
use std::time::Duration;

const HYDROLAKES_URL: &str =
    "https://data.hydrosheds.org/file/HydroLAKES/HydroLAKES_polys_v10.gdb.zip";
const HYDROLAKES_BYTES: u64 = 762_519_774;
pub const MAX_HYDROLOGY_DOWNLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024;

pub fn worldcover_sources_for_bounds(
    min_latitude: f64,
    max_latitude: f64,
    min_longitude: f64,
    max_longitude: f64,
) -> Result<Vec<KnownSource>, SourceCatalogError> {
    worldcover_sources_for_bounds_impl(
        min_latitude,
        max_latitude,
        min_longitude,
        max_longitude,
        |_| Ok(None),
    )
}

pub(crate) fn worldcover_sources_for_bounds_cached(
    min_latitude: f64,
    max_latitude: f64,
    min_longitude: f64,
    max_longitude: f64,
    cache: &SourceCache,
) -> Result<Vec<KnownSource>, SourceCatalogError> {
    worldcover_sources_for_bounds_impl(
        min_latitude,
        max_latitude,
        min_longitude,
        max_longitude,
        |id| {
            let Some(lock) = cache
                .known_lock(id)
                .map_err(|error| SourceCatalogError::Cache(error.to_string()))?
            else {
                return Ok(None);
            };
            let Some(name) = id.strip_prefix("worldcover-2021-v200:") else {
                return Ok(None);
            };
            let expected_url = format!("{WORLD_COVER_BASE_URL}/{name}");
            if lock.provider != Provider::EsaWorldCover
                || lock.release != "ESA WorldCover 2021 v200"
                || lock.url != expected_url
                || lock.native_resolution != "10 meters"
                || lock.crs != "EPSG:4326"
                || lock.vertical_datum != "not applicable"
                || lock.license_reference != "CC BY 4.0; ESA WorldCover attribution required"
            {
                return Err(SourceCatalogError::Cache(
                    "cached WorldCover metadata differs from the fixed release".to_owned(),
                ));
            }
            Ok(Some(lock.bytes))
        },
    )
}

fn worldcover_sources_for_bounds_impl(
    min_latitude: f64,
    max_latitude: f64,
    min_longitude: f64,
    max_longitude: f64,
    mut cached_bytes: impl FnMut(&str) -> Result<Option<u64>, SourceCatalogError>,
) -> Result<Vec<KnownSource>, SourceCatalogError> {
    let tile_ids = worldcover_tile_ids(min_latitude, max_latitude, min_longitude, max_longitude)?;
    if tile_ids.len() > MAX_WORLDCOVER_TILES {
        return Err(SourceCatalogError::TooManyWorldCoverTiles);
    }
    let mut sources = Vec::new();
    for (latitude, longitude) in tile_ids {
        let name = format!(
            "ESA_WorldCover_10m_2021_v200_{}{}_Map.tif",
            latitude_tag(latitude),
            longitude_tag(longitude)
        );
        let url = format!("{WORLD_COVER_BASE_URL}/{name}");
        let id = format!("worldcover-2021-v200:{name}");
        let bytes = match cached_bytes(&id)? {
            Some(bytes) => bytes,
            None => head_bytes(&url)?,
        };
        sources.push(KnownSource {
            id,
            provider: Provider::EsaWorldCover,
            release: "ESA WorldCover 2021 v200".to_owned(),
            url,
            bytes,
            expected_checksum: ExpectedChecksum::Sha256OnFirstAcquisition,
            native_resolution: "10 meters".to_owned(),
            crs: "EPSG:4326".to_owned(),
            vertical_datum: "not applicable".to_owned(),
            license_reference: "CC BY 4.0; ESA WorldCover attribution required".to_owned(),
        });
    }
    Ok(sources)
}

/// Pure tile selection used by tests and by callers that have already
/// resolved source metadata. Bounds are closed to avoid losing an exact tile
/// boundary sample.
pub fn worldcover_tile_ids(
    min_latitude: f64,
    max_latitude: f64,
    min_longitude: f64,
    max_longitude: f64,
) -> Result<Vec<(i32, i32)>, SourceCatalogError> {
    if ![min_latitude, max_latitude, min_longitude, max_longitude]
        .iter()
        .all(|value| value.is_finite())
        || min_latitude < -90.0
        || max_latitude > 82.75
        || min_latitude >= max_latitude
        || min_longitude < -180.0
        || max_longitude > 180.0
        || min_longitude >= max_longitude
    {
        return Err(SourceCatalogError::InvalidBounds);
    }
    let min_latitude = (min_latitude / 3.0).floor() as i32 * 3;
    let max_latitude = (max_latitude / 3.0).floor() as i32 * 3;
    let min_longitude = (min_longitude / 3.0).floor() as i32 * 3;
    let max_longitude = (max_longitude / 3.0).floor() as i32 * 3;
    let latitude_count = (max_latitude.min(81) - min_latitude).div_euclid(3) + 1;
    let longitude_count = (max_longitude.min(177) - min_longitude).div_euclid(3) + 1;
    if latitude_count <= 0
        || longitude_count <= 0
        || i64::from(latitude_count) * i64::from(longitude_count) > MAX_WORLDCOVER_TILES as i64
    {
        return Err(SourceCatalogError::TooManyWorldCoverTiles);
    }
    let mut tiles = Vec::new();
    for latitude in (min_latitude..=max_latitude.min(81)).step_by(3) {
        for longitude in (min_longitude..=max_longitude.min(177)).step_by(3) {
            tiles.push((latitude, longitude));
        }
    }
    if tiles.is_empty() {
        return Err(SourceCatalogError::InvalidBounds);
    }
    Ok(tiles)
}

/// One fixed HydroRIVERS v1.0 regional shapefile package. HydroSHEDS
/// publishes rivers per continental region; each wired region is pinned by
/// SHA-256 and by the extent its shapefile header records.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HydroRiversRegion {
    /// Provider region code used in the package and member names.
    pub code: &'static str,
    pub release: &'static str,
    pub bytes: u64,
    pub sha256: [u8; 32],
    pub native_resolution: &'static str,
    /// Header extent of the pinned shapefile: min/max longitude, min/max latitude.
    pub extent: RiverExtent,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RiverExtent {
    pub min_longitude: f64,
    pub max_longitude: f64,
    pub min_latitude: f64,
    pub max_latitude: f64,
}

impl HydroRiversRegion {
    pub fn id(&self) -> String {
        format!("hydrorivers-v1.0-{}-shp", self.code)
    }

    pub fn url(&self) -> String {
        format!(
            "https://data.hydrosheds.org/file/HydroRIVERS/HydroRIVERS_v10_{}_shp.zip",
            self.code
        )
    }

    /// The shapefile inside the archive.
    pub fn member(&self) -> String {
        format!("HydroRIVERS_v10_{0}_shp/HydroRIVERS_v10_{0}.shp", self.code)
    }

    pub fn known_source(&self) -> KnownSource {
        KnownSource {
            id: self.id(),
            provider: Provider::HydroSheds,
            release: self.release.to_owned(),
            url: self.url(),
            bytes: self.bytes,
            expected_checksum: ExpectedChecksum::Sha256(self.sha256),
            native_resolution: self.native_resolution.to_owned(),
            crs: "EPSG:4326".to_owned(),
            vertical_datum: "not applicable".to_owned(),
            license_reference: "HydroSHEDS license for scientific, educational, and commercial use"
                .to_owned(),
        }
    }
}

/// All HydroRIVERS v1.0 regions in stable catalog order. The extents come
/// from the shapefile headers of the pinned archives.
pub static HYDRORIVERS_REGIONS: [HydroRiversRegion; 9] = [
    HydroRiversRegion {
        code: "eu",
        release: "HydroRIVERS v1.0 Europe and Middle East",
        bytes: 67_648_957,
        sha256: [
            0x50, 0x0d, 0xa7, 0xd3, 0x6c, 0xee, 0xe0, 0xaa, 0x4c, 0x82, 0xdd, 0x62, 0x5f, 0x5c,
            0x53, 0xd8, 0x0b, 0xa2, 0xf7, 0xac, 0x14, 0xad, 0x02, 0x2c, 0xd3, 0xa6, 0x60, 0x1b,
            0xf5, 0x50, 0x68, 0xe5,
        ],
        native_resolution: "15 arc-seconds; regional Europe/Middle East",
        extent: RiverExtent {
            min_longitude: -24.472916666666663,
            max_longitude: 69.5166666666652,
            min_latitude: 12.602083333333333,
            max_latitude: 81.78958333333222,
        },
    },
    HydroRiversRegion {
        code: "as",
        release: "HydroRIVERS v1.0 Asia",
        bytes: 90_510_995,
        sha256: [
            0x29, 0x78, 0x0b, 0x0a, 0x75, 0xf9, 0x00, 0x24, 0xf2, 0x2e, 0x7e, 0x20, 0x29, 0xe5,
            0xe3, 0x04, 0x5f, 0x73, 0x25, 0xcd, 0xa0, 0x52, 0x8d, 0xb6, 0x5c, 0x5c, 0xc4, 0xc8,
            0x64, 0xb9, 0x85, 0x25,
        ],
        native_resolution: "15 arc-seconds; regional Asia",
        extent: RiverExtent {
            min_longitude: 57.63958333333335,
            max_longitude: 150.46874999999847,
            min_latitude: 1.2729166666666387,
            max_latitude: 55.89999999999909,
        },
    },
    HydroRiversRegion {
        code: "af",
        release: "HydroRIVERS v1.0 Africa",
        bytes: 107_873_468,
        sha256: [
            0x63, 0xcc, 0x61, 0x51, 0x34, 0xd8, 0x81, 0x2b, 0x73, 0xf2, 0x7e, 0xe9, 0xdf, 0xd9,
            0xd7, 0x90, 0xc5, 0x20, 0xaf, 0x96, 0xbc, 0x60, 0x9d, 0xfc, 0x97, 0xbc, 0xd4, 0x78,
            0x11, 0xfe, 0xc1, 0x25,
        ],
        native_resolution: "15 arc-seconds; regional Africa",
        extent: RiverExtent {
            min_longitude: -17.99374999999995,
            max_longitude: 54.416666666665535,
            min_latitude: -34.79374999999997,
            max_latitude: 37.33124999999892,
        },
    },
    HydroRiversRegion {
        code: "ar",
        release: "HydroRIVERS v1.0 Arctic",
        bytes: 22_048_523,
        sha256: [
            0xfd, 0x67, 0x9e, 0xd1, 0x59, 0x59, 0x44, 0x06, 0x39, 0x4b, 0x74, 0x38, 0x23, 0x17,
            0x62, 0x51, 0x6c, 0xc3, 0xf9, 0x28, 0x68, 0xb0, 0xa3, 0xf2, 0xc5, 0x06, 0xd0, 0x9e,
            0x50, 0x48, 0x9e, 0x16,
        ],
        native_resolution: "15 arc-seconds; regional Arctic",
        extent: RiverExtent {
            min_longitude: -179.99791666666667,
            max_longitude: -61.118750000001896,
            min_latitude: 51.22708333333332,
            max_latitude: 83.2062499999995,
        },
    },
    HydroRiversRegion {
        code: "au",
        release: "HydroRIVERS v1.0 Australasia",
        bytes: 48_770_754,
        sha256: [
            0x53, 0x8c, 0x87, 0x86, 0x86, 0x36, 0xc6, 0x3c, 0xb3, 0x93, 0x3b, 0x12, 0x1a, 0xb4,
            0xda, 0x07, 0x57, 0x7c, 0x67, 0xba, 0x73, 0xed, 0x3b, 0x06, 0xf3, 0x9e, 0x77, 0x70,
            0xda, 0x95, 0x42, 0xf4,
        ],
        native_resolution: "15 arc-seconds; regional Australasia",
        extent: RiverExtent {
            min_longitude: 95.10416666666677,
            max_longitude: 179.99791666666547,
            min_latitude: -54.73958333333332,
            max_latitude: 20.795833333332183,
        },
    },
    HydroRiversRegion {
        code: "gr",
        release: "HydroRIVERS v1.0 Greenland",
        bytes: 9_377_170,
        sha256: [
            0x43, 0x6b, 0xd1, 0x12, 0x71, 0x8f, 0x14, 0xad, 0xa7, 0xd7, 0xcd, 0xa0, 0x18, 0x24,
            0x26, 0xb1, 0x4f, 0x25, 0x61, 0x32, 0x8f, 0x77, 0x2b, 0x5e, 0x73, 0x98, 0xec, 0xac,
            0x1c, 0xb9, 0x6d, 0xbc,
        ],
        native_resolution: "15 arc-seconds; regional Greenland",
        extent: RiverExtent {
            min_longitude: -72.66458333333333,
            max_longitude: -12.302083333334288,
            min_latitude: 59.80208333333335,
            max_latitude: 83.589583333333,
        },
    },
    HydroRiversRegion {
        code: "na",
        release: "HydroRIVERS v1.0 North America",
        bytes: 66_335_898,
        sha256: [
            0x47, 0xc2, 0xe3, 0x00, 0x41, 0xb1, 0xa6, 0xe0, 0x7b, 0xa3, 0xc1, 0xd8, 0x2f, 0x07,
            0xc7, 0x0f, 0x2b, 0xfd, 0xd3, 0x76, 0xa2, 0x63, 0x15, 0x36, 0x99, 0x90, 0x2c, 0xf9,
            0x6e, 0xa0, 0x06, 0xea,
        ],
        native_resolution: "15 arc-seconds; regional North America",
        extent: RiverExtent {
            min_longitude: -137.93541666666664,
            max_longitude: -52.66458333333467,
            min_latitude: 5.51041666666665,
            max_latitude: 62.67291666666578,
        },
    },
    HydroRiversRegion {
        code: "sa",
        release: "HydroRIVERS v1.0 South America",
        bytes: 95_257_204,
        sha256: [
            0x38, 0xbf, 0xdc, 0xdf, 0xcc, 0x06, 0x98, 0xb1, 0xb3, 0x7c, 0x17, 0x00, 0x43, 0x4b,
            0xcd, 0x65, 0xe7, 0x92, 0x24, 0x4d, 0x70, 0x41, 0x53, 0xf0, 0x55, 0x96, 0x9f, 0x35,
            0x6d, 0x5c, 0xc7, 0xd5,
        ],
        native_resolution: "15 arc-seconds; regional South America",
        extent: RiverExtent {
            min_longitude: -91.65625,
            max_longitude: -34.79375000000096,
            min_latitude: -55.877083333333225,
            max_latitude: 14.877083333332171,
        },
    },
    HydroRiversRegion {
        code: "si",
        release: "HydroRIVERS v1.0 Siberia",
        bytes: 47_301_335,
        sha256: [
            0xea, 0x74, 0x32, 0xbe, 0x3b, 0x35, 0x0f, 0x3e, 0x83, 0xf2, 0x27, 0x50, 0xde, 0x33,
            0xfd, 0x76, 0x5a, 0xe6, 0x1b, 0x2e, 0x18, 0x47, 0xc5, 0x25, 0x17, 0x59, 0x39, 0xb0,
            0x6f, 0xf1, 0xcb, 0x15,
        ],
        native_resolution: "15 arc-seconds; regional Siberia",
        extent: RiverExtent {
            min_longitude: 59.01666666666665,
            max_longitude: 179.99791666666476,
            min_latitude: 45.60208333333335,
            max_latitude: 81.18958333333278,
        },
    },
];

/// The pinned global HydroLAKES package.
pub fn hydrolakes_source() -> KnownSource {
    KnownSource {
        id: "hydrolakes-v1.0-global-gdb".to_owned(),
        provider: Provider::HydroSheds,
        release: "HydroLAKES v1.0".to_owned(),
        url: HYDROLAKES_URL.to_owned(),
        bytes: HYDROLAKES_BYTES,
        expected_checksum: ExpectedChecksum::Sha256([
            0x1c, 0x13, 0x03, 0xa4, 0x88, 0x2c, 0x59, 0x7b, 0x76, 0x9f, 0x4a, 0x2b, 0xea, 0xe6,
            0xc7, 0x28, 0x04, 0xc5, 0x2a, 0xd4, 0x18, 0xa0, 0xb4, 0x07, 0x88, 0x17, 0xcf, 0x10,
            0x62, 0x11, 0x66, 0x43,
        ]),
        native_resolution: "global lakes >= 10 ha".to_owned(),
        crs: "EPSG:4326".to_owned(),
        vertical_datum: "not applicable".to_owned(),
        license_reference: "HydroSHEDS license; CC BY 4.0 product attribution".to_owned(),
    }
}

/// Global HydroLAKES plus the pinned river regions selected for the footprint.
pub fn hydrology_vector_sources(rivers: &[&HydroRiversRegion]) -> Vec<KnownSource> {
    std::iter::once(hydrolakes_source())
        .chain(rivers.iter().map(|region| region.known_source()))
        .collect()
}

fn latitude_tag(latitude: i32) -> String {
    if latitude < 0 {
        format!("S{:02}", latitude.unsigned_abs())
    } else {
        format!("N{latitude:02}")
    }
}

fn longitude_tag(longitude: i32) -> String {
    if longitude < 0 {
        format!("W{:03}", longitude.unsigned_abs())
    } else {
        format!("E{longitude:03}")
    }
}

fn head_bytes(url: &str) -> Result<u64, SourceCatalogError> {
    let agent = crate::source_cache::http_agent(Some(Duration::from_secs(15)));
    let response = agent
        .head(url)
        .call()
        .map_err(|error| SourceCatalogError::Request(error.to_string()))?;
    response
        .headers()
        .get("Content-Length")
        .and_then(|value| value.to_str().ok())
        .ok_or(SourceCatalogError::InvalidSourceSize)
        .and_then(|bytes| {
            bytes
                .parse()
                .map_err(|_| SourceCatalogError::InvalidSourceSize)
        })
}
