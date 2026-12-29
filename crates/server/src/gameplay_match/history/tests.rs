use super::*;
use aoe_simulation::RealmStatistics;

mod match_record;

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
