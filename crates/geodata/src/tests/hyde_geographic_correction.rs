use super::*;

const PREPROCESSING: &str = "hyde-600ad-area-pages-v3";

fn request() -> MapRequest {
    MapRequest::default()
}

fn source(id: &str) -> HistoricalSourceCitation {
    HistoricalSourceCitation {
        id: id.to_owned(),
        citation: format!("Fixture citation for {id}"),
    }
}

fn quantities(valid: f64, crop: f64) -> HistoricalQuantityPatch {
    HistoricalQuantityPatch {
        valid_land_area_square_meters: valid,
        crop_area_square_kilometers: crop,
        grazing_area_square_kilometers: 0.0,
        population: 2.0,
    }
}

#[test]
fn only_cited_historical_evidence_changes_quantities_and_unknown_clears_valid_land() {
    let mut document =
        GeographicHistoricalCorrectionDocument::empty(request(), 2, PREPROCESSING).unwrap();
    document.sources = vec![source("historical"), source("modern"), source("unknown")];
    document.corrections = vec![
        GeographicHistoricalCorrection {
            cell_x: 0,
            cell_y: 0,
            source_id: "historical".into(),
            evidence: GeographicHistoricalEvidence::HistoricalModel {
                quantities: quantities(500_000.0, 0.25),
            },
        },
        GeographicHistoricalCorrection {
            cell_x: 1,
            cell_y: 0,
            source_id: "modern".into(),
            evidence: GeographicHistoricalEvidence::ModernObservation {
                observation_year_ce: 2026,
                quantities: quantities(500_000.0, 0.25),
            },
        },
        GeographicHistoricalCorrection {
            cell_x: 0,
            cell_y: 1,
            source_id: "unknown".into(),
            evidence: GeographicHistoricalEvidence::Unknown,
        },
    ];
    document.validate_for(request(), 2, PREPROCESSING).unwrap();
    assert!(document.changes_historical_land_use());
    let original = HydeAreaAllocation {
        land_area_square_meters: 1_000_000.0,
        valid_land_area_square_meters: 1_000_000.0,
        crop_area_square_kilometers: 0.1,
        population: 1.0,
        ..HydeAreaAllocation::default()
    };
    let mut cells = vec![original; 4];
    document
        .apply_page(request(), 0, 0, 2, 2, &mut cells)
        .unwrap();
    assert_eq!(cells[0].valid_land_area_square_meters, 500_000.0);
    assert_eq!(cells[0].crop_area_square_kilometers, 0.25);
    assert_eq!(cells[1], original);
    assert_eq!(cells[2].land_area_square_meters, 1_000_000.0);
    assert_eq!(cells[2].valid_land_area_square_meters, 0.0);
    assert_eq!(cells[2].crop_area_square_kilometers, 0.0);
    assert_eq!(cells[3], original);
    document.corrections[0].source_id = "missing".into();
    assert!(document.validate_for(request(), 2, PREPROCESSING).is_err());
}
