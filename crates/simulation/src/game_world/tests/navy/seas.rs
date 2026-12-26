//! Bodies of water that never meet: the region layer over water refuses a
//! ship's route between them before any search, and never one within either.
use super::*;
use aoe_map::{FieldPyramid, PyramidLevel, WaterPage, ordered_water_page_root};

/// Water east of x = 150, and a lake in 40..70 x 40..70, land between.
fn wet(x: u16, y: u16) -> bool {
    x >= 150 || ((40..70).contains(&x) && (40..70).contains(&y))
}

/// Two seas, west of x = 100 and east of x = 150, land between. Each is a
/// comb: two-tile lanes, one land row apart, joined by a column at the map
/// edge, so every chunk holds many regions, more than a bounded proof could
/// run dry, as a real coast does.
fn two_seas(x: u16, y: u16) -> bool {
    let lane = y % 3 != 2;
    (x < 100 && (lane || x < 2)) || (x >= 150 && (lane || x >= 254))
}

/// A 256-tile map with the sea and the lake, and a wet tile in each.
fn sea_and_lake() -> (GameWorld, TileCoord, TileCoord) {
    let world = water_world(wet);
    let (sea, lake) = (TileCoord::new(200, 128), TileCoord::new(55, 55));
    assert_wet(&world, &[sea, lake]);
    (world, sea, lake)
}

fn assert_wet(world: &GameWorld, tiles: &[TileCoord]) {
    for &tile in tiles {
        assert!(
            world
                .unit_tile_passable(UnitKind::FishingShip, tile, &|| false)
                .unwrap()
        );
    }
}

/// A 256-tile map whose water is exactly `wet`, at full resolution.
fn water_world(wet: fn(u16, u16) -> bool) -> GameWorld {
    let (mut package, pages, _) = economy::fixture::flat_fixture(true);
    package.request.requested_side_meters = 15_360;
    let mut water = Vec::new();
    let mut levels = Vec::new();
    for level in 0..=8 {
        let axis = 256_u16 >> level;
        let mut level_pages = Vec::new();
        for py in 0..axis.div_ceil(64) {
            for px in 0..axis.div_ceil(64) {
                let side = axis.min(64) as u8;
                let ocean = (0..u16::from(side) * u16::from(side))
                    .map(|i| {
                        let x = (px * 64 + i % u16::from(side)) << level;
                        let y = (py * 64 + i / u16::from(side)) << level;
                        if wet(x, y) { 100 } else { 0 }
                    })
                    .collect();
                level_pages.push(WaterPage {
                    level,
                    x: px,
                    y: py,
                    width: side,
                    height: side,
                    ocean_coverage_percent: ocean,
                    inland_coverage_percent: vec![0; usize::from(side).pow(2)],
                });
            }
        }
        levels.push(PyramidLevel {
            samples_per_axis: axis,
            ordered_page_root: ordered_water_page_root(&level_pages).unwrap(),
        });
        water.extend(level_pages);
    }
    package.environment.water = Some(FieldPyramid { levels });
    let package = MapPackage::with_prepared_environment(
        1,
        package.request,
        Vec::new(),
        package.projection,
        package.provenance,
        package.environment,
    )
    .unwrap();
    GameWorld::from_prepared_map(package, pages, water, Vec::new(), Vec::new()).unwrap()
}

fn searches(world: &GameWorld) -> u64 {
    world
        .order_diagnostics
        .demand
        .iter()
        .map(|d| d.route_searches)
        .sum()
}

#[test]
fn a_ship_is_refused_a_route_to_another_body_of_water_without_a_search() {
    let (mut world, sea, lake) = sea_and_lake();
    assert!(world.naval_route_disconnected(sea, lake));
    assert!(world.naval_route_disconnected(lake, sea));
    let boat = ship(&mut world, UnitKind::FishingShip, sea, 0);
    let before = searches(&world);
    assert!(world.issue_task_move(boat, at(lake)).is_err());
    assert_eq!(searches(&world), before, "the region layer answers alone");
}

#[test]
fn a_ship_still_plans_within_its_own_body_of_water() {
    let (mut world, sea, lake) = sea_and_lake();
    let along = TileCoord::new(sea.x + 30, sea.y + 60);
    let across = TileCoord::new(lake.x + 10, lake.y - 10);
    assert!(!world.naval_route_disconnected(sea, along));
    assert!(!world.naval_route_disconnected(lake, across));
    let boat = ship(&mut world, UnitKind::FishingShip, sea, 0);
    assert_eq!(world.issue_task_move(boat, at(along)), Ok(true));
}

#[test]
fn a_ship_is_refused_a_route_between_two_large_seas_without_a_search() {
    let mut world = water_world(two_seas);
    let (west, east) = (TileCoord::new(50, 129), TileCoord::new(200, 129));
    assert_wet(&world, &[west, east]);
    assert!(world.naval_route_disconnected(east, west));
    let boat = ship(&mut world, UnitKind::FishingShip, east, 0);
    let before = searches(&world);
    assert!(world.issue_task_move(boat, at(west)).is_err());
    assert_eq!(searches(&world), before, "the region layer answers alone");
    let north = TileCoord::new(west.x, 30);
    assert!(!world.naval_route_disconnected(west, north));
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

#[test]
fn a_fish_in_another_body_of_water_stays_refused_while_the_regions_prove_it() {
    let (mut world, sea, lake) = sea_and_lake();
    let player = PlayerId(0);
    let area = (sea.x.div_euclid(32), sea.y.div_euclid(32));
    // What `note_ship_search_limit` keeps once the water regions prove it.
    world
        .economy
        .fish_out_of_reach
        .insert((player, 7, area), (sea, lake));
    world
        .economy
        .fish_out_of_reach
        .insert((player, 8, area), (sea, sea));
    assert!(world.fish_out_of_reach(player, 7, sea));
    assert!(!world.fish_out_of_reach(player, 8, sea), "joined water");
    assert!(!world.fish_out_of_reach(player, 7, lake), "another area");
    // No timeout: game time alone changes nothing.
    let ticks = 121 * world.config().tick_hz;
    advance(&mut world, ticks);
    assert!(world.fish_out_of_reach(player, 7, sea));
}

/// Land closes the way east with a bay open to the west: a wall at
/// 120..130 and two arms reaching west to x = 60.
fn bay(x: u16, y: u16) -> bool {
    let wall = (120..130).contains(&x) && (20..236).contains(&y);
    let arm = (20..26).contains(&y) || (230..236).contains(&y);
    !(wall || arm && (60..130).contains(&x))
}

/// The search steered for the tile nearest the goal: a ship sailed to the end
/// of the bay, then all the way back out of it.
#[test]
fn a_ship_sails_round_a_bay_and_never_into_it() {
    let mut world = water_world(bay);
    let (west, east) = (TileCoord::new(30, 128), TileCoord::new(220, 128));
    assert_wet(&world, &[west, east, TileCoord::new(90, 128)]);
    let boat = ship(&mut world, UnitKind::FishingShip, west, 0);
    world.issue_task_move(boat, at(east)).unwrap();
    for _ in 0..900 * world.config().tick_hz {
        world.advance();
        let tile = world.unit(boat).unwrap().position.tile_floor();
        assert!(
            !((70..120).contains(&tile.x) && (30..226).contains(&tile.y)),
            "in the bay at {tile:?}"
        );
        if tile == east {
            break;
        }
    }
    assert_eq!(world.unit(boat).unwrap().position.tile_floor(), east);
    assert!(world.route_metrics.ship_courses > 0);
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

#[test]
fn a_transport_lands_its_men_beside_an_idle_ship_in_the_berth() {
    let mut world = water_world(west_shore);
    let open =
        |world: &GameWorld, kind, tile| world.unit_tile_passable(kind, tile, &|| false).unwrap();
    let land = (20..60)
        .flat_map(|y| (0..40).map(move |x| TileCoord::new(x, y)))
        .find(|&t| {
            open(&world, UnitKind::Villager, t)
                && (-1..=1).all(|dy| {
                    open(
                        &world,
                        UnitKind::TransportShip,
                        TileCoord::new(t.x + 1, t.y + dy),
                    )
                })
        })
        .expect("a dry bank with three berths");
    let berth = TileCoord::new(land.x + 1, land.y);
    let far = TileCoord::new(land.x + 12, land.y);
    assert_wet(&world, &[berth, far]);
    let idle = ship(&mut world, UnitKind::TransportShip, berth, 0);
    let boat = ship(&mut world, UnitKind::TransportShip, far, 0);
    let passenger = world.spawn_villager(PlayerId(0), at(land)).unwrap();
    assert!(world.restore_embarked(passenger, boat));
    world.issue_unload(PlayerId(0), boat, land).unwrap();
    for _ in 0..3_000 {
        world.advance();
        if world.transport_cargo(boat).is_empty() {
            break;
        }
    }
    assert!(world.unit(idle).unwrap().hp > 0);
    assert!(world.transport_cargo(boat).is_empty(), "still aboard");
    assert!(!world.embarked(passenger));
}
