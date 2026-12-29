use super::*;
use crate::HistoricalLandUsePage;

fn page(coverage: Vec<HistoricalCoverage>) -> HistoricalLandUsePage {
    HistoricalLandUsePage {
        level: 0,
        x: 0,
        y: 0,
        width: 2,
        height: 2,
        crop_percent: vec![0; 4],
        grazing_percent: vec![0; 4],
        population_pressure_per_square_kilometer: vec![0; 4],
        coverage,
    }
}

#[test]
fn raw_coverage_preserves_valid_zero_nodata_and_unobserved_land() {
    let coverage = vec![
        HistoricalCoverage {
            land_percent: 100,
            valid_land_percent: 100,
            ..HistoricalCoverage::default()
        },
        HistoricalCoverage {
            nodata_percent: 100,
            ..HistoricalCoverage::default()
        },
        HistoricalCoverage {
            land_percent: 100,
            ..HistoricalCoverage::default()
        },
        HistoricalCoverage {
            lake_percent: 100,
            ..HistoricalCoverage::default()
        },
    ];
    let source = page(coverage.clone());
    source.validate().unwrap();
    let history = HistoricalLandUse::new(2, [((0, 0), source)].into());
    for (index, tile) in [
        TileCoord::new(0, 0),
        TileCoord::new(2, 0),
        TileCoord::new(0, 2),
        TileCoord::new(2, 2),
    ]
    .into_iter()
    .enumerate()
    {
        let observation = history.at_observation(tile, 3).unwrap();
        assert_eq!(observation.coverage, Some(coverage[index]));
        assert_eq!(observation.crop_percent, 0);
        assert_eq!(observation.grazing_percent, 0);
        assert_eq!(observation.population_pressure, 0);
    }
}
