//! Whole-world relief. One kilometre per game level loses both the tops
//! and the folds of a range. Keep the centre sample for climate, movement
//! and combat. Sculpt the shared vertices used for drawing and picking.
use super::*;
use crate::terrain::{Provenance, TileSurface, WaterKind, relief, surface};
use relief::{Latitudes, MAX_OUTCROP, MAX_UPLIFT};

const FOOTHILLS_CM: i32 = 85_000;
const ALPINE_CM: i32 = 220_000;
const WATER_REACH: u8 = 6;

impl<const N: usize, const W: usize> Memo<'_, N, W> {
    /// Independent of dressing: a rock can inspect its site without
    /// recursively asking whether that site is under a rock.
    pub(in super::super) fn mountain_surface(
        &self,
        at: TileCoord,
        base: Tile,
    ) -> Result<TileSurface, EnvironmentPageError> {
        if self.generator.latitude != Some(Latitudes::World) || !upland(base) {
            return Ok(base.surface);
        }
        let mut levels = base.surface.corner_game_height_levels;
        for (height, (dx, dy)) in levels.iter_mut().zip([(0, 0), (1, 0), (1, 1), (0, 1)]) {
            let vertex = TileCoord::new(at.x + dx, at.y + dy);
            *height = height.saturating_add(i16::from(self.uplift(vertex, *height)?));
        }
        let kind = if levels == [levels[0]; 4] {
            SurfaceKind::Plateau
        } else {
            SurfaceKind::Ramp
        };
        Ok(surface::mesh(levels, kind))
    }

    fn uplift(&self, vertex: TileCoord, level: i16) -> Result<u8, EnvironmentPageError> {
        let index = self.index(vertex);
        if let Some(i) = index
            && let Some(lift) = self.entries.borrow()[i].uplift
        {
            return Ok(lift);
        }
        let lift = self.vertex_lift(vertex, level)?;
        if let Some(i) = index {
            self.put(i, vertex, |entry| entry.uplift = Some(lift));
        }
        Ok(lift)
    }

    fn vertex_lift(&self, v: TileCoord, level: i16) -> Result<u8, EnvironmentPageError> {
        // Four incident centres recover the fractional height between
        // contours. The lowest controls the fade into a pass. If any tile
        // must keep its source corner, all four keep it, even across chunks.
        let mut lowest = ALPINE_CM;
        let mut sum = 0_i64;
        for dy in [-1, 0] {
            for dx in [-1, 0] {
                let Some(tile) = self.base(TileCoord::new(v.x + dx, v.y + dy))? else {
                    return Ok(0);
                };
                if !upland(tile) {
                    return Ok(0);
                }
                lowest = lowest.min(tile.geographic_height_centimeters);
                sum += i64::from(tile.geographic_height_centimeters);
            }
        }
        let mean = (sum / 4) as i32;
        let boost = ridge(self.generator, v, mean);
        if boost == 0 {
            return Ok(0);
        }
        let strength = (lowest - FOOTHILLS_CM) * 100 / (ALPINE_CM - FOOTHILLS_CM);
        let fade = strength.min(i32::from(self.clearance(v)?.saturating_sub(1)) * 20);
        if fade == 0 {
            return Ok(0);
        }
        let compression = self
            .generator
            .provider_compression
            .or_else(|| self.generator.elevation.as_ref().map(|e| e.compression))
            .ok_or(EnvironmentPageError::Invalid)?;
        let target = relief::game_centimeters(mean, compression) + i64::from(boost * fade / 100);
        Ok((target / 100 - i64::from(level)).clamp(0, i64::from(MAX_UPLIFT)) as u8)
    }

    /// Chebyshev distance to water from the four incident tiles. Share the
    /// horizontal search between successive rows. No scan beyond the
    /// composer's existing depth halo, even at a four-chunk junction.
    fn clearance(&self, v: TileCoord) -> Result<u8, EnvironmentPageError> {
        if self.probe_reach
            && !self
                .generator
                .water_possible_near(v, i32::from(WATER_REACH), self.cancelled)?
        {
            return Ok(WATER_REACH);
        }
        let mut best = WATER_REACH;
        for d in 0..WATER_REACH {
            if d >= best {
                break;
            }
            for y in [v.y - 1 - i32::from(d), v.y + i32::from(d)] {
                best = best.min(d.max(self.dry_span(TileCoord::new(v.x, y))?));
            }
        }
        Ok(best)
    }

    fn dry_span(&self, at: TileCoord) -> Result<u8, EnvironmentPageError> {
        let index = self.index(at);
        if let Some(i) = index
            && let Some(span) = self.entries.borrow()[i].dry_span
        {
            return Ok(span);
        }
        let mut span = WATER_REACH;
        for d in 0..WATER_REACH {
            let wet = |x| {
                self.water(TileCoord::new(x, at.y))
                    .map(|w| w.is_some_and(|kind| kind != WaterKind::None))
            };
            if wet(at.x - 1 - i32::from(d))? || wet(at.x + i32::from(d))? {
                span = d;
                break;
            }
        }
        if let Some(i) = index {
            self.put(i, at, |entry| entry.dry_span = Some(span));
        }
        Ok(span)
    }
}

fn upland(tile: Tile) -> bool {
    tile.geographic_height_centimeters > FOOTHILLS_CM
        && tile.elevation_provenance == Provenance::SourceDerived
        && tile.water == WaterKind::None
        && tile.surface.walkable()
}

/// Fold three rotated noise fields along their midlines. Their zero
/// crossings form long crests, shorter spurs and sharp summits where they
/// meet. Source altitude lifts the entire range by 65 game cm per km.
fn ridge(generator: &MapChunkGenerator, v: TileCoord, mean: i32) -> i32 {
    let (x, y) = (i64::from(v.x), i64::from(v.y));
    let fold = |domain, u, v, period| {
        (relief::smooth(relief::relief_key(generator, domain), u, v, period) - 128).abs() as i32
    };
    let spine = fold(0x0072_6964_6765, 2 * x + y, 2 * y - x, 63);
    let spur = fold(0x7370_7572, 3 * x - y, 3 * y + x, 35);
    let detail = fold(0x0073_6372_6565, x + y, y - x, 9);
    (460 + (mean - FOOTHILLS_CM) / 1540 - spine * 6 - spur * 3 - detail * 2)
        .clamp(0, i32::from(MAX_UPLIFT) * 100)
}

/// Only a loose-rock footprint can acquire a new vertical face. Neighbouring
/// rocks share the same upper edge. The ledge tapers to zero in the valleys.
pub(in super::super) fn raise_outcrop(surface: &mut TileSurface, base: TileSurface) {
    if *surface == base {
        return;
    }
    let mut levels = surface.corner_game_height_levels;
    for (level, source) in levels.iter_mut().zip(base.corner_game_height_levels) {
        let rise = level.saturating_sub(source);
        *level = level.saturating_add(((rise + 2) / 3).min(i16::from(MAX_OUTCROP)));
    }
    *surface = surface::mesh(levels, SurfaceKind::CliffLedge);
}
