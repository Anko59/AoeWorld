//! Twenty before a wall: those in reach strike, and shut the gap behind them.
use super::*;
use crate::{BuildingKind, UnitKind};
use aoe_core::{PlayerId, Seed, TileRect, WorldConfig};

const FOE: PlayerId = PlayerId(1);
/// The ground just outside the wall.
const SOUTH: i32 = 101 * 1024;
const FRONT: i32 = SOUTH + 213;
const SECOND: i32 = SOUTH + 788;
const MIDDLE: i32 = 103 * 1024 + 512;

/// A wall with a soldier before it at each end of a gap, and a second row that
/// strikes over the gap, `missing` of its men short of a full one.
fn before_the_wall(missing: i32) -> (GameWorld, EntityId) {
    let config = WorldConfig::new(256, 256, Seed(1)).unwrap();
    let mut w = GameWorld::new(config).unwrap();
    w.set_fog_disabled(true);
    let mut wall = Vec::new();
    for x in 97..=110 {
        let tile = TileRect::from_xywh(x, 100, 1, 1);
        let part = w.insert_building(FOE, BuildingKind::StoneWall, tile, true);
        wall.push(part.unwrap());
    }
    for n in -5..=5_i32 {
        let x = MIDDLE + n * 473;
        if n.abs() == 5 {
            soldier(&mut w, x, FRONT);
        }
        if n < 0 || n >= missing {
            soldier(&mut w, x, SECOND);
        }
    }
    (w, wall[6])
}

fn soldier(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    w.spawn_kind(PlayerId(0), UnitKind::Militia, WorldPosition::new(x, y))
        .unwrap()
}

fn asks(w: &GameWorld, id: EntityId, wall: EntityId) -> bool {
    let goal = Goal::Building(w.building(wall).unwrap().footprint);
    let gap = WorldPosition::new(MIDDLE, FRONT);
    let unit = w.unit(id).unwrap();
    assert!(w.contact_unclaimed(id, gap), "nobody stands in the gap");
    w.closed_off(&unit, &goal, gap)
}

#[test]
fn a_gap_behind_a_full_second_row_is_no_place_for_the_man_behind_it() {
    let (mut w, wall) = before_the_wall(0);
    let behind = soldier(&mut w, MIDDLE + 200, SECOND + 480);
    assert!(asks(&w, behind, wall));
    // Whoever is in the pocket walks along it.
    let inside = soldier(&mut w, MIDDLE - 900, FRONT);
    assert!(!asks(&w, inside, wall));
}

#[test]
fn a_gap_with_an_opening_in_the_second_row_is_a_place() {
    let (mut w, wall) = before_the_wall(3);
    let behind = soldier(&mut w, MIDDLE - 700, SECOND + 480);
    assert!(!asks(&w, behind, wall));
}
