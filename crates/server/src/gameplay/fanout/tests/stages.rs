//! The build reports its wall stages, and the split passes build what one pass builds.
use super::*;
use aoe_core::{Seed, TileCoord, TileRect, WorldConfig, WorldPosition};
use aoe_simulation::GameWorld;

#[test]
fn the_build_reports_each_stage_and_the_slowest_join_branch() {
    use crate::gameplay_match::stats::phases::NAMES;

    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let primary = world.spawn_unit(PlayerId(0), at(20, 20)).unwrap();
    world.spawn_unit(PlayerId(1), at(60, 20)).unwrap();
    let views = [View {
        session_id: 1,
        subscription: Subscription {
            revision: 1,
            region: TileRect::new(TileCoord::new(0, 0), TileCoord::new(256, 256)),
            unit_zoom: true,
        },
        vision: None,
        fog_disabled: None,
        everything: false,
        viewer: PlayerId(0),
        primary,
        ai: false,
        watch_towns: false,
        rebuild: true,
    }];
    let built = build(&world, &[], &views, &Changed::default(), (None, 1)).unwrap();

    // Five stage slots: viewers, frame, nearby, sessions, observations.
    let [viewers, frame, nearby, sessions, observations] = built.phases;
    let _ = (sessions, observations);
    let branches = [("viewers", viewers), ("frame", frame), ("nearby", nearby)];
    let slowest = built.slowest_join_branch();
    let largest = branches.iter().map(|(_, took)| *took).max().unwrap();
    assert_eq!(
        branches
            .iter()
            .find(|(name, _)| *name == slowest)
            .map(|(_, took)| *took),
        Some(largest),
        "the slowest join branch must be the largest of viewers, frame and nearby"
    );
    for name in [
        "viewers",
        "frame",
        "nearby",
        "session_views",
        "observations",
    ] {
        assert!(NAMES.contains(&name), "{name} is not a listed phase");
    }
}

#[test]
fn the_split_passes_build_the_same_sessions_in_the_same_order() {
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let human = world.spawn_unit(PlayerId(0), at(20, 20)).unwrap();
    let ai = world.spawn_unit(PlayerId(1), at(60, 20)).unwrap();
    let seat = world.spawn_unit(PlayerId(2), at(100, 20)).unwrap();
    let view = |session_id, viewer, primary, ai, watch_towns| View {
        session_id,
        subscription: Subscription {
            revision: 1,
            region: TileRect::new(TileCoord::new(0, 0), TileCoord::new(256, 256)),
            unit_zoom: true,
        },
        vision: None,
        fog_disabled: None,
        everything: false,
        viewer: PlayerId(viewer),
        primary,
        ai,
        watch_towns,
        rebuild: true,
    };
    let views = [
        view(1, 0, human, false, false),
        view(2, 1, ai, true, false),
        view(3, 2, seat, true, true),
    ];
    let changes = Changed::default();
    let single = build(&world, &[], &views, &changes, (None, 1)).unwrap();
    let seats = BTreeMap::new();
    let split =
        build_passes(&world, &[], &views, &changes, (None, 1), &seats, true).expect("split build");

    let sessions = |built: &Built| {
        built
            .sessions
            .iter()
            .map(|s| {
                (
                    s.session_id,
                    s.revision,
                    s.viewer,
                    s.units.clone(),
                    s.fog.clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(sessions(&split).len(), 3);
    assert_eq!(sessions(&split), sessions(&single));
    // Seat views, human frames, ordinary-AI frames: one session each.
    assert_eq!(split.kind_counts, [1, 1, 1]);
    let [_viewers, _frame, _nearby, pass, _observations] = split.phases;
    let [seat_pass, human_pass, ai_pass] = split.kind_phases;
    assert!(
        seat_pass + human_pass + ai_pass <= pass,
        "sequential kind passes cannot exceed the sessions pass they sit in"
    );
}

#[test]
fn only_recurring_rust_decisions_skip_private_waypoints() {
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 10)).expect("position");
    let config = WorldConfig::new(128, 128, Seed(7)).expect("world config");
    let mut world = GameWorld::new(config).expect("world");
    let primary = world.spawn_unit(PlayerId(1), at(10)).expect("walker");
    world.issue_queued_move(primary, at(14)).expect("move");
    world
        .issue_queued_leg(primary, at(18), true)
        .expect("attack");
    let region = TileRect::new(TileCoord::new(0, 0), TileCoord::new(64, 64));
    let view = |session_id, ai, watch_towns| View {
        session_id,
        subscription: Subscription {
            revision: 1,
            region,
            unit_zoom: true,
        },
        vision: None,
        fog_disabled: None,
        everything: false,
        viewer: PlayerId(1),
        primary,
        ai,
        watch_towns,
        rebuild: true,
    };
    let views = [
        view(1, true, true),
        view(2, false, false),
        view(3, true, false),
    ];
    let seats = BTreeMap::from([(
        1,
        observation::Seat {
            region,
            resources: None,
            resident: Vec::new(),
        },
    )]);
    let changes = Changed::default();
    for workers in [1, 6] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .expect("pool");
        pool.install(|| {
            let first = build(&world, &[], &views[..1], &changes, (None, 0)).expect("first look");
            let opening = &first.sessions[0];
            assert_eq!(opening.move_queues[0].destinations, [at(14), at(18)]);
            assert!(opening.move_queues[0].is_attack_move(1));
            for split in [true, false] {
                let built = build_passes(&world, &[], &views, &changes, (None, 1), &seats, split)
                    .expect("decision");
                assert_eq!(built.sessions.len(), 3);
                assert!(built.sessions[0].move_queues.is_empty());
                for session in &built.sessions[1..] {
                    assert_eq!(session.move_queues, opening.move_queues);
                }
                assert!(built.sessions.iter().all(|s| s.units == opening.units));
            }
        });
    }
}

#[test]
fn a_large_view_keeps_private_waypoints_in_unit_order_across_worker_boundaries() {
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let mut ids = Vec::new();
    for n in 0..=1152 {
        let player = PlayerId((n % 2) as u16);
        let id = world
            .spawn_unit(player, at(8 + n % 48, 8 + n / 48))
            .unwrap();
        if matches!(n % 384, 0 | 383) {
            world.issue_queued_move(id, at(80, 80)).unwrap();
            world.issue_queued_leg(id, at(82, 81), true).unwrap();
        }
        ids.push(id);
    }
    let viewer = PlayerId(0);
    let expected = move_queues(&world, viewer, ids.iter().copied());
    assert_eq!(expected.len(), 4);
    let views = [View {
        session_id: 1,
        subscription: Subscription {
            revision: 1,
            region: TileRect::from_xywh(0, 0, 96, 96),
            unit_zoom: true,
        },
        vision: None,
        fog_disabled: None,
        everything: false,
        viewer,
        primary: ids[0],
        ai: false,
        watch_towns: false,
        rebuild: true,
    }];
    for workers in [1, 6] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap();
        pool.install(|| {
            let built = build(&world, &[], &views, &Changed::default(), (None, 1)).unwrap();
            let session = &built.sessions[0];
            assert_eq!(session.units.as_ref().unwrap().len(), ids.len());
            assert_eq!(session.move_queues.as_slice(), expected);
        });
    }
}
