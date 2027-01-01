//! Summits: where a group of the DE mountain pieces stands. A summit is the
//! highest corner of its surroundings and carries the largest piece; smaller
//! ones follow the ridge to both sides, with open ground between two groups. A
//! plateau, however high, carries none.
use super::{Latitudes, MAX_UPLIFT, relief_key, smooth};
use crate::terrain::{elevation::AxisPosition, provider};
use crate::{Biome, EnvironmentPageError, GroundMaterial, MapChunkGenerator};
use aoe_core::TileCoord;

/// Summits stand on every second corner, which leaves no equal neighbours.
pub(crate) const LATTICE: i32 = 2;
/// Tiles around a summit in which nothing is higher. Two groups, which reach
/// seven tiles each, so stand at least 24 tiles apart: nine stay open between
/// them, for a line of twenty men.
const DOMAIN: i32 = 22;
/// From the summit to the farthest tile that its group blocks.
pub(crate) const GROUP_REACH: i32 = 7;
/// The shoulders of the summit and the foot of the group, in tiles from it.
const SHOULDER: i32 = 4;
const FOOT: i32 = 6;

/// What stands in a group, the largest first.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Peak {
    Summit,
    Shoulder,
    Hill,
    Rocks,
}

impl Peak {
    /// Tiles blocked on each side of its own.
    pub(crate) const fn reach(self) -> i32 {
        match self {
            Self::Summit => 2,
            _ => 1,
        }
    }
}

/// The pieces of a group and their tiles, the summit first.
pub(crate) type Group = [Option<(TileCoord, Peak)>; 5];

const fn apart(a: (i32, i32), b: (i32, i32)) -> i32 {
    let (x, y) = ((a.0 - b.0).abs(), (a.1 - b.1).abs());
    if x > y { x } else { y }
}
/// Least height of a summit over the lowest ground of its domain, in
/// geographic centimetres. A piece stands for a real mountain at every scale;
/// the folded ridges of the world map ask for two and a half of its levels.
const LEAST_RISE: i64 = 40_000;
const LEAST_WORLD_RISE: i64 = 250_000;

/// Ridges of the world map grow from the foothills to their full height here.
pub(in crate::terrain) const FOOTHILLS_CM: i32 = 85_000;
pub(in crate::terrain) const ALPINE_CM: i32 = 220_000;

/// The drawn pieces, in the order of `n_mountain_01` to `n_mountain_11`.
const GREEN: [u8; 3] = [0, 1, 4];
const DESERT: [u8; 2] = [2, 3];
const SNOW_CAPPED: [u8; 3] = [5, 6, 7];
const SNOWY: [u8; 3] = [8, 9, 10];

/// The piece that fits the ground at its foot.
pub(crate) fn mountain_piece(material: GroundMaterial, biome: Biome, roll: u64) -> u8 {
    let pieces: &[u8] = match (material, biome) {
        (GroundMaterial::Snow, _) => &SNOWY,
        (GroundMaterial::Rock, Biome::Desert) => &DESERT,
        (GroundMaterial::Rock, _) => &SNOW_CAPPED,
        (GroundMaterial::Sand | GroundMaterial::CrackedDesert, _) => &DESERT,
        (_, Biome::Desert | Biome::Savanna) => &DESERT,
        _ => &GREEN,
    };
    pieces[(roll % pieces.len() as u64) as usize]
}

/// Fold three rotated noise fields along their midlines. Their zero
/// crossings form long crests, shorter spurs and sharp summits where they
/// meet. Source altitude lifts the entire range by 65 game cm per km.
pub(in crate::terrain) fn ridge(generator: &MapChunkGenerator, v: TileCoord, mean: i32) -> i32 {
    let (x, y) = (i64::from(v.x), i64::from(v.y));
    let fold = |domain, u, v, period| {
        (smooth(relief_key(generator, domain), u, v, period) - 128).abs() as i32
    };
    let spine = fold(0x0072_6964_6765, 2 * x + y, 2 * y - x, 63);
    let spur = fold(0x7370_7572, 3 * x - y, 3 * y + x, 35);
    let detail = fold(0x0073_6372_6565, x + y, y - x, 9);
    (460 + (mean - FOOTHILLS_CM) / 1540 - spine * 6 - spur * 3 - detail * 2)
        .clamp(0, i32::from(MAX_UPLIFT) * 100)
}

/// Share of the ridge height in percent that ground this high carries.
pub(in crate::terrain) fn ridge_strength(height: i32) -> i32 {
    ((height - FOOTHILLS_CM) * 100 / (ALPINE_CM - FOOTHILLS_CM)).clamp(0, 100)
}

impl MapChunkGenerator {
    /// Whether the drawn land has ridges that its source heights do not have.
    pub(in crate::terrain) fn has_ridges(&self) -> bool {
        self.latitude == Some(Latitudes::World) || self.sculpted && self.latitude.is_some()
    }

    /// Height of the drawn land at a tile corner in geographic centimetres:
    /// the source with the ridges of the world map on it, before the banks of
    /// rivers and lakes flatten them. `None` for a map without relief.
    pub(super) fn compute_height(
        &self,
        x: i32,
        y: i32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<i64>, EnvironmentPageError> {
        if let Some(cut) = &self.cut {
            return match cut.global(TileCoord::new(x, y)) {
                Some(at) => cut.source.shaped_height(at.x, at.y, cancelled),
                None => Ok(None),
            };
        }
        let Some(height) = self.corner_height(x, y, cancelled)? else {
            return Ok(None);
        };
        let lift = if self.sculpted && self.latitude.is_some() {
            self.sculpted_lift(TileCoord::new(x, y), height, cancelled)?
        } else if ridge_strength(height) > 0 && self.has_ridges() {
            ridge(self, TileCoord::new(x, y), height) * ridge_strength(height) / 100
        } else {
            0
        };
        if lift == 0 {
            return Ok(Some(i64::from(height)));
        }
        let compression = self
            .provider_compression
            .or_else(|| self.elevation.as_ref().map(|e| e.compression))
            .ok_or(EnvironmentPageError::Invalid)?;
        Ok(Some(
            i64::from(height)
                + i64::from(lift) * i64::from(compression.numerator)
                    / i64::from(compression.denominator.max(1)),
        ))
    }

    /// Source height of a tile corner; `None` for a map without relief.
    pub(super) fn source_height(
        &self,
        x: i32,
        y: i32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<i32>, EnvironmentPageError> {
        if self.provider.is_some() {
            let samples = self
                .provider_environment
                .as_ref()
                .ok_or(EnvironmentPageError::Invalid)?
                .samples_per_axis;
            if samples <= 1 {
                return Ok(None);
            }
            return provider::sample_bilinear_elevation(
                self,
                x,
                y,
                samples,
                AxisPosition::Corner,
                cancelled,
            )
            .map(Some);
        }
        self.elevation
            .as_ref()
            .filter(|elevation| {
                elevation.has_relief() || (self.sculpted && elevation.samples_per_axis > 1)
            })
            .map(|elevation| {
                elevation
                    .corner(x, y, self.width_tiles)
                    .ok_or(EnvironmentPageError::Invalid)
            })
            .transpose()
    }

    /// How far the drawn land of a high range rises toward the south-east, in
    /// geographic centimetres per tile, measured `reach` tiles each way. `None`
    /// below the foothills and on maps without drawn ridges.
    pub fn ridge_rise(
        &self,
        tile: TileCoord,
        reach: i32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<i64>, EnvironmentPageError> {
        if let Some(cut) = &self.cut {
            return cut
                .global(tile)
                .map_or(Ok(None), |at| cut.source.ridge_rise(at, reach, cancelled));
        }
        if !self.has_ridges() {
            return Ok(None);
        }
        let Some(height) = self.corner_height(tile.x, tile.y, cancelled)? else {
            return Ok(None);
        };
        let mountains = if self.sculpted {
            self.lie(tile, height, cancelled)?.rugged > 0
        } else {
            ridge_strength(height) > 0
        };
        if !mountains {
            return Ok(None);
        }
        let reach = reach.max(1);
        let at = |dx: i32, dy: i32| {
            self.shaped_height(
                tile.x.saturating_add(dx),
                tile.y.saturating_add(dy),
                cancelled,
            )
            .map(|height| height.unwrap_or(0))
        };
        let rise = at(reach, 0)? - at(-reach, 0)? + at(0, reach)? - at(0, -reach)?;
        Ok(Some(rise / (2 * i64::from(reach))))
    }

    /// The mountains around a summit. Both shoulders and a hill stand on the
    /// highest ground around it, which is the ridge, the shoulders on either
    /// side; the rocks lie at the lowest foot that faces the viewer.
    pub(crate) fn group_around(
        &self,
        summit: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Group, EnvironmentPageError> {
        let pick = |radius: i32, fits: &dyn Fn((i32, i32)) -> bool, sign: i64| {
            let mut best: Option<(i64, (i32, i32))> = None;
            for dy in (-radius..=radius).step_by(LATTICE as usize) {
                for dx in (-radius..=radius).step_by(LATTICE as usize) {
                    if dx.abs().max(dy.abs()) != radius || !fits((dx, dy)) {
                        continue;
                    }
                    let at = (summit.x + dx, summit.y + dy);
                    let Some(height) = self.shaped_height(at.0, at.1, cancelled)? else {
                        continue;
                    };
                    if best.is_none_or(|(top, _)| height * sign > top) {
                        best = Some((height * sign, (dx, dy)));
                    }
                }
            }
            Ok::<_, EnvironmentPageError>(best.map(|(_, at)| at))
        };
        let clear = |near: &[Option<(i32, i32)>], at, tiles| {
            near.iter()
                .flatten()
                .all(|&other| apart(at, other) >= tiles)
        };
        let first = pick(SHOULDER, &|_| true, 1)?;
        let beyond = |at: (i32, i32)| {
            first.is_some_and(|a| apart(a, at) >= SHOULDER && a.0 * at.0 + a.1 * at.1 <= 0)
        };
        let second = pick(SHOULDER, &beyond, 1)?;
        let hill = pick(FOOT, &|at| clear(&[first, second], at, SHOULDER), 1)?;
        let front = |at: (i32, i32)| at.0 + at.1 >= 4 && clear(&[first, second, hill], at, 3);
        let rocks = pick(FOOT, &front, -1)?;
        let piece = |at: Option<(i32, i32)>, peak| {
            at.map(|(dx, dy)| (TileCoord::new(summit.x + dx, summit.y + dy), peak))
        };
        Ok([
            Some((summit, Peak::Summit)),
            piece(first, Peak::Shoulder),
            piece(second, Peak::Shoulder),
            piece(hill, Peak::Hill),
            piece(rocks, Peak::Rocks),
        ])
    }

    /// Whether the tile holds a summit. Most tiles end at the first neighbours.
    pub(crate) fn summit_at(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        if tile.x.rem_euclid(LATTICE) != 0 || tile.y.rem_euclid(LATTICE) != 0 {
            return Ok(false);
        }
        let Some(top) = self.shaped_height(tile.x, tile.y, cancelled)? else {
            return Ok(false);
        };
        let least = if self.sculpted {
            self.at_scale(LEAST_WORLD_RISE)
        } else if self.has_ridges() {
            LEAST_WORLD_RISE
        } else {
            LEAST_RISE
        };
        if top < least {
            return Ok(false);
        }
        let mut lowest = top;
        for ring in 1..=DOMAIN / LATTICE {
            for dy in -ring..=ring {
                for dx in -ring..=ring {
                    if dx.abs().max(dy.abs()) != ring {
                        continue;
                    }
                    let (x, y) = (tile.x + dx * LATTICE, tile.y + dy * LATTICE);
                    let Some(height) = self.shaped_height(x, y, cancelled)? else {
                        return Ok(false);
                    };
                    // Of two equal corners the northern, then western one wins.
                    if height > top || height == top && (dy, dx) < (0, 0) {
                        return Ok(false);
                    }
                    lowest = lowest.min(height);
                }
            }
        }
        Ok(top - lowest >= least)
    }
}
