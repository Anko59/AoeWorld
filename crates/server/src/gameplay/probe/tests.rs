use super::*;
use aoe_core::Seed;
use aoe_protocol::GameplayServerMessage;
use std::sync::Arc;

#[tokio::test]
async fn retired_world_is_released_after_its_service_and_sessions_are_dropped() {
    let old = GameplayService::new(Seed(1));
    let replacement = GameplayService::new(Seed(2));
    let world = Arc::downgrade(&old.world);
    let (tx, mut rx) = tokio::sync::mpsc::channel(8);
    old.register(None, tx).await;
    old.retire(replacement.world_id()).await;
    assert!(matches!(
        rx.recv().await,
        Some(GameplayServerMessage::WorldReset { .. })
    ));
    assert!(old.sessions.lock().await.is_empty());
    drop(old);
    assert!(
        world.upgrade().is_none(),
        "the retired service must not pin its world"
    );
}

#[test]
fn process_sample_reports_rss_components_in_bytes_and_rejects_missing_or_invalid_units() {
    let status = "Name:\tgame\nVmRSS:\t  128 kB\nRssAnon: 99 kB\nRssFile: 25 kB\nRssShmem: 4 kB\n";
    let p = process::parse_status(status).unwrap();
    assert_eq!(p.rss_bytes, 128 * 1024);
    assert_eq!(p.anonymous_bytes, 99 * 1024);
    assert_eq!(p.file_bytes, 25 * 1024);
    assert_eq!(p.shared_memory_bytes, 4 * 1024);
    assert!(process::parse_status(&status.replace("99 kB", "99 B")).is_none());
    assert!(process::parse_status("VmRSS: 0 kB\n").is_none());
}

#[tokio::test]
async fn only_admin_counts_backing_storage_and_process_pages() {
    let service = GameplayService::new(Seed(5));
    let (tx, _rx) = tokio::sync::mpsc::channel(8);
    service.register(None, tx).await;
    let basic = serde_json::to_value(service.memory_usage().await).unwrap();
    let admin = serde_json::to_value(service.admin_memory(12345).await).unwrap();
    assert!(basic.get("simulation_bytes").is_none());
    assert!(basic.get("process").is_none());
    assert_eq!(admin["sessions"], 1);
    assert_eq!(admin["units"], basic["units"]);
    assert_eq!(admin["terrain_cache_bytes"], 12345);
    assert!(admin["delivery"]["sessions_bytes"].as_u64().unwrap() > 0);
    assert!(admin["simulation_bytes"]["unit_slots"].is_number());
    assert!(admin["accounted_heap_bytes"].as_u64().unwrap() > 12345);
    let unchanged = serde_json::to_value(service.admin_memory(0).await).unwrap();
    // Other tests can populate the process-wide snapshot store concurrently.
    let local = |sample: &serde_json::Value| {
        sample["accounted_heap_bytes"].as_u64().unwrap()
            - sample["navigation_heap_bytes"].as_u64().unwrap()
    };
    assert_eq!(local(&admin), local(&unchanged) + 12345);
}
