use super::*;
use crate::game_world::navy::channel::river_world;
use aoe_map::{GroundMaterial, WaterKind};

pub(super) fn river() -> GameWorld {
    river_width(10 * 256)
}

fn river_width(width_units: u16) -> GameWorld {
    river_channels(width_units, false)
}

pub(super) fn river_channels(width_units: u16, separate_stream: bool) -> GameWorld {
    river_world(width_units, separate_stream, false)
}

#[test]
fn transport_carries_a_land_army_from_the_west_bank_to_the_east_bank() {
    let mut world = river();
    let (west, west_water, east_water, east) = banks(&world);
    assert!(west.x < 128 && east.x > 128);
    let transport = ship(&mut world, UnitKind::TransportShip, west_water, 0);
    let mut army = Vec::new();
    for _ in 0..3 {
        army.push(world.spawn_militia(PlayerId(0), at(west)).unwrap());
    }
    assert_eq!(
        world.issue_move(army[0], at(west_water)),
        Err(GameWorldError::InvalidPosition)
    );
    world.issue_load(PlayerId(0), &army, transport).unwrap();
    world.issue_move(transport, at(east_water)).unwrap();
    for _ in 0..400 {
        world.advance();
        let unit = world.unit(transport).unwrap();
        assert!(
            world
                .unit_tile_passable(UnitKind::FishingShip, unit.position.tile_floor(), &|| false)
                .unwrap()
        );
        if !unit.moving && !unit.planning {
            break;
        }
    }
    assert_eq!(world.unit(transport).unwrap().position, at(east_water));
    assert_eq!(world.transport_cargo(transport), army.as_slice());
    world.issue_unload(PlayerId(0), transport, east).unwrap();
    assert!(world.transport_cargo(transport).is_empty());
    for id in army {
        let unit = world.unit(id).unwrap();
        assert_eq!(unit.position, at(east));
        assert!(unit.hp > 0 && unit.position.tile_floor().x > 128);
        assert!(world.unit_visible_to(PlayerId(0), id));
        assert!(
            world
                .query(TileRect::from_xywh(east.x, east.y, 1, 1))
                .0
                .iter()
                .any(|unit| unit.id == id)
        );
        assert_eq!(
            world.issue_move(id, at(east_water)),
            Err(GameWorldError::InvalidPosition)
        );
    }
}

#[test]
fn buildings_stand_on_dry_ground_never_on_shallows() {
    let world = river_width(2 * 256);
    let Terrain::Map { generator, .. } = world.terrain() else {
        unreachable!()
    };
    let is_ford = |x: i32, y: i32| {
        generator
            .tile_at(TileCoord::new(x, y))
            .is_some_and(|t| t.material == GroundMaterial::Ford && t.passable)
    };
    let origin = (30..210)
        .find(|&y| {
            let all_ford = (128..130).all(|x| (y..y + 2).all(|y| is_ford(x, y)));
            let dry =
                (120..122).all(|x| (y..y + 2).all(|y| world.tile_passable(TileCoord::new(x, y))));
            all_ford && dry
        })
        .expect("a two-tile ford beside dry ground");
    let player = PlayerId(0);
    assert_eq!(
        world.validate_building_placement(player, BuildingKind::House, TileCoord::new(128, origin)),
        Err(EconomyError::InvalidFootprint),
        "a house on shallows is refused"
    );
    // A footprint with a single shallow tile is refused too.
    assert_eq!(
        world.validate_building_placement(player, BuildingKind::House, TileCoord::new(127, origin)),
        Err(EconomyError::InvalidFootprint)
    );
    assert_eq!(
        world.validate_building_placement(player, BuildingKind::House, TileCoord::new(120, origin)),
        Ok(())
    );
    // Gates sit in walls, which cross fords: a horizontal gate over one is fine.
    let (gx, gy) = (30..210)
        .flat_map(|y| (100..150).map(move |x| (x, y)))
        .find(|&(x, y)| {
            (x..x + 4).any(|x| is_ford(x, y))
                && (x..x + 4).all(|x| world.tile_passable(TileCoord::new(x, y)))
        })
        .expect("a passable row of four tiles with a ford");
    assert_eq!(
        world.validate_building_placement(
            player,
            BuildingKind::PalisadeGate,
            TileCoord::new(gx, gy)
        ),
        Ok(())
    );
}

pub(super) fn banks(world: &GameWorld) -> (TileCoord, TileCoord, TileCoord, TileCoord) {
    (20..230)
        .find_map(|y| {
            let wet = (110..146)
                .filter(|&x| {
                    let Terrain::Map { generator, .. } = world.terrain() else {
                        unreachable!()
                    };
                    generator
                        .tile_at(TileCoord::new(x, y))
                        .is_some_and(|tile| tile.water == WaterKind::River)
                })
                .collect::<Vec<_>>();
            let (&first, &last) = (wet.first()?, wet.last()?);
            let west = TileCoord::new(first - 1, y);
            let east = TileCoord::new(last + 1, y);
            (first < 128
                && last > 128
                && world.tile_passable(west)
                && world.tile_passable(east)
                && (first..=last).all(|x| {
                    world
                        .unit_tile_passable(UnitKind::TransportShip, TileCoord::new(x, y), &|| {
                            false
                        })
                        .unwrap()
                }))
            .then_some((
                west,
                TileCoord::new(first, y),
                TileCoord::new(last, y),
                east,
            ))
        })
        .expect("river needs a clear crossing between two passable dry banks")
}

#[test]
fn passengers_stay_aboard_their_ship_through_a_save() {
    let mut world = river();
    let (west, west_water, east_water, east) = banks(&world);
    let transport = ship(&mut world, UnitKind::TransportShip, west_water, 0);
    let army: Vec<_> = (0..3)
        .map(|_| world.spawn_militia(PlayerId(0), at(west)).unwrap())
        .collect();
    world.issue_load(PlayerId(0), &army, transport).unwrap();
    world.issue_move(transport, at(east_water)).unwrap();
    for _ in 0..400 {
        world.advance();
        let unit = world.unit(transport).unwrap();
        if !unit.moving && !unit.planning {
            break;
        }
    }
    assert_eq!(world.transport_cargo(transport), army.as_slice());
    let (mut restored, report) =
        crate::game_world::tests::snapshot_roundtrip::roundtrip(&world, river());
    assert_eq!(
        (report.units_lost, report.buildings_lost),
        (0, 0),
        "{report:?}"
    );
    assert_eq!(restored.transport_cargo(transport), army.as_slice());
    restored.issue_unload(PlayerId(0), transport, east).unwrap();
    for id in army {
        assert_eq!(restored.unit(id).unwrap().position, at(east));
    }
}
