//! One person sees the whole live world; no other seat learns of it (#2433),
//! and the game goes on as if the person's own units saw what the camera
//! shows (#2529).
use super::scenario::{Fixture, start_with};
use aoe_core::{EntityId, PlayerId, Seed, TileCoord, TileRect, WorldConfig, WorldPosition};
use aoe_protocol::{GameplayServerMessage as M, MAX_ECONOMY_BUILDINGS};
use aoe_simulation::{BuildingKind, GameWorld, LateGameSeat, WorldLimits};
use std::collections::BTreeSet;

fn arrived(fixture: &mut Fixture, index: usize) -> Vec<M> {
    std::iter::from_fn(|| fixture.receivers[index].try_recv().ok()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn seeing_everything_from_home_changes_nothing_for_the_game_or_another_seat() {
    // Slot 0 is the one person, the others are AI seats; the last session is
    // a second page of the person that keeps its own view. The person's camera
    // is over the own village, which runs in full detail either way.
    let mut plain = start_with(false).await;
    let mut watched = start_with(false).await;
    watched.service.set_sight(watched.ids[0], true).await;
    let mut enemies = false;
    for tick in 0..60 {
        plain.service.tick().await;
        watched.service.tick().await;
        let (a, b) = (
            plain.service.world.read().await.canonical_hash(),
            watched.service.world.read().await.canonical_hash(),
        );
        assert_eq!(a, b, "the world of tick {tick} differs");
        for index in 1..plain.ids.len() {
            assert_eq!(
                arrived(&mut plain, index),
                arrived(&mut watched, index),
                "session {index} was told something else at tick {tick}"
            );
        }
        for message in arrived(&mut watched, 0) {
            if let M::Tick { changed_units, .. } = message {
                enemies |= changed_units.iter().any(|unit| unit.player != PlayerId(0));
            }
        }
    }
    let region = TileRect::from_xywh(watched.placed[1].x - 20, watched.placed[1].y - 20, 40, 40);
    watched
        .service
        .subscribe(watched.ids[0], 2, region, true)
        .await;
    let view = arrived(&mut watched, 0);
    let place = |kind: fn(&M) -> bool| view.iter().position(kind).unwrap();
    assert!(
        place(|m| matches!(m, M::FogState(_))) < place(|m| matches!(m, M::WildlifeState { .. })),
        "the client knows whose view it is before it remembers an animal"
    );
    for message in view {
        match message {
            M::Snapshot {
                units, buildings, ..
            } => {
                enemies |= units.iter().any(|unit| unit.player == PlayerId(1));
                assert!(buildings.iter().any(|b| b.player == PlayerId(1)));
            }
            M::FogState(fog) => assert!(fog.disabled && fog.tiles.is_empty()),
            _ => {}
        }
    }
    assert!(enemies, "the person sees another realm");
}

#[tokio::test]
async fn the_map_counts_follow_the_view_at_once_when_it_changes() {
    let mut fixture = start_with(false).await;
    let home = fixture.placed[0];
    let region = TileRect::from_xywh(home.x - 20, home.y - 20, 40, 40);
    let id = fixture.ids[0];
    arrived(&mut fixture, 0);
    // The foreign men counted by map cell in the answer to each new view.
    let mut counted = Vec::new();
    for (revision, everything) in [(2, false), (3, true), (4, false)] {
        fixture.service.set_sight(id, everything).await;
        fixture.service.subscribe(id, revision, region, true).await;
        let mut fog = false;
        let mut men = None;
        for message in arrived(&mut fixture, 0) {
            match message {
                M::FogState(_) => fog = true,
                M::Minimap { forces, .. } => {
                    assert!(fog, "the client drops the old counts when the fog changes");
                    men = Some(forces.iter().map(|force| force.3).sum::<u32>());
                }
                _ => {}
            }
        }
        counted.push(men);
    }
    assert_eq!(
        counted[0], None,
        "a camera that only moves needs no new counts"
    );
    assert!(
        counted[1] > counted[2] && counted[2].is_some(),
        "{counted:?}"
    );
}

/// The simulation learns of the switch at once, also while the camera stands
/// still: it decides whether the place is played in full detail (#2529).
#[tokio::test]
async fn the_simulation_is_told_whether_the_camera_sees_through_the_fog() {
    use aoe_simulation::HumanView;
    let fixture = start_with(false).await;
    let id = fixture.ids[0];
    let enemy = fixture.placed[1];
    let region = TileRect::from_xywh(enemy.x - 20, enemy.y - 20, 40, 40);
    fixture.service.subscribe(id, 2, region, true).await;
    for (everything, player) in [
        (false, PlayerId(0)),
        (true, HumanView::SEES_ALL),
        (false, PlayerId(0)),
    ] {
        fixture.service.set_sight(id, everything).await;
        fixture.service.tick().await;
        let world = fixture.service.world.read().await;
        let mut views = world.human_views().iter();
        assert!(
            views.any(|view| view.player == player && view.region == region),
            "everything {everything}: {:?}",
            world.human_views()
        );
    }
}

#[tokio::test]
async fn no_seat_of_a_match_may_see_everything() {
    // Neither a person among others, nor the one person of a match, nor an AI.
    for shared in [true, false] {
        let fixture = start_with(shared).await;
        for id in &fixture.ids[..2] {
            fixture.service.see_everything(*id, true).await;
            let sessions = fixture.service.sessions.lock().await;
            assert!(!sessions[id].everything, "shared {shared}, session {id}");
        }
    }
}

#[tokio::test]
async fn a_paused_match_still_sends_every_building_of_the_whole_map() {
    let mut world = GameWorld::new(WorldConfig::new(1024, 1024, Seed(7)).unwrap()).unwrap();
    world.set_limits(WorldLimits::for_match(100));
    let count = MAX_ECONOMY_BUILDINGS + 100;
    let town = LateGameSeat {
        buildings: vec![(BuildingKind::House, count as u32)],
        radius: 480,
        ..LateGameSeat::default()
    };
    let enemy = world
        .seed_late_game(PlayerId(1), TileCoord::new(512, 512), &town)
        .unwrap();
    assert!(enemy.buildings > MAX_ECONOMY_BUILDINGS as u64);
    let at = WorldPosition::from_tile_center(TileCoord::new(2, 2)).unwrap();
    let primary = world.spawn_unit(PlayerId(0), at).unwrap();
    let service = crate::GameplayService::from_scale_world(world, primary);
    let (sender, mut receiver) = tokio::sync::mpsc::channel(64);
    let (id, _) = service.register(None, sender).await;
    let region = TileRect::from_xywh(256, 256, 512, 512);
    service.tick().await;
    service.set_paused(true);
    service.set_sight(id, true).await;
    service.subscribe(id, 1, region, false).await;
    let tick = service.world.read().await.tick();
    let mut held = BTreeSet::<EntityId>::new();
    for _ in 0..4 {
        service.settle_paused().await;
        tokio::task::yield_now().await;
        while let Ok(message) = receiver.try_recv() {
            match message {
                M::Snapshot { buildings, .. } => held.extend(buildings.iter().map(|b| b.id)),
                M::Tick {
                    changed_buildings, ..
                } => {
                    held.extend(changed_buildings.iter().map(|b| b.id));
                }
                _ => {}
            }
        }
    }
    assert_eq!(held.len() as u64, enemy.buildings, "a house is missing");
    assert_eq!(
        service.world.read().await.tick(),
        tick,
        "the match stayed paused"
    );
    // Nothing is left to send, so a paused match is quiet.
    service.settle_paused().await;
    assert!(receiver.try_recv().is_err());
}

#[tokio::test]
async fn what_the_camera_shows_comes_before_a_large_realms_other_buildings() {
    let mut world = GameWorld::new(WorldConfig::new(1024, 1024, Seed(7)).unwrap()).unwrap();
    world.set_limits(WorldLimits::for_match(100));
    let mut seed = |player, center, count, radius| {
        let town = LateGameSeat {
            buildings: vec![(BuildingKind::House, count)],
            radius,
            ..LateGameSeat::default()
        };
        world.seed_late_game(player, center, &town).unwrap()
    };
    // His own houses are older and more than one message holds.
    let own = seed(
        PlayerId(0),
        TileCoord::new(400, 400),
        MAX_ECONOMY_BUILDINGS as u32 + 100,
        380,
    );
    assert!(own.buildings > MAX_ECONOMY_BUILDINGS as u64);
    let theirs = seed(PlayerId(1), TileCoord::new(930, 930), 50, 60);
    let at = WorldPosition::from_tile_center(TileCoord::new(2, 2)).unwrap();
    let primary = world.spawn_unit(PlayerId(0), at).unwrap();
    let service = crate::GameplayService::from_scale_world(world, primary);
    let (sender, mut receiver) = tokio::sync::mpsc::channel(64);
    let (id, _) = service.register(None, sender).await;
    service.tick().await;
    service.set_sight(id, true).await;
    let region = TileRect::from_xywh(840, 840, 184, 184);
    for (revision, close) in [(1, true), (2, false), (3, true)] {
        service.subscribe(id, revision, region, close).await;
        tokio::task::yield_now().await;
        let mut shown = None;
        while let Ok(message) = receiver.try_recv() {
            if let M::Snapshot { buildings, .. } = message {
                assert_eq!(buildings.len(), MAX_ECONOMY_BUILDINGS);
                shown = Some(buildings.iter().filter(|b| b.player == PlayerId(1)).count());
            }
        }
        assert_eq!(shown, Some(theirs.buildings as usize), "view {revision}");
    }
}
