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
