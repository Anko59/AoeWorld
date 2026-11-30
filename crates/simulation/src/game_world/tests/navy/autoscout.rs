//! Ship auto-scout explores one connected water body and ignores sealed water.
use super::*;
const HALF: i32 = 12;

/// A centre whose whole `(2 * HALF + 1)` square is open water.
fn open_water(world: &GameWorld) -> TileCoord {
    let wet = |x, y| {
        world
            .unit_tile_passable(UnitKind::Galley, TileCoord::new(x, y), &|| false)
            .unwrap()
    };
    for y in HALF + 2..120 {
        for x in HALF + 2..world_width(world) - HALF - 2 {
            if (-HALF..=HALF).all(|dy| (-HALF..=HALF).all(|dx| wet(x + dx, y + dy))) {
                return TileCoord::new(x, y);
            }
        }
    }
    panic!("prepared coast needs an open water square");
}

fn world_width(world: &GameWorld) -> i32 {
    world.config().width_tiles
}

#[test]
fn only_warships_and_transports_may_auto_scout_and_manual_orders_cancel_it() {
    let mut w = coast();
    let c = open_water(&w);
    let fisher = ship(&mut w, UnitKind::FishingShip, c, 0);
    assert_eq!(
        w.issue_auto_scout(PlayerId(0), fisher, true),
        Err(EconomyError::WrongUnitKind)
    );
    let galley = ship(&mut w, UnitKind::Galley, c, 0);
    assert_eq!(
        w.issue_auto_scout(PlayerId(1), galley, true),
        Err(EconomyError::NotOwner)
    );
    w.issue_auto_scout(PlayerId(0), galley, true).unwrap();
    w.issue_stop(PlayerId(0), galley).unwrap();
    assert!(!w.unit(galley).unwrap().auto_scout);
}
