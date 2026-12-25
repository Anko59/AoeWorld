use super::*;
use crate::{HeadlessMatch, HeadlessPlan};
use aoe_core::Tick;

fn snapshot(note: &[Message]) -> (u64, Tick, usize) {
    note.iter()
        .find_map(|message| match message {
            Message::Snapshot {
                revision,
                tick,
                units,
                ..
            } => Some((*revision, *tick, units.len())),
            _ => None,
        })
        .unwrap()
}

/// A noted game is the same game, and a page of a server that stands still is shown any note of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_is_shown_the_noted_map_without_the_game_being_played() {
    let maps = tempfile::tempdir().unwrap();
    let games = tempfile::tempdir().unwrap();
    let plan = HeadlessPlan {
        package_directory: maps.path().to_owned(),
        map_hash: HeadlessMatch::store_square_package(maps.path(), 128, 5).unwrap(),
        seats: 2,
        seed: 5,
        late_game_percent: None,
        record_orders: false,
        human: false,
    };
    let folder = games.path().join("notes");
    let mut ends = Vec::new();
    let mut units = 0;
    for noted in [false, true] {
        let game = HeadlessMatch::start(&plan).await.unwrap();
        if noted {
            game.note_every(100, &folder).await.unwrap();
        }
        for _ in 0..600 {
            game.tick().await.unwrap();
        }
        let world = game.gameplay().world.read().await;
        ends.push(world.canonical_hash());
        units = world.units().count();
    }
    assert_eq!(ends[0], ends[1], "taking notes changes nothing");
    assert!(note_at(&folder, 99).unwrap().is_none());
    let early = note_at(&folder, 399).unwrap().unwrap();
    assert_eq!(snapshot(&early).1, Tick(300));
    let last = note_at(&folder, 9000).unwrap().unwrap();
    assert_eq!(snapshot(&last), (1, Tick(600), units));
    assert!(last.iter().any(|m| matches!(m, Message::Holdings { .. })));

    let still = HeadlessMatch::start(&plan).await.unwrap();
    let service = still.gameplay();
    let (sender, mut told) = mpsc::channel(VIEW_MESSAGES);
    let joined = service.register_access(Access::Spectate, sender).await;
    let (page, _) = joined.unwrap();
    let whole = TileRect::from_xywh(0, 0, 128, 128);
    service.subscribe(page, 7, whole, false).await;
    while told.try_recv().is_ok() {}
    service.show_note(&last).await;
    let shown: Vec<_> = std::iter::from_fn(|| told.try_recv().ok()).collect();
    assert_eq!(snapshot(&shown), (7, Tick(600), units));
}

/// A map wider than one page is noted in windows: a page on the seam is shown both sides of it once.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_on_the_seam_of_two_windows_is_shown_both_sides() {
    let maps = tempfile::tempdir().unwrap();
    let plan = HeadlessPlan {
        package_directory: maps.path().to_owned(),
        map_hash: HeadlessMatch::store_square_package(maps.path(), 640, 5).unwrap(),
        seats: 4,
        seed: 5,
        late_game_percent: None,
        record_orders: false,
        human: false,
    };
    let game = HeadlessMatch::start(&plan).await.unwrap();
    let service = game.gameplay();
    let note = service.note().await.unwrap();
    let windows = note
        .iter()
        .filter(|m| matches!(m, Message::Snapshot { .. }));
    assert_eq!(windows.count(), 4);
    let world = service.world.read().await;
    let whole = TileRect::from_xywh(0, 0, 640, 640);
    let seen = seen_from(&note, whole);
    let Some(Message::Snapshot {
        units, buildings, ..
    }) = seen.iter().find(|m| matches!(m, Message::Snapshot { .. }))
    else {
        panic!("no snapshot");
    };
    assert_eq!(units.len(), world.units().count());
    assert_eq!(buildings.len(), world.buildings().count());
    let unit = world.units().next().unwrap().position.tile_floor();
    let near = seen_from(&note, TileRect::from_xywh(unit.x, unit.y, 1, 1));
    assert!(snapshot(&near).2 >= 1);
    assert!(snapshot(&near).2 < units.len());
}
