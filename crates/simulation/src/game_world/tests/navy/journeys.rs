use super::crossing::{banks, river};
use super::*;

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

fn loaded(world: &GameWorld) -> GameWorld {
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut loaded = river();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    loaded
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

#[test]
fn a_man_who_deserts_on_the_way_to_a_ship_does_not_end_the_voyage_of_the_rest() {
    let mut world = river();
    let (west, west_water, _, _) = banks(&world);
    // A realm with a building keeps a food store.
    let house = TileRect::from_xywh(west.x - 20, west.y - 6, 2, 2);
    world
        .insert_building(PlayerId(0), crate::BuildingKind::House, house, true)
        .unwrap();
    let boat = ship(&mut world, UnitKind::TransportShip, west_water, 0);
    let [first, last] = [6, 8].map(|back| {
        let tile = TileCoord::new(west.x - back, west.y);
        world.spawn_militia(PlayerId(0), at(tile)).unwrap()
    });
    world.issue_load(PlayerId(0), &[first, last], boat).unwrap();
    // Hungry enough for one of the two to leave: the newest.
    let bill = u64::from(world.food_upkeep(PlayerId(0)).0);
    let realm = world.economy.players.get_mut(&PlayerId(0)).unwrap();
    realm.stockpile.food = 0;
    realm.upkeep_hunger = bill * 8 + 24 * bill / 2;
    for _ in 0..800 {
        world.advance();
        if !world.transport_cargo(boat).is_empty() {
            break;
        }
    }
    assert_eq!(world.economy.soldiers_deserted, 1);
    assert!(world.unit(last).is_none_or(|_| world.is_deserter(last)));
    assert_eq!(world.transport_cargo(boat), &[first]);
}
