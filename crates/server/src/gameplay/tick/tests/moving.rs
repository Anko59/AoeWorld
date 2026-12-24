//! A camera that moves gets what came into view and what left it, not a new
//! snapshot: what the client then holds must be what a snapshot would say.
use super::scenario::{Fixture, orders, start_with, view_region};
use crate::gameplay::{diplomacy, economy, fanout, sight::Sight};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_protocol::{
    DiplomacyView, FogState, GameplayBuildingState, GameplayPlayerState, GameplayServerMessage,
    GameplayUnitState, MoveQueue,
};
use std::collections::BTreeMap;

/// What the browser keeps, by its own rules: a message counts when it is for
/// the view held.
#[derive(Default)]
struct Client {
    revision: u64,
    units: BTreeMap<EntityId, GameplayUnitState>,
    players: BTreeMap<PlayerId, GameplayPlayerState>,
    buildings: BTreeMap<EntityId, GameplayBuildingState>,
    queues: Vec<MoveQueue>,
    diplomacy: Option<DiplomacyView>,
    fog: Option<FogState>,
    moves: usize,
    snapshots: usize,
    came: usize,
    went: usize,
    /// Buildings a tick took away: the browser draws their rubble.
    razed: usize,
    /// The view whose animals it was last told.
    animals: u64,
}

impl Client {
    fn apply(&mut self, message: GameplayServerMessage) {
        match message {
            GameplayServerMessage::Snapshot {
                revision,
                units,
                players,
                buildings,
                ..
            } => {
                self.snapshots += 1;
                self.revision = revision;
                self.units = units.into_iter().map(|u| (u.id, u)).collect();
                self.players = players.into_iter().map(|p| (p.player, p)).collect();
                self.buildings = buildings.into_iter().map(|b| (b.id, b)).collect();
                self.queues.clear();
            }
            GameplayServerMessage::ViewMoved {
                revision,
                entered,
                left,
                ..
            } => {
                self.moves += 1;
                self.came += entered.len();
                self.went += left.len();
                assert!(revision > self.revision);
                self.revision = revision;
                for id in left {
                    assert!(self.units.remove(&id).is_some(), "{id:?} was not held");
                }
                for unit in entered {
                    assert!(
                        self.units.insert(unit.id, unit).is_none(),
                        "{unit:?} was held"
                    );
                }
            }
            GameplayServerMessage::Tick {
                revision,
                changed_units,
                removals,
                changed_players,
                changed_buildings,
                building_removals,
                ..
            } => {
                assert_eq!(revision, self.revision, "a tick for a view not held");
                self.units
                    .extend(changed_units.into_iter().map(|u| (u.id, u)));
                self.players
                    .extend(changed_players.into_iter().map(|p| (p.player, p)));
                self.buildings
                    .extend(changed_buildings.into_iter().map(|b| (b.id, b)));
                for id in removals {
                    self.units.remove(&id);
                }
                self.razed += building_removals.len();
                for id in building_removals {
                    self.buildings.remove(&id);
                }
            }
            GameplayServerMessage::MoveQueues {
                revision, queues, ..
            } if revision == self.revision => self.queues = queues,
            GameplayServerMessage::Diplomacy(view) if view.revision == self.revision => {
                self.diplomacy = Some(view);
            }
            GameplayServerMessage::FogState(state) => {
                assert_eq!(state.revision, self.revision);
                self.fog = Some(state);
            }
            GameplayServerMessage::FogDelta(delta) => {
                assert_eq!(delta.revision, self.revision);
                self.fog = None;
            }
            GameplayServerMessage::WildlifeState { revision, .. } => self.animals = revision,
            _ => {}
        }
    }
}

/// The client holds what a snapshot of its session's view would say now.
async fn assert_current(fixture: &Fixture, client: &Client, tick: u32) {
    let (id, viewer) = (fixture.ids[0], fixture.viewers[0]);
    let world = fixture.service.world.read().await;
    let (region, primary) = {
        let sessions = fixture.service.sessions.lock().await;
        let session = &sessions[&id];
        (
            session.subscription.unwrap().region,
            session.primary_unit_id,
        )
    };
    let seen = economy::query_units(&world, region, primary, viewer);
    let want: BTreeMap<_, _> = seen
        .iter()
        .map(|u| (u.id, economy::unit_state(&world, u).for_viewer(viewer)))
        .collect();
    assert_eq!(client.units, want, "units at tick {tick}");
    assert_eq!(
        client.buildings,
        economy::buildings(&world, viewer),
        "buildings at tick {tick}"
    );
    assert_eq!(
        client.players.values().cloned().collect::<Vec<_>>(),
        economy::player(&world, viewer)
            .into_iter()
            .collect::<Vec<_>>(),
        "player at tick {tick}"
    );
    assert_eq!(
        client.queues,
        fanout::move_queues(&world, viewer, seen.iter().map(|u| u.id)),
        "queues at tick {tick}"
    );
    let slots = &fixture.service.slots;
    let scores = diplomacy::scores::Scores::new(&world, slots);
    let mut held = client.diplomacy.clone().unwrap();
    held.revision = 0;
    let mut now = diplomacy::view(&world, slots, viewer, 0, false, Some(&scores)).unwrap();
    // The scoreboard is refreshed on its own beat.
    now.scoreboard.clone_from(&held.scoreboard);
    assert_eq!(held, now, "diplomacy at tick {tick}");
}

#[tokio::test]
async fn a_moving_camera_holds_what_a_snapshot_would_say() {
    let mut fixture = start_with(true).await;
    let id = fixture.ids[0];
    let home = fixture.placed[0];
    // The limit of ten views a second counts wall time otherwise.
    fixture.service.start_command_clock(id).await;
    {
        // Somebody else's people in sight of home come and go with the camera.
        let mut world = fixture.service.world.write().await;
        let mut placed = 0;
        for at in (0..144).map(|k| TileCoord::new(home.x - 4 + k % 12, home.y - 4 + k / 12)) {
            let at = aoe_core::WorldPosition::from_tile_center(at).unwrap();
            placed += usize::from(placed < 40 && world.spawn_villager(PlayerId(1), at).is_ok());
        }
        assert_eq!(placed, 40);
    }
    let mut client = Client::default();
    let mut revision = 1;
    for tick in 0..240_u32 {
        orders(
            &mut *fixture.service.world.write().await,
            tick,
            &fixture.placed,
        );
        fixture.service.tick().await;
        // Out over the neighbours and back, twice on some ticks.
        for step in 0..[0, 1, 2, 1][tick as usize % 4] {
            revision += 1;
            let out = 3 * (tick as i32 % 120 - 60).abs() + step;
            let base = view_region(TileCoord::new(home.x - out, home.y - out / 2));
            let config = fixture.service.world.read().await.config();
            let region: TileRect = base.clamp(config.width_tiles, config.height_tiles);
            fixture.service.subscribe(id, revision, region, true).await;
            while let Ok(message) = fixture.receivers[0].try_recv() {
                client.apply(message);
            }
        }
        while let Ok(message) = fixture.receivers[0].try_recv() {
            client.apply(message);
        }
        assert_current(&fixture, &client, tick).await;
    }
    assert!(client.moves > 200, "{} moves", client.moves);
    assert!(client.snapshots <= 2, "{} snapshots", client.snapshots);
    assert!(
        client.came > 60 && client.went > 60,
        "{} came into view and {} left it",
        client.came,
        client.went
    );
}

/// Messages waiting in the first session's queue, applied by the client.
fn drain(fixture: &mut Fixture, client: &mut Client) {
    while let Ok(message) = fixture.receivers[0].try_recv() {
        client.apply(message);
    }
}

/// Fills the first session's queue, as a browser that stops reading does.
async fn stall(fixture: &Fixture) {
    let sessions = fixture.service.sessions.lock().await;
    let noise = || GameplayServerMessage::Error {
        code: 429,
        message: "the browser is busy".to_owned(),
    };
    while sessions[&fixture.ids[0]].sender.try_send(noise()).is_ok() {}
}

/// Reads again until everything that waited has come.
async fn read_on(fixture: &mut Fixture, client: &mut Client) {
    let id = fixture.ids[0];
    while fixture.service.sessions.lock().await[&id].behind() {
        drain(fixture, client);
        tokio::task::yield_now().await;
    }
    drain(fixture, client);
}

#[tokio::test]
async fn a_client_that_stops_reading_gets_only_the_last_view_it_asked_for() {
    let mut fixture = start_with(true).await;
    let (id, home) = (fixture.ids[0], fixture.placed[0]);
    fixture.service.start_command_clock(id).await;
    let mut client = Client::default();
    for _ in 0..3 {
        fixture.service.tick().await;
    }
    drain(&mut fixture, &mut client);
    let snapshots = client.snapshots;
    stall(&fixture).await;
    // The first move waits for room; those after it only replace each other.
    let looks = |step: i32| view_region(TileCoord::new(home.x + 6 * step, home.y));
    let mut revision = client.revision;
    for step in 1..=20 {
        revision += 1;
        fixture
            .service
            .subscribe(id, revision, looks(step), true)
            .await;
        fixture.service.tick().await;
    }
    {
        let sessions = fixture.service.sessions.lock().await;
        let session = &sessions[&id];
        assert!(session.behind());
        assert_eq!(session.asked.unwrap().revision, revision);
        assert!(session.rebuild_buildings, "what it missed is owed");
    }
    // It reads again: first what waited, then one tick with the last view.
    read_on(&mut fixture, &mut client).await;
    assert!(client.revision < revision);
    fixture.service.tick().await;
    drain(&mut fixture, &mut client);
    assert_eq!(client.revision, revision);
    assert_eq!(client.moves, 2, "one move that waited and the last one");
    assert_eq!(client.snapshots, snapshots, "no snapshot was built for it");
    assert_eq!(client.fog.as_ref().unwrap().region, looks(20));
    assert_eq!(client.animals, revision, "it heard which animals are there");
    assert_current(&fixture, &client, 0).await;
}

/// Paused, or a recorded game at its end, whose clock waits without a pause.
#[tokio::test]
async fn a_view_asked_for_just_before_a_pause_comes_while_the_match_stands() {
    for paused in [true, false] {
        let mut fixture = start_with(true).await;
        let (id, home) = (fixture.ids[0], fixture.placed[0]);
        fixture.service.start_command_clock(id).await;
        let mut client = Client::default();
        for _ in 0..3 {
            fixture.service.tick().await;
        }
        drain(&mut fixture, &mut client);
        stall(&fixture).await;
        // The first view waits for room, the second for the first.
        let mut revision = client.revision;
        for step in 1..=2 {
            revision += 1;
            let region = view_region(TileCoord::new(home.x + 6 * step, home.y));
            fixture.service.subscribe(id, revision, region, true).await;
        }
        fixture.service.set_paused(paused);
        fixture.service.settle_paused().await;
        read_on(&mut fixture, &mut client).await;
        assert!(client.revision < revision, "it had not caught up yet");
        fixture.service.settle_paused().await;
        read_on(&mut fixture, &mut client).await;
        assert_eq!(client.revision, revision);
        assert_current(&fixture, &client, 0).await;
    }
}

/// Points the client's camera at `region` and takes the answer, and what
/// `ticks` ticks say after it.
async fn look(
    fixture: &mut Fixture,
    client: &mut Client,
    region: TileRect,
    close: bool,
    ticks: usize,
) {
    let (id, revision) = (fixture.ids[0], client.revision + 1);
    fixture.service.subscribe(id, revision, region, close).await;
    for _ in 0..ticks {
        fixture.service.tick().await;
    }
    drain(fixture, client);
    assert_eq!(client.revision, revision);
}

#[tokio::test]
async fn a_far_pan_with_the_fog_off_keeps_the_buildings_of_the_world() {
    let mut fixture = start_with(false).await;
    let (id, viewer) = (fixture.ids[0], fixture.viewers[0]);
    fixture.service.start_command_clock(id).await;
    fixture.service.see_everything(id, true).await;
    let primary = fixture.service.sessions.lock().await[&id].primary_unit_id;
    let town = view_region(fixture.placed[1]);
    let away = TileRect::from_xywh(0, 0, 32, 32);
    let mut client = Client::default();
    drain(&mut fixture, &mut client);
    // From the player's own view to the whole map: a snapshot.
    look(&mut fixture, &mut client, town, false, 1).await;
    let (snapshots, moves) = (client.snapshots, client.moves);
    let theirs = |client: &Client| client.buildings.values().any(|b| b.player != viewer);
    let buildings = client.buildings.clone();
    assert!(client.fog.as_ref().unwrap().disabled && theirs(&client));

    look(&mut fixture, &mut client, away, false, 0).await;
    assert!(client.went > 0, "the town's people are out of view");
    assert_eq!(client.buildings, buildings);
    look(&mut fixture, &mut client, town, false, 0).await;
    assert_eq!(client.buildings, buildings);
    assert_eq!((client.snapshots, client.moves), (snapshots, moves + 2));
    let world = fixture.service.world.read().await;
    let sight = Sight {
        player: viewer,
        all: true,
    };
    let seen = economy::query_units(&world, town, primary, sight);
    assert!(seen.iter().map(|u| u.id).eq(client.units.keys().copied()));
    drop(world);

    // Up close it holds its own buildings and those in view.
    look(&mut fixture, &mut client, away, true, 1).await;
    assert_eq!(client.snapshots, snapshots + 1);
    assert!(!theirs(&client));
    look(&mut fixture, &mut client, town, true, 1).await;
    assert!(theirs(&client));
}

#[tokio::test]
async fn a_slow_client_up_close_without_fog_is_not_told_that_what_it_left_was_razed() {
    let mut fixture = start_with(false).await;
    let (id, viewer) = (fixture.ids[0], fixture.viewers[0]);
    fixture.service.start_command_clock(id).await;
    fixture.service.see_everything(id, true).await;
    let town = view_region(fixture.placed[1]);
    let away = TileRect::from_xywh(0, 0, 32, 32);
    let mut client = Client::default();
    drain(&mut fixture, &mut client);
    look(&mut fixture, &mut client, town, true, 1).await;
    let theirs = |client: &Client| client.buildings.values().any(|b| b.player != viewer);
    assert!(theirs(&client));
    let (snapshots, razed) = (client.snapshots, client.razed);
    stall(&fixture).await;
    let mut revision = client.revision;
    // The first view waits for room, the second for the first.
    for region in [town, away] {
        revision += 1;
        fixture.service.subscribe(id, revision, region, true).await;
        fixture.service.tick().await;
    }
    read_on(&mut fixture, &mut client).await;
    assert!(theirs(&client));
    fixture.service.tick().await;
    drain(&mut fixture, &mut client);

    assert_eq!(client.revision, revision);
    assert!(!theirs(&client));
    assert_eq!(client.snapshots, snapshots + 2, "each view came whole");
    assert_eq!(client.razed, razed, "nothing was destroyed");
}

/// The browser asks for its view right after it changed its sight, but a tick
/// can come between the two.
#[tokio::test]
async fn a_tick_right_after_the_fog_came_back_razes_nothing_that_was_only_hidden() {
    let mut fixture = start_with(false).await;
    let (id, viewer) = (fixture.ids[0], fixture.viewers[0]);
    fixture.service.start_command_clock(id).await;
    fixture.service.see_everything(id, true).await;
    let town = view_region(fixture.placed[1]);
    let mut client = Client::default();
    drain(&mut fixture, &mut client);
    look(&mut fixture, &mut client, town, false, 1).await;
    assert!(client.buildings.values().any(|b| b.player != viewer));
    let (snapshots, razed) = (client.snapshots, client.razed);

    fixture.service.see_everything(id, false).await;
    fixture.service.tick().await;
    drain(&mut fixture, &mut client);
    assert_eq!(client.razed, razed, "hidden, not destroyed");
    assert_eq!(client.snapshots, snapshots + 1, "the view came whole");
    assert!(!client.fog.as_ref().unwrap().disabled);
    assert_current(&fixture, &client, 1).await;
    look(&mut fixture, &mut client, town, false, 1).await;
    assert_eq!(client.razed, razed);
    assert_current(&fixture, &client, 2).await;
}

#[tokio::test]
async fn a_moved_camera_does_not_send_the_known_resources_again() {
    let mut fixture = start_with(true).await;
    let (id, home) = (fixture.ids[0], fixture.placed[0]);
    fixture.service.start_command_clock(id).await;
    let mut client = Client::default();
    for _ in 0..3 {
        fixture.service.tick().await;
    }
    drain(&mut fixture, &mut client);
    let held = fixture.service.sessions.lock().await[&id].resource_revision;
    let next = view_region(TileCoord::new(home.x + 6, home.y));
    let revision = client.revision + 1;
    fixture.service.subscribe(id, revision, next, true).await;
    drain(&mut fixture, &mut client);
    assert_eq!((client.revision, client.moves), (revision, 1));
    let sessions = fixture.service.sessions.lock().await;
    assert_eq!(sessions[&id].resource_revision, held);
}

#[path = "camera_locks.rs"]
mod camera_locks;
#[path = "world_pan.rs"]
mod world_pan;
