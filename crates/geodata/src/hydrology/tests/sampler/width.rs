//! A river is drawn by importance: the width follows discharge, from a narrow
//! stream at the smallest kept discharge to a wide river, on every map size
//! (the cutoff itself scales with compression, the width mapping does not).

use super::*;

#[test]
fn coarse_offcentre_rivers_rasterize_as_continuous_lines() {
    let directory = TestDirectory::new();
    let mut sampler = sampler(&directory, 4326);
    sampler.axis = 17;
    sampler.ocean = vec![0; 17 * 17];
    sampler.river_cells = vec![None; 17 * 17];
    sampler.tiles.clear();
    sampler.lakes = vector_dataset(
        &directory.path("dry.gpkg"),
        "lakes",
        OGRwkbGeometryType::wkbPolygon,
    );
    let (pages, _) = sampler.pages().expect("off-centre line on dry ground");
    let page = &pages[0];
    for x in 4..13 {
        assert!(
            (6..10).any(|y| page.kind[y * 17 + x] == HydrologyKind::River as u8),
            "off-centre river missing at column {x}"
        );
    }
}
