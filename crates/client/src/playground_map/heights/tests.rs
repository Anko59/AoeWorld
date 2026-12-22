use super::parse_bounds;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn height_probe_fifo_reuses_entries_and_evicts_old_coordinates_on_repeated_sweeps() {
    let mut probes = std::collections::BTreeMap::new();
    let mut order = std::collections::VecDeque::new();
    for _ in 0..3 {
        for x in 0..24 {
            super::remember_probe(&mut probes, &mut order, (x, 0), (0, 1), 8);
            super::remember_probe(&mut probes, &mut order, (x, 0), (2, 3), 8);
            assert!(probes.len() <= 8);
            assert_eq!(order.len(), probes.len());
            assert_eq!(probes[&(x, 0)], (2, 3));
        }
        assert_eq!(
            probes.keys().copied().collect::<Vec<_>>(),
            (16..24).map(|x| (x, 0)).collect::<Vec<_>>()
        );
    }
}

#[wasm_bindgen_test]
fn compact_bounds_decoder_keeps_identity_integer_range_and_order_checks() {
    let bounds = |hash: &str, min: &str, max: &str| {
        format!(
            r#"{{"content_hash":"{hash}","minimum_height_level":{min},"maximum_height_level":{max}}}"#
        )
    };
    assert_eq!(
        parse_bounds(&bounds("map", "-32768", "32767"), "map").unwrap(),
        (-32768, 32767)
    );
    for (hash, min, max) in [
        ("other", "0", "1"),
        ("map", "2", "1"),
        ("map", "-32769", "0"),
        ("map", "0", "32768"),
        ("map", "0.5", "1"),
        ("map", "null", "1"),
        ("map", "\"0\"", "1"),
    ] {
        assert!(parse_bounds(&bounds(hash, min, max), "map").is_err());
    }
    assert!(parse_bounds(r#"{"content_hash":"map"}"#, "map").is_err());
    assert!(parse_bounds(r#"["map",0,1]"#, "map").is_err());
}

#[wasm_bindgen_test]
fn a_distant_peak_does_not_expand_a_flat_view_but_unprobed_land_stays_covered() {
    use super::{
        CHUNK_TILES, Camera, TileRect, projection::projected_subscription,
        visible_tiles_for_height_bounds,
    };
    let camera = Camera {
        center: [128., 128.],
        viewport: [800., 600.],
        zoom: 2.,
        focus_elevation_meters: 0.,
    };
    let config = aoe_core::WorldConfig::new(256, 256, aoe_core::Seed(7)).unwrap();
    let whole = TileRect::from_xywh(64, 64, 128, 128);
    let mut probes = std::collections::BTreeMap::new();
    let region = |probes: &_| projected_subscription(camera, config, whole, probes);
    assert_eq!(region(&probes), whole);
    let first = 64 / CHUNK_TILES;
    let last = 191 / CHUNK_TILES;
    for x in first..=last {
        for y in first..=last {
            probes.insert((x, y), (0, 0));
        }
    }
    let flat = visible_tiles_for_height_bounds(camera, config, 0., Some((0, 0)));
    assert_eq!(region(&probes), flat);
    assert!(flat.width() < whole.width());
    probes.remove(&(first, first));
    let partial = region(&probes);
    assert_eq!(partial.min, whole.min);
    assert_eq!(partial.max, flat.max);
}

#[wasm_bindgen_test]
fn a_flat_view_can_shrink_with_only_the_probes_the_loader_requests() {
    use super::{
        Camera, candidate_chunks, projection::projected_subscription,
        visible_tiles_for_height_bounds,
    };
    let camera = Camera {
        center: [128., 128.],
        viewport: [1920., 1080.],
        zoom: 1.,
        focus_elevation_meters: 0.,
    };
    let config = aoe_core::WorldConfig::new(256, 256, aoe_core::Seed(7)).unwrap();
    let bounds = (0, 100);
    let whole = visible_tiles_for_height_bounds(camera, config, 0., Some(bounds));
    let flat = visible_tiles_for_height_bounds(camera, config, 0., Some((0, 0)));
    let probes = candidate_chunks(camera, config, bounds, super::MAX_HEIGHT_PROBES)
        .into_iter()
        .map(|key| (key, (0, 0)))
        .collect();
    assert!(flat.width() < whole.width());
    let visible = projected_subscription(camera, config, whole, &probes);
    assert_eq!(visible, flat);
}
