use super::{HydeAreaAllocation, HydeAreaState, HydeSourceAreaCell};
use crate::GeodataError;
use aoe_map::HistoricalCoverage;

impl HydeAreaAllocation {
    pub(in crate::hyde) fn to_coverage(self) -> HistoricalCoverage {
        let total = self.covered_area_square_meters();
        if total <= 0.0 {
            return HistoricalCoverage {
                outside_percent: 100,
                ..HistoricalCoverage::default()
            };
        }
        // Preserve even sub-percent positive coverage as a nonzero signal.
        let percent = |area: f64| {
            if area > 0.0 {
                (area / total * 100.0).round().clamp(1.0, 100.0) as u8
            } else {
                0
            }
        };
        let land_percent = percent(self.land_area_square_meters);
        HistoricalCoverage {
            land_percent,
            // HYDE's spherical denominator can slightly exceed ellipsoidal
            // land area. Coverage cannot exceed observed land; preserve the
            // unrounded source denominator for historical ratios separately.
            valid_land_percent: percent(self.valid_land_area_square_meters).min(land_percent),
            lake_percent: percent(self.lake_area_square_meters),
            ocean_percent: percent(self.ocean_area_square_meters),
            nodata_percent: percent(self.nodata_area_square_meters),
            outside_percent: percent(self.outside_area_square_meters),
        }
    }
}

pub(super) fn add_land_quantities(
    target: &mut HydeAreaAllocation,
    (crop, grazing, population, valid_land): (f64, f64, f64, f64),
    share: f64,
) {
    target.valid_land_area_square_meters += valid_land * 1_000_000.0 * share;
    target.crop_area_square_kilometers += crop * share;
    target.grazing_area_square_kilometers += grazing * share;
    target.population += population * share;
}

pub(super) fn account_coverage(
    allocation: &mut HydeAreaAllocation,
    area: f64,
) -> Result<(), GeodataError> {
    let covered = allocation.covered_area_square_meters();
    let tolerance = area.max(1.0) * 1.0e-9;
    if covered > area + tolerance {
        return Err(GeodataError::Preparation(
            "HYDE source cells overlap within a target cell",
        ));
    }
    let outside = (area - covered).max(0.0);
    if outside > tolerance {
        allocation.outside_area_square_meters += outside;
    }
    Ok(())
}

pub(super) fn source_quantities(
    source: &HydeSourceAreaCell,
    land_area_square_meters: f64,
) -> Result<(f64, f64, f64, f64), GeodataError> {
    if source.state != HydeAreaState::Land {
        if source.crop_area_square_kilometers.is_some()
            || source.grazing_area_square_kilometers.is_some()
            || source.population.is_some()
            || source.valid_land_area_square_kilometers.is_some()
        {
            return Err(GeodataError::Preparation(
                "non-land HYDE cell carries land quantities",
            ));
        }
        return Ok((0.0, 0.0, 0.0, 0.0));
    }
    let (Some(crop), Some(grazing), Some(population)) = (
        source.crop_area_square_kilometers,
        source.grazing_area_square_kilometers,
        source.population,
    ) else {
        return Err(GeodataError::Preparation(
            "HYDE land cell lacks a required value",
        ));
    };
    let valid_land_km2 = source
        .valid_land_area_square_kilometers
        .unwrap_or(land_area_square_meters / 1_000_000.0);
    if [crop, grazing, population]
        .into_iter()
        .chain([valid_land_km2])
        .any(|value| !value.is_finite() || value < 0.0)
    {
        return Err(GeodataError::Preparation(
            "HYDE land cell has an invalid quantity",
        ));
    }
    // Decimal source quantities can sum one or two binary ULPs above their
    // equally rounded denominator. Preserve quantities; tolerate arithmetic
    // roundoff only, never source-area or material land-use inconsistencies.
    let capacity = valid_land_km2 + valid_land_km2.max(1.0) * f64::EPSILON * 4.0;
    if crop > capacity || grazing > capacity {
        return Err(GeodataError::Preparation(
            "HYDE land quantity exceeds valid land area",
        ));
    }
    if crop + grazing > capacity {
        return Err(GeodataError::Preparation(
            "HYDE crop and grazing quantities exceed source-cell capacity",
        ));
    }
    Ok((crop, grazing, population, valid_land_km2))
}
