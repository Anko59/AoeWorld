use super::*;
use crate::{BuildingKind, WorldConfig};
use aoe_core::{PlayerId, TileRect};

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

#[test]
fn a_shape_made_from_another_route_is_not_taken() {
    let mut w = beside_a_house();
    let ids: Vec<_> = (0..4)
        .map(|n| {
            w.spawn_kind(PlayerId(0), UnitKind::Militia, centre(100 + n, 100))
                .unwrap()
        })
        .collect();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        aoe_core::Formation::Line,
        centre(150, 108),
        false,
        false,
    )
    .unwrap();
    let leader = ids
        .iter()
        .copied()
        .find(|id| w.formations.get(id).is_some())
        .unwrap();
    let index = w.lookup[&leader];
    let order = w.units[index].order.unwrap();
    let route = VecDeque::from([centre(130, 101), centre(150, 108)]);
    let shape = |end: WorldPosition| Shape {
        end,
        waypoint: order.waypoint,
        length: 2,
        points: Some(vec![(0, order.waypoint), (2, end)]),
    };
    w.units[index].route = route.clone();
    let (mut group, place) = w.formations.take(&leader).unwrap();
    group.taut_end = None;
    let other = shape(centre(150, 109));
    assert!(w.take_shape(index, &mut group, order, &other).is_none());
    assert_eq!(group.taut_end, None, "it is shaped again next tick");
    let same = shape(centre(150, 108));
    let taken = w.take_shape(index, &mut group, order, &same).unwrap();
    assert_eq!(taken, [order.waypoint, centre(150, 108)]);
    assert_eq!(group.taut_end, Some(centre(150, 108)));
    w.formations.put(leader, group, place);
}
