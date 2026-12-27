use super::*;
use aoe_simulation::RealmStatistics;

mod match_record;

#[test]
fn long_history_preserves_the_original_peak_and_rate_denominator() {
    let dir = tempfile::tempdir().unwrap();
    let player = PlayerId(0);
    let mut writer = archive::Writer::new(dir.path());
    for n in 0_u64..2160 {
        let mut row = RealmStatistics {
            player,
            villager_ticks: 20 * n,
            ..Default::default()
        };
        row.villager_deliveries[0] = 2 * n;
        row.stock[0] = if n == 11 { 91_729 } else { 48 };
        writer
            .append(&MatchStatistics {
                tick: n * 100,
                start: n.saturating_sub(1) * 100,
                realms: vec![row],
                pairs: vec![],
            })
            .unwrap();
    }
    let windows = archive::read(dir.path(), player, 0, 215_900, 30).unwrap();
    assert!(windows.len() <= 30);
    assert_eq!(windows.first().unwrap().start, 0);
    assert_eq!(windows.last().unwrap().tick, 215_900);
    assert!(windows.iter().any(|w| w.gauges[0].max == [1100, 91_729]));
    assert_eq!(
        windows.iter().map(|w| w.villager_ticks).sum::<u64>(),
        20 * (0..2160).sum::<u64>()
    );
    let zoomed = archive::read(dir.path(), player, 1000, 1200, 30).unwrap();
    assert_eq!(
        zoomed.iter().map(|w| w.tick).collect::<Vec<_>>(),
        [1000, 1100, 1200]
    );
}

#[test]
fn missing_interval_survives_compaction_and_prefix_cut() {
    let dir = tempfile::tempdir().unwrap();
    let player = PlayerId(0);
    let mut writer = archive::Writer::new(dir.path());
    for n in (0_u64..100).filter(|&n| n != 14) {
        writer
            .append(&MatchStatistics {
                tick: n * 100,
                start: n.saturating_sub(1) * 100,
                realms: vec![RealmStatistics {
                    player,
                    ..Default::default()
                }],
                pairs: vec![],
            })
            .unwrap();
    }
    let cut = archive::read(dir.path(), player, 0, 4800, 18).unwrap();
    assert_eq!(cut.last().unwrap().tick, 4800);
    assert!(cut.iter().any(|w| w.gap == Some([1300, 1400])));
}

#[test]
fn an_unobserved_pair_is_absent_from_the_viewer_archive() {
    let dir = tempfile::tempdir().unwrap();
    let attacker = PlayerId(0);
    let victim = PlayerId(1);
    archive::Writer::new(dir.path())
        .append(&MatchStatistics {
            tick: 100,
            start: 0,
            realms: vec![],
            pairs: vec![aoe_simulation::EncounterStatistics {
                attacker,
                victim,
                stance: aoe_core::DiplomaticStance::Enemy,
                incoming_visible: false,
                outgoing_visible: true,
                kills: 2,
                cargo: 0,
            }],
        })
        .unwrap();
    assert!(
        archive::opponents(dir.path(), victim, 100)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        archive::opponents(dir.path(), attacker, 100).unwrap(),
        std::collections::BTreeSet::from([victim])
    );
    assert_eq!(
        archive::encounter(dir.path(), attacker, victim, 100).unwrap()[0],
        2
    );
    assert_eq!(
        archive::encounter(dir.path(), victim, attacker, 100).unwrap(),
        [0; 6]
    );
}

#[tokio::test]
async fn encounter_backpressure_marks_a_gap_and_keeps_the_final_sample() {
    let (mut world, _) = GameWorld::default_with_village(aoe_core::Seed(5));
    let history = History::new(&mut world);
    let journal = history.journal.as_ref().unwrap();
    let available = journal.pair_space.available_permits() as u32;
    let _pressure = journal.pair_space.try_acquire_many(available).unwrap();
    let sample = |start, tick| MatchStatistics {
        start,
        tick,
        realms: vec![RealmStatistics::default()],
        pairs: vec![aoe_simulation::EncounterStatistics {
            attacker: PlayerId(0),
            victim: PlayerId(1),
            stance: aoe_core::DiplomaticStance::Enemy,
            incoming_visible: true,
            outgoing_visible: true,
            kills: 1,
            cargo: 0,
        }],
    };
    history.publish(sample(0, STEP), false);
    history.publish(sample(STEP, STEP + 1), true);
    let mut published = journal.committed.clone();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        published.wait_for(|tick| *tick == Some(STEP + 1)),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(journal.pressure.dropped.load(Ordering::Relaxed), 1);
    let windows = archive::read(journal.root.path(), PlayerId(0), 0, STEP + 1, 20).unwrap();
    assert_eq!(windows.len(), 2);
    assert_eq!(windows[1].gap, Some([0, STEP]));
    assert_eq!(windows[1].tick, STEP + 1);
}

#[tokio::test]
async fn a_sealed_cut_excludes_the_future_of_the_live_branch() {
    let directory = Arc::new(tempfile::tempdir().unwrap());
    let (mut world, _) = GameWorld::default_with_village(aoe_core::Seed(5));
    let history = History::new(&mut world);
    let step_to = |world: &mut GameWorld, at: u64| {
        while world.statistics_tick() < at {
            world.advance();
            history.observe(world, false);
        }
    };
    step_to(&mut world, STEP + STEP / 2);
    let snapshot = history.checkpoint(&world);
    let saved = history
        .seal(snapshot, directory.clone())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved.segments.len(), 1);
    assert_eq!(saved.segments[0].through, STEP);
    step_to(&mut world, STEP * 3);
    let journal = history.journal.as_ref().unwrap();
    let mut published = journal.committed.clone();
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        published.wait_for(|tick| *tick == Some(STEP * 3)),
    )
    .await
    .unwrap()
    .unwrap();
    let prefix = &saved.segments[0];
    let path = seal::resolve(directory.path(), prefix).unwrap();
    let windows = archive::read(&path, PlayerId(0), 0, prefix.through, 20).unwrap();
    assert_eq!(
        windows.iter().map(|w| w.tick).collect::<Vec<_>>(),
        [0, STEP]
    );
    assert_eq!(
        archive::read(journal.root.path(), PlayerId(0), 0, STEP * 3, 20)
            .unwrap()
            .last()
            .unwrap()
            .tick,
        STEP * 3
    );
}

#[test]
fn a_twenty_minute_zoom_keeps_native_samples_across_a_saved_prefix() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let player = PlayerId(0);
    let mut prefix = archive::Writer::new(first.path());
    let mut branch = archive::Writer::new(second.path());
    for n in 0_u64..361 {
        let writer = if n <= 120 { &mut prefix } else { &mut branch };
        writer
            .append(&MatchStatistics {
                tick: n * STEP,
                start: n.saturating_sub(1) * STEP,
                realms: vec![RealmStatistics {
                    player,
                    ..Default::default()
                }],
                pairs: Vec::new(),
            })
            .unwrap();
    }
    let segments = [
        (first.path().to_owned(), 120 * STEP),
        (second.path().to_owned(), 360 * STEP),
    ];
    let zoomed = routes::read_windows(&segments, player, 0, 240 * STEP, Vec::new()).unwrap();
    assert_eq!(
        zoomed.iter().map(|row| row.tick).collect::<Vec<_>>(),
        (0..=240).map(|n| n * STEP).collect::<Vec<_>>()
    );
}

#[test]
fn economy_row_reports_the_ticks_its_rates_divide_by() {
    let mut row = RealmStatistics {
        player: PlayerId(0),
        villager_ticks: 400,
        ..Default::default()
    };
    row.deliveries[1] = 30;
    row.villager_deliveries[1] = 20;
    let window = window::Window::new(100, 200, None, row);
    let page = routes::Row::from_window(window, routes::View::Economy, None);
    let json = serde_json::to_value(page).unwrap();
    assert_eq!(json["span"], serde_json::json!([100, 400]));
    assert_eq!(json["rate"][1], 30.0 * 1200.0 / 100.0);
    assert_eq!(json["productivity"][1], 20.0 * 1200.0 / 400.0);
}

#[test]
fn a_flushed_copy_of_many_small_files_is_whole_and_reports_a_file_it_cannot_open() {
    let (source, target) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let seat = source.path().join("seat");
    std::fs::create_dir(&seat).unwrap();
    for n in 0..200 {
        std::fs::write(seat.join(n.to_string()), n.to_string()).unwrap();
    }
    let out = target.path().join("copy");
    seal::copy(source.path(), &out, true).unwrap();
    for n in 0..200 {
        let text = std::fs::read_to_string(out.join("seat").join(n.to_string())).unwrap();
        assert_eq!(text, n.to_string());
    }
    let mut paths: Vec<_> = (0..200).map(|n| seat.join(n.to_string())).collect();
    paths.push(seat.join("missing"));
    assert!(seal::flush(&paths).is_err());
}
