use super::*;
use aoe_map::{MAP_GENERATOR_VERSION, MapPackage, MapRequest, Ratio};
use aoe_protocol::GameplayServerMessage;
use axum::http::HeaderValue;

mod levels;
fn state() -> AppState {
    let config = crate::Config {
        bind: "127.0.0.1:0".parse().expect("address"),
        scenario: aoe_scenario::SMOKE,
        tick_hz: 20,
        asset_pack: None,
        map_package_directory: None,
        open_map_package: None,
        map_worker: None,
        geodata_cache_directory: ".cache/geodata".into(),
    };
    let mut state = AppState::new(&config, "skirmish-test").expect("state");
    state.skirmish = Arc::new(Skirmish::new());
    state
}

/// A 500-tile procedural package the state holds; returns its hash.
async fn small_map(state: &AppState) -> String {
    let request = MapRequest {
        requested_side_meters: 1_000,
        compression: Ratio::new(1, 1).expect("ratio"),
        ..MapRequest::default()
    };
    let package = MapPackage::new(MAP_GENERATOR_VERSION, request, Vec::new()).expect("package");
    let hash = package.content_hash_hex();
    state
        .map_packages
        .write()
        .await
        .insert(hash.clone(), package);
    hash
}

/// Connects a browser-like controller and returns its token header.
async fn controller(state: &AppState) -> HeaderMap {
    let gameplay = state.gameplay.read().await.clone();
    let (sender, receiver) = tokio::sync::mpsc::channel(64);
    std::mem::forget(receiver);
    let (_, welcome) = gameplay.register(None, sender).await;
    let GameplayServerMessage::Welcome {
        resume_token: token,
        ..
    } = welcome
    else {
        panic!("a controller welcome");
    };
    let mut headers = HeaderMap::new();
    let hex: String = token.0.iter().map(|byte| format!("{byte:02x}")).collect();
    headers.insert(
        "x-aoeworld-controller-token",
        HeaderValue::from_str(&hex).expect("header"),
    );
    headers
}

/// Waits up to a minute: a deadline for progress, not a speed bound. Ten
/// seconds expired under coverage instrumentation on dev (run 43590504145).
async fn until(state: &AppState, phase: Phase) -> Status {
    for _ in 0..2400 {
        let current = status(state).await;
        if current.phase == phase {
            return current;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("never reached {phase:?}: {:?}", status(state).await);
}

#[tokio::test]
async fn starter_authority_ends_when_an_unrelated_world_replaces_the_skirmish() {
    let state = state();
    let hash = small_map(&state).await;
    let starter = controller(&state).await;
    let _ = start(
        State(state.clone()),
        starter.clone(),
        Json(StartRequest {
            relic_victory: false,
            map_hash: hash.clone(),
            opponents: 0,
            save: None,
            civilisations: None,
            levels: None,
        }),
    )
    .await
    .unwrap();
    until(&state, Phase::Ready).await;
    // The original starter may cancel its own replacement.
    assert!(authorize(&state, &starter).await.is_ok());
    let replacement = self::state().gameplay.read().await.clone();
    *state.gameplay.write().await = replacement;
    // A page that reloads now must not wait for the replaced match.
    assert_eq!(status(&state).await.phase, Phase::Stopped);
    // No watcher sleep: authority must end synchronously with replacement.
    let refused = start(
        State(state.clone()),
        starter.clone(),
        Json(StartRequest {
            relic_victory: false,
            map_hash: hash,
            opponents: 0,
            save: None,
            civilisations: None,
            levels: None,
        }),
    )
    .await;
    assert_eq!(refused.err().map(|e| e.0), Some(StatusCode::FORBIDDEN));
    assert_eq!(
        stop(State(state.clone()), starter).await.err().map(|e| e.0),
        Some(StatusCode::FORBIDDEN)
    );
    let current = controller(&state).await;
    assert!(authorize(&state, &current).await.is_ok());
}

#[tokio::test]
async fn replacement_while_seating_opponents_stops_the_old_skirmish() {
    let state = state();
    let original = state.gameplay.read().await.world_id();
    {
        let mut inner = state.skirmish.lock();
        inner.status.id = 1;
        inner.status.phase = Phase::ConnectingAi;
        inner.starter_world = Some(original);
    }
    let replacement = self::state().gameplay.read().await.clone();
    assert_ne!(replacement.world_id(), original);
    *state.gameplay.write().await = replacement;
    watch(&state, 1).await;
    assert_eq!(state.skirmish.lock().status.phase, Phase::Stopped);
}
