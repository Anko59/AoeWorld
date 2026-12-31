//! Native-art terrain with and without a Town Center, shared by all three backends.
use super::*;
use crate::surface_mesh::ProjectedSurfaceTriangle;
use crate::surface_mesh::directory::fixture;

/// The directory-fixture grass scene (near zoom), after the production ground pass.
pub(crate) fn faces(building: bool) -> Vec<ProjectedSurfaceTriangle> {
    let camera = fixture::camera(0);
    let town_center = SceneUnit {
        kind: crate::SceneUnitKind::TownCenter,
        id: aoe_core::EntityId(2),
        position: camera.center,
        visual: crate::SceneUnitVisual::new(false).with_selected(false),
        facing: 0,
        elevation_meters: 0.0,
    };
    let units = if building {
        vec![town_center]
    } else {
        Vec::new()
    };
    direct_world_layers(
        fixture::scene(0),
        &fixture::art(),
        &[],
        &[],
        &units,
        camera,
        0,
    )
    .into_iter()
    .filter_map(|layer| match layer {
        WorldLayer::Surface(face) => Some(face),
        _ => None,
    })
    .collect()
}

/// A building must leave every channel of the underlying ground intact.
pub(crate) fn assert_unchanged(plain: &[[u8; 4]], built: &[[u8; 4]]) {
    assert!(!plain.is_empty());
    for (index, pixel) in plain.iter().enumerate() {
        assert!(
            pixel[..3].iter().any(|&v| v != 0),
            "probe {index} samples native art"
        );
    }
    assert_eq!(plain, built);
}
