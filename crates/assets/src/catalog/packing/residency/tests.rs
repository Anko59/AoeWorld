use super::*;

#[test]
fn a_full_native_cache_evicts_old_frames_and_protects_visible_frames() {
    let mut cache = FrameCache::new(8, 1, 10).unwrap();
    for key in 0..1024 {
        assert!(
            cache
                .reserve(key, [60, 60], false, true)
                .unwrap()
                .placement
                .is_some()
        );
    }
    let first = cache.lookup(0).unwrap();
    let victim = cache.lookup(1).unwrap();
    cache.begin_frame(&[0]);
    let next = cache.reserve(1024, [60, 60], true, true).unwrap();
    assert_eq!(next.evicted, vec![1]);
    assert_eq!(next.placement, Some(victim));
    assert_eq!(cache.lookup(0), Some(first));
    assert_eq!(cache.lookup(1), None);
    assert_eq!(cache.len(), 1024);
}

#[test]
fn cache_pressure_defers_new_cells_without_evicting_current_pixels() {
    let mut cache = FrameCache::new(8, 1, 10).unwrap();
    let full = cache
        .reserve(1, [2044, 2044], true, true)
        .unwrap()
        .placement
        .unwrap();
    let deferred = cache.reserve(2, [1, 1], true, true).unwrap();
    assert_eq!(deferred.placement, None);
    assert!(deferred.evicted.is_empty());
    assert_eq!(cache.lookup(1), Some(full));
    assert_eq!(cache.lookup(2), None);
    for _ in 0..3 {
        cache.begin_frame(&[]);
    }
    let next = cache.reserve(2, [1, 1], true, true).unwrap();
    assert_eq!(next.evicted, vec![1]);
    assert!(next.placement.is_some());
    assert_eq!(cache.lookup(1), None);
}

#[test]
fn visible_cache_cells_survive_fragmentation_and_partial_evictions_are_reported() {
    let mut cache = FrameCache::new(8, 1, 10).unwrap();
    cache.reserve(1, [60, 60], false, true).unwrap();
    cache.reserve(2, [60, 60], false, true).unwrap();
    cache.begin_frame(&[1]);
    let deferred = cache.reserve(3, [2044, 2044], true, true).unwrap();
    assert_eq!(deferred.placement, None);
    assert_eq!(deferred.evicted, vec![2]);
    assert!(cache.lookup(1).is_some());
    assert_eq!(cache.lookup(2), None);
}

#[test]
fn native_frame_cache_rejects_invalid_budgets_and_sizes_before_mutation() {
    for (base, pairs, limit) in [(7, 1, 64), (9, 1, 64), (8, 0, 64), (62, 2, 64), (8, 1, 257)] {
        assert!(FrameCache::new(base, pairs, limit).is_err());
    }
    let mut cache = FrameCache::new(8, 1, 10).unwrap();
    for size in [[0, 1], [1, 0], [2045, 1], [1, 2045]] {
        assert!(cache.reserve(1, size, true, true).is_err());
        assert_eq!(cache.len(), 0);
    }
}

#[test]
fn atlas_growth_waits_for_renderer_permission_and_prefetch_never_expands_it() {
    let mut cache = FrameCache::new(8, 1, 14).unwrap();
    let old = cache
        .reserve(1, [2044; 2], true, true)
        .unwrap()
        .placement
        .unwrap();
    let blocked = cache.reserve(2, [1; 2], true, false).unwrap();
    assert!(blocked.placement.is_none());
    assert!(blocked.evicted.is_empty());
    assert_eq!(cache.layer_count(), 10);
    let prefetch = cache.reserve(2, [1; 2], false, true).unwrap();
    assert!(prefetch.placement.is_none());
    assert_eq!(cache.layer_count(), 10);
    let admitted = cache.reserve(2, [1; 2], true, true).unwrap();
    assert_eq!(admitted.placement.unwrap().page, 10);
    assert_eq!(cache.layer_count(), 12);
    assert_eq!(cache.lookup(1), Some(old));
}

#[test]
fn padded_cells_fit_the_page_and_never_overlap_across_rows() {
    assert_eq!(tile_size([1, 1]), Ok([32, 32]));
    assert_eq!(tile_size([61, 61]), Ok([80, 72]));
    assert_eq!(tile_size([256; 2]), Ok([272, 264]));
    assert_eq!(tile_size([2044, 2044]), Ok([2048, 2048]));
    assert!(tile_size([1, u16::MAX]).is_err());
    let mut cache = FrameCache::new(8, 1, 10).unwrap();
    let mut occupied = vec![false; COLS * ROWS];
    let mut placed = 0;
    for id in 0..800 {
        let size = [[60, 60], [61, 61], [83, 55], [31, 67]][id as usize % 4];
        let result = cache.reserve(id, size, true, false).unwrap();
        assert!(result.evicted.is_empty());
        let Some(p) = result.placement else { break };
        assert_eq!(p.page, 8);
        let x = p.x - GUTTER;
        let y = p.y - GUTTER;
        assert_eq!((x % COLUMN, y % ROW), (0, 0));
        let [w, h] = tile_size(size).unwrap();
        assert!(x + w <= PAGE_SIDE && y + h <= PAGE_SIDE);
        for row in y / ROW..(y + h) / ROW {
            for col in x / COLUMN..(x + w) / COLUMN {
                let key = usize::from(row) * COLS + usize::from(col);
                assert!(!std::mem::replace(&mut occupied[key], true));
            }
        }
        placed += 1;
    }
    assert!(placed > 500, "only {placed} frames fit a pair");
}

#[test]
fn reusing_a_cold_rectangle_rechecks_its_age_and_newly_protected_pixels() {
    let mut cache = FrameCache::new(8, 1, 10).unwrap();
    for key in [1, 2, 3, 4] {
        cache.reserve(key, [1020; 2], true, false).unwrap();
    }
    let old = cache.lookup(1).unwrap();
    let pinned = cache.lookup(2).unwrap();
    for _ in 0..16 {
        cache.begin_frame(&[]);
    }
    let first = cache.reserve(5, [1017; 2], true, false).unwrap();
    assert_eq!(first.evicted, [1]);
    let new = first.placement.unwrap();
    assert_eq!((new.page, new.x, new.y), (old.page, old.x, old.y));
    assert_eq!([new.width, new.height], [1017; 2]);
    cache.protect(&[2]);
    let second = cache.reserve(6, [1020; 2], true, false).unwrap();
    assert_eq!(second.evicted, [3]);
    assert_eq!(cache.lookup(2), Some(pinned));
    assert_eq!(cache.lookup(5), Some(new));
}
