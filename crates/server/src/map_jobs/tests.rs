use super::*;
use std::{future::Future, task::Poll};

pub(super) fn state_with_job() -> (AppState, u64, MapPackage) {
    let config = crate::Config {
        bind: "127.0.0.1:0".parse().expect("bind"),
        scenario: aoe_scenario::SMOKE,
        tick_hz: 20,
        asset_pack: None,
        map_package_directory: None,
        open_map_package: None,
        map_worker: None,
        geodata_cache_directory: ".cache/geodata".into(),
    };
    let state = AppState::new(&config, "publication-test").expect("state");
    let request = MapRequest::default();
    let (job, _) = state
        .map_jobs
        .try_lock()
        .expect("manager")
        .enqueue(
            request,
            request.estimate().expect("estimate"),
            PreparationPlan::fallback(),
        )
        .expect("enqueue");
    let package = MapPackage::new(MAP_GENERATOR_VERSION, request, Vec::new()).expect("package");
    (state, job.id, package)
}

#[tokio::test]
async fn cancellation_during_publication_wait_prevents_success_and_registration() {
    let (state, id, package) = state_with_job();
    let registry = state.map_packages.write().await;
    let mut pending = Box::pin(finish(&state, id, Ok(package)));
    assert!(
        std::future::poll_fn(|cx| Poll::Ready(pending.as_mut().poll(cx)))
            .await
            .is_pending()
    );
    assert_eq!(
        cancel(&state, id)
            .await
            .expect("cancel")
            .expect("job")
            .state,
        JobState::CancelRequested
    );
    drop(registry);
    pending.await;
    assert_eq!(
        status(&state, id).await.expect("job").state,
        JobState::Cancelled
    );
    assert!(state.map_packages.read().await.is_empty());
}
