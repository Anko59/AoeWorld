use super::*;

#[test]
fn a_town_center_foundation_opens_its_arches_only_on_completion() {
    let mut world = super::super::far_orders::wide_world();
    let footprint = aoe_core::TileRect::from_xywh(64, 64, 4, 4);
    let tc = world
        .insert_building(PlayerId(0), BuildingKind::TownCenter, footprint, false)
        .unwrap();
    for y in 64..68 {
        for x in 64..68 {
            assert!(world.tile_passable(TileCoord::new(x, y)));
        }
    }
    let builder = super::buildings::villager_beside(&mut world, 64, 66);
    world.building_mut(tc).unwrap().work_total = 6;
    world.issue_construct(PlayerId(0), &[builder], tc).unwrap();
    world.advance();
    assert_eq!(world.building(tc).unwrap().work_done, 3);
    assert!(!world.building(tc).unwrap().is_complete());
    for y in 64..68 {
        for x in 64..68 {
            assert!(!world.tile_passable(TileCoord::new(x, y)));
        }
    }
    world.advance();
    assert!(world.building(tc).unwrap().is_complete());
    for y in 64..68 {
        for x in 64..68 {
            assert_eq!(
                world.tile_passable(TileCoord::new(x, y)),
                !(x < 66 && y < 66)
            );
        }
    }
}
