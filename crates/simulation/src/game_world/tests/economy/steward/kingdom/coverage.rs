//! Every walking villager in an active territory ends up managed or Idle.
use super::*;

/// A "Moving" villager that does not move is invisible to the idle pass
/// (its task is not Idle) and to the stall watchdog (it is not yet managed).
#[test]
fn a_frozen_moving_villager_in_the_territory_is_recovered_and_employed() {
    let (mut w, steward, workers, node) = wood_realm(4);
    reserves(&mut w, 30_000, 0, 30_000, 30_000);
    let at = w.unit(workers[0]).unwrap().position.tile_floor();
    let strays = workers_near(&mut w, at, 4);
    for &id in &strays {
        let index = w.lookup[&id];
        w.units[index].state.task = UnitTask::Moving;
        let u = w.unit(id).unwrap();
        assert!(!u.moving && !u.planning, "the fixture must be frozen");
    }
    let everyone: Vec<_> = workers.iter().chain(&strays).copied().collect();
    advance(&mut w, 20 * 40);
    let managed = everyone
        .iter()
        .filter(|id| w.steward_controller(**id) == Some(steward))
        .count();
    let frozen = strays
        .iter()
        .filter(|id| {
            let u = w.unit(**id).unwrap();
            u.task == UnitTask::Moving && !u.moving && !u.planning
        })
        .count();
    eprintln!(
        "coverage: managed {managed}/{} frozen {frozen}/4 near {:?}",
        everyone.len(),
        node.tile
    );
    assert_eq!(frozen, 0, "frozen Moving villagers stayed frozen");
    assert_eq!(managed, everyone.len(), "every villager must be managed");
}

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
