use super::*;

#[test]
fn prepared_hydrology_fails_closed_for_bad_axis_or_missing_vector_sources() {
    let root =
        std::env::temp_dir().join(format!("aoe-hydrology-plan-prepare-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let plan = HydrologySourcePlan {
        worldcover: Vec::new(),
        sources: Vec::new(),
        footprint: project_river_footprint(MapRequest::default(), 2, &AtomicBool::new(false))
            .unwrap(),
    };
    assert!(matches!(
        prepare_hydrology_with_plan(
            root.clone(),
            MapRequest::default(),
            1,
            HydrologySourcePlan {
                worldcover: Vec::new(),
                sources: Vec::new(),
                footprint: project_river_footprint(
                    MapRequest::default(),
                    2,
                    &AtomicBool::new(false)
                )
                .unwrap(),
            },
            &[],
        ),
        Err(GeodataError::Preparation(
            "hydrology preparation supports 2 through 1024 samples per axis"
        ))
    ));
    assert!(matches!(
        prepare_hydrology_with_plan(
            root.clone(),
            MapRequest {
                schema_version: 2,
                ..MapRequest::default()
            },
            2,
            HydrologySourcePlan {
                worldcover: Vec::new(),
                sources: Vec::new(),
                footprint: project_river_footprint(
                    MapRequest::default(),
                    2,
                    &AtomicBool::new(false)
                )
                .unwrap(),
            },
            &[],
        ),
        Err(GeodataError::Preparation("invalid map request"))
    ));
    assert!(matches!(
        prepare_hydrology_with_plan(root.clone(), MapRequest::default(), 2, plan, &[]),
        Err(GeodataError::Preparation(
            "HydroLAKES cache path is missing"
        ))
    ));
    let _ = std::fs::remove_dir_all(root);
}
