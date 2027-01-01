//! Snow and bare rock from an estimated warmest-month temperature. Packages
//! carry no temperature or precipitation field, so the estimate is a lapse
//! rate proxy from latitude and elevation, kept in one function that a real
//! climate field can replace. Both lines are perturbed by continuous
//! world-anchored noise, so their edges are irregular and never follow a
//! chunk, a source sample or a vegetation cell. The land around a tile decides
//! with its height: high plateaux are dry and stay open, crests keep their
//! snow, and steep faces shed it.
use super::{relief_key, smooth};
use crate::{Biome, EnvironmentPageError, MapChunkGenerator, MapRequest};
use aoe_core::TileCoord;

/// Latitude assumed for a map without a geographic request.
const DEFAULT_LATITUDE_E7: i32 = 460_000_000;
/// Summer snow and ice persist where the warmest month is at most 4 °C.
const SNOW_MILLICELSIUS: i64 = 4_000;
/// Bare rock replaces turf where the warmest month is at most 7.5 °C.
const ROCK_MILLICELSIUS: i64 = 7_500;
/// Lapse rate: 6.5 °C per kilometre, in millidegrees per metre.
const LAPSE_PER_METER_TIMES_TEN: i64 = 65;
/// Tundra vegetation is a second cold signal: its snow line is 150 m lower.
const TUNDRA_LOWERING_CENTIMETERS: i64 = 15_000;
const HIGHEST_SNOW_LINE: i64 = 520_000;
/// Tiles from a tile to the corners that tell the shape of the land around it.
const SURROUNDINGS_TILES: i32 = 8;
/// Tiles over which the slope of a face is measured, each way.
const FACE_TILES: i32 = 2;
/// Height differences on the world map (1:1000) in centimetres: between the
/// surroundings of a mountain, and across a face too steep to hold snow.
const MOUNTAIN_SPREAD: i64 = 80_000;
const STEEP_FACE: i64 = 45_000;
/// Level ground raises its snow line by the height of that line over the one at
/// 46°, up to `DRIEST_LIFT`: the plateaux of Tibet and the Andes are cold but dry.
const DRY_FROM: i64 = 277_000;
const DRIEST_LIFT: i64 = 150_000;
/// On the ridges of the world map a tile counts higher by this share of its
/// height over the drawn land around it, and lower in a valley: the snow
/// follows the crests, not the source heights below them.
const RIDGE_PER_CENT: i64 = 35;
const MOST_RIDGE: i64 = 150_000;
/// A drawn tile that falls this far from corner to corner, in centimetres, is
/// a face: the steepest tenth of a high range.
const RIDGE_FACE: i64 = 100_000;
/// Recipe 6 keeps snow to the high crests: its line lies this much higher.
const SCULPTED_SNOW_LIFT: i64 = 120_000;
/// The treeline of recipe 6 above the line where bare rock begins.
const TREELINE_OVER_ROCK: i64 = 110_000;
const MILLIMETERS_PER_DEGREE: i64 = 111_195_000;

/// Estimated mean temperature of the warmest month in millidegrees Celsius:
/// 22 °C at sea level at 46°, 0.65 °C colder per degree toward the pole and
/// 6.5 °C colder per kilometre of height. The only climate input of the map.
pub(crate) fn warmest_month_millicelsius(latitude_e7: i32, height_centimeters: i32) -> i64 {
    let poleward_e7 = i64::from(latitude_e7).abs() - i64::from(DEFAULT_LATITUDE_E7);
    22_000
        - poleward_e7 * 65 / 1_000_000
        - i64::from(height_centimeters) * LAPSE_PER_METER_TIMES_TEN / 1_000
}

/// Height in centimetres at which the estimate falls to `millicelsius`.
fn isotherm_centimeters(latitude_e7: i32, millicelsius: i64) -> i64 {
    (warmest_month_millicelsius(latitude_e7, 0) - millicelsius) * 1_000 / LAPSE_PER_METER_TIMES_TEN
}

/// How the rows of a map lie on the Earth.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::terrain) enum Latitudes {
    /// Centre latitude, optional longitude (1e-7 degrees), and ground scale.
    Region(i32, Option<i32>, u64),
    /// The equal-area world map, where a degree is ever fewer rows poleward.
    World,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Cover {
    Snow,
    Rock,
}

impl MapChunkGenerator {
    /// Binds the geographic latitude of the map centre and the ground size of
    /// one tile; north is toward smaller `y`.
    pub fn with_latitude(mut self, center_e7: i32, millimeters_per_tile: u64) -> Self {
        self.latitude = Some(Latitudes::Region(center_e7, None, millimeters_per_tile));
        self.derived = Default::default();
        self
    }

    /// Bind both coordinates for regional packages with a geographic projection.
    pub fn with_region(mut self, latitude: i32, longitude: i32, millimeters_per_tile: u64) -> Self {
        self.latitude = Some(Latitudes::Region(
            latitude,
            Some(longitude),
            millimeters_per_tile,
        ));
        self.derived = Default::default();
        self
    }

    /// Geographic tile centre (latitude, longitude in 1e-7 degrees). Regional
    /// maps invert the azimuthal equidistant grid, world maps the equal-area grid.
    pub fn coordinates_e7(&self, tile: TileCoord) -> Option<(i32, i32)> {
        if let Some(cut) = &self.cut {
            return cut.source.coordinates_e7(cut.global(tile)?);
        }
        let width = f64::from(self.width_tiles.max(1));
        let x = f64::from(tile.x) + 0.5 - width / 2.0;
        let y = width / 2.0 - f64::from(tile.y) - 0.5;
        let (origin, meridian, scale) = match self.latitude? {
            Latitudes::World => {
                return Some((
                    self.latitude_e7(tile),
                    (x * 3_600_000_000.0 / width).round() as i32,
                ));
            }
            Latitudes::Region(lat, lon, scale) => (lat, lon?, scale),
        };
        let lat = (f64::from(origin) / 1e7).to_radians();
        let lon = (f64::from(meridian) / 1e7).to_radians();
        let distance = x.hypot(y) * scale as f64 / 6_371_008_800.0;
        let bearing = x.atan2(y);
        let (s, c) = distance.sin_cos();
        let north = (lat.sin() * c + lat.cos() * s * bearing.cos())
            .clamp(-1.0, 1.0)
            .asin();
        let east = lon + (bearing.sin() * s * lat.cos()).atan2(c - lat.sin() * north.sin());
        let degrees = (east.to_degrees() + 180.0).rem_euclid(360.0) - 180.0;
        Some((
            (north.to_degrees() * 1e7).round() as i32,
            (degrees * 1e7).round() as i32,
        ))
    }

    /// The tiles are the rows of the whole-world map (`MapRequest::world_latitude`).
    pub fn with_world_latitudes(mut self) -> Self {
        self.latitude = Some(Latitudes::World);
        self.derived = Default::default();
        self
    }

    pub fn latitude_e7(&self, tile: TileCoord) -> i32 {
        let (center, millimeters_per_tile) = match self.latitude {
            None => return DEFAULT_LATITUDE_E7,
            Some(Latitudes::Region(center, _, millimeters_per_tile)) => {
                (center, millimeters_per_tile)
            }
            Some(Latitudes::World) => {
                let row = (f64::from(tile.y) + 0.5) / f64::from(self.width_tiles.max(1));
                let degrees = MapRequest::world_latitude(row).to_degrees();
                return (degrees * 1_000.0).round() as i32 * 10_000;
            }
        };
        let south = i64::from(tile.y) - i64::from(self.width_tiles.max(1) - 1) / 2;
        let millimeters = south.saturating_mul(i64::try_from(millimeters_per_tile).unwrap_or(0));
        let offset = (i128::from(millimeters) * 10_000_000 / i128::from(MILLIMETERS_PER_DEGREE))
            .clamp(-1_800_000_000, 1_800_000_000) as i64;
        (i64::from(center) - offset).clamp(-900_000_000, 900_000_000) as i32
    }

    /// Height of the snow line in centimetres at a tile's latitude: about
    /// 2,770 m at 46°, 100 m lower per degree toward the pole, never above
    /// 5,200 m, and below sea level from about 74°.
    pub fn snow_line_centimeters(&self, tile: TileCoord) -> i32 {
        isotherm_centimeters(self.latitude_e7(tile), SNOW_MILLICELSIUS)
            .clamp(-HIGHEST_SNOW_LINE, HIGHEST_SNOW_LINE) as i32
    }

    /// A height difference of the world map at this map's scale. Real relief
    /// grows with the square root of the distance, not in proportion to it.
    pub(super) fn at_scale(&self, world_centimeters: i64) -> i64 {
        let Some(scale) = self.provider_compression.or_else(|| {
            self.elevation
                .as_ref()
                .map(|elevation| elevation.compression)
        }) else {
            return world_centimeters;
        };
        let square = i128::from(world_centimeters).pow(2) * i128::from(scale.numerator)
            / (1_000 * i128::from(scale.denominator.max(1)));
        i64::try_from(square.max(1).isqrt()).unwrap_or(world_centimeters)
    }

    /// Share of full forest, 0 to 1000, that ground of this drawn height
    /// carries in recipe 6: all of it in valleys and on lower slopes,
    /// thinning to none at the treeline.
    pub(crate) fn treeline_support(&self, tile: TileCoord, height_centimeters: i64) -> u16 {
        let snow = i64::from(self.snow_line_centimeters(tile)) + SCULPTED_SNOW_LIFT;
        let treeline = snow
            - (ROCK_MILLICELSIUS - SNOW_MILLICELSIUS) * 1_000 / LAPSE_PER_METER_TIMES_TEN
            + TREELINE_OVER_ROCK;
        (((treeline - height_centimeters) * 1_000 / 120_000).clamp(0, 1_000)) as u16
    }

    /// Snow above the noisy snow line, bare rock in the band below it and on
    /// steep faces. Level high ground is dry and has a higher line.
    pub(crate) fn ground_cover(
        &self,
        tile: TileCoord,
        height_centimeters: i32,
        biome: Biome,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Cover>, EnvironmentPageError> {
        let lowering = if biome == Biome::Tundra {
            TUNDRA_LOWERING_CENTIMETERS
        } else {
            0
        };
        let lift = if self.sculpted { SCULPTED_SNOW_LIFT } else { 0 };
        let snow = i64::from(self.snow_line_centimeters(tile)) + lift - lowering;
        let rock =
            snow - (ROCK_MILLICELSIUS - SNOW_MILLICELSIUS) * 1_000 / LAPSE_PER_METER_TIMES_TEN;
        let height = i64::from(height_centimeters);
        // The noise moves a line by at most 384 m, a ridge by `MOST_RIDGE`;
        // skip both far below the lines.
        let ridges = self.has_ridges();
        // Walls of rock stand in the mountains at any height.
        let walls = self.sculpted && ridges && height > 0;
        if !walls && height < rock - 40_000 - if ridges { MOST_RIDGE } else { 0 } {
            return Ok(None);
        }
        let mut land = self.land_around(tile, height, cancelled)?;
        let height = if ridges {
            height + self.ridge_around(tile, &mut land, cancelled)?
        } else {
            height
        };
        if walls && height + wander(self, tile, 0x726f_636b) <= rock {
            return Ok((land.face > STEEP_FACE).then_some(Cover::Rock));
        }
        let level = MOUNTAIN_SPREAD - land.spread.min(MOUNTAIN_SPREAD);
        let lift = (snow - DRY_FROM).clamp(0, DRIEST_LIFT) * level / MOUNTAIN_SPREAD;
        if height + wander(self, tile, 0x736e_6f77) > snow + lift {
            let bare = land.face > STEEP_FACE && !land.crest;
            return Ok(Some(if bare { Cover::Rock } else { Cover::Snow }));
        }
        Ok((height + wander(self, tile, 0x726f_636b) > rock + lift).then_some(Cover::Rock))
    }

    /// The shape of the land around a tile, its differences on the scale of
    /// the world map. A map without relief is level everywhere.
    fn land_around(
        &self,
        tile: TileCoord,
        height: i64,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Land, EnvironmentPageError> {
        let at = |dx: i32, dy: i32| -> Result<i64, EnvironmentPageError> {
            Ok(self
                .corner_height(
                    tile.x.saturating_add(dx),
                    tile.y.saturating_add(dy),
                    cancelled,
                )?
                .map_or(height, i64::from))
        };
        let (far, near) = (SURROUNDINGS_TILES, FACE_TILES);
        let around = [at(far, 0)?, at(-far, 0)?, at(0, far)?, at(0, -far)?];
        let (mut low, mut high) = (height, height);
        for value in around {
            low = low.min(value);
            high = high.max(value);
        }
        let face = (at(near, 0)? - at(-near, 0)?)
            .abs()
            .max((at(0, near)? - at(0, -near)?).abs());
        let mountain = self.at_scale(MOUNTAIN_SPREAD).max(1);
        Ok(Land {
            spread: (high - low).saturating_mul(MOUNTAIN_SPREAD) / mountain,
            face: face.saturating_mul(MOUNTAIN_SPREAD) / mountain,
            crest: 4 * height > around.iter().sum(),
        })
    }

    /// What the ridges drawn on the world map change on a tile: its steepness,
    /// whether it is a crest, and by how much the snow lies lower on it.
    fn ridge_around(
        &self,
        tile: TileCoord,
        land: &mut Land,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<i64, EnvironmentPageError> {
        let at = |dx: i32, dy: i32| {
            self.shaped_height(
                tile.x.saturating_add(dx),
                tile.y.saturating_add(dy),
                cancelled,
            )
            .map(|height| height.unwrap_or(0))
        };
        let corners = [at(0, 0)?, at(1, 0)?, at(1, 1)?, at(0, 1)?];
        let (low, high) = corners
            .iter()
            .fold((i64::MAX, i64::MIN), |(low, high), &v| {
                (low.min(v), high.max(v))
            });
        let (far, near) = (SURROUNDINGS_TILES, SURROUNDINGS_TILES / 2);
        let mut around = 0;
        for (dx, dy) in [
            (far, 0),
            (-far, 0),
            (0, far),
            (0, -far),
            (near, near),
            (-near, near),
            (near, -near),
            (-near, -near),
        ] {
            around += at(dx, dy)?;
        }
        let rise = corners.iter().sum::<i64>() / 4 - around / 8;
        land.crest = rise > 0;
        land.face = if high - low >= RIDGE_FACE {
            STEEP_FACE + 1
        } else if self.sculpted {
            // Regional slopes can be steep well below the world-scale ridge threshold.
            land.face
        } else {
            0
        };
        Ok((rise * RIDGE_PER_CENT / 100).clamp(-MOST_RIDGE, MOST_RIDGE))
    }
}

struct Land {
    /// Between the highest and the lowest ground around.
    spread: i64,
    /// Across the face the tile lies on.
    face: i64,
    /// Higher than the land around it on average.
    crest: bool,
}

/// Three octaves (40, 13 and 5 tiles), centred on zero, in centimetres.
fn wander(generator: &MapChunkGenerator, tile: TileCoord, domain: u64) -> i64 {
    let (x, y) = (i64::from(tile.x), i64::from(tile.y));
    let octave = |index: u64, period: i64| {
        smooth(relief_key(generator, domain ^ (index << 40)), x, y, period) - 128
    };
    (octave(1, 40) * 3 + octave(2, 13) * 2 + octave(3, 5)) * 50
}
