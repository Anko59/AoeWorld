use super::*;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn vassal_foundations_share_villagers_with_the_economy() {
    let (mut w, vassal, _) = setup();
    let player = PlayerId(0);
    w.set_fog_disabled(true);
    let town = w
        .player_buildings_of(player, BuildingKind::TownCenter)
        .next()
        .unwrap()
        .id;
    let steward = w.spawn_kind(player, UnitKind::Steward, at(63, 64)).unwrap();
    w.issue_garrison(player, steward, town).unwrap();
    for i in 0..24 {
        w.spawn_villager(player, at(80 + i % 6, 78 + i / 6))
            .unwrap();
    }
    let existing: BTreeSet<_> = w.buildings().map(|b| b.id).collect();
    let mut idle = 0;
    let mut total = 0;
    let mut controlled = 0;
    let seconds = 180;
    let tick_hz = w.config.tick_hz;
    for _ in 0..seconds {
        advance(&mut w, tick_hz);
        for u in w
            .units()
            .filter(|u| u.player == player && u.kind == UnitKind::Villager && u.hp > 0)
        {
            total += 1;
            idle += usize::from(u.task == UnitTask::Idle && !u.moving && !u.planning);
            controlled += usize::from(w.vassal_controller(u.id).is_some());
        }
    }
    let newly_complete = w
        .buildings()
        .filter(|b| b.player == player && b.is_complete() && !existing.contains(&b.id))
        .count();
    eprintln!("{newly_complete} new own foundations complete in {seconds}s");
    let finished = w.vassal_status(vassal).unwrap().finished.count;
    eprintln!(
        "{finished} foundations in {seconds}s; idle {idle}/{total} villager-seconds; Vassal-controlled {controlled}/{total}"
    );
    assert_eq!(
        controlled, 0,
        "Vassals plan buildings and never own villagers"
    );
    // The same seeded scenario with Vassal rosters completed 68 foundations
    // and recorded 37 idle samples out of 4,860.
    assert_eq!(total, 4_860);
    assert!(finished >= 68, "foundation throughput fell below baseline");
    assert!(idle <= 37, "idle share exceeded baseline: {idle}/{total}");
}
