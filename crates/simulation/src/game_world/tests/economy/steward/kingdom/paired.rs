//! Same starting kingdoms, training policy and duration. Only the camera moves.
use super::*;

#[derive(Debug, Default, PartialEq, Eq)]
struct Output {
    delivered: [u64; 4],
    idle_ticks: usize,
    buildings: usize,
    farms: usize,
    trained: usize,
    idle_without_job: usize,
}

fn run(watched: bool, hands: usize) -> Output {
    let (mut w, steward, workers, _) = roomy_wood_realm(hands);
    reserves(&mut w, 900, 600, 300, 200);
    super::super::manager::training_on(&mut w, steward);
    w.set_unwatched_trips(true);
    w.set_human_seats(&[PlayerId(1)]);
    let x = if watched { 0 } else { 2000 };
    w.set_human_views(&[crate::HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(x, x, 512, 512),
        unit_zoom: true,
    }]);
    w.start_match_statistics(None);
    let mut result = Output::default();
    let mut complete: BTreeSet<_> = w
        .buildings()
        .filter(|b| b.is_complete())
        .map(|b| b.id)
        .collect();
    let mut villagers: BTreeSet<_> = workers.into_iter().collect();
    for _ in 0..6000 {
        w.advance();
        for u in w.units().filter(|u| u.kind == UnitKind::Villager) {
            result.trained += usize::from(villagers.insert(u.id));
            if w.worker_activity(&u) == UnitTask::Idle {
                result.idle_ticks += 1;
                result.idle_without_job += usize::from(w.gathering_kind(u.id).is_none());
            }
        }
        // Count completion transitions, including rebuilding a spent plot.
        for b in w.buildings() {
            if !b.is_complete() {
                complete.remove(&b.id);
            } else if complete.insert(b.id) {
                result.buildings += 1;
                result.farms += usize::from(b.kind == BuildingKind::Farm);
            }
        }
    }
    result.delivered = w.take_match_statistics().realms[0].villager_deliveries;
    result
}

/// Twelve towns that differ by one villager each. A single town is one course of events: one more
/// villager moves its idle time by more than a tenth, so idle time is compared over all of them. What
/// a town brings home, builds and trains must hold in every single one.
#[test]
fn paired_economy() {
    let mut idle = [[0; 2]; 2];
    for hands in 14..26 {
        let [watched, office] = [true, false].map(|watched| run(watched, hands));
        eprintln!("{hands} villagers: {watched:?} {office:?}");
        assert!(
            watched.delivered.iter().sum::<u64>() > 0
                && watched.trained > 0
                && watched.buildings > 0
        );
        assert!(
            office.delivered.iter().sum::<u64>() * 100
                >= watched.delivered.iter().sum::<u64>() * 95
        );
        assert!(office.buildings >= watched.buildings && office.farms >= watched.farms);
        assert!(office.trained >= watched.trained);
        for (sum, town) in idle.iter_mut().zip([&watched, &office]) {
            sum[0] += town.idle_ticks;
            sum[1] += town.idle_without_job;
        }
        if hands == 20 {
            assert_eq!(office, run(false, hands));
        }
    }
    let [watched, office] = idle;
    assert!(office[0] <= watched[0], "idle: {office:?}, {watched:?}");
    assert!(
        office[1] <= watched[1],
        "without a job: {office:?}, {watched:?}"
    );
}
