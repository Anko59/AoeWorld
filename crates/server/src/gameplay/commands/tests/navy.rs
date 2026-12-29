use super::*;
use aoe_core::{PlayerId, TileCoord, WorldPosition};
use aoe_simulation::{BuildingKind, GameWorld, OfficeRank, UnitKind};

#[test]
fn ordering_an_empty_transport_to_a_shore_ferries_the_nearby_army() {
    let (mut world, _) = GameWorld::navy_offices_demo(Seed(7)).unwrap();
    let player = PlayerId(0);
    let dock = world
        .player_buildings_of(player, BuildingKind::Dock)
        .next()
        .unwrap()
        .footprint;
    let shore_y = dock.min.y + 28;
    let landing = (0..world.config().width_tiles - 1)
        .rev()
        .find_map(|x| {
            let at = TileCoord::new(x, shore_y);
            let east = TileCoord::new(x + 1, shore_y);
            let coast = matches!(world.terrain(), aoe_simulation::Terrain::Map { generator, .. }
                if generator.tile_at(east).is_some_and(|tile|
                    matches!(tile.water, aoe_map::WaterKind::Ocean)));
            (coast && world.tile_passable(at)).then_some(at)
        })
        .expect("a dry landing tile next to the sea");
    let tile = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let soldier = world
        .spawn_kind(player, UnitKind::Militia, tile(dock.min.x - 4, dock.min.y))
        .unwrap();
    let captain = world
        .spawn_kind(
            player,
            UnitKind::Captain,
            tile(dock.min.x - 3, dock.min.y + 2),
        )
        .unwrap();
    let transport = world
        .spawn_kind(
            player,
            UnitKind::TransportShip,
            tile(dock.max.x + 5, dock.min.y + 5),
        )
        .unwrap();
    assert!(world.tile_passable(landing));
    assert_eq!(world.captain_controller(soldier), Some(captain));
    assert_eq!(
        apply(
            &mut world,
            player,
            PendingAction::Unload {
                transport_id: transport,
                destination: landing
            }
        ),
        CommandResult::Accepted,
    );
    assert!(
        world
            .office_held_by(OfficeRank::Skipper, transport)
            .is_some()
    );
    let mut boarded = false;
    for _ in 0..1_400 {
        world.advance();
        boarded |= world.transport_cargo(transport).contains(&captain);
        if world.navy_passengers_landed() == 2 {
            break;
        }
    }
    assert!(boarded);
    assert!(world.transport_cargo(transport).is_empty());
    assert_eq!(world.navy_passengers_landed(), 2);
    assert_eq!(world.captain_controller(soldier), Some(captain));
}

#[test]
fn a_mixed_load_keeps_the_company_on_the_passenger_manifest() {
    let (mut world, _) = GameWorld::navy_offices_demo(Seed(7)).unwrap();
    let player = PlayerId(0);
    let dock = world
        .player_buildings_of(player, BuildingKind::Dock)
        .next()
        .unwrap()
        .footprint;
    let tile = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let soldier = world
        .spawn_kind(player, UnitKind::Militia, tile(dock.min.x - 4, dock.min.y))
        .unwrap();
    let captain = world
        .spawn_kind(
            player,
            UnitKind::Captain,
            tile(dock.min.x - 3, dock.min.y + 2),
        )
        .unwrap();
    let transport = world
        .spawn_kind(
            player,
            UnitKind::TransportShip,
            tile(dock.max.x + 5, dock.min.y + 5),
        )
        .unwrap();
    assert_eq!(world.captain_controller(soldier), Some(captain));
    let load = PendingAction::Load {
        unit_ids: vec![soldier, captain],
        transport_id: transport,
    };
    assert_eq!(apply(&mut world, player, load), CommandResult::Accepted);
    for _ in 0..1400 {
        world.advance();
        if world.transport_cargo(transport).len() == 2 {
            break;
        }
    }
    assert!(world.transport_cargo(transport).contains(&captain));
    assert!(world.transport_cargo(transport).contains(&soldier));
    assert_eq!(world.captain_controller(soldier), Some(captain));
}
