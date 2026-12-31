//! What an open order costs while the map changes around it.
use super::*;

fn wall(world: &mut GameWorld, x: i32, y: i32) -> EntityId {
    let tile = TileRect::from_xywh(x, y, 1, 1);
    world
        .insert_building(PLAYER, BuildingKind::PalisadeWall, tile, true)
        .unwrap()
}

fn housed(world: &mut GameWorld) {
    let state = world.economy.players.get_mut(&PLAYER).unwrap();
    state.population_cap = 1000;
}

/// Twenty Barracks behind a wall with one gap, so their walks are searched.
fn walled() -> (GameWorld, Vec<EntityId>) {
    let mut world = plain();
    let sites = (0..20)
        .map(|i| build(&mut world, BuildingKind::Barracks, 400, 100 + 6 * i))
        .collect();
    for y in (80..240).filter(|y| !(150..154).contains(y)) {
        wall(&mut world, 450, y);
    }
    housed(&mut world);
    (world, sites)
}

fn raise(world: &mut GameWorld) {
    let mix = ArmyMix(vec![(MILITIA, 1000)]);
    world.issue_raise_army(PLAYER, at(500, 160), &mix).unwrap();
}

fn searches(world: &GameWorld) -> u64 {
    world.route_metrics.army_route_queries
}

fn second(world: &mut GameWorld) {
    let ticks = world.config().tick_hz;
    advance(world, ticks);
}

fn gate(world: &mut GameWorld) -> EntityId {
    let line = TileRect::from_xywh(600, 600, 4, 1);
    world
        .insert_building(PLAYER, BuildingKind::PalisadeGate, line, true)
        .unwrap()
}

/// One second of building, demolishing, paving and locking far away.
fn churn(world: &mut GameWorld, gate: EntityId, n: i32) {
    let house = build(world, BuildingKind::House, 700 + 4 * n, 700);
    if n % 2 == 0 {
        world.remove_building(house);
    }
    world.road_finished(TileCoord::new(700 + n, 650));
    world.set_gate_locked(PLAYER, gate, n % 2 == 0).unwrap();
    second(world);
}

#[test]
fn changes_elsewhere_cost_an_open_order_no_search() {
    let (mut world, sites) = walled();
    let gate = gate(&mut world);
    raise(&mut world);
    assert!(sites.iter().all(|&id| queued(&world, id) == 5));
    assert_eq!(searches(&world), 20);
    for n in 0..10 {
        churn(&mut world, gate, n);
        assert_eq!(searches(&world), 20, "second {n}");
    }
}

#[test]
fn a_producer_walled_in_is_noticed_and_priced_alone() {
    let (mut world, sites) = walled();
    raise(&mut world);
    for x in 399..=403 {
        for y in 99..=103 {
            if x == 399 || x == 403 || y == 99 || y == 103 {
                wall(&mut world, x, y);
            }
        }
    }
    second(&mut world);
    assert_eq!(searches(&world), 21);
    assert_eq!(queued(&world, sites[0]), 1);
    let report = &world.army_orders(PLAYER).0[0];
    assert_eq!(report.waits, aoe_core::ArmyWait::NoRoute);
    second(&mut world);
    assert_eq!(searches(&world), 21);
}

#[test]
fn a_place_without_a_way_is_not_searched_every_second() {
    let (mut world, sites) = walled();
    let gate = gate(&mut world);
    let mut ring = Vec::new();
    for x in 497..=503 {
        for y in 157..=163 {
            if x == 497 || x == 503 || y == 157 || y == 163 {
                ring.push(wall(&mut world, x, y));
            }
        }
    }
    raise(&mut world);
    assert!(sites.iter().all(|&id| queued(&world, id) == 0));
    assert_eq!(searches(&world), 20);
    for n in 0..9 {
        churn(&mut world, gate, n);
    }
    assert_eq!(searches(&world), 20);
    second(&mut world);
    second(&mut world);
    assert_eq!(searches(&world), 40);
    // A way that opens is found at a later try. The churn's houses reset
    // the housing given by hand.
    housed(&mut world);
    for id in ring {
        world.remove_building(id);
    }
    for _ in 0..10 {
        second(&mut world);
    }
    assert!(sites.iter().all(|&id| queued(&world, id) > 0));
}

#[test]
fn a_loaded_game_keeps_the_walks_it_had_priced() {
    let (mut world, _) = walled();
    raise(&mut world);
    // A second gap that the kept walks do not take.
    let tile = world.building_at_tile(TileCoord::new(450, 100)).unwrap();
    world.remove_building(tile);
    second(&mut world);
    let snapshot = world.snapshot([0; 32]).unwrap();
    let bytes = postcard::to_allocvec(&snapshot).unwrap();
    let snapshot = postcard::from_bytes(&bytes).unwrap();
    let mut loaded = GameWorld::new(world.config()).unwrap();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    let orders = |world: &GameWorld| {
        let mut hash = blake3::Hasher::new();
        world.economy.army_orders.hash(&mut hash);
        hash.finalize()
    };
    assert_eq!(orders(&loaded), orders(&world));
    for world in [&mut world, &mut loaded] {
        wall(world, 450, 151);
        second(world);
        second(world);
    }
    assert_eq!(orders(&loaded), orders(&world));
}

/// The slowest tick of the next second.
fn slowest_tick(world: &mut GameWorld) -> std::time::Duration {
    let ticks = (0..world.config().tick_hz).map(|_| {
        let start = std::time::Instant::now();
        advance(world, 1);
        start.elapsed()
    });
    ticks.max().unwrap()
}

/// Wall-clock cost of an open order with 100 producers on long walks past
/// three walls: the filling that places it, a second in which nothing closes,
/// and the second after the gap they all share narrows. Run it with
/// `--run-ignored only --no-capture`, in release for figures worth quoting.
#[test]
#[ignore = "an on-demand measurement of the order filling"]
fn open_order_fill_time() {
    let mut world = plain();
    for i in 0..100 {
        build(&mut world, BuildingKind::Barracks, 40, 40 + 6 * i);
    }
    for (x, gap) in [(250, 100), (500, 900), (750, 100)] {
        for y in (20..1000).filter(|y| !(gap..gap + 6).contains(y)) {
            wall(&mut world, x, y);
        }
    }
    housed(&mut world);
    let mix = ArmyMix(vec![(MILITIA, 100_000)]);
    let start = std::time::Instant::now();
    world.issue_raise_army(PLAYER, at(900, 500), &mix).unwrap();
    let first = start.elapsed();
    let filled = searches(&world);
    let mut steady: Vec<_> = (0..5)
        .map(|n| {
            build(&mut world, BuildingKind::House, 800 + 4 * n, 40);
            slowest_tick(&mut world)
        })
        .collect();
    steady.sort_unstable();
    let kept = searches(&world);
    // The last gap on the way closes to its southernmost tile.
    for y in 100..105 {
        wall(&mut world, 750, y);
    }
    let closed = slowest_tick(&mut world);
    println!(
        "first fill {first:?} ({filled} searches); steady second {:?} ({}); \
         after the gap narrows {closed:?} ({})",
        steady[2],
        kept - filled,
        searches(&world) - kept
    );
}
