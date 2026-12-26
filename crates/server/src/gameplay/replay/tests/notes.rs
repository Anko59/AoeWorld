use super::*;
use crate::gameplay::Access;
use crate::{HeadlessMatch, HeadlessPlan};
use tokio::sync::mpsc;

/// Room for one view and the Welcome before it.
const ROOM: usize = 64;

async fn started(maps: &Path, side: u32, seats: usize) -> HeadlessMatch {
    let plan = HeadlessPlan {
        package_directory: maps.to_owned(),
        map_hash: HeadlessMatch::store_square_package(maps, side, 5).unwrap(),
        seats,
        seed: 5,
        late_game_percent: None,
        record_orders: false,
        human: false,
    };
    HeadlessMatch::start(&plan).await.unwrap()
}

/// A page that connects and looks at `region`: its messages after the first view, and its session.
async fn page(service: &GameplayService, region: TileRect) -> (mpsc::Receiver<Message>, u64) {
    let (sender, told) = mpsc::channel(ROOM);
    let joined = service.register_access(Access::Spectate, sender).await;
    let (session, _) = joined.unwrap();
    service.subscribe(session, 7, region, false).await;
    (told, session)
}

fn read(told: &mut mpsc::Receiver<Message>) -> Vec<Message> {
    std::iter::from_fn(|| told.try_recv().ok()).collect()
}

fn snapshot(view: &[Message]) -> (u64, Tick, usize) {
    view.iter()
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

fn towns(view: &[Message]) -> usize {
    view.iter()
        .map(|message| match message {
            Message::Snapshot { buildings, .. } => buildings.len(),
            Message::Tick {
                changed_buildings, ..
            } => changed_buildings.len(),
            _ => 0,
        })
        .sum()
}

/// A noted game is the same game, and a page of a server that stands still is shown any note of it,
/// earlier or later than the one before, then the game again.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_is_shown_the_noted_map_without_the_game_being_played() {
    let maps = tempfile::tempdir().unwrap();
    let games = tempfile::tempdir().unwrap();
    let folder = games.path().join("notes");
    let mut ends = Vec::new();
    let mut units = 0;
    for noted in [false, true] {
        let game = started(maps.path(), 128, 2).await;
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
    assert_eq!(early.tick, Tick(300));
    let last = note_at(&folder, 9000).unwrap().unwrap();
    assert_eq!((last.tick, last.units.len()), (Tick(600), units));

    let still = started(maps.path(), 128, 2).await;
    let service = still.gameplay();
    let whole = TileRect::from_xywh(0, 0, 128, 128);
    let (mut told, _) = page(service, whole).await;
    let live = snapshot(&read(&mut told)).2;

    // The page held the game: it connects again, and what it asks for then is the note.
    service.show_note(last).await;
    assert!(told.recv().await.is_none());
    let (mut told, session) = page(service, whole).await;
    let shown = read(&mut told);
    assert_eq!(snapshot(&shown), (7, Tick(600), units));
    assert!(shown.iter().any(|m| matches!(m, Message::Holdings { .. })));
    // Moving the camera, and the clock of the game that stands, leave it at the note;
    // the page also learns, once, which trees and mines stand, or it would draw none.
    service.settle_paused().await;
    let stands = read(&mut told);
    assert!(!stands.is_empty());
    assert!(
        stands
            .iter()
            .all(|m| matches!(m, Message::ResourceState(_)))
    );
    service.settle_paused().await;
    assert!(read(&mut told).is_empty());
    service.subscribe(session, 8, whole, false).await;
    assert_eq!(snapshot(&read(&mut told)), (8, Tick(600), units));

    // An earlier note: again a new connection. A later one after it: the same page.
    service.show_note(early.clone()).await;
    assert!(told.recv().await.is_none());
    let (mut told, _) = page(service, whole).await;
    assert_eq!(snapshot(&read(&mut told)).1, Tick(300));
    service.show_note(early).await;
    assert_eq!(snapshot(&read(&mut told)).1, Tick(300));

    service.end_note().await;
    assert!(told.recv().await.is_none());
    let (mut told, _) = page(service, whole).await;
    assert_eq!(snapshot(&read(&mut told)), (7, Tick(0), live));
}

/// A map wider than a page may ask for is noted whole, and each page is shown its own part, once.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_is_shown_its_own_part_of_a_wide_map() {
    let maps = tempfile::tempdir().unwrap();
    let game = started(maps.path(), 640, 4).await;
    let service = game.gameplay();
    let note = service.note().await.unwrap();
    let world = service.world.read().await;
    assert_eq!(note.units.len(), world.units().count());
    assert_eq!(note.buildings.len(), world.buildings().count());
    assert_eq!(note.animals.len(), world.animals().count());
    // Two halves of the map show every unit and animal once.
    let halves = [(0, 320), (320, 320)].map(|(x, wide)| {
        let mut asked = Subscription {
            revision: 3,
            region: TileRect::from_xywh(x, 0, wide, 640),
            unit_zoom: true,
        };
        let half = note.seen_from(asked);
        // Far out each half shows the towns of the whole map.
        asked.unit_zoom = false;
        let far = note.seen_from(asked);
        assert!(towns(&half) < note.buildings.len());
        assert_eq!(towns(&far), note.buildings.len());
        let animals = half.iter().find_map(|m| match m {
            Message::WildlifeState { animals, .. } => Some(animals.len()),
            _ => None,
        });
        (snapshot(&half).2, animals.unwrap())
    });
    assert_eq!(halves[0].0 + halves[1].0, note.units.len());
    assert_eq!(halves[0].1 + halves[1].1, note.animals.len());
    assert!(halves.iter().all(|half| half.0 > 0 && half.1 > 0));
}

/// An arrow belongs to the part of the map it flies over at that tick, as in the live game.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_is_shown_the_arrows_over_its_part_of_the_map() {
    let maps = tempfile::tempdir().unwrap();
    let game = started(maps.path(), 128, 2).await;
    let service = game.gameplay();
    let mut world = service.world.write().await;
    let row = |x, y| (0..5).map(move |step| aoe_core::TileCoord::new(x + step, y));
    let (x, y) = (0..128 * 128)
        .map(|n| (n % 123, n / 128))
        .find(|&(x, y)| row(x, y).all(|tile| world.tile_passable(tile)))
        .unwrap();
    let at = |x, y| WorldPosition::from_tile_center(aoe_core::TileCoord::new(x, y)).unwrap();
    let (me, other) = (service.slots[0].player, service.slots[1].player);
    let archer = world.spawn_kind(me, aoe_simulation::UnitKind::Archer, at(x, y));
    let target = world.spawn_villager(other, at(x + 4, y)).unwrap();
    world.issue_attack(me, archer.unwrap(), target).unwrap();
    let tiles = (0..400)
        .find_map(|_| {
            world.advance();
            let now = world.tick();
            world.projectiles().find_map(|p| {
                let tiles = [p.from, p.position(now), p.to].map(WorldPosition::tile_floor);
                (tiles[1] != tiles[0] && tiles[1] != tiles[2]).then_some(tiles)
            })
        })
        .expect("an arrow between two tiles");
    let note = Note::of(&world, &service.slots).unwrap();
    let sight = Sight {
        player: me,
        all: true,
    };
    let shown = tiles.map(|tile| {
        let region = TileRect::from_xywh(tile.x, tile.y, 1, 1);
        let view = note.seen_from(Subscription {
            revision: 3,
            region,
            unit_zoom: true,
        });
        let noted = view.into_iter().find_map(|message| match message {
            Message::Projectiles { projectiles, .. } => Some(projectiles),
            _ => None,
        });
        assert_eq!(noted, Some(wildlife::projectiles(&world, region, sight)));
        noted.unwrap().len()
    });
    assert_eq!(shown, [0, 1, 0]);
}
