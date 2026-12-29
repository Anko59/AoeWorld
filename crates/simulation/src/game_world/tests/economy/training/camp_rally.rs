//! A gather point on a camp or mill that is finished when a villager comes out.

use super::spent_rally::{rallied, train};
use super::*;

/// Room for a building of two by two tiles near `from`, with free tiles all round.
fn room_near(world: &GameWorld, from: TileCoord) -> TileRect {
    (2_i32..8)
        .flat_map(|r| (-r..=r).flat_map(move |y| (-r..=r).map(move |x| (x, y))))
        .map(|(x, y)| TileRect::from_xywh(from.x + x, from.y + y, 2, 2))
        .find(|rect| {
            (-1..3).all(|y| {
                (-1..3).all(|x| world.tile_free(TileCoord::new(rect.min.x + x, rect.min.y + y)))
            })
        })
        .expect("room for the building")
}

/// The gather point of a village on a finished `building` beside a node of `kind`.
fn rallied_to(building: BuildingKind, kind: ResourceKind) -> (GameWorld, EntityId, TileRect) {
    let (mut world, center, node) = rallied(kind);
    let site = room_near(&world, node.tile);
    let id = world
        .insert_building(PlayerId(0), building, site, true)
        .unwrap();
    world
        .issue_set_rally(PlayerId(0), center, crate::RallyTarget::Building(id))
        .unwrap();
    (world, center, site)
}

#[test]
fn a_new_villager_works_beside_a_finished_camp() {
    for (camp, kind) in [
        (BuildingKind::LumberCamp, ResourceKind::Wood),
        (BuildingKind::MiningCamp, ResourceKind::Gold),
        (BuildingKind::Mill, ResourceKind::Food),
    ] {
        let (mut world, center, _) = rallied_to(camp, kind);
        let trained = train(&mut world, center);
        assert_eq!(world.gathering_kind(trained), Some(kind), "{camp:?}");
    }
}
