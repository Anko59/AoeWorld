//! Relief of new maps (recipe 6): peaks, ridges and valleys between the
//! coarse source samples. The source says where a range is rugged, which
//! ground is a crest and which a valley, and which way it falls; folded noise
//! adds the spine and the gullies that run down that fall. Valleys and low
//! plains stay as the source has them, so they can be walked and settled.
use super::{relief_key, smooth};
use crate::{EnvironmentPageError, MapChunkGenerator};
use aoe_core::TileCoord;

/// Tiles from a vertex to the ring that reads the land around it.
const RING: i32 = 12;
const DIAGONAL: i32 = 9;
/// Height range of the ring in centimetres (at 1:1000): no ridges below the
/// first, full ridges from the second.
const GENTLE: i64 = 15_000;
const RUGGED: i64 = 80_000;
/// High plateaux are rugged in their own right, up to this share.
const PLATEAU_FROM: i64 = 300_000;
const PLATEAU_SPAN: i64 = 150_000;
const PLATEAU_SHARE: i64 = 60;

/// What the source says of the land around a vertex.
#[derive(Clone, Copy, Default)]
pub(crate) struct Lie {
    /// How mountainous, 0 to 100.
    pub rugged: i32,
    /// From a valley floor (-100) to a crest (100).
    crest: i32,
    fall: (i64, i64),
}

impl MapChunkGenerator {
    /// The lie of the land at a corner of mean height `mean` centimetres.
    pub(crate) fn lie(
        &self,
        v: TileCoord,
        mean: i32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Lie, EnvironmentPageError> {
        if mean <= 0 {
            return Ok(Lie::default());
        }
        let mut ring = [0_i64; 8];
        let points = [
            (RING, 0),
            (-RING, 0),
            (0, RING),
            (0, -RING),
            (DIAGONAL, DIAGONAL),
            (-DIAGONAL, -DIAGONAL),
            (DIAGONAL, -DIAGONAL),
            (-DIAGONAL, DIAGONAL),
        ];
        for (value, (dx, dy)) in ring.iter_mut().zip(points) {
            *value = self
                .corner_height(v.x.saturating_add(dx), v.y.saturating_add(dy), cancelled)?
                .map_or(i64::from(mean), i64::from);
        }
        let mean = i64::from(mean);
        let (low, high) = ring
            .iter()
            .fold((mean, mean), |(a, b), &h| (a.min(h), b.max(h)));
        let (gentle, rugged) = (self.at_scale(GENTLE), self.at_scale(RUGGED));
        let range = high - low;
        let folded = ((range - gentle) * 100 / (rugged - gentle).max(1)).clamp(0, 100);
        let plateau =
            ((mean - PLATEAU_FROM) * PLATEAU_SHARE / PLATEAU_SPAN).clamp(0, PLATEAU_SHARE);
        // The ridges fade out over the last hundred metres above the sea.
        let shore = (mean / 100).clamp(0, 100);
        let around = ring.iter().sum::<i64>() / 8;
        Ok(Lie {
            rugged: (folded.max(plateau) * shore / 100) as i32,
            crest: ((mean - around) * 100 / (range / 3).max(1)).clamp(-100, 100) as i32,
            fall: (ring[0] - ring[1], ring[2] - ring[3]),
        })
    }

    /// Height added at a tile corner in game centimetres, 0 to 800.
    pub(crate) fn sculpted_lift(
        &self,
        v: TileCoord,
        mean: i32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<i32, EnvironmentPageError> {
        let lie = self.lie(v, mean, cancelled)?;
        if lie.rugged == 0 {
            return Ok(0);
        }
        let (x, y) = (i64::from(v.x), i64::from(v.y));
        let fold = |domain: u64, a: i64, b: i64, period: i64| {
            (smooth(relief_key(self, domain), a, b, period) - 128).abs()
        };
        // Spines cross; peaks stand where two of them meet.
        let spine = fold(0x0072_6964_6765, 2 * x + y, 2 * y - x, 58);
        let cross = fold(0x7370_7572, 3 * x - y, 3 * y + x, 46);
        // Gullies run down the fall of the source land, so that spurs leave
        // the crests where water would. Four directions, weighed by how close
        // the fall is to each.
        let (gx, gy) = lie.fall;
        let steep = (gx.saturating_mul(gx) + gy.saturating_mul(gy)).max(1);
        let (mut sum, mut weights) = (0_i64, 0_i64);
        for (dx, dy, double) in [(1, 0, 2), (1, 1, 1), (0, 1, 2), (-1, 1, 1)] {
            let dot = gx * dx + gy * dy;
            let cos = (i128::from(dot) * i128::from(dot) * 500 * double / i128::from(steep)) as i64;
            let weight = cos * cos / 1_000 + 30;
            let (along, across) = (x * dx + y * dy, y * dx - x * dy);
            sum += weight * fold(0x6775_6c6c + double as u64, along.div_euclid(4), across, 9);
            weights += weight;
        }
        let gully = sum / weights;
        let crest = i64::from(lie.crest);
        let lift = 560 + crest * 3 - spine * 6 - cross * 2 - gully * 3;
        Ok(
            (lift.clamp(0, i64::from(super::MAX_UPLIFT) * 100) * i64::from(lie.rugged) / 100)
                as i32,
        )
    }
}
