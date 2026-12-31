use super::*;

pub(in crate::game_world::tests::economy) fn river_width(
    horizontal: bool,
    span: std::ops::Range<usize>,
) -> GameWorld {
    river_coverage(horizontal, span, 100)
}

pub(super) fn river_coverage(
    horizontal: bool,
    span: std::ops::Range<usize>,
    coverage: u8,
) -> GameWorld {
    river_lane(horizontal, span, coverage, None)
}

pub(super) fn river_lane(
    horizontal: bool,
    span: std::ops::Range<usize>,
    coverage: u8,
    cross: Option<usize>,
) -> GameWorld {
    river_sized(horizontal, span, coverage, cross, 3_840)
}

pub(in crate::game_world::tests::economy) fn river_sized(
    horizontal: bool,
    span: std::ops::Range<usize>,
    coverage: u8,
    cross: Option<usize>,
    side_meters: u64,
) -> GameWorld {
    rivers_sized(horizontal, &[span], coverage, cross, side_meters)
}

/// Rivers side by side, each across the whole map.
pub(super) fn rivers_sized(
    horizontal: bool,
    spans: &[std::ops::Range<usize>],
    coverage: u8,
    cross: Option<usize>,
    side_meters: u64,
) -> GameWorld {
    let (mut package, _, _) = fixture::flat_fixture(true);
    package.request.requested_side_meters = side_meters;
    let mut ocean = vec![0; 64 * 64];
    for (i, sample) in ocean.iter_mut().enumerate() {
        let (x, y) = (i % 64, i / 64);
        let (along, across) = if horizontal { (x, y) } else { (y, x) };
        if spans.iter().any(|span| span.contains(&along)) && cross.is_none_or(|row| row == across) {
            *sample = coverage;
        }
    }
    let (mut environment, elevation, water, vegetation) =
        crate::game_world::tests::far_orders::flat_pages(ocean, 0, vec![28; 64 * 64]);
    environment.geographic_millimeters_per_sample =
        package.environment.geographic_millimeters_per_sample;
    let package = MapPackage::with_prepared_environment(
        1,
        package.request,
        Vec::new(),
        package.projection,
        package.provenance,
        environment,
    )
    .unwrap();
    GameWorld::from_prepared_map(package, elevation, water, vegetation, Vec::new()).unwrap()
}

/// Remove procedural resources so focused terrain tests have known free sites.
pub(in crate::game_world::tests::economy) fn clear_nodes(world: &mut GameWorld, rect: TileRect) {
    if let Terrain::Map { generator, overlay } = &mut world.terrain {
        for y in rect.min.y..rect.max.y {
            for x in rect.min.x..rect.max.x {
                if let Some(node) = generator.object_at(TileCoord::new(x, y)) {
                    overlay
                        .deplete(generator, node.id, node.initial_amount)
                        .unwrap();
                }
            }
        }
    }
}
