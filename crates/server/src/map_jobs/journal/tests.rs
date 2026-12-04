use super::*;

fn manager_with_jobs() -> Manager {
    let request = MapRequest::default();
    let estimate = request.estimate().unwrap();
    let mut manager = Manager::default();
    manager
        .enqueue(request, estimate, PreparationPlan::fallback())
        .unwrap();
    manager
        .enqueue(request, estimate, PreparationPlan::fallback())
        .unwrap();
    manager
}

#[tokio::test]
async fn restart_recovers_history_and_ids_without_restarting_interrupted_work() {
    let directory = tempfile::tempdir().unwrap();
    let mut manager = manager_with_jobs();
    manager.jobs.get_mut(&1).unwrap().job.state = JobState::CancelRequested;
    persist(Some(directory.path()), &manager).await.unwrap();
    let mut restored = Manager::load(Some(directory.path()), &BTreeMap::new()).unwrap();
    assert_eq!(restored.jobs[&0].job.state, JobState::Failed);
    assert!(
        restored.jobs[&0]
            .job
            .error
            .as_ref()
            .unwrap()
            .contains("restarted")
    );
    assert_eq!(restored.jobs[&1].job.state, JobState::Cancelled);
    assert!(!restored.active());
    assert_eq!(restored.queued(), 0);
    let (next, start) = restored
        .enqueue(
            MapRequest::default(),
            MapRequest::default().estimate().unwrap(),
            PreparationPlan::fallback(),
        )
        .unwrap();
    assert_eq!(next.id, 2);
    assert_eq!(start, Some(2));
}

#[tokio::test]
async fn failed_enqueue_and_cancel_checkpoint_leave_live_state_unchanged() {
    let (mut state, id, _) = crate::map_jobs::tests::state_with_job();
    let directory = tempfile::tempdir().unwrap();
    let blocked = directory.path().join("blocked");
    fs::write(&blocked, b"not a directory").unwrap();
    state.map_package_directory = Some(blocked);
    let next_id = state.map_jobs.lock().await.next_id;
    let input = CreationRequest {
        request: MapRequest::default(),
        preparation: PreparationPreference::Automatic,
        hydrology_mode: crate::map_jobs::HydrologyMode::None,
    };
    assert!(crate::map_jobs::start(&state, input, None).await.is_err());
    assert_eq!(state.map_jobs.lock().await.next_id, next_id);
    assert!(crate::map_jobs::cancel(&state, id).await.is_err());
    let manager = state.map_jobs.lock().await;
    assert_eq!(manager.jobs[&id].job.state, JobState::Running);
    assert!(
        !manager.jobs[&id]
            .cancelled
            .load(std::sync::atomic::Ordering::Acquire)
    );
}

#[tokio::test]
async fn failed_completion_checkpoint_does_not_publish_or_start_queued_work() {
    let (mut state, id, package) = crate::map_jobs::tests::state_with_job();
    let directory = tempfile::tempdir().unwrap();
    let blocked = directory.path().join("blocked");
    fs::write(&blocked, b"not a directory").unwrap();
    state.map_package_directory = Some(blocked);
    let request = MapRequest::default();
    let (queued, _) = state
        .map_jobs
        .lock()
        .await
        .enqueue(
            request,
            request.estimate().unwrap(),
            PreparationPlan::fallback(),
        )
        .unwrap();
    crate::map_jobs::finish(&state, id, Ok(package)).await;
    assert!(state.map_packages.read().await.is_empty());
    let manager = state.map_jobs.lock().await;
    assert_eq!(manager.jobs[&id].job.state, JobState::Failed);
    assert!(
        manager.jobs[&id]
            .job
            .error
            .as_ref()
            .unwrap()
            .contains("storage failed")
    );
    assert_eq!(manager.jobs[&queued.id].job.state, JobState::Failed);
    assert_eq!(manager.jobs[&queued.id].job.request, request);
    assert!(!manager.active());
}

#[cfg(unix)]
#[tokio::test]
async fn restart_discovers_complete_orphans_without_claiming_job_success() {
    use std::os::unix::fs::PermissionsExt;
    let (mut state, id, package) = crate::map_jobs::tests::state_with_job();
    let directory = tempfile::tempdir().unwrap();
    state.map_package_directory = Some(directory.path().to_owned());
    persist(Some(directory.path()), &*state.map_jobs.lock().await)
        .await
        .unwrap();
    crate::map_store::persist(Some(directory.path()), &package).unwrap();
    let hash = package.content_hash_hex();
    let jobs = directory.path().join("jobs");
    fs::set_permissions(&jobs, fs::Permissions::from_mode(0o500)).unwrap();
    crate::map_jobs::finish(&state, id, Ok(package.clone())).await;
    fs::set_permissions(&jobs, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(state.map_packages.read().await.is_empty());
    assert_eq!(
        state.map_jobs.lock().await.jobs[&id].job.state,
        JobState::Failed
    );
    let packages = crate::map_store::load(Some(directory.path())).unwrap();
    assert!(packages.contains_key(&hash));
    let restored = Manager::load(Some(directory.path()), &packages).unwrap();
    assert_eq!(restored.jobs[&id].job.state, JobState::Failed);
    assert_eq!(restored.jobs[&id].job.content_hash, None);
}
