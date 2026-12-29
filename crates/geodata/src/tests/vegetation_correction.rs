use super::*;

fn request() -> MapRequest {
    MapRequest::default()
}

fn patch(id: &str, priority: u16, operation: VegetationPatchOperation) -> VegetationPatch {
    VegetationPatch {
        id: id.into(),
        source_id: "historical-model".into(),
        priority,
        rectangle_east_north_meters: [-10_000, -10_000, 10_000, 10_000],
        applicable_year_start_ce: 500,
        applicable_year_end_ce: 700,
        operation,
    }
}

#[test]
fn cited_patch_precedence_applies_only_historical_operations() {
    let mut doc = VegetationPatchDocument::empty(request(), 2).unwrap();
    doc.sources.push(VegetationPatchSource {
        id: "historical-model".into(),
        citation: "Fixture reconstruction".into(),
    });
    doc.patches = vec![
        patch(
            "a",
            0,
            VegetationPatchOperation::HistoricalBiome { class: 27 },
        ),
        patch(
            "b",
            1,
            VegetationPatchOperation::ModernObservation {
                observation_year_ce: 2026,
                class: 15,
            },
        ),
        patch("c", 2, VegetationPatchOperation::Unknown),
    ];
    doc.validate_for(request(), 2).unwrap();
    let mut classes = vec![16; 4];
    doc.apply(2, &mut classes).unwrap();
    assert_eq!(classes, [0, 0, 0, 0]);
    doc.patches.pop();
    doc.apply(2, &mut classes).unwrap();
    assert_eq!(classes, [27, 27, 27, 27]);
    doc.patches[0].source_id = "uncited".into();
    assert!(doc.validate_for(request(), 2).is_err());
}

#[test]
fn patch_year_geometry_and_class_are_validated() {
    let mut doc = VegetationPatchDocument::empty(request(), 2).unwrap();
    doc.sources.push(VegetationPatchSource {
        id: "historical-model".into(),
        citation: "Fixture reconstruction".into(),
    });
    doc.patches.push(patch(
        "a",
        0,
        VegetationPatchOperation::HistoricalBiome { class: 27 },
    ));
    doc.validate_for(request(), 2).unwrap();
    doc.patches[0].applicable_year_start_ce = 601;
    assert!(doc.validate_for(request(), 2).is_err());
    doc.patches[0].applicable_year_start_ce = 500;
    doc.patches[0].rectangle_east_north_meters = [1, -1, 0, 1];
    assert!(doc.validate_for(request(), 2).is_err());
    doc.patches[0].rectangle_east_north_meters = [-10_000, -10_000, 10_000, 10_000];
    doc.patches[0].operation = VegetationPatchOperation::HistoricalBiome { class: 255 };
    assert!(doc.validate_for(request(), 2).is_err());
}
