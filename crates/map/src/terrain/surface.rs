use super::MapChunkGenerator;
use crate::EnvironmentPageError;
use crate::GroundMaterial;
use crate::Ratio;
use aoe_core::TileCoord;
use serde::{Deserialize, Serialize};

pub const MAX_TRAVERSABLE_SOURCE_GRADE_PERCENT: u16 = 35;

impl GroundMaterial {
    /// The older ground each drawn-variety sheet stands for where only the
    /// coarse character matters (province terrain mix): physics and counts
    /// treat a variant exactly as its base.
    pub fn base(self) -> Self {
        match self {
            Self::Savannah => Self::DryGrass,
            Self::CrackedDesert => Self::Sand,
            Self::JungleGrass => Self::LushGrass,
            Self::FlowerGrass => Self::TemperateGrass,
            other => other,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum SurfaceKind {
    Plateau,
    Ramp,
    Cliff,
    /// A deliberately raised contour ledge, distinct from continuous steep ground.
    CliffLedge,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum SurfaceDiagonal {
    NorthwestSoutheast,
    NortheastSouthwest,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EdgePassability {
    Passable,
    Blocked,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct TileSurface {
    /// Shared corners ordered northwest, northeast, southeast, southwest.
    pub corner_game_height_levels: [i16; 4],
    pub kind: SurfaceKind,
    pub triangulation: SurfaceDiagonal,
}

impl TileSurface {
    /// Keep geographic depth separate from the displayed water plane.
    /// Without a model, use sea level for ocean and local height inland.
    pub(super) fn set_water_level(
        &mut self,
        water: crate::WaterKind,
        height: &mut i16,
        modeled: Option<i16>,
    ) {
        use crate::WaterKind;
        if water == WaterKind::None {
            return;
        }
        *height = modeled.unwrap_or(if water == WaterKind::Ocean {
            0
        } else {
            *height
        });
        self.corner_game_height_levels = [*height; 4];
        self.kind = SurfaceKind::Plateau;
        self.triangulation = SurfaceDiagonal::NorthwestSoutheast;
    }

    pub const fn walkable(self) -> bool {
        !self.is_cliff()
    }

    pub const fn is_cliff(self) -> bool {
        matches!(self.kind, SurfaceKind::Cliff | SurfaceKind::CliffLedge)
    }
}

impl MapChunkGenerator {
    /// Determines whether an adjacent terrain edge can be crossed without
    /// interpreting center-height samples as a substitute for shared geometry.
    /// Both cached and cold reads use the composed terrain's walkability.
    pub fn edge_between(&self, from: TileCoord, to: TileCoord) -> EdgePassability {
        self.edge_between_with_cancel(from, to, &|| false)
            .unwrap_or(EdgePassability::Blocked)
    }

    pub fn edge_between_with_cancel(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<EdgePassability, EnvironmentPageError> {
        let delta_x = to.x.saturating_sub(from.x).unsigned_abs();
        let delta_y = to.y.saturating_sub(from.y).unsigned_abs();
        if (delta_x == 0 && delta_y == 0) || delta_x > 1 || delta_y > 1 {
            return Ok(EdgePassability::Blocked);
        }
        if let Some(edge) = self.cached_edge(from, to, cancelled)? {
            return Ok(edge);
        }
        let from = self
            .walk_at_with_cancel(from, cancelled)?
            .ok_or(EnvironmentPageError::Invalid)?;
        let to = self
            .walk_at_with_cancel(to, cancelled)?
            .ok_or(EnvironmentPageError::Invalid)?;
        Ok(from.edge_to(to))
    }
}

pub(super) fn from_heights(
    geographic_height_centimeters: [i32; 4],
    compression: Ratio,
) -> TileSurface {
    let corner_game_height_levels = geographic_height_centimeters.map(|height| {
        let height = i64::from(height).saturating_mul(i64::from(compression.denominator))
            / (100 * i64::from(compression.numerator));
        height.clamp(i64::from(i16::MIN), i64::from(i16::MAX)) as i16
    });
    let minimum = *corner_game_height_levels.iter().min().unwrap_or(&0);
    let maximum = *corner_game_height_levels.iter().max().unwrap_or(&0);
    let source_grade_exceeded =
        has_excessive_source_grade(geographic_height_centimeters, compression);
    let kind = if minimum == maximum && !source_grade_exceeded {
        SurfaceKind::Plateau
    } else if !source_grade_exceeded && i32::from(maximum) - i32::from(minimum) == 1 {
        SurfaceKind::Ramp
    } else {
        SurfaceKind::Cliff
    };
    let triangulation = if i32::from(corner_game_height_levels[0])
        + i32::from(corner_game_height_levels[2])
        <= i32::from(corner_game_height_levels[1]) + i32::from(corner_game_height_levels[3])
    {
        SurfaceDiagonal::NorthwestSoutheast
    } else {
        SurfaceDiagonal::NortheastSouthwest
    };
    TileSurface {
        corner_game_height_levels,
        kind,
        triangulation,
    }
}

fn has_excessive_source_grade(corners: [i32; 4], compression: Ratio) -> bool {
    let rise = [
        (i64::from(corners[0]) - i64::from(corners[1])).abs(),
        (i64::from(corners[1]) - i64::from(corners[2])).abs(),
        (i64::from(corners[2]) - i64::from(corners[3])).abs(),
        (i64::from(corners[3]) - i64::from(corners[0])).abs(),
    ]
    .into_iter()
    .max()
    .unwrap_or(0);
    rise.saturating_mul(i64::from(compression.denominator))
        .saturating_mul(100)
        > i64::from(MAX_TRAVERSABLE_SOURCE_GRADE_PERCENT)
            .saturating_mul(200)
            .saturating_mul(i64::from(compression.numerator))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_level_patterns_are_ramps_and_saddles_have_a_stable_diagonal() {
        let ramp = from_heights([0, 100, 100, 0], Ratio::new(1, 1).expect("ratio"));
        assert_eq!(ramp.kind, SurfaceKind::Cliff);
        let ramp = from_heights(
            [2_999, 5_099, 5_099, 2_999],
            Ratio::new(30, 1).expect("ratio"),
        );
        assert_eq!(ramp.kind, SurfaceKind::Ramp);
        assert_eq!(ramp.triangulation, SurfaceDiagonal::NorthwestSoutheast);
    }

    #[test]
    fn steep_or_multi_level_surfaces_are_cliffs() {
        assert_eq!(
            from_heights([0, 100, 100, 0], Ratio::new(1, 1).expect("ratio")).kind,
            SurfaceKind::Cliff
        );
        assert_eq!(
            from_heights([0, 6_000, 6_000, 0], Ratio::new(30, 1).expect("ratio")).kind,
            SurfaceKind::Cliff
        );
    }

    #[test]
    fn source_grade_rejects_a_quantized_plateau_at_the_boundary() {
        let ratio = Ratio::new(30, 1).expect("ratio");
        assert_eq!(
            from_heights([0, 2_100, 2_100, 0], ratio).kind,
            SurfaceKind::Plateau
        );
        assert_eq!(
            from_heights([0, 2_101, 2_101, 0], ratio).kind,
            SurfaceKind::Cliff
        );
    }
}
