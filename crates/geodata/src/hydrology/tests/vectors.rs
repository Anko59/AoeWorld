use super::*;

/// The two steps of the overview worker: first the footprint, then the vectors in it.
fn prepare_vectors(
    cache_root: PathBuf,
    request: MapRequest,
    axis: u16,
    elevation: &[aoe_map::ElevationPage],
    water: &[aoe_map::WaterPage],
    corrections: WaterCorrectionDocument,
    cancelled: &AtomicBool,
) -> Result<PreparedHydrology, GeodataError> {
    let footprint = project_river_footprint(request, axis, cancelled)?;
    prepare_vectors_validated(
        cache_root,
        footprint,
        elevation,
        water,
        corrections,
        cancelled,
    )
}

#[test]
fn vector_api_cancel_and_invalid_axis_fail_before_context_cache_or_network() {
    let root = std::env::temp_dir().join(format!("aoe-vector-no-cache-{}", std::process::id()));
    assert!(!root.exists(), "test root must not already exist");
    let request = MapRequest::default();
    let corrections = WaterCorrectionDocument::empty(request, 2).expect("corrections");
    assert!(matches!(
        prepare_vectors(
            root.clone(),
            request,
            2,
            &[],
            &[],
            corrections.clone(),
            &AtomicBool::new(true),
        ),
        Err(GeodataError::Cache(crate::CacheError::Cancelled))
    ));
    assert!(!root.exists());
    assert!(matches!(
        prepare_vectors(
            root.clone(),
            request,
            1,
            &[],
            &[],
            corrections.clone(),
            &AtomicBool::new(false),
        ),
        Err(GeodataError::Preparation(
            "hydrology preparation supports 2 through 1024 samples per axis"
        ))
    ));
    assert!(
        prepare_vectors(
            root.clone(),
            MapRequest {
                schema_version: 2,
                ..request
            },
            2,
            &[],
            &[],
            corrections,
            &AtomicBool::new(false),
        )
        .is_err()
    );
    assert!(!root.exists());
}

#[test]
fn validated_footprint_is_reused_and_cannot_be_rebound_to_another_grid() {
    let request = MapRequest::default();
    let footprint = project_river_footprint(request, 2, &AtomicBool::new(false)).unwrap();
    assert!(footprint.covered());
    assert!(footprint.check_binding(request, 2).is_ok());
    for (request, axis) in [(request, 15), (MapRequest { seed: 2, ..request }, 2)] {
        assert!(footprint.check_binding(request, axis).is_err());
    }
    let root = std::env::temp_dir().join(format!("aoe-plan-grid-{}", std::process::id()));
    std::fs::write(&root, b"untouched").unwrap();
    let plan = HydrologySourcePlan {
        worldcover: Vec::new(),
        sources: Vec::new(),
        footprint,
    };
    let result = prepare_with_plan(
        root.clone(),
        request,
        15,
        plan,
        &[],
        HydrologySelection::WorldCover,
    );
    assert!(
        matches!(result,Err(GeodataError::Preparation(message)) if message.contains("preflight grid"))
    );
    assert_eq!(std::fs::read(&root).unwrap(), b"untouched");
    std::fs::remove_file(root).unwrap();
}
