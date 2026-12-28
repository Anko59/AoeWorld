use super::*;

#[test]
fn session_views_reuse_the_same_bounded_worker_pool_across_ticks() {
    let world = GameWorld::with_population(
        WorldConfig::new(1024, 1024, Seed(7)).unwrap(),
        13_400,
        0,
        100,
    )
    .unwrap();
    let views = (0..100_u16)
        .map(|player| View {
            session_id: u64::from(player),
            subscription: Subscription {
                revision: 1,
                region: TileRect::from_xywh(0, 0, 96, 96),
                unit_zoom: true,
            },
            vision: Some(world.player_vision_revision(PlayerId(player))),
            viewer: PlayerId(player),
            primary: EntityId(u32::from(player)),
            ai: true,
            watch_towns: false,
            met_count: 0,
            fog_disabled: Some(world.fog_disabled()),
            everything: false,
            rebuild: false,
        })
        .collect::<Vec<_>>();
    // Every pool size builds the same views: work stealing only moves them.
    let mut baseline = None;
    let changes = Changed::default();
    for threads in [2, 2, 1, 4, 12] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        let built = pool.install(|| build(&world, &[], &views, &changes, (None, 1)).unwrap());
        assert_eq!(built.sessions.len(), 100);
        let workers: std::collections::HashSet<_> = built.workers.iter().collect();
        assert!(
            workers.len() <= threads,
            "per-tick OS threads escaped the shared pool: {} workers",
            workers.len()
        );
        assert_eq!(
            built.frame.part_count(),
            4,
            "13k frames must share conversion work"
        );
        for (slot, unit) in world.units().enumerate() {
            assert_eq!(
                *built.frame.state(slot as u32),
                super::super::super::economy::unit_state(&world, &unit)
            );
        }
        let states = built
            .sessions
            .iter()
            .map(|session| {
                (
                    session.session_id,
                    session.units.as_ref().map(|slots| {
                        slots
                            .iter()
                            .map(|slot| *built.frame.state(*slot))
                            .collect::<Vec<_>>()
                    }),
                )
            })
            .collect::<Vec<_>>();
        if let Some(expected) = &baseline {
            assert_eq!(&states, expected);
        } else {
            baseline = Some(states);
        }
    }
}
