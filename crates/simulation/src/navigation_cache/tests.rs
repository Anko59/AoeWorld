use super::*;
use aoe_map::Path;

const AREA: TileRect = TileRect::new(TileCoord::new(0, 0), TileCoord::new(4, 4));

fn path(x: i32) -> MovementOutcome {
    MovementOutcome::Path(Path {
        tiles: vec![TileCoord::new(x, 0)],
        cost: 0,
    })
}

#[test]
fn full_cache_eviction_does_not_scan_thousands_of_unrelated_routes() {
    let mut cache = NavigationCache::default();
    let origin = TileCoord::new(0, 0);
    for x in 0..MAX_NAVIGATION_CACHE_ENTRIES as i32 + 32 {
        cache.insert(
            (false, aoe_core::PlayerId(0)),
            origin,
            TileCoord::new(x, 0),
            32,
            AREA,
            path(x),
        );
    }
    assert_eq!(cache.entry_count(), MAX_NAVIGATION_CACHE_ENTRIES);
    assert!(
        cache
            .get(
                (false, aoe_core::PlayerId(0)),
                origin,
                TileCoord::new(0, 0),
                32
            )
            .is_none()
    );
    assert!(
        cache
            .get(
                (false, aoe_core::PlayerId(0)),
                origin,
                TileCoord::new(32, 0),
                32
            )
            .is_some()
    );
    assert!(
        cache.eviction_candidates <= 32,
        "eviction inspected {} entries for 32 replacements",
        cache.eviction_candidates
    );
}

#[test]
fn cache_profiles_keep_player_gate_permissions_separate() {
    let mut cache = NavigationCache::default();
    let from = TileCoord::new(0, 0);
    let to = TileCoord::new(1, 0);
    cache.insert((false, aoe_core::PlayerId(0)), from, to, 32, AREA, path(1));
    assert!(
        cache
            .get((false, aoe_core::PlayerId(1)), from, to, 32)
            .is_none()
    );
    assert!(
        cache
            .peek((false, aoe_core::PlayerId(1)), from, to, 32)
            .is_none()
    );
    cache.insert(
        (false, aoe_core::PlayerId(1)),
        from,
        to,
        32,
        AREA,
        MovementOutcome::Unreachable,
    );
    assert_eq!(
        cache.get((false, aoe_core::PlayerId(0)), from, to, 32),
        Some((path(1), 32))
    );
    assert_eq!(
        cache.get((false, aoe_core::PlayerId(1)), from, to, 32),
        Some((MovementOutcome::Unreachable, 32))
    );
}
