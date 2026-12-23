use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn native_patch_backpressure_reserves_both_planes_and_growth_requires_idle() {
    let health = Health::default();
    assert!(health.idle().unwrap());
    health.state().uploads = MAX_UPLOADS - 1;
    assert!(
        !health.uploads_ready().unwrap(),
        "one free slot cannot admit a paired cell"
    );
    assert!(!health.idle().unwrap());
    health.state().uploads = MAX_UPLOADS - 2;
    assert!(health.uploads_ready().unwrap());
    health.state().uploads = 0;
    health.state().frames = 1;
    assert!(!health.idle().unwrap());
    health.state().frames = 0;
    assert!(health.idle().unwrap());
    assert!(health.state().waiting_since.is_none());
}

#[wasm_bindgen_test]
fn idle_native_demand_never_starts_an_unsubmitted_work_deadline() {
    let health = Health::default();
    assert!(health.uploads_ready().unwrap());
    assert!(health.state().waiting_since.is_none());
    health.state().frames = MAX_FRAMES;
    assert!(!health.uploads_ready().unwrap());
    assert!(health.state().waiting_since.is_none());
}

#[wasm_bindgen_test]
fn continuous_queue_progress_refreshes_the_unchanged_five_second_deadline() {
    let health = Health::default();
    {
        let mut state = health.state();
        state.frames = 2;
        state.waiting_since = Some(now() - DEADLINE_MS - 1.0);
    }
    health.completed(false);
    assert!(
        health.check().is_ok(),
        "one frame completed; the queue is progressing"
    );
    assert_eq!(health.state().frames, 1);
    health.completed(false);
    assert!(health.state().waiting_since.is_none());
}

#[wasm_bindgen_test]
fn a_queue_without_progress_still_expires_after_five_seconds() {
    let health = Health::default();
    let mut state = health.state();
    state.frames = 1;
    state.waiting_since = Some(now() - DEADLINE_MS - 1.0);
    drop(state);
    assert!(health.check().is_err());
}

#[wasm_bindgen_test]
fn one_upload_completion_can_retire_a_batch_without_retiring_later_work() {
    let health = Health::default();
    health.state().uploads = 10;
    health.state().frames = 1;
    health.retire(true, 8);
    assert_eq!(health.state().uploads, 2);
    assert_eq!(health.state().frames, 1);
    assert!(!health.idle().unwrap());
    health.retire(true, 2);
    assert!(!health.idle().unwrap());
    health.completed(false);
    assert!(health.idle().unwrap());
    assert!(health.state().waiting_since.is_none());
}
