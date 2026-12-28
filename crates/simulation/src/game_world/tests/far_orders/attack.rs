//! Far attack orders: edge targets, sealed pockets, and bounded repeat work.
use super::*;
use super::{center, wide_world};
use crate::UnitKind;
use aoe_map::{
    ENVIRONMENT_PAGE_SAMPLES, ElevationPage, FieldPyramid, PotentialBiomePage, PreparedEnvironment,
    PyramidLevel, Ratio, WaterPage, ordered_biome_page_root, ordered_page_root,
    ordered_water_page_root,
};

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
    let (mut elevations, mut waters, mut biomes) = (Vec::new(), Vec::new(), Vec::new());
    let (mut e_levels, mut w_levels, mut b_levels) = (Vec::new(), Vec::new(), Vec::new());
    let (mut axis, mut level) = (AXIS, 0_u8);
    loop {
        let side = axis as u8;
        let count = usize::from(axis) * usize::from(axis);
        let elevation = ElevationPage {
            level,
            x: 0,
            y: 0,
            width: side,
            height: side,
            geographic_height_centimeters: vec![0; count],
        };
        let mut ocean = vec![0; count];
        if level == 0 {
            for row in RING {
                for column in RING {
                    let edge = [row, column]
                        .iter()
                        .any(|&n| n < RING.start() + 2 || n > RING.end() - 2);
                    if edge {
                        ocean[row * usize::from(axis) + column] = 100;
                    }
                }
            }
        }
        let water = WaterPage {
            level,
            x: 0,
            y: 0,
            width: side,
            height: side,
            ocean_coverage_percent: ocean,
            inland_coverage_percent: vec![0; count],
        };
        let biome = PotentialBiomePage {
            level,
            x: 0,
            y: 0,
            width: side,
            height: side,
            potential_biome_class: vec![28; count],
        };
        let level_of = |root| PyramidLevel {
            samples_per_axis: axis,
            ordered_page_root: root,
        };
        e_levels.push(level_of(
            ordered_page_root(std::slice::from_ref(&elevation)).expect("elevation root"),
        ));
        w_levels.push(level_of(
            ordered_water_page_root(std::slice::from_ref(&water)).expect("water root"),
        ));
        b_levels.push(level_of(
            ordered_biome_page_root(std::slice::from_ref(&biome)).expect("biome root"),
        ));
        elevations.push(elevation);
        waters.push(water);
        biomes.push(biome);
        if axis == 1 {
            break;
        }
        axis = axis.div_ceil(2);
        level += 1;
    }
    let environment = PreparedEnvironment {
        samples_per_axis: AXIS,
        geographic_millimeters_per_sample: 1_000,
        page_samples: ENVIRONMENT_PAGE_SAMPLES,
        elevation: FieldPyramid { levels: e_levels },
        water: Some(FieldPyramid { levels: w_levels }),
        vegetation: Some(FieldPyramid { levels: b_levels }),
        historical_land_use: None,
        hydrology_evidence: None,
    };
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

fn militia(world: &mut GameWorld, player: u16, x: i32, y: i32) -> EntityId {
    world
        .spawn_kind(PlayerId(player), UnitKind::Militia, center(x, y))
        .expect("militia")
}

#[test]
fn a_far_attack_on_a_target_at_the_west_or_north_edge_is_accepted() {
    for (target, from) in [((2, 700), (1_700, 700)), ((700, 1), (700, 1_700))] {
        let mut world = wide_world();
        let attacker = militia(&mut world, 0, from.0, from.1);
        let victim = militia(&mut world, 1, target.0, target.1);
        assert_eq!(world.issue_attack(PlayerId(0), attacker, victim), Ok(()));
        let goal = world.movement_order(attacker).expect("walking").destination;
        let tile = goal.tile_floor();
        assert!(tile.x >= 0 && tile.y >= 0, "{tile:?}");
        assert!((tile.x - target.0).abs() <= 3 && (tile.y - target.1).abs() <= 3);
    }
}

#[test]
fn a_far_attack_from_a_sealed_pocket_is_rejected_not_walked() {
    let mut world = walled_world();
    let attacker = militia(&mut world, 0, 512, 512);
    let victim = militia(&mut world, 1, 800, 512);
    let error = world
        .issue_attack(PlayerId(0), attacker, victim)
        .expect_err("the pocket is a land of its own");
    assert_eq!(error, EconomyError::NoAttackPosition);
    assert!(world.movement_order(attacker).is_none());
    // A target inside the same pocket is reachable and accepted.
    let mut open = walled_world();
    let near = militia(&mut open, 0, 512, 512);
    let friend_foe = militia(&mut open, 1, 512, 400);
    assert_eq!(open.issue_attack(PlayerId(0), near, friend_foe), Ok(()));
}

fn far_attackers(count: i32) -> (GameWorld, Vec<EntityId>) {
    let mut world = wide_world();
    let mut ids = Vec::new();
    for row in 0..count {
        let attacker = militia(&mut world, 0, 100, 100 + 3 * row);
        let victim = militia(&mut world, 1, 1_700, 100 + 3 * row);
        world
            .issue_attack(PlayerId(0), attacker, victim)
            .expect("far attack");
        ids.push(attacker);
    }
    (world, ids)
}

#[test]
fn stale_and_first_far_searches_all_run_on_the_next_tick() {
    for stale in [true, false] {
        let (mut world, ids) = far_attackers(10);
        let old = TileCoord::new(0, 0);
        for id in &ids {
            let entry = world.combat.attackers.get_mut(id).expect("attacker");
            entry.far = stale.then_some(crate::game_world::combat::FarAttack {
                centre: old,
                destination: center(0, 0),
            });
            entry.repath_tick = 0;
        }
        world.advance();
        let searched = ids
            .iter()
            .filter(|id| {
                world.combat.attackers[*id]
                    .far
                    .is_some_and(|far| far.centre != old)
            })
            .count();
        assert_eq!(
            searched,
            ids.len(),
            "no attacker waits for another (stale {stale})"
        );
    }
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

#[test]
fn a_walled_pocket_across_a_chunk_edge_does_not_flood_the_mainland() {
    let mut world = wide_world();
    for wall in [
        TileRect::from_xywh(796, 496, 9, 1),
        TileRect::from_xywh(796, 504, 9, 1),
        TileRect::from_xywh(796, 497, 1, 7),
        TileRect::from_xywh(804, 497, 1, 7),
    ] {
        world.management_wall_changed(wall, true);
    }
    let seat = (EntityId(1), TileRect::from_xywh(80, 80, 4, 4));
    let worker = TileCoord::new(800, 500);
    let (owners, tiles) = world
        .domain_owners(PlayerId(0), &[seat], [worker].into_iter())
        .unwrap();
    assert!(owners.is_empty());
    assert!(tiles <= 20 * 32 * 32, "{tiles} tiles");
}
