//! Roads use ordinary construction, never movement collision.
use super::*;

#[test]
fn road_line_is_atomic_dark_age_buildable_and_nonblocking() {
    let (mut w, _, _) = village();
    let worker = w
        .spawn_villager(PlayerId(0), WorldPosition::new(80 * 1024, 80 * 1024))
        .unwrap();
    let stock = w.player_economy(PlayerId(0)).unwrap().stockpile;
    assert!(
        w.issue_build_wall(
            PlayerId(0),
            &[worker],
            BuildingKind::Road,
            TileCoord::new(80, 80),
            TileCoord::new(300, 80),
            false
        )
        .is_err()
    );
    assert_eq!(w.player_economy(PlayerId(0)).unwrap().stockpile, stock);
    let ids = w
        .issue_build_wall(
            PlayerId(0),
            &[worker],
            BuildingKind::Road,
            TileCoord::new(80, 80),
            TileCoord::new(84, 80),
            false,
        )
        .unwrap();
    assert_eq!(ids.len(), 5);
    assert!(w.tile_passable(TileCoord::new(82, 80)));
    assert!(
        w.issue_build(
            PlayerId(0),
            &[worker],
            BuildingKind::House,
            TileCoord::new(82, 80),
            false
        )
        .is_err()
    );
    for _ in 0..2000 {
        w.advance();
    }
    assert!(ids.iter().all(|id| w.building(*id).unwrap().is_complete()));
    assert_eq!(
        w.player_economy(PlayerId(0)).unwrap().stockpile.wood,
        stock.wood - 5
    );
}
