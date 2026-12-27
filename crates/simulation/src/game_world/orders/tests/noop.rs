use super::*;
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}
fn world() -> GameWorld {
    GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap()
}

#[test]
fn a_near_goal_plain_move_keeps_the_route_but_drops_queued_waypoints() {
    let mut w = world();
    let id = w.spawn_unit(PlayerId(0), at(20, 20)).unwrap();
    w.issue_move(id, at(100, 20)).unwrap();
    w.issue_queued_move(id, at(140, 20)).unwrap();
    for _ in 0..8 {
        w.advance();
    }
    let order = w.movement_order(id);
    assert_eq!(w.issue_move(id, at(101, 20)), Ok(true));
    assert_eq!(w.movement_order(id), order);
    assert!(!w.move_queues.contains_key(&id));
}

#[test]
fn a_retained_move_reselects_a_contact_reserved_by_a_new_task() {
    let mut w = world();
    let id = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(20, 20))
        .unwrap();
    let other = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(20, 30))
        .unwrap();
    let goal = at(100, 20);
    w.issue_move(id, goal).unwrap();
    assert_eq!(w.movement_order(id).unwrap().destination, goal);
    w.issue_task_move(other, goal).unwrap();
    assert!(w.destination_point_reserved(goal, id));
    w.issue_move(id, goal).unwrap();
    let contact = w.movement_order(id).unwrap().destination;
    assert_ne!(
        contact, goal,
        "the old arrival contact is no longer available"
    );
    assert!(!w.destination_point_reserved(contact, id));
}

#[test]
fn nearby_interaction_contacts_remain_distinct_but_exact_repeats_keep_progress() {
    let mut w = world();
    let id = w.spawn_unit(PlayerId(0), at(20, 20)).unwrap();
    w.issue_task_move(id, at(100, 20)).unwrap();
    for _ in 0..8 {
        w.advance();
    }
    let before = w.canonical_hash();
    w.issue_task_move(id, at(100, 20)).unwrap();
    assert_eq!(w.canonical_hash(), before);
    w.issue_task_move(id, at(101, 20)).unwrap();
    assert_eq!(w.movement_order(id).unwrap().destination, at(101, 20));
}

#[test]
fn repeated_goal_orders_replay_with_one_and_four_workers() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut w = world();
                let trips: Vec<_> = (0..128)
                    .map(|i| {
                        let id = w
                            .spawn_kind(
                                PlayerId(0),
                                UnitKind::Militia,
                                at(20 + (i % 16) * 3, 20 + (i / 16) * 3),
                            )
                            .unwrap();
                        let goal = at(180 + (i % 16) * 3, 110 + (i / 16) * 3);
                        w.issue_move(id, goal).unwrap();
                        (id, goal)
                    })
                    .collect();
                let mut hashes = Vec::new();
                for tick in 0..60 {
                    if tick % 10 == 0 {
                        for &(id, goal) in &trips {
                            w.issue_move(id, goal).unwrap();
                        }
                    }
                    w.advance();
                    hashes.push(w.canonical_hash());
                }
                hashes
            })
    };
    assert_eq!(run(1), run(4));
}

#[test]
fn shared_order_locations_preserve_the_original_issuer_file_and_line() {
    let mut w = world();
    let id = w.spawn_unit(PlayerId(0), at(20, 20)).unwrap();
    let goal = at(100, 20);
    assert_eq!(w.retained_memory_bytes()["order_diagnostics"], 0);
    w.issue_move(id, goal).unwrap();
    w.with_order_issuer(OrderIssuer::Steward, |w| {
        let first = line!() + 1;
        w.demand_accepted(id, goal);
        let second = line!() + 1;
        w.demand_attempt(id, goal);
        let source = format!("steward -> steward | {0}:{first} -> {0}:{second}", file!());
        assert_eq!(w.order_redundancy_sources()[&source].near_reissues, 1);
    });
    assert!(w.retained_memory_bytes()["order_diagnostics"] > 0);
    assert_eq!(w.last_order_tick(id), Some(w.tick().0));
    assert_eq!(w.last_order_issuer(id), Some(OrderIssuer::Steward));
    w.forget_order_demand(id);
    assert_eq!(w.last_order_tick(id), None);
    assert_eq!(w.last_order_issuer(id), None);
}
