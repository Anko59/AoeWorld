use super::crossing::{banks, river};
use super::*;

#[test]
fn an_attack_move_cancels_pending_boarding() {
    let mut world = river();
    let (west, _, east_water, _) = banks(&world);
    let inland = TileCoord::new(west.x - 4, west.y);
    let boat = ship(&mut world, UnitKind::TransportShip, east_water, 0);
    let passenger = world.spawn_militia(PlayerId(0), at(inland)).unwrap();
    world.issue_load(PlayerId(0), &[passenger], boat).unwrap();
    assert!(!world.economy.transport_journeys.is_empty());
    world.issue_attack_move(passenger, at(inland)).unwrap();
    assert!(world.economy.transport_journeys.is_empty());
    advance(&mut world, 800);
    assert!(world.transport_cargo(boat).is_empty());
}

#[test]
fn boarding_chooses_a_shore_reachable_by_the_ship_instead_of_the_nearest_disconnected_stream() {
    let mut world = super::crossing::river_channels(10 * 256, true);
    let (land, water, main_bank) = (30..210)
        .find_map(|y| {
            let Terrain::Map { generator, .. } = world.terrain() else {
                unreachable!()
            };
            let wet = |x| {
                generator
                    .tile_at(TileCoord::new(x, y))
                    .is_some_and(|t| t.water == aoe_map::WaterKind::River)
            };
            let small_end = (110..121).filter(|x| wet(*x)).max()?;
            let main_start = (121..136).find(|x| wet(*x))?;
            let land = TileCoord::new(small_end + 1, y);
            (main_start - small_end >= 4
                && world.tile_passable(land)
                && world
                    .unit_tile_passable(UnitKind::TransportShip, TileCoord::new(128, y), &|| false)
                    .ok()?)
            .then_some((land, TileCoord::new(128, y), main_start))
        })
        .expect("two disconnected streams with a clear dry strip");
    let boat = ship(&mut world, UnitKind::TransportShip, water, 0);
    let passenger = world.spawn_militia(PlayerId(0), at(land)).unwrap();
    world.issue_load(PlayerId(0), &[passenger], boat).unwrap();
    for _ in 0..800 {
        world.advance();
        if !world.transport_cargo(boat).is_empty() {
            break;
        }
    }
    assert_eq!(world.transport_cargo(boat), &[passenger]);
    assert!(world.unit(boat).unwrap().position.tile_floor().x >= main_bank - 2);
}

#[test]
fn a_second_group_called_to_the_ship_joins_the_first() {
    let mut world = river();
    let (west, _, east_water, _) = banks(&world);
    let inland = TileCoord::new(west.x - 4, west.y);
    let boat = ship(&mut world, UnitKind::TransportShip, east_water, 0);
    let first = world.spawn_militia(PlayerId(0), at(inland)).unwrap();
    let second = world.spawn_militia(PlayerId(0), at(inland)).unwrap();
    world.issue_load(PlayerId(0), &[first], boat).unwrap();
    world.issue_load(PlayerId(0), &[second], boat).unwrap();
    advance(&mut world, 1_200);
    assert_eq!(world.transport_cargo(boat), &[first, second]);
}

#[test]
fn a_group_called_on_another_shore_does_not_wait_for_the_first() {
    let mut world = river();
    let (west, _, east_water, east) = banks(&world);
    let boat = ship(&mut world, UnitKind::TransportShip, east_water, 0);
    let far = TileCoord::new(west.x - 4, west.y);
    let near = TileCoord::new(east.x + 4, east.y);
    let left = world.spawn_militia(PlayerId(0), at(far)).unwrap();
    let called = world.spawn_militia(PlayerId(0), at(near)).unwrap();
    world.issue_load(PlayerId(0), &[left], boat).unwrap();
    world.issue_load(PlayerId(0), &[called], boat).unwrap();
    advance(&mut world, 1_200);
    assert_eq!(world.transport_cargo(boat), &[called]);
}

#[test]
fn a_death_on_the_way_does_not_leave_the_others_ashore() {
    let mut world = river();
    let (west, _, east_water, _) = banks(&world);
    let inland = TileCoord::new(west.x - 4, west.y);
    let boat = ship(&mut world, UnitKind::TransportShip, east_water, 0);
    let lost = world.spawn_militia(PlayerId(0), at(inland)).unwrap();
    let left = world.spawn_militia(PlayerId(0), at(inland)).unwrap();
    world.issue_load(PlayerId(0), &[lost, left], boat).unwrap();
    advance(&mut world, 2);
    assert!(world.transport_cargo(boat).is_empty());
    world.kill_unit(world.lookup[&lost]);
    advance(&mut world, 1_200);
    assert_eq!(world.transport_cargo(boat), &[left]);
}

fn loaded(world: &GameWorld) -> GameWorld {
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut loaded = river();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    loaded
}

#[test]
fn after_a_load_a_ship_still_takes_the_people_called_to_it_aboard() {
    let mut world = river();
    let (west, _, east_water, _) = banks(&world);
    let inland = TileCoord::new(west.x - 4, west.y);
    let boat = ship(&mut world, UnitKind::TransportShip, east_water, 0);
    let first = world.spawn_militia(PlayerId(0), at(inland)).unwrap();
    let second = world.spawn_militia(PlayerId(0), at(inland)).unwrap();
    world
        .issue_load(PlayerId(0), &[first, second], boat)
        .unwrap();
    advance(&mut world, 10);
    assert!(world.transport_cargo(boat).is_empty());
    let mut loaded = loaded(&world);
    advance(&mut loaded, 1_200);
    assert_eq!(loaded.transport_cargo(boat), &[first, second]);
}

#[test]
fn after_a_load_a_ship_still_lands_its_people() {
    let mut world = river();
    let (west, west_water, _, east) = banks(&world);
    let boat = ship(&mut world, UnitKind::TransportShip, west_water, 0);
    let soldier = world.spawn_militia(PlayerId(0), at(west)).unwrap();
    world.issue_load(PlayerId(0), &[soldier], boat).unwrap();
    assert_eq!(world.transport_cargo(boat), &[soldier]);
    world.issue_unload(PlayerId(0), boat, east).unwrap();
    advance(&mut world, 10);
    assert_eq!(world.transport_cargo(boat), &[soldier]);
    let mut loaded = loaded(&world);
    advance(&mut loaded, 1_200);
    assert!(loaded.transport_cargo(boat).is_empty());
    let landed = loaded.unit(soldier).unwrap().position.tile_floor();
    assert!(landed.x >= east.x - 1, "{landed:?}, shore {east:?}");
}
