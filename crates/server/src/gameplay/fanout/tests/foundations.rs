use super::*;

#[tokio::test]
async fn no_fog_tick_orders_owned_plans_among_public_buildings() {
    use aoe_protocol::{GameplayServerMessage, encode_gameplay_server};

    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let owner = PlayerId(0);
    let tile = |x, y| TileCoord::new(x, y);
    let primary = world.initialize_village(owner, tile(20, 20)).unwrap();
    let worker = world
        .spawn_villager(
            owner,
            WorldPosition::from_tile_center(tile(40, 40)).unwrap(),
        )
        .unwrap();
    world.set_fog_disabled(true);
    let service = super::super::super::GameplayService::from_scale_world(world, primary);
    let (sender, mut receiver) = tokio::sync::mpsc::channel(32);
    let (session, _) = service.register(None, sender).await;
    service
        .subscribe(session, 1, TileRect::from_xywh(0, 0, 128, 128), true)
        .await;
    while receiver.try_recv().is_ok() {}
    let expected = {
        let mut world = service.world.write().await;
        let first = world.place_town_center(PlayerId(1), tile(48, 48)).unwrap();
        let plan = world
            .issue_build(
                owner,
                &[worker],
                aoe_simulation::BuildingKind::House,
                tile(64, 64),
                false,
            )
            .unwrap();
        let last = world.place_town_center(PlayerId(1), tile(80, 80)).unwrap();
        [first, plan, last]
    };
    service.tick().await;
    assert!(
        service
            .world
            .read()
            .await
            .building(expected[1])
            .unwrap()
            .is_unstarted()
    );
    while let Ok(message) = receiver.try_recv() {
        encode_gameplay_server(&message).expect("mixed building tick is valid on the wire");
        if let GameplayServerMessage::Tick {
            changed_buildings, ..
        } = message
        {
            let ids: Vec<_> = changed_buildings.iter().map(|b| b.id).collect();
            assert_eq!(ids, expected);
            return;
        }
    }
    panic!("no tick delivered");
}

#[test]
fn full_fanout_reveals_a_foundation_only_after_work_even_with_fog_disabled() {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let owner = PlayerId(0);
    let other = PlayerId(1);
    world
        .initialize_village(owner, TileCoord::new(20, 20))
        .unwrap();
    world.set_fog_disabled(true);
    let worker = world
        .spawn_villager(
            owner,
            // Touching the foundation's west side: work starts on the first tick.
            WorldPosition::new(64 * 1024 - 213, 64 * 1024 + 512),
        )
        .unwrap();
    let plan = world
        .issue_build(
            owner,
            &[worker],
            aoe_simulation::BuildingKind::House,
            TileCoord::new(64, 64),
            false,
        )
        .unwrap();
    let views = [owner, other].map(|viewer| View {
        session_id: u64::from(viewer.0),
        subscription: Subscription {
            revision: 1,
            region: TileRect::from_xywh(0, 0, 256, 256),
            unit_zoom: true,
        },
        vision: None,
        met_count: 0,
        fog_disabled: Some(true),
        everything: false,
        viewer,
        primary: worker,
        ai: false,
        watch_towns: false,
        rebuild: true,
    });
    let has_plan = |states: &BTreeMap<Sight, ViewerState>, player| {
        let Buildings::Full(buildings, private) = &states[&Sight { player, all: true }].buildings
        else {
            panic!("no-fog fanout builds a full view");
        };
        buildings.contains_key(&plan) || private.contains_key(&plan)
    };
    let private = viewer_states(&world, &views, &Changed::default());
    assert!(has_plan(&private, owner));
    assert!(!has_plan(&private, other));
    assert!(
        economy::subscription_buildings(&world, owner, Some(views[0].subscription.region))
            .contains_key(&plan)
    );
    assert!(
        !economy::subscription_buildings(&world, other, Some(views[1].subscription.region))
            .contains_key(&plan)
    );
    world.advance();
    assert!(!world.building(plan).unwrap().is_unstarted());
    let public = viewer_states(&world, &views, &Changed::default());
    assert!(has_plan(&public, owner));
    assert!(has_plan(&public, other));
    assert!(
        economy::subscription_buildings(&world, other, Some(views[1].subscription.region))
            .contains_key(&plan)
    );
}

#[tokio::test]
async fn strategic_subscription_delivers_foreign_buildings_outside_the_camera() {
    use aoe_protocol::GameplayServerMessage;

    let mut world = GameWorld::new(WorldConfig::new(1024, 1024, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let owner = PlayerId(0);
    let primary = world
        .initialize_village(owner, TileCoord::new(20, 20))
        .unwrap();
    let foreign = world
        .place_town_center(PlayerId(1), TileCoord::new(900, 900))
        .unwrap();
    let service = super::super::super::GameplayService::from_scale_world(world, primary);
    let (sender, mut receiver) = tokio::sync::mpsc::channel(32);
    let (session, _) = service.register(None, sender).await;
    let region = TileRect::from_xywh(0, 0, 128, 128);
    service.subscribe(session, 1, region, false).await;

    let snapshot = std::iter::from_fn(|| receiver.try_recv().ok())
        .find_map(|message| {
            if let GameplayServerMessage::Snapshot { buildings, .. } = message {
                Some(buildings)
            } else {
                None
            }
        })
        .expect("strategic subscription snapshot");
    assert!(snapshot.iter().any(|building| building.id == foreign));

    let added = service
        .world
        .write()
        .await
        .place_town_center(PlayerId(1), TileCoord::new(920, 920))
        .unwrap();
    service.tick().await;
    assert!(
        std::iter::from_fn(|| receiver.try_recv().ok()).any(|message| {
            matches!(message, GameplayServerMessage::Tick { changed_buildings, .. }
            if changed_buildings.iter().any(|building| building.id == added))
        })
    );
}
