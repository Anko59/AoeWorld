use super::*;
use crate::BuildingKind;
use aoe_core::{PlayerId, TileRect, WorldConfig};

fn beside_a_house() -> GameWorld {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    w.insert_building(
        PlayerId(1),
        BuildingKind::House,
        TileRect::from_xywh(98, 102, 30, 2),
        true,
    )
    .unwrap();
    w
}

fn centre(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn a_company_beside_a_wall_does_not_turn_square_to_its_way() {
    let w = beside_a_house();
    let route: Vec<_> = (101..=120).map(|x| centre(x, 101)).collect();
    let start = centre(100, 101);
    let (pushed, _) = w.roomy_vertices(UnitKind::Militia, start, &route, &mut 4096);
    for (ahead, (to, from)) in (1..).zip(pushed.iter().zip(&route)) {
        let aside = (to.y - from.y).abs() / 1024;
        assert!(aside <= ahead, "{aside} tiles aside, {ahead} ahead");
    }
    // Farther on the way it still takes the room there is.
    assert!(
        pushed.iter().any(|to| to.y <= centre(0, 97).y),
        "{pushed:?}"
    );
}
