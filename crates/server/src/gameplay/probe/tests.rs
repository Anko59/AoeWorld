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
    let host = memory::HostStorage {
        terrain_cache_bytes: 12345,
        static_files_bytes: 88,
        tick_history_bytes: 91,
        minimap_cache_bytes: 36,
        environment_pages_bytes: 203,
    };
    let admin = serde_json::to_value(service.admin_memory(host).await).unwrap();
    assert!(basic.get("simulation_bytes").is_none());
    assert!(basic.get("process").is_none());
    assert_eq!(admin["sessions"], 1);
    assert_eq!(admin["units"], basic["units"]);
    assert_eq!(admin["terrain_cache_bytes"], 12345);
    assert!(admin["delivery"]["sessions_bytes"].as_u64().unwrap() > 0);
    assert!(admin["simulation_bytes"]["unit_slots"].is_number());
    assert!(admin["accounted_heap_bytes"].as_u64().unwrap() > 12345);
    let unchanged = serde_json::to_value(service.admin_memory(Default::default()).await).unwrap();
    // Other tests can populate the process-wide snapshot store concurrently.
    let local = |sample: &serde_json::Value| {
        sample["accounted_heap_bytes"].as_u64().unwrap()
            - sample["navigation_heap_bytes"].as_u64().unwrap()
    };
    assert_eq!(
        local(&admin),
        local(&unchanged) + 12345 + 88 + 91 + 36 + 203
    );
}

#[tokio::test]
async fn shared_movement_baselines_count_once_and_pending_maps_include_their_cells() {
    let service = GameplayService::new(Seed(5));
    let (tx, _rx) = tokio::sync::mpsc::channel(8);
    let (one, _) = service.register(None, tx.clone()).await;
    let (two, _) = service.register(None, tx).await;
    let moves = Arc::new(vec![aoe_protocol::MoveQueue {
        entity_id: aoe_core::EntityId(1),
        destinations: vec![aoe_core::WorldPosition::new(8, 8)],
        attack_move_mask: 0,
        order_ids: vec![7],
    }]);
    let expected = memory::vector(&moves)
        + memory::vector(&moves[0].destinations)
        + memory::vector(&moves[0].order_ids);
    let baseline = serde_json::to_value(service.admin_memory(Default::default()).await).unwrap();
    let units = vec![(3, aoe_core::PlayerId(1), 5); 41];
    let payload = memory::vector(&units);
    {
        let mut sessions = service.sessions.lock().await;
        sessions.get_mut(&one).unwrap().resident_move_queues = moves.clone();
        let other = sessions.get_mut(&two).unwrap();
        other.resident_move_queues = moves;
        other.pending_minimap = Some(GameplayServerMessage::Minimap {
            units,
            buildings: vec![],
            forces: vec![],
        });
    }
    let admin = serde_json::to_value(service.admin_memory(Default::default()).await).unwrap();
    assert_eq!(admin["delivery"]["move_queues_bytes"], expected);
    assert_eq!(admin["delivery"]["pending_minimaps"], 1);
    assert_eq!(
        admin["delivery"]["pending_bytes"].as_u64().unwrap(),
        baseline["delivery"]["pending_bytes"].as_u64().unwrap() + payload as u64
    );
}

#[test]
fn mappings_count_only_resident_pages_without_exposing_paths() {
    let smaps = "1000-2000 rw-p 0 00:00 0 [heap]\nSize: 64 kB\nRss: 8 kB\nPss: 8 kB\n\
        2000-3000 rw-p 0 00:00 0\nRss: 16 kB\n\
        3000-4000 r--s 0 00:02 1 /private place/navigation/a.bin\nRss: 4 kB\n\
        4000-5000 r--s 0 00:02 2 /private/pages/b.bin\nRss: 12 kB\n\
        5000-6000 r-xp 0 00:02 3 /private/server\nRss: 32 kB\n\
        6000-7000 rw-p 0 00:00 0 [stack]\nRss: 4 kB\n\
        7000-8000 r-xp 0 00:00 0 [vdso]\nRss: 4 kB\n";
    let report = serde_json::to_value(process::mappings(smaps.as_bytes()).unwrap()).unwrap();
    assert_eq!(report["rss_bytes"], 80 * 1024);
    assert_eq!(report["main_heap_bytes"], 8 * 1024);
    assert_eq!(report["anonymous_mapping_bytes"], 16 * 1024);
    assert_eq!(report["navigation_bytes"], 4 * 1024);
    assert_eq!(report["environment_page_bytes"], 12 * 1024);
    assert_eq!(report["other_file_bytes"], 32 * 1024);
    assert_eq!(report["stack_bytes"], 4 * 1024);
    assert_eq!(report["special_bytes"], 4 * 1024);
    assert!(!report.to_string().contains("private"));
    assert!(process::mappings(&b"Rss: 4 kB\n"[..]).is_none());
    assert!(process::mappings(smaps.replace("8 kB", "8 B").as_bytes()).is_none());
}
