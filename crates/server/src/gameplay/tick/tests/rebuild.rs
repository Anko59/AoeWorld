//! A session whose delivery misses a tick's building changes must still end
//! up with the buildings its viewer knows: nothing may leave it stale.
use super::scenario::{Fixture, start_with, view_region};

/// The scenario with every seat a person's: each session here is a browser, and an AI
/// realm's start-kit Steward (#1976) would change its Town Center on ticks an AI seat is not
/// shown.
async fn start_people() -> Fixture {
    start_with(true).await
}
use crate::gameplay::economy;
use crate::gameplay::sight::Sight;
use aoe_core::{EntityId, PlayerId, TileCoord};
use aoe_protocol::{GameplayBuildingState, GameplayServerMessage};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::task::Poll;

type Buildings = BTreeMap<EntityId, GameplayBuildingState>;

/// What a client holds after applying every message it was sent.
fn apply(client: &mut Buildings, fixture: &mut Fixture, index: usize) -> bool {
    let mut over_limit = false;
    while let Ok(message) = fixture.receivers[index].try_recv() {
        match message {
            GameplayServerMessage::Snapshot { buildings, .. } => {
                *client = buildings.into_iter().map(|b| (b.id, b)).collect();
            }
            GameplayServerMessage::Tick {
                changed_buildings,
                building_removals,
                ..
            } => {
                for building in changed_buildings {
                    client.insert(building.id, building);
                }
                for id in building_removals {
                    client.remove(&id);
                }
            }
            GameplayServerMessage::SubscriptionRejected { code: 413, .. } => over_limit = true,
            _ => {}
        }
    }
    over_limit
}

async fn known(fixture: &Fixture, viewer: PlayerId) -> Buildings {
    economy::buildings(&*fixture.service.world.read().await, viewer)
}

/// Places a house for `player` near its home at once, through the world.
async fn place_house(fixture: &Fixture, player: PlayerId) -> EntityId {
    let mut world = fixture.service.world.write().await;
    let home = fixture.placed[usize::from(player.0)];
    for dy in (-40..=40).step_by(3) {
        for dx in (-40..=40).step_by(3) {
            let at = TileCoord::new(home.x + dx, home.y + dy);
            if let Ok(id) = world.place_town_center(player, at) {
                return id;
            }
        }
    }
    panic!("no site for a building near {home:?}");
}

async fn settle(fixture: &mut Fixture, clients: &mut [Buildings], ticks: usize) {
    for _ in 0..ticks {
        fixture.service.tick().await;
    }
    for (index, client) in clients.iter_mut().enumerate() {
        apply(client, fixture, index);
    }
}

async fn assert_converged(fixture: &Fixture, clients: &[Buildings]) {
    for (index, client) in clients.iter().enumerate() {
        let viewer = fixture.viewers[index];
        let mut truth = known(fixture, viewer).await;
        let (everything, region) = {
            let sessions = fixture.service.sessions.lock().await;
            let session = &sessions[&fixture.ids[index]];
            (session.everything, session.subscription.unwrap().region)
        };
        if everything {
            // Its own buildings, and the live ones in the camera.
            let sight = Sight {
                player: viewer,
                all: true,
            };
            let world = fixture.service.world.read().await;
            truth = economy::subscription_buildings(&world, sight, Some(region));
        }
        for id in client.keys().chain(truth.keys()) {
            assert_eq!(
                client
                    .get(id)
                    .map(|b| (b.progress_permille, b.hp, b.construction)),
                truth
                    .get(id)
                    .map(|b| (b.progress_permille, b.hp, b.construction)),
                "the client of session {index} is stale about {id:?}"
            );
        }
        let sessions = fixture.service.sessions.lock().await;
        assert_eq!(
            sessions[&fixture.ids[index]].resident_buildings, truth,
            "the server baseline of session {index} is stale"
        );
    }
}

fn poll_once<F: Future + Unpin>(future: &mut F) -> impl Future<Output = ()> + '_ {
    std::future::poll_fn(move |cx| {
        let _ = Pin::new(&mut *future).poll(cx);
        Poll::Ready(())
    })
}

/// Starts a house for player 0 and returns it with the number of ticks it
/// needs to complete, found by running one fixture to completion.
async fn house_and_completion_ticks() -> usize {
    let fixture = start_people().await;
    let house = start_house(&fixture).await;
    for ticks in 1..2_000 {
        fixture.service.tick().await;
        if complete(&fixture, house).await {
            return ticks;
        }
    }
    let b = known(&fixture, PlayerId(0)).await.get(&house).cloned();
    panic!(
        "the house never completed: {:?}",
        b.map(|b| (b.progress_permille, b.construction))
    );
}

async fn complete(fixture: &Fixture, house: EntityId) -> bool {
    known(fixture, PlayerId(0))
        .await
        .get(&house)
        .is_some_and(|b| b.construction == aoe_protocol::ConstructionState::Complete)
}

/// Orders a house through the world on the first reachable site.
async fn start_house(fixture: &Fixture) -> EntityId {
    let mut world = fixture.service.world.write().await;
    let workers = world
        .units()
        .filter(|u| u.player == PlayerId(0) && u.kind == aoe_simulation::UnitKind::Villager)
        .map(|u| u.id)
        .take(4)
        .collect::<Vec<_>>();
    let home = fixture.placed[0];
    let mut offsets = (-30..=30)
        .step_by(3)
        .flat_map(|dy| (-30..=30).step_by(3).map(move |dx| (dx, dy)))
        .collect::<Vec<(i32, i32)>>();
    offsets.sort_by_key(|(dx, dy)| dx * dx + dy * dy);
    for (dx, dy) in offsets {
        let at = TileCoord::new(home.x + dx, home.y + dy);
        let kind = aoe_simulation::BuildingKind::House;
        if let Ok(id) = world.issue_build(PlayerId(0), &workers, kind, at, false) {
            return id;
        }
    }
    panic!("no reachable house site near {home:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_subscribe_that_races_the_tick_still_learns_the_ticks_buildings() {
    // The simulation is deterministic: a first run tells which tick completes
    // the house, a second one races exactly that tick.
    let completing = house_and_completion_ticks().await;
    let mut fixture = start_people().await;
    let house = start_house(&fixture).await;
    let mut clients = vec![Buildings::new(); fixture.ids.len()];
    settle(&mut fixture, &mut clients, completing - 1).await;
    assert!(!complete(&fixture, house).await);
    assert_converged(&fixture, &clients).await;
    let (session, region) = (fixture.ids[0], view_region(fixture.placed[0]));
    // The tick queues for command intake first. The subscribe holds the
    // world read lock while waiting behind it, so it publishes a pre-tick
    // baseline before the tick can advance. The later view capture must
    // deliver the house's completion to this new subscription.
    let held = fixture.service.sessions.lock().await;
    let mut tick = Box::pin(fixture.service.tick());
    poll_once(&mut tick).await;
    let mut subscribe = Box::pin(fixture.service.subscribe(session, 9, region, true));
    poll_once(&mut subscribe).await;
    drop(held);
    tokio::join!(tick, subscribe);
    apply(&mut clients[0], &mut fixture, 0);
    assert!(
        complete(&fixture, house).await,
        "the raced tick did not complete the house, so the race proved nothing"
    );
    settle(&mut fixture, &mut clients, 2).await;
    assert_converged(&fixture, &clients).await;
}

async fn fill_over_limit_region(fixture: &Fixture, home: TileCoord) {
    let crowd = {
        let mut world = fixture.service.world.write().await;
        let mut crowd = Vec::new();
        let mut n = 0;
        while crowd.len() <= aoe_protocol::MAX_SUBSCRIBED_UNITS {
            // Visitors standing in plain sight of the village.
            let at = TileCoord::new(home.x + 1 + n % 5, home.y + 1 + (n / 5) % 5);
            n += 1;
            let position = aoe_core::WorldPosition::from_tile_center(at).unwrap();
            if let Ok(id) = world.spawn_unit(PlayerId(9), position) {
                crowd.push(id);
            }
            if n > 400_000 {
                break;
            }
        }
        crowd
    };
    assert!(
        crowd.len() > aoe_protocol::MAX_SUBSCRIBED_UNITS,
        "the world refuses a crowd this size: {}",
        crowd.len()
    );
}

#[tokio::test]
async fn rejected_admin_views_never_watch_an_over_limit_region() {
    use crate::gameplay::Access;
    use aoe_protocol::GameplayServerMessage::{Snapshot, SubscriptionRejected};
    let fixture = start_people().await;
    let service = &fixture.service;
    let home = fixture.placed[3];
    fill_over_limit_region(&fixture, home).await;
    let region = view_region(home);
    let (sender, mut told) = tokio::sync::mpsc::channel(512);
    let (id, _) = service
        .register_access(Access::AdminMap, sender)
        .await
        .unwrap();
    let watching = || service.human_views.lock().unwrap().contains_key(&id);
    for revision in [1, 2] {
        if revision == 1 {
            // The first request waits for the tick to release the world.
            let held = service.world.write().await;
            service.subscribe(id, revision, region, true).await;
            drop(held);
        } else {
            // Player zero cannot see the crowd. Its view fits until fog lifts.
            service.subscribe(id, revision, region, true).await;
            let mut messages = std::iter::from_fn(|| told.try_recv().ok());
            assert!(messages.any(|m| matches!(m, Snapshot { .. })));
            while told.try_recv().is_ok() {}
            service.see_everything(id, true).await;
        }
        assert!(!watching());
        service.tick().await;
        let mut messages = std::iter::from_fn(|| told.try_recv().ok());
        assert!(messages.any(|m| matches!(m, SubscriptionRejected { code: 413, .. })));
        assert!(!watching());
        service.see_everything(id, false).await;
        assert!(!watching());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tick_skipped_for_an_over_limit_region_does_not_lose_buildings() {
    let mut fixture = start_people().await;
    let mut clients = vec![Buildings::new(); fixture.ids.len()];
    settle(&mut fixture, &mut clients, 3).await;
    let home = fixture.placed[3];
    fill_over_limit_region(&fixture, home).await;
    place_house(&fixture, PlayerId(3)).await;
    fixture.service.tick().await;
    let overloaded = apply(&mut clients[3], &mut fixture, 3);
    assert!(overloaded, "the region never went over the limit");
    // The view moves off the crowd (same revision), so delivery resumes.
    {
        let mut sessions = fixture.service.sessions.lock().await;
        let session = sessions.get_mut(&fixture.ids[3]).unwrap();
        let revision = session.subscription.unwrap().revision;
        session.subscription = Some(crate::gameplay::Subscription {
            revision,
            region: aoe_core::TileRect::from_xywh(home.x + 25, home.y + 25, 30, 30),
            unit_zoom: true,
        });
    }
    settle(&mut fixture, &mut clients, 3).await;
    assert_converged(&fixture, &clients).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn seeing_everything_rebuilds_the_buildings_baseline_of_that_session_alone() {
    let mut fixture = start_people().await;
    let mut clients = vec![Buildings::new(); fixture.ids.len()];
    settle(&mut fixture, &mut clients, 3).await;
    let fogged = clients[0].len();
    let others: Vec<_> = clients[1..].iter().map(Buildings::len).collect();
    let see = |on| {
        let (sessions, id) = (fixture.service.sessions.clone(), fixture.ids[0]);
        async move {
            sessions
                .lock()
                .await
                .get_mut(&id)
                .unwrap()
                .see_everything(on)
        }
    };
    let (on, off) = (see(true), see(false));
    on.await;
    settle(&mut fixture, &mut clients, 2).await;
    assert!(clients[0].len() > fogged, "it sees every building in view");
    let now: Vec<_> = clients[1..].iter().map(Buildings::len).collect();
    assert_eq!(now, others, "nobody else sees more");
    assert_converged(&fixture, &clients).await;
    place_house(&fixture, PlayerId(1)).await;
    settle(&mut fixture, &mut clients, 2).await;
    assert_converged(&fixture, &clients).await;
    off.await;
    settle(&mut fixture, &mut clients, 3).await;
    assert_eq!(clients[0].len(), fogged, "enemy buildings left again");
    assert_converged(&fixture, &clients).await;
}

#[tokio::test]
async fn a_guarded_subscription_can_exceed_the_limit_while_the_visible_region_fits() {
    use aoe_core::{TileRect, WorldPosition};

    let mut fixture = start_people().await;
    let service = &fixture.service;
    let viewer = fixture.viewers[0];
    let home = fixture.placed[0];
    let camera = TileCoord::new(home.x + 34, home.y);
    let visible = TileRect::from_xywh(camera.x - 5, camera.y - 5, 10, 10);
    let guarded = TileRect::from_xywh(camera.x - 69, camera.y - 69, 138, 138);
    let session = fixture.ids[0];
    let receiver = &mut fixture.receivers[0];
    while receiver.try_recv().is_ok() {}

    let primary = service.sessions.lock().await[&session].primary_unit_id;
    service.world.write().await.set_fog_disabled(true);
    {
        let mut world = service.world.write().await;
        let own = world.units().filter(|unit| unit.player == viewer).count();
        let position = world.unit(primary).unwrap().position;
        assert!(!visible.contains(position.tile_floor()));
        for _ in own..65_000 {
            world.spawn_villager(viewer, position).unwrap();
        }

        // Use actual passable tiles in each rectangle. Existing enemy
        // villagers also count against the viewer's subscription limit.
        let enemies = |world: &aoe_simulation::GameWorld, region| {
            world
                .query(region)
                .0
                .iter()
                .filter(|unit| unit.player != viewer)
                .count()
        };
        let band_count = enemies(&world, guarded) - enemies(&world, visible);
        for (region, inner, missing) in [
            (visible, None, 100 - enemies(&world, visible)),
            (guarded, Some(visible), 500 - band_count),
        ] {
            if missing == 0 {
                continue;
            }
            let position = (region.min.y..region.max.y)
                .flat_map(|y| (region.min.x..region.max.x).map(move |x| TileCoord::new(x, y)))
                .filter(|tile| inner.is_none_or(|inner| !inner.contains(*tile)))
                .filter_map(|tile| WorldPosition::from_tile_center(tile).ok())
                .find(|position| world.spawn_unit(PlayerId(9), *position).is_ok())
                .expect("passable enemy spawn tile");
            for _ in 1..missing {
                world.spawn_unit(PlayerId(9), position).unwrap();
            }
        }
        assert_eq!(
            economy::query_units(&world, guarded, primary, viewer).len(),
            65_600
        );
    }

    service.subscribe(session, 2, guarded, true).await;
    assert_eq!(
        receiver.try_recv().unwrap(),
        GameplayServerMessage::SubscriptionRejected {
            revision: 2,
            code: 413
        }
    );
    assert_eq!(
        service.sessions.lock().await[&session]
            .subscription
            .unwrap()
            .revision,
        1
    );

    service.subscribe(session, 3, visible, true).await;
    let GameplayServerMessage::Snapshot {
        revision, units, ..
    } = receiver.try_recv().unwrap()
    else {
        panic!("plain view did not produce a snapshot");
    };
    assert_eq!(revision, 3);
    assert_eq!(units.len(), 65_100);
    assert_eq!(
        units.iter().filter(|unit| unit.player == viewer).count(),
        65_000
    );
}

/// With time left a tick delivers before it ends; when the next tick is due it
/// leaves the delivery to run beside that one, and nothing is lost.
#[tokio::test]
async fn a_delivery_that_would_hold_up_the_next_tick_runs_beside_it() {
    let mut fixture = super::scenario::start().await;
    let service = &fixture.service;
    let waiting = || service.overlap.0.lock().unwrap().is_some();
    let now = std::time::Instant::now();
    let later = now + std::time::Duration::from_secs(600);
    service.tick_overlapped(false, Some(later)).await;
    assert!(!waiting());
    service.tick_overlapped(false, Some(now)).await;
    assert!(waiting());
    service.tick().await;
    assert!(!waiting());
    let mut ticks = Vec::new();
    while let Ok(message) = fixture.receivers[0].try_recv() {
        if let aoe_protocol::GameplayServerMessage::Tick { tick, .. } = message {
            ticks.push(tick.0);
        }
    }
    let last = service.world.read().await.tick().0;
    assert_eq!(ticks, [last - 2, last - 1, last]);
}

/// An overlapped delivery takes the next tick's inputs early. Who starts to see
/// everything after that must still hear of every building of that tick.
#[tokio::test]
async fn a_tick_prepared_before_a_person_saw_everything_still_tells_them_what_was_built() {
    let mut fixture = start_people().await;
    let mut clients = vec![Buildings::new(); fixture.ids.len()];
    settle(&mut fixture, &mut clients, 3).await;
    fixture.service.tick_overlapped(true, None).await;
    let id = fixture.ids[0];
    // The delivery holds the sessions until it has taken those inputs.
    let mut sessions = fixture.service.sessions.lock().await;
    sessions.get_mut(&id).unwrap().see_everything(true);
    drop(sessions);
    let town = view_region(fixture.placed[1]);
    fixture.service.subscribe(id, 2, town, true).await;
    let built = place_house(&fixture, PlayerId(1)).await;
    settle(&mut fixture, &mut clients, 1).await;
    assert!(clients[0].contains_key(&built));
    assert_converged(&fixture, &clients).await;
}
