use super::*;

#[test]
fn an_owner_move_clears_the_job_held_during_support_construction() {
    let (mut w, steward, workers, _) = wood_realm(1);
    let worker = workers[0];
    reserves(&mut w, 30_000, 1_000, 30_000, 30_000);
    for _ in 0..3_000 {
        w.advance();
        if w.gathering_kind(worker) == Some(ResourceKind::Wood)
            && w.unit(worker).unwrap().task == UnitTask::Gathering
        {
            break;
        }
    }
    assert_eq!(w.unit(worker).unwrap().task, UnitTask::Gathering);
    let camps: Vec<_> = w
        .player_buildings_of(PlayerId(0), BuildingKind::LumberCamp)
        .map(|b| b.id)
        .collect();
    for camp in camps {
        w.remove_building(camp);
    }
    reserves(&mut w, 0, 30_000, 30_000, 30_000);
    for _ in 0..2_000 {
        w.advance();
        if w.economy.builders.contains_key(&worker) && w.steward_has_held_job(worker) {
            let destination = distant_manual_destination(&w, w.unit(worker).unwrap().position);
            w.issue_move(worker, destination).unwrap();
            for _ in 0..200 {
                w.advance();
                assert!(!w.steward_has_held_job(worker));
                assert_eq!(w.steward_controller(worker), None);
                assert_eq!(
                    w.movement_order(worker).map(|o| o.destination),
                    Some(destination)
                );
            }
            return;
        }
    }
    panic!("expected a managed logger borrowed for support construction by {steward:?}");
}
