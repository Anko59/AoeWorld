use super::*;

/// A lone walker and a three-man formation of player 1 marching east, with
/// player 0 as the only human seat when `watched`.
fn march(watched: bool) -> (GameWorld, [EntityId; 2]) {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    if watched {
        w.set_human_seats(&[PlayerId(0)]);
    }
    let tile = |x, y| WorldPosition::new(x * 1024, y * 1024);
    let walker = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, tile(60, 60))
        .unwrap();
    w.issue_move(walker, tile(160, 60)).unwrap();
    let army: Vec<_> = (0..3)
        .map(|n| {
            w.spawn_kind(PlayerId(1), UnitKind::Militia, tile(60, 100 + n))
                .unwrap()
        })
        .collect();
    w.issue_formation_move(
        PlayerId(1),
        &army,
        Formation::Line,
        tile(160, 101),
        false,
        false,
    )
    .unwrap();
    (w, [walker, army[1]])
}

#[test]
fn a_mover_on_a_screen_at_unit_zoom_steps_every_tick() {
    let (mut w, [walker, _]) = march(true);
    w.set_human_views(&[crate::HumanView {
        player: PlayerId(0),
        region: aoe_core::TileRect::from_xywh(50, 40, 120, 40),
        unit_zoom: true,
    }]);
    let mut steps = 0;
    for _ in 0..40 {
        let before = w.unit(walker).unwrap().position;
        w.advance();
        steps += u32::from(w.unit(walker).unwrap().position != before);
    }
    assert!(steps >= 36, "stepped on {steps} of 40 ticks");
}

#[test]
fn a_view_wakes_a_dozing_rider_at_once() {
    let (mut w, [_, member]) = march(true);
    let leader = w.units[w.lookup[&member]].formation.unwrap();
    let dozed = (0..80).any(|_| {
        w.advance();
        // A rider: a sitting-out group waits for its stride turn instead.
        w.formations.dozing(&leader).is_some_and(|doze| !doze.bank)
    });
    assert!(dozed, "the unseen group never dozed as a rider");
    let at = w.unit(member).unwrap().position.tile_floor();
    w.set_human_views(&[crate::HumanView {
        player: PlayerId(0),
        region: aoe_core::TileRect::from_xywh(at.x - 8, at.y - 8, 16, 16),
        unit_zoom: true,
    }]);
    assert!(w.formations.dozing(&leader).is_none());
    assert!(w.formations.active.contains_key(&leader));
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn simultaneous_column_turns_are_independent_of_worker_count() {
    fn play(workers: usize) -> Vec<Vec<crate::GameUnit>> {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(10)).unwrap())
                    .unwrap();
                w.set_human_seats(&[PlayerId(0)]);
                w.set_column_turn(8);
                let at = |x, y| WorldPosition::new(x * 1024, y * 1024);
                let mut ids = Vec::new();
                for y in (36..180).step_by(12) {
                    for (p, x, to) in [(PlayerId(1), 65, 110), (PlayerId(2), 87, 47)] {
                        // Plain moves: an attack-mover with an enemy this near steers every tick.
                        let unit = w.spawn_kind(p, UnitKind::Militia, at(x, y)).unwrap();
                        w.issue_formation_move(
                            p,
                            &[unit],
                            Formation::Line,
                            at(to, y),
                            false,
                            false,
                        )
                        .unwrap();
                        ids.push(unit);
                    }
                }
                let mut history = Vec::new();
                for _ in 0..180 {
                    w.advance();
                    history.push(ids.iter().filter_map(|&id| w.unit(id)).collect());
                }
                assert!(w.route_metrics.column_proposals > 24);
                assert!(w.formations.columns[1] > 24);
                history
            })
    }
    assert_eq!(play(1), play(6));
}

#[test]
fn the_wake_oracle_stays_empty_through_a_watched_march() {
    let (mut w, _) = march(true);
    for tick in 0..400 {
        w.advance();
        if tick % 8 == 0 {
            assert_eq!(w.wake_oracle(), [], "at tick {}", w.tick.0);
        }
    }
}
