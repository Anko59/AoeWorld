//! The record of the whole match, beside the realms' own series.
use super::*;
use aoe_simulation::{EncounterStatistics, Fight, FightSide, RealmMinute};

fn realm(player: u16, value_lost: u64, age: u8) -> RealmMinute {
    RealmMinute {
        player: PlayerId(player),
        value_lost,
        age,
        ..RealmMinute::default()
    }
}

fn minute(tick: u64, land: &[(u64, u16)], fights: Vec<Fight>) -> MinuteStatistics {
    MinuteStatistics {
        tick,
        realms: vec![realm(0, 10, u8::from(tick > MINUTE)), realm(1, 1, 0)],
        land: land.iter().map(|&(id, by)| (id, PlayerId(by))).collect(),
        fights,
        pacts: if land.len() == 1 {
            vec![(PlayerId(0), PlayerId(1), aoe_core::DiplomaticStance::Ally)]
        } else {
            Vec::new()
        },
    }
}

fn fight(until: u64, dead: u32) -> Fight {
    Fight {
        from: 100,
        number: 1,
        until,
        dead,
        places: [0, 0],
        sides: [(PlayerId(0), FightSide::default())].into(),
    }
}

#[test]
fn the_parts_of_a_saved_match_are_read_as_one() {
    let (saved, live) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut before = whole::Writer::new(saved.path());
    let held = [(7, 0), (8, 1)];
    before
        .minute(minute(0, &held, vec![fight(100, 3)]))
        .unwrap();
    before
        .minute(minute(MINUTE, &held, vec![fight(MINUTE, 5)]))
        .unwrap();
    // Played on after the save, then loaded again: this minute never was.
    before
        .minute(minute(2 * MINUTE, &[], vec![fight(2 * MINUTE, 99)]))
        .unwrap();
    let mut after = whole::Writer::new(live.path());
    after.minute(minute(2 * MINUTE, &held, Vec::new())).unwrap();
    after
        .minute(minute(3 * MINUTE, &[(8, 0)], Vec::new()))
        .unwrap();
    after.machine(3 * MINUTE, "{\"kind\":\"server\"}").unwrap();
    let segments = [
        (saved.path().to_owned(), MINUTE),
        (live.path().to_owned(), 3 * MINUTE),
    ];

    let all = whole::minutes(&segments, 0, 3 * MINUTE, 100).unwrap();
    let ticks: Vec<u64> = all.iter().map(|(tick, _)| *tick).collect();
    assert_eq!(ticks, [0, MINUTE, 2 * MINUTE, 3 * MINUTE]);
    let joined = whole::minutes(&segments, 0, 3 * MINUTE, 2).unwrap();
    assert_eq!(joined.len(), 2);
    assert_eq!(joined[1].0, 3 * MINUTE);
    assert_eq!(joined[1].1[0].value_lost, 20, "both minutes' losses");

    assert_eq!(
        whole::land(&segments, 0, 3 * MINUTE).unwrap(),
        [
            (0, 7, Some(0)),
            (0, 8, Some(1)),
            (3 * MINUTE, 7, None),
            (3 * MINUTE, 8, Some(0)),
        ]
    );
    let ally = aoe_core::DiplomaticStance::Ally;
    assert_eq!(
        whole::pacts(&segments, 3 * MINUTE).unwrap(),
        [(3 * MINUTE, PlayerId(0), PlayerId(1), ally, false)]
    );
    assert_eq!(
        whole::land(&segments, MINUTE, 2 * MINUTE).unwrap(),
        [(MINUTE, 7, Some(0)), (MINUTE, 8, Some(1))],
        "who held it when the time asked for began"
    );
    assert_eq!(
        whole::pacts(&segments[1..], 3 * MINUTE).unwrap().len(),
        1,
        "a first record without a pact tells none"
    );
    let fights = whole::fights(&segments, 0, 3 * MINUTE).unwrap();
    assert_eq!(fights.len(), 1);
    assert_eq!(fights[0].dead, 5, "as it was told last before the save");
    let rows = whole::machine(&segments, 0, 3 * MINUTE).unwrap();
    assert_eq!(rows, [(3 * MINUTE, "{\"kind\":\"server\"}".to_owned())]);
}

#[test]
fn true_kills_are_summed_over_the_time_asked_for() {
    let folder = tempfile::tempdir().unwrap();
    let writer = whole::Writer::new(folder.path());
    let pair = |visible, kills| EncounterStatistics {
        attacker: PlayerId(0),
        victim: PlayerId(1),
        stance: aoe_core::DiplomaticStance::Enemy,
        incoming_visible: visible,
        outgoing_visible: visible,
        kills,
        cargo: 1,
    };
    for tick in [STEP, 2 * STEP] {
        writer
            .kills(tick, &[pair(true, 2), pair(false, 3)])
            .unwrap();
    }
    let segments = [(folder.path().to_owned(), 2 * STEP)];
    let end = 2 * STEP;
    let sum = |from, step| {
        let mut pairs = whole::kills(&segments, from, end, step).unwrap();
        pairs.remove(&(0, 1)).unwrap()
    };
    let all = sum(0, Some(STEP));
    assert_eq!((all.units, all.aboard), (10, 4), "seen by the seats or not");
    assert_eq!(all.steps, [(0, 5), (1, 5)].into());
    let last = sum(end, None);
    assert_eq!((last.units, last.steps.len()), (5, 0));
    let through = whole::kills_at(&segments, &[0, STEP + 1, end]).unwrap();
    assert_eq!(through[&0], [0, 5, 10]);
}

#[tokio::test]
async fn a_live_match_records_its_minutes_with_the_samples() {
    let (mut world, _) = GameWorld::default_with_village(aoe_core::Seed(5));
    let history = History::new(&mut world);
    while world.statistics_tick() < MINUTE {
        world.advance();
        history.observe(&mut world, false);
    }
    let journal = history.journal.as_ref().unwrap();
    let mut published = journal.committed.clone();
    let done = published.wait_for(|tick| *tick == Some(MINUTE));
    let waited = tokio::time::timeout(std::time::Duration::from_secs(5), done).await;
    waited.unwrap().unwrap();
    let minutes = whole::minutes(&journal.segments(), 0, MINUTE, 10).unwrap();
    let ticks: Vec<u64> = minutes.iter().map(|(tick, _)| *tick).collect();
    assert_eq!(ticks, [0, MINUTE]);
}

#[test]
fn what_was_so_before_the_first_record_of_a_running_game_has_no_moment() {
    let minute = |tick, age, surrendered_to| {
        let mut one = realm(3, 0, age);
        one.surrendered_to = surrendered_to;
        (tick, vec![one])
    };
    let late = [
        minute(100 * MINUTE, 2, None),
        minute(101 * MINUTE, 3, Some(PlayerId(1))),
    ];
    let marks = |minutes: &[(u64, Vec<RealmMinute>)]| -> Vec<(String, bool)> {
        admin::told_events(minutes)
            .iter()
            .map(|(_, event)| (event["kind"].to_string(), event["before"] == true))
            .collect()
    };
    assert_eq!(
        marks(&late),
        [
            ("\"age\"".to_owned(), true),
            ("\"age\"".to_owned(), false),
            ("\"defeat\"".to_owned(), false),
        ]
    );
    assert_eq!(
        marks(&[minute(MINUTE, 1, None)]),
        [("\"age\"".to_owned(), false)]
    );
}

#[test]
fn a_pact_older_than_the_record_is_told_as_already_made() {
    let folder = tempfile::tempdir().unwrap();
    let mut writer = whole::Writer::new(folder.path());
    for tick in [100 * MINUTE, 101 * MINUTE] {
        writer.minute(minute(tick, &[(7, 0)], Vec::new())).unwrap();
    }
    let segments = [(folder.path().to_owned(), 101 * MINUTE)];
    let ally = aoe_core::DiplomaticStance::Ally;
    assert_eq!(
        whole::pacts(&segments, 101 * MINUTE).unwrap(),
        [(100 * MINUTE, PlayerId(0), PlayerId(1), ally, true)]
    );
}
