//! Intersect a whole-world page in geographic coordinates. Both grids have
//! straight meridian and parallel edges, including at the dateline and poles.
use super::{
    HydeAreaAllocation, HydeAreaState, HydeGeographicPoint, HydeSourceAreaCell, HydeTargetAreaCell,
    account_coverage, add_land_quantities, source_quantities, validate_limits,
};
use crate::GeodataError;

#[derive(Clone, Copy)]
struct Rect {
    west: f64,
    east: f64,
    south: f64,
    north: f64,
}

impl Rect {
    fn from_grid_cell(polygon: &[HydeGeographicPoint]) -> Self {
        Self {
            west: polygon[0].longitude_degrees,
            east: polygon[2].longitude_degrees,
            south: polygon[2].latitude_degrees,
            north: polygon[0].latitude_degrees,
        }
    }

    fn area(self) -> f64 {
        if self.east <= self.west || self.north <= self.south {
            return 0.0;
        }
        // Integrate the WGS84 surface element over longitude and latitude.
        const SEMI_MAJOR_AXIS: f64 = 6_378_137.0;
        const ECCENTRICITY: f64 = 0.081_819_190_842_621_5;
        let eccentricity_squared = ECCENTRICITY * ECCENTRICITY;
        let integral = |latitude: f64| {
            let sine = latitude.to_radians().sin();
            let scaled = ECCENTRICITY * sine;
            (sine / (1.0 - scaled * scaled) + scaled.atanh() / ECCENTRICITY) / 2.0
        };
        SEMI_MAJOR_AXIS.powi(2)
            * (1.0 - eccentricity_squared)
            * (self.east - self.west).to_radians()
            * (integral(self.north) - integral(self.south))
    }

    fn intersect(self, other: Self) -> Self {
        Self {
            west: self.west.max(other.west),
            east: self.east.min(other.east),
            south: self.south.max(other.south),
            north: self.north.min(other.north),
        }
    }
}

pub(in crate::hyde) fn allocate_rectangular(
    sources: &[HydeSourceAreaCell],
    targets: &[HydeTargetAreaCell],
    width: usize,
) -> Result<Vec<HydeAreaAllocation>, GeodataError> {
    validate_limits(sources.len(), targets.len())?;
    let bounds = targets
        .iter()
        .map(|cell| Rect::from_grid_cell(&cell.polygon))
        .collect::<Vec<_>>();
    let rows = bounds.chunks_exact(width).collect::<Vec<_>>();
    let mut allocations = vec![HydeAreaAllocation::default(); targets.len()];
    for cell in sources {
        let source = Rect::from_grid_cell(&cell.polygon);
        let area = source.area();
        let quantities = source_quantities(cell, area)?;
        let first = rows.partition_point(|row| row[0].south >= source.north);
        for (row, targets) in rows.iter().enumerate().skip(first) {
            if targets[0].north <= source.south {
                break;
            }
            let column = targets.partition_point(|target| target.east <= source.west);
            for (column, &target) in targets.iter().enumerate().skip(column) {
                if target.west >= source.east {
                    break;
                }
                let overlap = source.intersect(target).area();
                let allocation = &mut allocations[row * width + column];
                allocation.add_state_area(cell.state, overlap);
                if cell.state == HydeAreaState::Land && overlap > 0.0 {
                    add_land_quantities(allocation, quantities, overlap / area);
                }
            }
        }
    }
    for (allocation, bounds) in allocations.iter_mut().zip(bounds) {
        account_coverage(allocation, bounds.area())?;
        if !allocation.is_valid() {
            return Err(GeodataError::Preparation(
                "HYDE allocation quantity overflowed",
            ));
        }
    }
    Ok(allocations)
}
