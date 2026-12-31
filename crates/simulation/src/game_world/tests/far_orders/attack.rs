//! Far attack orders: edge targets, sealed pockets, and bounded repeat work.
use super::center;
use super::*;

const AXIS: u16 = 64;
/// A sixteenth of the other maps: its lands are worked out in a moment.
const SMALL: i32 = 1_024;
/// Two samples of water, 32 tiles, along the border of the sample block
/// `RING` seal a land pocket of 320 x 320 tiles around tile (512, 512). A
/// short search reads 64 regions of 32 x 32 tiles, so it cannot prove this.
const RING: std::ops::RangeInclusive<usize> = 20..=43;

/// Flat barren ground with a sealed pocket enclosed by water, and its lands
/// as the server prepares them for every map.
fn walled_world() -> GameWorld {
    let axis = usize::from(AXIS);
    let mut ocean = vec![0; axis * axis];
    for row in RING {
        for column in RING {
            if [row, column]
                .iter()
                .any(|&n| n < RING.start() + 2 || n > RING.end() - 2)
            {
                ocean[row * axis + column] = 100;
            }
        }
    }
    let (environment, elevations, waters, biomes) = flat_pages(ocean, 0, vec![BARREN; axis * axis]);
    let generator = MapChunkGenerator::new([0; 32], 0, SMALL)
        .with_prepared_elevation(
            Ratio::new(1, 1).expect("compression"),
            &environment,
            elevations,
        )
        .expect("flat elevation")
        .with_prepared_water(&environment, waters)
        .expect("wall coverage")
        .with_prepared_biomes(&environment, biomes)
        .expect("barren biome");
    let side = SMALL / aoe_map::CHUNK_TILES;
    let chunks = (0..side * side)
        .map(|at| generator.prepare_static_navigation_chunk(at % side, at / side, &|| false))
        .collect::<Result<_, _>>()
        .expect("chunks");
    generator.install_static_navigation(chunks).expect("lands");
    let config = WorldConfig::new(SMALL, SMALL, Seed(0)).expect("config");
    let mut world = GameWorld::new(config).expect("world");
    world.terrain = Terrain::Map {
        generator,
        overlay: ResourceOverlay::default(),
    };
    world
}

#[test]
fn a_capture_shares_one_region_walk_and_rejects_the_seatless_island() {
    use crate::BuildingKind::{House, TownCenter};
    let mut world = walled_world();
    let giver = PlayerId(0);
    let winner = PlayerId(1);
    let town = |w: &mut GameWorld, owner, x, y| {
        w.insert_building(owner, TownCenter, TileRect::from_xywh(x, y, 4, 4), true)
            .unwrap()
    };
    let seat = town(&mut world, giver, 80, 80);
    let other = town(&mut world, giver, 80, 900);
    town(&mut world, winner, 60, 80);
    let mut houses = Vec::new();
    for (x, y, owner) in [(836, 68, winner), (484, 484, giver)] {
        for i in 0..64 {
            let at = TileRect::from_xywh(x + (i % 8) * 3, y + (i / 8) * 3, 2, 2);
            let house = world.insert_building(giver, House, at, true).unwrap();
            houses.push((house, owner));
        }
    }
    let worker = world.spawn_villager(giver, center(859, 80)).unwrap();
    let islander = world.spawn_villager(giver, center(508, 490)).unwrap();
    let passed = world
        .transfer_domain(seat, winner, &mut Vec::new())
        .unwrap();
    assert_eq!((passed.buildings, passed.people), (65, 1));
    assert_eq!(world.building(other).unwrap().player, giver);
    for (house, owner) in houses {
        assert_eq!(world.building(house).unwrap().player, owner);
    }
    assert_eq!(world.unit(worker).unwrap().player, winner);
    assert_eq!(world.unit(islander).unwrap().player, giver);
    // A corridor of 25 chunks plus its halo, the island endpoint and
    // the other seat. Even a single flood of the mainland would fail.
    let tiles = world.counters()["capture_ground_tiles"];
    assert!((1..=100 * 32 * 32).contains(&tiles), "{tiles} tiles");
}

#[test]
fn ground_labelled_before_the_clock_leaves_a_capture_little_to_label() {
    use crate::BuildingKind::{House, StoneWall, TownCenter};
    let capture = |prepare: bool, walled: bool| {
        let mut world = walled_world();
        let town = |w: &mut GameWorld, owner, x, y| {
            w.insert_building(owner, TownCenter, TileRect::from_xywh(x, y, 4, 4), true)
                .unwrap()
        };
        let seat = town(&mut world, PlayerId(0), 80, 80);
        town(&mut world, PlayerId(0), 80, 900);
        town(&mut world, PlayerId(1), 60, 80);
        let houses: Vec<_> = [(836, 68), (84, 700)]
            .into_iter()
            .map(|(x, y)| {
                let at = TileRect::from_xywh(x, y, 2, 2);
                world.insert_building(PlayerId(0), House, at, true).unwrap()
            })
            .collect();
        if prepare {
            world.label_handover_ground(&|| false);
        }
        // A wall built afterwards, round the far house of the second column.
        for step in (0..if walled { 8 } else { 0 }).flat_map(|i| [(i, 0), (i, 7), (0, i), (7, i)]) {
            let at = TileRect::from_xywh(81 + step.0, 697 + step.1, 1, 1);
            let _ = world.insert_building(PlayerId(1), StoneWall, at, true);
        }
        let passed = world
            .transfer_domain(seat, PlayerId(1), &mut Vec::new())
            .unwrap();
        let owners: Vec<_> = houses
            .iter()
            .map(|&id| world.building(id).unwrap().player)
            .collect();
        (
            passed.buildings,
            owners,
            world.counters()["capture_ground_tiles"],
        )
    };
    let (cold, ready) = (capture(false, false), capture(true, false));
    assert_eq!((cold.0, &cold.1), (ready.0, &ready.1));
    assert!(cold.2 > 0);
    assert!(ready.2 * 10 < cold.2, "{} after {}", ready.2, cold.2);
    let (cold, ready) = (capture(false, true), capture(true, true));
    assert_eq!((cold.0, &cold.1), (ready.0, &ready.1));
}

#[test]
fn an_island_seat_costs_only_its_own_chunk_for_a_mainland_claim() {
    let world = walled_world();
    let mainland = (EntityId(1), TileRect::from_xywh(80, 496, 4, 4));
    let island = (EntityId(2), TileRect::from_xywh(496, 496, 4, 4));
    let house = TileCoord::new(752, 496);
    let resolve = |seats: &[_]| {
        world
            .domain_owners(PlayerId(0), seats, [house].into_iter())
            .unwrap()
    };
    let (alone, tiles) = resolve(&[mainland]);
    let (both, with_island) = resolve(&[mainland, island]);
    assert_eq!(alone[&house], mainland.0);
    assert_eq!(both, alone);
    assert_eq!(with_island, tiles + 32 * 32);
}
