//! The record of the whole match, beside the realms' own series.
use super::*;
use aoe_simulation::{Fight, FightSide, RealmMinute};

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
