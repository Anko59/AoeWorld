//! Public spectators observe only. The live admin map watches its close view (#2433).
use super::scenario::{SEATS, start_with};
use crate::gameplay::Access;
use aoe_core::{PlayerId, TileRect, WorldPosition};
use aoe_protocol::{GameplayClientMessage as C, GameplayServerMessage as M};
use std::collections::BTreeSet;
use tokio::sync::mpsc;

/// The units a new view showed, and whether it was without fog.
fn view(told: &mut mpsc::Receiver<M>) -> (usize, bool) {
    let mut shown = (0, false);
    while let Ok(message) = told.try_recv() {
        match message {
            M::Snapshot { units, .. } => shown.0 += units.len(),
            M::FogState(fog) => shown.1 |= fog.disabled,
            _ => {}
        }
    }
    shown
}

#[tokio::test(flavor = "multi_thread")]
async fn a_passive_spectator_sees_all_or_one_player_and_changes_nothing() {
    let plain = start_with(false).await;
    let watched = start_with(false).await;
    let service = &watched.service;
    let (sender, mut told) = mpsc::channel(64);
    let (id, _) = service
        .register_access(Access::Spectate, sender)
        .await
        .unwrap();
    let seats = service.presence().await;
    assert_eq!(seats, plain.service.presence().await, "it holds no seat");
    let enemy = watched.placed[1];
    let region = TileRect::from_xywh(enemy.x - 20, enemy.y - 20, 40, 40);
    service.subscribe(id, 1, region, true).await;
    let (everybody, open) = view(&mut told);
    assert!(everybody > 0 && open, "the whole live world");
    let unit = service.world.read().await.units().next().unwrap().id;
    let destination = WorldPosition::from_tile_center(enemy).unwrap();
    let order = C::MoveOrder {
        sequence: 1,
        entity_id: unit,
        destination,
        attack_move: false,
    };
    assert!(service.dispatch_client_message(id, order).await.is_none());
    assert!(matches!(told.try_recv(), Ok(M::Error { code: 403, .. })));
    service.see_everything(id, false).await;
    service.watch(id, PlayerId(0)).await;
    service.subscribe(id, 2, region, true).await;
    let (own, open) = view(&mut told);
    assert!(own < everybody && !open, "player 0 does not see there");
    // The other player's map counts come with that player's view, not up to
    // two seconds later; a camera that only moves needs none.
    let mut counted = Vec::new();
    for (revision, player) in [(3, 0), (4, 1), (5, 1)] {
        service.watch(id, PlayerId(player)).await;
        service.subscribe(id, revision, region, true).await;
        let answer = std::iter::from_fn(|| told.try_recv().ok());
        counted.push(answer.filter(|m| matches!(m, M::Minimap { .. })).count());
    }
    assert_eq!(counted, [0, 1, 0]);
    for _ in 0..40 {
        plain.service.tick().await;
        service.tick().await;
    }
    let (a, b) = (
        plain.service.world.read().await.canonical_hash(),
        service.world.read().await.canonical_hash(),
    );
    assert_eq!(a, b);
}

/// Its camera stands still, so nothing asks for a new view: the next tick must
/// bring one, never a correction of what the first player saw.
#[tokio::test]
async fn whoever_a_spectator_watches_next_is_shown_whole() {
    let watched = start_with(false).await;
    let service = &watched.service;
    let (sender, mut told) = mpsc::channel(64);
    let (id, _) = service
        .register_access(Access::Spectate, sender)
        .await
        .unwrap();
    // Whose units a whole view shows: a player's own are in it wherever they
    // are, so two villages of one size count the same.
    let mut shown = || {
        let told = std::iter::from_fn(|| told.try_recv().ok()).collect::<Vec<_>>();
        let of_units =
            |m: &&M| matches!(m, M::Snapshot { .. } | M::Tick { .. } | M::ViewMoved { .. });
        let Some(M::Snapshot { units, .. }) = told.iter().find(of_units) else {
            panic!("a player's view starts with a whole snapshot");
        };
        units.iter().map(|u| u.player).collect::<BTreeSet<_>>()
    };
    service.see_everything(id, false).await;
    service.watch(id, PlayerId(0)).await;
    let home = watched.placed[0];
    let region = TileRect::from_xywh(home.x - 20, home.y - 20, 40, 40);
    service.subscribe(id, 1, region, true).await;
    service.tick().await;
    assert!(shown().contains(&PlayerId(0)));
    // The village at the far end of the row sees nothing of the first one.
    let far = PlayerId(SEATS as u16 - 1);
    service.watch(id, far).await;
    service.tick().await;
    assert_eq!(shown(), BTreeSet::from([far]));
}

#[tokio::test]
async fn a_match_with_a_person_is_not_open_and_its_seats_see_their_own_realm() {
    assert!(!start_with(true).await.service.open_to_all());
    let mut fixture = start_with(false).await;
    assert!(!fixture.service.open_to_all(), "one person plays it");
    let id = fixture.ids[0];
    while fixture.receivers[0].try_recv().is_ok() {}
    fixture.service.see_everything(id, true).await;
    let told = fixture.receivers[0].try_recv().unwrap();
    assert!(matches!(told, M::Error { code: 403, .. }), "{told:?}");
    assert!(!fixture.service.sessions.lock().await[&id].everything);
}

#[tokio::test]
async fn only_the_live_admin_map_watches_its_admitted_close_view() {
    use aoe_simulation::HumanView;
    let fixture = start_with(false).await;
    let service = &fixture.service;
    assert!(service.spectator_access(false).is_none());
    let access = service.spectator_access(true).unwrap();
    let (sender, mut told) = mpsc::channel(512);
    let (id, _) = service.register_access(access, sender).await.unwrap();
    let region = TileRect::from_xywh(10, 10, 32, 32);
    let tile = region.min;
    let active = || {
        let views = service.human_views.lock().unwrap();
        views.get(&id).copied()
    };
    service.subscribe(id, 1, region, true).await;
    service.tick().await;
    {
        let world = service.world.read().await;
        assert!(world.watched_tile(tile));
        for seat in 0..SEATS {
            assert!(!world.building_visible_to(PlayerId(seat as u16), region));
        }
    }
    assert_eq!(active().unwrap().player, HumanView::SEES_ALL);
    assert!(view(&mut told).1);
    let invalid = TileRect::from_xywh(0, 0, 513, 10);
    service.subscribe(id, 2, invalid, true).await;
    assert_eq!(active().unwrap().region, region);
    let next = TileRect::from_xywh(320, 320, 32, 32);
    service.subscribe(id, 3, next, true).await;
    assert_eq!(active().unwrap().region, next);
    service.subscribe(id, 4, next, false).await;
    assert!(!active().unwrap().unit_zoom);
    service.subscribe(id, 5, region, true).await;
    service.see_everything(id, false).await;
    assert!(active().is_none());
    service.see_everything(id, true).await;
    assert!(active().is_none(), "still awaiting admission");
    service.tick().await;
    assert_eq!(active().unwrap().region, region);
    service.disconnect(id).await;
    assert!(active().is_none());
    for _ in 0..45 {
        service.tick().await;
    }
    assert!(!service.world.read().await.watched_tile(tile));
}

#[tokio::test]
async fn returning_to_an_unexplored_town_sends_the_same_sites_live_and_paused() {
    let fixture = start_with(false).await;
    let service = &fixture.service;
    let enemy = fixture.placed[SEATS - 1];
    let town = TileRect::from_xywh(enemy.x - 20, enemy.y - 20, 40, 40);
    let away = TileRect::from_xywh(10, 10, 32, 32);
    service.tick().await;
    let expected = {
        let world = service.world.read().await;
        assert!(!world.building_visible_to(PlayerId(0), town));
        world
            .buildings()
            .filter(|b| b.player == PlayerId((SEATS - 1) as u16) && !b.is_unstarted())
            .filter(|b| crate::gameplay::economy::overlaps(b.footprint, town))
            .map(|b| b.id)
            .collect::<BTreeSet<_>>()
    };
    assert!(!expected.is_empty());
    for access in [Access::Spectate, Access::AdminMap] {
        let (sender, mut told) = mpsc::channel(128);
        let (id, _) = service.register_access(access, sender).await.unwrap();
        for (i, (region, close)) in [
            (town, true),
            (away, true),
            (town, false),
            (town, true),
            (away, true),
            (town, true),
        ]
        .into_iter()
        .enumerate()
        {
            service.set_paused(i >= 3);
            service.subscribe(id, i as u64 + 1, region, close).await;
            if i >= 3 {
                service.settle_paused().await;
            } else {
                service.tick().await;
            }
            let shown = std::iter::from_fn(|| told.try_recv().ok())
                .find_map(|message| match message {
                    M::Snapshot { buildings, .. } => Some(
                        buildings
                            .into_iter()
                            .filter(|b| expected.contains(&b.id))
                            .map(|b| b.id)
                            .collect::<BTreeSet<_>>(),
                    ),
                    _ => None,
                })
                .expect("a new whole-map camera has a fresh baseline");
            if close && region == away {
                assert!(shown.is_empty());
            } else {
                assert_eq!(shown, expected, "camera step {i}");
            }
            while told.try_recv().is_ok() {}
        }
        service.disconnect(id).await;
        service.set_paused(false);
    }
}
