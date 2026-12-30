use super::*;

#[test]
fn chopped_trees_follow_each_species_dat_reference_and_use_reviewed_art() {
    for (stage, (unit, full)) in trees::STAGES
        .iter()
        .zip([(349, 4652), (350, 4654), (351, 4653)])
    {
        assert_eq!((stage.unit, stage.full_slp), (unit, full));
        assert_eq!(
            (
                stage.chopped_graphic,
                stage.chopped_slp,
                stage.stump_unit,
                stage.stump_slp
            ),
            (1699, 1252, 415, 1035)
        );
        for id in [stage.full_slp, stage.chopped_slp, stage.stump_slp] {
            assert!(
                OPTIONAL_RESOURCE_SOURCES
                    .iter()
                    .any(|source| source.id == id)
            );
        }
    }
}

#[test]
fn catalog_has_unique_roles_and_nonempty_frame_ranges() {
    let mut roles = REQUIRED_RENDER_SOURCES
        .iter()
        .chain(OPTIONAL_RESOURCE_SOURCES.iter())
        .chain(OPTIONAL_TERRAIN_SOURCES.iter())
        .map(|source| source.role)
        .collect::<Vec<_>>();
    roles.sort_unstable();
    roles.dedup();
    assert_eq!(
        roles.len(),
        REQUIRED_RENDER_SOURCES.len()
            + OPTIONAL_RESOURCE_SOURCES.len()
            + OPTIONAL_TERRAIN_SOURCES.len()
    );
    assert!(
        REQUIRED_RENDER_SOURCES
            .iter()
            .chain(OPTIONAL_RESOURCE_SOURCES.iter())
            .chain(OPTIONAL_TERRAIN_SOURCES.iter())
            .all(|source| source.frames > 0)
    );
    // The same catalog now includes regional Gaia animations.
    assert_eq!(VERSION, 30);
    assert_eq!(aoe_core::AnimalKind::ALL.len(), 70);
    assert_eq!(GAMEPLAY_BUILDING_IDS.len(), 67);
    assert!(GAMEPLAY_BUILDING_IDS.ends_with(&[199, 234, 235]));
    assert_eq!(
        GAMEPLAY_BUILDING_IDS
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        GAMEPLAY_BUILDING_IDS.len()
    );
    assert_eq!(AssetRole::StoneDeposit as usize, 13);
    assert_eq!(AssetRole::TreeConifer as usize, 14);
    assert_eq!(AssetRole::TreePalm as usize, 15);
    assert_eq!(AssetRole::Gravel as usize, 22);
    assert_eq!(AssetRole::Snow as usize, 28);
    assert_eq!(OPTIONAL_TERRAIN_SOURCES[8].id, 15033);
    assert_eq!(OPTIONAL_TERRAIN_SOURCES[9].id, 15024);
    assert_eq!(
        OPTIONAL_TERRAIN_SOURCES[4..8]
            .iter()
            .map(|source| (source.role as usize, source.id, source.frames))
            .collect::<Vec<_>>(),
        vec![
            (AssetRole::GrassDirt as usize, 15006, 100),
            (AssetRole::WornGrass as usize, 15009, 100),
            (AssetRole::LushGrass as usize, 15001, 100),
            (AssetRole::Gravel as usize, 15017, 100),
        ]
    );
    assert!(OPTIONAL_TERRAIN_SOURCES[4..8].iter().all(|source| {
        source
            .terrain_topology
            .is_some_and(|topology| topology.supports_frames(source.frames))
    }));
    assert_eq!(OPTIONAL_TERRAIN_SOURCES[0].id, 15011);
    assert_eq!(OPTIONAL_TERRAIN_SOURCES[0].frames, 10);
    assert_eq!(AssetRole::WaterMedium as usize, 16);
    assert_eq!(AssetRole::Shallows as usize, 18);
    // Water depth sheets: light shallow water stays the required sheet;
    // medium, deep and walkable marsh shallows are optional periodic sheets.
    assert_eq!(REQUIRED_RENDER_SOURCES.last().unwrap().id, 15002);
    assert_eq!(
        OPTIONAL_TERRAIN_SOURCES[1..4]
            .iter()
            .map(|source| (
                source.role,
                source.id,
                source.frames,
                source.terrain_topology
            ))
            .collect::<Vec<_>>(),
        [
            (AssetRole::WaterMedium, 15016),
            (AssetRole::WaterDeep, 15015),
            (AssetRole::Shallows, 15014),
        ]
        .map(|(role, id)| (
            role,
            id,
            100,
            Some(TerrainFrameTopology::PeriodicXMajorReversedY {
                columns: 10,
                rows: 10
            })
        ))
    );
    assert_eq!(
        REQUIRED_RENDER_SOURCES
            .iter()
            .chain(OPTIONAL_RESOURCE_SOURCES.iter())
            .chain(OPTIONAL_TERRAIN_SOURCES.iter())
            .map(|source| source.frames as usize)
            .sum::<usize>(),
        MAX_REVIEWED_FRAMES as usize
    );
}

#[test]
fn no_load_list_names_a_sheet_that_no_renderer_reads() {
    // Light Cavalry rows 3008/3004 and the nine male villager sheets: a unit is
    // drawn from its native DE actor, or as a marker without one. Scrub 4474 is
    // suppressed and deadwood never draws the bare snag 1262.
    let undrawn = [
        3008, 3004, 1479, 1484, 1535, 1536, 2589, 2592, 2117, 1552, 1560, 4474, 1262,
    ];
    let listed = undrawn
        .into_iter()
        .filter(|id| {
            REQUIRED_RENDER_SOURCES
                .iter()
                .chain(OPTIONAL_RESOURCE_SOURCES.iter())
                .any(|source| source.archive == "graphics.drs" && source.id == *id)
        })
        .collect::<Vec<_>>();
    assert!(
        listed.is_empty(),
        "undrawn sheets selected at page start: {listed:?}"
    );
}
