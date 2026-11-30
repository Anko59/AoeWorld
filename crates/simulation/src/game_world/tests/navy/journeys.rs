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
