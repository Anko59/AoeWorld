use super::*;

#[tokio::test]
async fn sightings_wait_for_the_tick_in_progress() {
    let config = crate::Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        scenario: aoe_scenario::SMOKE,
        tick_hz: 10,
        asset_pack: None,
        map_package_directory: None,
        open_map_package: None,
        map_worker: None,
        geodata_cache_directory: ".cache/geodata".into(),
    };
    let state = AppState::new(&config, "test").unwrap();
    let service = state.gameplay.read().await.clone();
    let token: String = service.slots[0]
        .token
        .0
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let mut headers = HeaderMap::new();
    headers.insert("x-aoeworld-controller-token", token.parse().unwrap());
    let mut writer = service.world.write().await;
    let view = MapView {
        x: 128,
        y: 128,
        radius: 32,
    };
    let mut response = std::pin::pin!(intelligence(State(state), headers, Query(view)));
    assert!(futures_util::poll!(&mut response).is_pending());
    writer.advance();
    let tick = writer.tick().0;
    drop(writer);
    assert_eq!(response.await.unwrap().tick, tick);
}
