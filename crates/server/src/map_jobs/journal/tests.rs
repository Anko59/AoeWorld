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
