use super::*;
use aoe_map::ResourceOverlay;

#[path = "tests/memory.rs"]
mod memory;
#[path = "tests/regrowth.rs"]
mod regrowth;

#[derive(Debug)]
struct Flat;
impl EnvironmentPageProvider for Flat {
    fn page(
        &self,
        key: aoe_map::EnvironmentPageKey,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Arc<aoe_map::EnvironmentPage>, aoe_map::EnvironmentPageError> {
        if cancelled() {
            return Err(aoe_map::EnvironmentPageError::Cancelled);
        }
        Ok(Arc::new(aoe_map::EnvironmentPage::Elevation(elevation(
            key.level,
        ))))
    }
}
fn elevation(level: u8) -> aoe_map::ElevationPage {
    let side = if level == 0 { 2 } else { 1 };
    aoe_map::ElevationPage {
        level,
        x: 0,
        y: 0,
        width: side,
        height: side,
        geographic_height_centimeters: vec![0; usize::from(side).pow(2)],
    }
}
fn package() -> MapPackage {
    use aoe_map::*;
    MapPackage::with_prepared_environment(
        1,
        MapRequest {
            requested_side_meters: 3_840,
            ..MapRequest::default()
        },
        Vec::new(),
        ProjectionMetadata::default(),
        EnvironmentalProvenance::default(),
        PreparedEnvironment {
            samples_per_axis: 2,
            geographic_millimeters_per_sample: 1_920_000,
            page_samples: ENVIRONMENT_PAGE_SAMPLES,
            elevation: FieldPyramid {
                levels: (0..2)
                    .map(|level| PyramidLevel {
                        samples_per_axis: if level == 0 { 2 } else { 1 },
                        ordered_page_root: ordered_page_root(&[elevation(level)]).unwrap(),
                    })
                    .collect(),
            },
            water: None,
            vegetation: None,
            historical_land_use: None,
            hydrology_evidence: None,
        },
    )
    .unwrap()
}
fn node(package: &MapPackage) -> aoe_map::ResourceNode {
    let generator = package
        .generator_with_page_provider(Arc::new(Flat))
        .unwrap();
    (0..2)
        .find_map(|y| (0..2).find_map(|x| generator.chunk(x, y).ok()?.resources.into_iter().next()))
        .expect("fixture resource")
}

#[tokio::test]
async fn persisted_depletion_survives_service_recreation_and_failed_save_is_atomic() {
    let directory = tempfile::tempdir().unwrap();
    let package = package();
    let node = node(&package);
    let service = GameplayService::from_stored_map(
        package.clone(),
        Some(Arc::new(Flat)),
        Some(directory.path().to_owned()),
        &|| false,
    )
    .unwrap()
    .unwrap();
    let result = service
        .deplete_resource_persisted(node.id, node.initial_amount)
        .await
        .unwrap();
    assert!(result.directory_synced);
    assert!(result.depletion.became_nonblocking);
    let snapshot = service.resource_snapshot().await.unwrap();
    let restored = GameplayService::from_stored_map(
        package.clone(),
        Some(Arc::new(Flat)),
        Some(directory.path().to_owned()),
        &|| false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(restored.resource_snapshot().await.unwrap(), snapshot);
    let failed_directory = tempfile::tempdir().unwrap();
    let failed = GameplayService::from_stored_map(
        package,
        Some(Arc::new(Flat)),
        Some(failed_directory.path().to_owned()),
        &|| false,
    )
    .unwrap()
    .unwrap();
    std::fs::write(
        failed_directory.path().join("resource-overlays"),
        b"sentinel",
    )
    .unwrap();
    let before = failed.resource_snapshot().await.unwrap();
    assert!(failed.deplete_resource_persisted(node.id, 1).await.is_err());
    assert_eq!(failed.resource_snapshot().await.unwrap(), before);
}

#[tokio::test]
async fn concurrent_changes_serialize_and_corrupt_restore_is_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let package = package();
    let node = node(&package);
    let service = GameplayService::from_stored_map(
        package.clone(),
        Some(Arc::new(Flat)),
        Some(directory.path().to_owned()),
        &|| false,
    )
    .unwrap()
    .unwrap();
    let (first, second) = tokio::join!(
        service.deplete_resource_persisted(node.id, 1),
        service.deplete_resource_persisted(node.id, 1)
    );
    first.unwrap();
    second.unwrap();
    assert_eq!(service.resource_snapshot().await.unwrap().revision, 2);
    let overlays = directory.path().join("resource-overlays");
    let saved = std::fs::read_dir(&overlays)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    std::fs::write(saved, b"{broken").unwrap();
    assert!(
        GameplayService::from_stored_map(
            package,
            Some(Arc::new(Flat)),
            Some(directory.path().to_owned()),
            &|| { false }
        )
        .is_err()
    );
}

#[test]
fn forgetting_saved_resources_leaves_nothing_to_restore() {
    let directory = tempfile::tempdir().unwrap();
    let package = package();
    let overlays = directory.path().join("resource-overlays");
    let snapshot = ResourceOverlay::default().snapshot(package.content_hash);
    store::save(&overlays, &snapshot, 0, 0).unwrap();
    store::save_clock(&overlays, package.content_hash, 0, 5).unwrap();
    assert!(
        store::load(&overlays, package.content_hash)
            .unwrap()
            .is_some()
    );
    GameplayService::forget_saved_resources(directory.path(), package.content_hash).unwrap();
    assert!(
        store::load(&overlays, package.content_hash)
            .unwrap()
            .is_none()
    );
    // Forgetting a map with nothing saved is not an error.
    GameplayService::forget_saved_resources(directory.path(), package.content_hash).unwrap();
}

#[test]
fn bounded_storage_rejects_oversized_json_and_wrong_map_on_restore() {
    let directory = tempfile::tempdir().unwrap();
    let package = package();
    let overlays = directory.path().join("resource-overlays");
    let snapshot = ResourceOverlay::default().snapshot(package.content_hash);
    store::save(&overlays, &snapshot, 0, 0).unwrap();
    let saved = std::fs::read_dir(&overlays)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(&saved)
        .unwrap();
    // Storage covers the supported overlay; reject one byte beyond that
    // derived bound, independently of the unchanged per-message wire cap.
    file.set_len(store::MAX_SNAPSHOT_BYTES + 1).unwrap();
    assert!(matches!(
        store::load(&overlays, package.content_hash),
        Err(ResourceLifecycleError::TooLarge)
    ));
    let mut wrong = snapshot;
    wrong.map_content_hash = [7; 32];
    std::fs::write(
        saved,
        serde_json::to_vec(&store::Checkpoint {
            snapshot: wrong,
            tick: 0,
        })
        .unwrap(),
    )
    .unwrap();
    assert!(
        GameplayService::from_stored_map(
            package,
            Some(Arc::new(Flat)),
            Some(directory.path().to_owned()),
            &|| { false }
        )
        .is_err()
    );
}

#[tokio::test]
async fn stale_service_cannot_overwrite_a_newer_persisted_revision() {
    let directory = tempfile::tempdir().unwrap();
    let package = package();
    let node = node(&package);
    let first = GameplayService::from_stored_map(
        package.clone(),
        Some(Arc::new(Flat)),
        Some(directory.path().to_owned()),
        &|| false,
    )
    .unwrap()
    .unwrap();
    let stale = GameplayService::from_stored_map(
        package,
        Some(Arc::new(Flat)),
        Some(directory.path().to_owned()),
        &|| false,
    )
    .unwrap()
    .unwrap();
    let before = stale.resource_snapshot().await.unwrap();
    first.deplete_resource_persisted(node.id, 1).await.unwrap();
    assert!(matches!(
        stale.deplete_resource_persisted(node.id, 2).await,
        Err(ResourceLifecycleError::StaleRevision)
    ));
    assert_eq!(stale.resource_snapshot().await.unwrap(), before);
    assert_eq!(first.resource_snapshot().await.unwrap().revision, 1);
}

#[test]
fn interrupted_temporary_snapshot_is_recovered_without_accumulating_files() {
    let directory = tempfile::tempdir().unwrap();
    let snapshot = ResourceOverlay::default().snapshot([5; 32]);
    let temporary = directory
        .path()
        .join(format!("{}.resource-tmp", "05".repeat(32)));
    std::fs::write(&temporary, b"incomplete prior write").unwrap();
    assert!(store::save(directory.path(), &snapshot, 0, 0).unwrap());
    assert!(!temporary.exists());
    assert_eq!(
        store::load(directory.path(), [5; 32])
            .unwrap()
            .unwrap()
            .snapshot,
        snapshot
    );
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[track_caller]
fn resource_message(
    receiver: &mut tokio::sync::mpsc::Receiver<aoe_protocol::GameplayServerMessage>,
) -> aoe_protocol::ResourceState {
    while let Ok(message) = receiver.try_recv() {
        if let aoe_protocol::GameplayServerMessage::ResourceState(state) = message {
            return state;
        }
    }
    panic!("resource message was not published");
}

#[tokio::test]
async fn subscribers_receive_snapshot_delta_and_reconnect_snapshot() {
    use aoe_protocol::GameplayServerMessage;
    let directory = tempfile::tempdir().unwrap();
    let package = package();
    let node = node(&package);
    let service = GameplayService::from_stored_map(
        package,
        Some(Arc::new(Flat)),
        Some(directory.path().to_owned()),
        &|| false,
    )
    .unwrap()
    .unwrap();
    service.world.write().await.set_fog_disabled(true);
    let (sender, mut receiver) = tokio::sync::mpsc::channel(8);
    let (id, welcome) = service.register(None, sender).await;
    let GameplayServerMessage::Welcome { resume_token, .. } = welcome else {
        panic!("welcome");
    };
    service
        .subscribe(id, 1, aoe_core::TileRect::from_xywh(0, 0, 64, 64), true)
        .await;
    // Drain subscription frames so the tick and resource snapshot both fit.
    while receiver.try_recv().is_ok() {}
    service.tick().await;
    let initial = resource_message(&mut receiver);
    assert_eq!(initial.from_revision, None);
    assert_eq!(initial.revision, 0);
    let kit = service.world.read().await.starting_resources();
    assert!(
        !kit.is_empty(),
        "fixture needs supplemental starting resources"
    );
    let expected: Vec<_> = kit
        .iter()
        .map(|node| aoe_protocol::ResourceAmount {
            id: node.id,
            remaining: node.initial_amount,
        })
        .collect();
    assert_eq!(initial.changes, expected);
    assert!(
        service.sessions.lock().await[&id]
            .resident_resources
            .is_empty(),
        "fog-disabled sessions use the shared journal/snapshot instead of per-seat overlay copies"
    );
    let frame = GameplayServerMessage::ResourceState(initial.clone());
    assert_eq!(
        aoe_protocol::decode_gameplay_server(
            &aoe_protocol::encode_gameplay_server(&frame).unwrap()
        )
        .unwrap(),
        frame
    );
    service
        .deplete_resource_persisted(node.id, node.initial_amount)
        .await
        .unwrap();
    service.tick().await;
    let delta = resource_message(&mut receiver);
    assert_eq!(delta.from_revision, Some(0));
    assert_eq!(delta.revision, 1);
    assert_eq!(
        delta.changes,
        vec![aoe_protocol::ResourceAmount {
            id: node.id,
            remaining: 0
        }]
    );
    service.disconnect(id).await;
    let (sender, mut receiver) = tokio::sync::mpsc::channel(8);
    let (id, _) = service.register(Some(resume_token), sender).await;
    service
        .subscribe(id, 1, aoe_core::TileRect::from_xywh(0, 0, 64, 64), true)
        .await;
    while receiver.try_recv().is_ok() {}
    service.tick().await;
    let restored = resource_message(&mut receiver);
    assert_eq!(restored.from_revision, None);
    assert_eq!(restored.revision, 1);
    let mut expected = initial.changes;
    expected.extend(delta.changes);
    expected.sort_by_key(|change| change.id);
    assert_eq!(restored.changes, expected);
}

#[tokio::test]
async fn resource_backpressure_keeps_the_session_and_publishes_once_there_is_room() {
    let service =
        GameplayService::from_stored_map(package(), Some(Arc::new(Flat)), None, &|| false)
            .unwrap()
            .unwrap();
    // The four frames of the first view fill this queue; nobody reads yet.
    let (sender, mut receiver) = tokio::sync::mpsc::channel(4);
    let (id, _) = service.register(None, sender).await;
    let region = aoe_core::TileRect::from_xywh(0, 0, 64, 64);
    service.subscribe(id, 1, region, true).await;
    service.tick().await;
    assert!(service.sessions.lock().await.get(&id).is_some());
    // The overflow is delivered by a background task, and resources wait for
    // it: keep reading (yielding to that task) until a tick publishes them.
    for _ in 0..64 {
        while receiver.try_recv().is_ok() {}
        tokio::task::yield_now().await;
        service.tick().await;
        while let Ok(message) = receiver.try_recv() {
            if matches!(
                message,
                aoe_protocol::GameplayServerMessage::ResourceState(_)
            ) {
                return;
            }
        }
    }
    panic!("resources were never published after the queue drained");
}

#[test]
fn amounts_skip_held_values_and_report_new_depleted_and_regrowing_nodes_in_id_order() {
    use aoe_protocol::ResourceAmount;

    let node = |id, remaining| ResourceAmount { id, remaining };
    let held = [
        node(2, 100),
        node(4, 20),
        node(7, 0),
        node(8, 2),
        node(9, 3),
    ];
    let known = [node(1, 25), node(4, 0), node(7, 4), node(8, 2), node(12, 9)];
    assert_eq!(changed_amounts(&[], &known), known);
    assert!(changed_amounts(&held, &[]).is_empty());
    assert!(changed_amounts(&held, &held).is_empty());
    assert_eq!(
        changed_amounts(&held, &known),
        [node(1, 25), node(4, 0), node(7, 4), node(12, 9)]
    );
}

#[tokio::test]
async fn rust_seat_without_fog_reads_public_amounts_and_keeps_none() {
    use aoe_sdk::ResourceObservation;
    for disabled in [false, true] {
        let directory = tempfile::tempdir().unwrap();
        let service = GameplayService::from_stored_map(
            package(),
            Some(Arc::new(Flat)),
            Some(directory.path().to_owned()),
            &|| false,
        )
        .unwrap()
        .unwrap();
        service.world.write().await.set_fog_disabled(disabled);
        let (sender, _receiver) = tokio::sync::mpsc::channel(64);
        let (id, _) = service.register(None, sender).await;
        let period = service
            .mark_rust_ai(id, true, aoe_ai::Config::default().decision_hz)
            .await;
        service
            .subscribe(id, 1, aoe_core::TileRect::from_xywh(0, 0, 64, 64), false)
            .await;
        assert!(!service.world.read().await.starting_resources().is_empty());
        for _ in 0..period {
            service.tick().await;
        }
        let observation = service
            .ai_seats
            .take(id)
            .expect("one observation per period");
        assert!(matches!(
            observation.resources,
            Some(ResourceObservation::Snapshot(_))
        ));
        let whole = service.observe_seat(id).await.unwrap();
        assert_eq!(observation.resources, whole.resources);
        let sessions = service.sessions.lock().await;
        let seat = &sessions[&id];
        assert_eq!(seat.resource_revision.is_none(), disabled);
        assert!(seat.resident_fog.is_none());
        assert_eq!(seat.ai_fog_tick, observation.fog.as_ref().map(|f| f.tick));
        if !disabled {
            assert!(observation.fog.is_some());
        }
        if disabled {
            assert!(seat.resident_resources.is_empty());
        }
    }
}

#[path = "tests/paused.rs"]
mod paused;
