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
    // Regression pin of the current output (Vassal works leave a Steward's
    // villagers to it, and return the ones they hired to an office): 157
    // foundations and 62 idle samples out of 4,860. Cost-weighted army upkeep
    // (a Militia bills 2 food a minute) moved these from 159 and 43.
    assert_eq!(total, 4_860);
    assert!(finished >= 157, "foundation throughput fell below baseline");
    assert!(idle <= 62, "idle share exceeded baseline: {idle}/{total}");
}

#[test]
fn vassal_works_never_take_a_villager_a_steward_owns_or_may_adopt() {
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
    advance(&mut w, 2);
    let wall = w
        .insert_building(
            player,
            BuildingKind::StoneWall,
            TileRect::from_xywh(94, 96, 1, 1),
            true,
        )
        .unwrap();
    let enemy = PlayerId(1);
    let raider = w.spawn_kind(enemy, UnitKind::Militia, at(93, 96)).unwrap();
    w.resolve_hit(
        (raider, enemy),
        wall,
        37,
        0,
        DamageKind::Melee,
        &mut Vec::new(),
    );
    assert!(w.building(wall).unwrap().hp < w.building(wall).unwrap().max_hp);
    let villagers: Vec<_> = (0..6)
        .map(|i| w.spawn_villager(player, at(80 + i, 78)).unwrap())
        .collect();
    for _ in 0..400 {
        w.advance();
        for &v in &villagers {
            let hired = w.economy.builders.get(&v).is_some_and(|task| {
                w.economy.dispatch.sites.get(&task.building) == Some(&Some(vassal))
            });
            // Only a villager the Steward found no work for may be lent, and
            // it stays the Steward's: nothing is taken before it adopts them.
            assert!(
                !hired || (w.steward_controller(v).is_some() && w.steward_found_no_work(v)),
                "Vassal works took a villager the Steward owns or may adopt"
            );
        }
    }
}
