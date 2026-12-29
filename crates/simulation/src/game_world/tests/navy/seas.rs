//! Bodies of water that never meet: the region layer over water refuses a
//! ship's route between them before any search, and never one within either.
use super::*;

fn assert_wet(world: &GameWorld, tiles: &[TileCoord]) {
    for &tile in tiles {
        assert!(
            world
                .unit_tile_passable(UnitKind::FishingShip, tile, &|| false)
                .unwrap()
        );
    }
}

fn searches(world: &GameWorld) -> u64 {
    world
        .order_diagnostics
        .demand
        .iter()
        .map(|d| d.route_searches)
        .sum()
}

/// Two seas meeting at one corner: (127, 127) and (128, 128) touch, both
/// orthogonal neighbours of the step are land.
fn corner_seas(x: u16, y: u16) -> bool {
    (x < 128 && y < 128) || (x >= 128 && y >= 128)
}

/// A ship never steps diagonally between two land corners, so the water
/// regions must not join two seas there: on the owner's Asia game ships
/// flooded about 4.75M tiles for goals the regions called reachable (#1378).
#[test]
fn seas_meeting_only_at_a_corner_are_two_bodies_of_water() {
    let mut world = water_world(corner_seas);
    let (north_west, south_east) = (TileCoord::new(60, 60), TileCoord::new(190, 190));
    assert_wet(&world, &[north_west, south_east]);
    assert!(world.naval_route_disconnected(north_west, south_east));
    assert!(world.naval_route_disconnected(south_east, north_west));
    let boat = ship(&mut world, UnitKind::FishingShip, north_west, 0);
    let before = searches(&world);
    assert!(world.issue_task_move(boat, at(south_east)).is_err());
    assert_eq!(searches(&world), before, "the region layer answers alone");
}

/// Land west of x = 20, open sea everywhere else.
fn west_shore(x: u16, _: u16) -> bool {
    x >= 20
}

#[test]
fn a_loaded_transport_sails_to_a_far_shore_and_lands_its_passenger() {
    let mut world = water_world(west_shore);
    let open =
        |world: &GameWorld, kind, tile| world.unit_tile_passable(kind, tile, &|| false).unwrap();
    let land = (20..60)
        .flat_map(|y| (0..40).map(move |x| TileCoord::new(x, y)))
        .find(|&t| {
            open(&world, UnitKind::Villager, t)
                && !open(&world, UnitKind::TransportShip, t)
                && open(
                    &world,
                    UnitKind::TransportShip,
                    TileCoord::new(t.x + 1, t.y),
                )
        })
        .expect("a dry bank beside the sea");
    let far = TileCoord::new(land.x + 200, land.y + 100);
    assert_wet(&world, &[far]);
    let boat = ship(&mut world, UnitKind::TransportShip, far, 0);
    let passenger = world.spawn_villager(PlayerId(0), at(land)).unwrap();
    assert!(world.restore_embarked(passenger, boat));
    assert_eq!(world.issue_unload(PlayerId(0), boat, land), Ok(()));
    for _ in 0..900 * world.config().tick_hz {
        world.advance();
        if world.transport_cargo(boat).is_empty() {
            break;
        }
    }
    assert!(world.transport_cargo(boat).is_empty());
    assert!(!world.embarked(passenger));
}
