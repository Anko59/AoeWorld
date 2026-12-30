use super::*;

#[test]
fn local_edits_evict_the_same_perimeters_as_scanning_both_generations() {
    let points = Arc::new(Positions {
        inner: vec![],
        outer: vec![],
        contact_tiles: vec![],
        constrained: false,
    });
    let mut places = WorkPositions::default();
    let mut expected = Vec::new();
    let entries = places.entries.get_mut().unwrap();
    // Two generations with different maximum widths, including a site
    // promoted from the previous generation before the edits.
    for n in 0..5000 {
        let x = n % 103 - 10;
        let y = n / 103 - 10;
        let width = if n < 4096 { 1 + n % 19 } else { 1 };
        let key = (TileCoord::new(x, y), TileCoord::new(x + width, y + 3), 1);
        entries.insert(key, Arc::clone(&points));
        expected.push(key);
    }
    assert!(entries.get(&expected[18]).is_some());
    let areas = [
        TileRect::from_xywh(-8, -8, 1, 1),
        TileRect::from_xywh(28, -10, 1, 1),
        TileRect::from_xywh(31, 31, 3, 5),
        TileRect::from_xywh(92, 0, 1000, 200),
    ];
    places.invalidate_all(&areas);
    let entries = places.entries.get_mut().unwrap();
    for key @ (min, max, _) in expected {
        let keep = areas.iter().all(|area| {
            max.x + 1 < area.min.x
                || max.y + 1 < area.min.y
                || min.x - 2 >= area.max.x
                || min.y - 2 >= area.max.y
        });
        let kept =
            entries.current.sites.contains_key(&key) || entries.previous.sites.contains_key(&key);
        assert_eq!(kept, keep, "{key:?}");
    }
}
