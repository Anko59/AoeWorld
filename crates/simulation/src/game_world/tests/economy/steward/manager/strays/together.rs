//! Many strays that ask for the same towns.
use super::*;

#[test]
fn strays_shut_in_on_one_ground_look_round_the_towns_once_between_them() {
    let looks = |strays: i32| {
        let (mut w, _, _) = two_towns();
        for y in 0..w.config().height_tiles {
            w.insert_building(
                PlayerId(0),
                BuildingKind::StoneWall,
                TileRect::from_xywh(50, y, 1, 1),
                true,
            )
            .unwrap();
        }
        for i in 0..strays {
            villager_at(&mut w, 10 + 2 * i, 10);
        }
        let ticks = 61 * w.config().tick_hz;
        advance(&mut w, ticks);
        pass(&mut w);
        assert_eq!(w.steward_strays_adopted(), 0);
        let counts = w.counters();
        assert_eq!(counts["stray_searches"], counts["stray_misses"]);
        (counts["stray_searches"], counts["stray_tiles"])
    };
    let ((alone, tiles), (all, shared)) = (looks(1), looks(6));
    assert_eq!(all, 6 * alone);
    // The other five only try the near corner of each of the two towns.
    assert_eq!(shared, tiles + 5 * 2 * alone);
}
