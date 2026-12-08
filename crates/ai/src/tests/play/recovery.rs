//! `ai/tests/test_worker_recovery.py`: the terrain survey for idle workers off camera.
use super::{eco, play_fresh};
use crate::tests::fake::{FakeWorld, base};

#[test]
fn idle_workers_off_camera_get_a_terrain_survey_before_castle_age() {
    let (units, buildings) = base(6);
    let mut world = FakeWorld::new(units, buildings);
    world.known_fn = Some(Box::new(|_| false));
    world.route_fn = Some(Box::new(|_, _| None));
    world.frontier_fn = Some(Box::new(|_, _| None));
    world.economy = Some(eco(0, 0, 0, 7, 10));
    let (mut brain, _) = play_fresh(&world);
    assert!(brain.board.worker_view_until > world.tick as i64);

    world.tick = brain.board.worker_view_until as u64;
    super::play(&world, &mut brain, &[]);
    assert_eq!(brain.board.worker_view_until, 0);
}
