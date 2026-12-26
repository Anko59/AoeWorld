//! A managed villager whose job yields nothing is given another one.
use super::*;

#[test]
fn a_managed_gatherer_without_a_harvest_is_reassigned() {
    check_reassigned(false);
}

#[test]
fn ai_march_reassigns_an_unproductive_gatherer() {
    check_reassigned(true);
}

fn check_reassigned(watch: bool) {
    let (mut w, steward, workers, _) = wood_realm(1);
    if watch {
        crate::game_world::tests::economy::fixture::watch_ai_march(&mut w);
    }
    reserves(&mut w, 30_000, 0, 30_000, 30_000);
    let worker = workers[0];
    for _ in 0..800 {
        w.advance();
        if w.unit(worker).unwrap().task == UnitTask::Gathering {
            break;
        }
    }
    assert_eq!(w.steward_controller(worker), Some(steward));
    assert_eq!(w.unit(worker).unwrap().task, UnitTask::Gathering);
    let failed = w.gather_tile(worker).unwrap();
    let mut refused = 0;
    // The watchdog samples on full visits: a stall is seen up to one full
    // visit later than with a sample every second.
    for _ in 0..20 * 25 + crate::STEWARD_RULES.full_visit_ticks {
        let accept = w.gather_tile(worker) != Some(failed);
        w.advance_with_resource_sink(&mut |_| {
            refused += usize::from(!accept);
            accept
        });
    }
    assert!(refused > 0);
    assert_eq!(w.steward_controller(worker), Some(steward));
    assert_ne!(w.gather_tile(worker), Some(failed));
    assert!(
        w.unit(worker).unwrap().carried.is_some() || resource_stock(&w, ResourceKind::Wood) > 0
    );
}
