//! DE's Dark Age palisade gate uses a four by one footprint.
use super::buildings::{finish, set_stock, villager_at};
use super::*;

#[test]
fn an_open_gate_and_the_unit_standing_on_it_survive_a_save() {
    let (mut world, _, _) = village();
    set_stock(&mut world, 1000, 1000, 0, 1000);
    let worker = villager_at(&mut world, 99, 100);
    let id = world
        .issue_build(
            PlayerId(0),
            &[worker],
            BuildingKind::PalisadeGate,
            TileCoord::new(100, 100),
            false,
        )
        .unwrap();
    finish(&mut world, id, 700);
    world.advance();
    let on_gate = WorldPosition::from_tile_center(TileCoord::new(101, 100)).unwrap();
    world.issue_move(worker, on_gate).unwrap();
    advance(&mut world, 200);
    assert_eq!(
        world.unit(worker).unwrap().position.tile_floor(),
        TileCoord::new(101, 100)
    );
    assert!(world.building(id).unwrap().gate_open);
    let (restored, report) =
        super::super::snapshot_roundtrip::roundtrip(&world, super::super::world());
    assert_eq!(
        (report.units_lost, report.buildings_lost),
        (0, 0),
        "{report:?}"
    );
    assert!(restored.building(id).unwrap().gate_open);
    assert!(
        restored.tile_passable(TileCoord::new(101, 100)),
        "the open gate is walkable"
    );
    assert_eq!(
        restored.unit(worker).unwrap().position.tile_floor(),
        TileCoord::new(101, 100),
        "the unit on the gate is still there"
    );
}

#[test]
fn the_last_body_of_a_crowd_can_open_a_gate_and_its_conversion_closes_it() {
    let mut game = world();
    let rect = aoe_core::TileRect::from_xywh(98, 99, 4, 1);
    let query = aoe_core::TileRect::from_xywh(96, 97, 8, 5);
    for n in 0..40 {
        let tile = TileCoord::new(96 + n % 8, 96 + n / 8);
        if tile.y != 99 {
            let at = WorldPosition::from_tile_center(tile).unwrap();
            game.spawn_militia(PlayerId(1), at).unwrap();
        }
    }
    let near = WorldPosition::from_tile_center(TileCoord::new(98, 101)).unwrap();
    let id = game.spawn_militia(PlayerId(0), near).unwrap();
    assert!(game.gate_wanted_open(query, rect, Some(PlayerId(0))));
    assert!(!game.gate_wanted_open(query, rect, None));
    assert!(game.convert_unit(id, PlayerId(1), &mut Vec::new()));
    assert!(!game.gate_wanted_open(query, rect, Some(PlayerId(0))));
    let middle = WorldPosition::from_tile_center(TileCoord::new(100, 99)).unwrap();
    let id = game.spawn_militia(PlayerId(1), middle).unwrap();
    assert!(game.gate_wanted_open(query, rect, None));
    game.kill_unit(game.lookup[&id]);
    assert!(!game.gate_wanted_open(query, rect, None));
}
