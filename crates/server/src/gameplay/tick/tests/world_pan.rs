use super::*;

#[tokio::test]
async fn a_far_pan_with_the_fog_off_keeps_buildings_and_replaces_the_nearby_units() {
    let mut fixture = start_with(false).await;
    let (id, viewer) = (fixture.ids[0], fixture.viewers[0]);
    let service = &fixture.service;
    service.world.write().await.set_fog_disabled(true);
    let town = view_region(fixture.placed[1]);
    let away = TileRect::from_xywh(0, 0, 32, 32);
    let mut client = Client::default();
    let mut drain = |client: &mut Client| {
        while let Ok(message) = fixture.receivers[0].try_recv() {
            client.apply(message);
        }
    };
    drain(&mut client);
    // Crossing from the player's own view to the map needs a snapshot.
    service.subscribe(id, 2, town, false).await;
    service.tick().await;
    drain(&mut client);
    assert_eq!(client.snapshots, 2);
    assert!(client.fog.as_ref().unwrap().disabled);
    let buildings = client.buildings.clone();
    assert!(buildings.values().any(|b| b.player == PlayerId(1)));
    let units = client.units.clone();
    assert!(units.values().any(|u| u.player == PlayerId(1)));

    service.subscribe(id, 3, away, false).await;
    drain(&mut client);
    assert_eq!(client.moves, 1);
    assert!(client.went > 0);
    assert!(
        client
            .units
            .values()
            .all(|u| u.player == viewer || away.contains(u.position.tile_floor()))
    );
    assert_eq!(client.buildings, buildings);
    service.subscribe(id, 4, town, false).await;
    drain(&mut client);
    assert_eq!(client.moves, 2);
    assert_eq!(client.units, units);
    assert_eq!(client.buildings, buildings);
    assert_eq!(client.snapshots, 2);

    // In a close view only the player's buildings and those in view stay.
    service.subscribe(id, 5, away, true).await;
    drain(&mut client);
    assert_eq!(client.snapshots, 3);
    assert!(
        client
            .buildings
            .values()
            .all(|b| economy::building_in_camera(b, viewer, away))
    );
    assert!(client.buildings.len() < buildings.len());
    service.subscribe(id, 6, town, true).await;
    drain(&mut client);
    assert_eq!(client.snapshots, 4);
    assert!(client.buildings.values().any(|b| b.player == PlayerId(1)));
    service.subscribe(id, 7, town, false).await;
    drain(&mut client);
    assert_eq!(client.snapshots, 5);
    assert_eq!(client.buildings, buildings);
}
